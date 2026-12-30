#!/usr/bin/env bash
set -euo pipefail
umask 077

is_local_ollama_host() {
    local host="${1:-127.0.0.1:11434}"
    [[ "$host" =~ ^(https?://)?(localhost|127\.0\.0\.1|\[::1\])(:[0-9]+)?/?$ ]]
}

stop_process() {
    local process_id="$1" seconds="$2" deadline
    deadline=$((SECONDS + seconds))
    kill "$process_id" 2>/dev/null || true

    while kill -0 "$process_id" 2>/dev/null && ((SECONDS < deadline)); do
        sleep 0.1
    done

    if kill -0 "$process_id" 2>/dev/null; then
        kill -KILL "$process_id" 2>/dev/null || true
        deadline=$((SECONDS + 2))
        while kill -0 "$process_id" 2>/dev/null && ((SECONDS < deadline)); do
            sleep 0.1
        done
    fi

    if ! kill -0 "$process_id" 2>/dev/null; then
        wait "$process_id" 2>/dev/null || true
    fi
}

run_with_timeout() {
    local seconds="$1"
    shift
    "$@" &
    local process_id=$! deadline=$((SECONDS + seconds))

    while kill -0 "$process_id" 2>/dev/null; do
        if ((SECONDS >= deadline)); then
            stop_process "$process_id" 1
            return 124
        fi

        sleep 0.1
    done

    wait "$process_id"
}

resolve_executable() {
    local executable

    executable="$(command -v "$1")" || {
        echo "Required executable is missing: $1" >&2
        return 1
    }

    [[ -f "$executable" && -x "$executable" ]] || {
        echo "Required executable is not an executable file: $1" >&2
        return 1
    }

    python3 -c 'import os,sys; print(os.path.realpath(sys.argv[1]))' "$executable"
}

toolchain_directories() {
    local node_executable npm_executable rust_sysroot cargo_executable rust_executable directory installation executable
    node_executable="$(resolve_executable node)" || return
    npm_executable="$(resolve_executable npm)" || return
    resolve_executable rustc >/dev/null || return
    resolve_executable cargo >/dev/null || return
    rust_sysroot="$(rustc --print sysroot)" || return
    rust_sysroot="$(cd "$rust_sysroot" && pwd -P)" || return
    rust_executable="$rust_sysroot/bin/rustc"
    [[ -x "$rust_executable" ]] || rust_executable="$(resolve_executable rustc)" || return
    cargo_executable="$rust_sysroot/bin/cargo"
    [[ -x "$cargo_executable" ]] || cargo_executable="$(resolve_executable cargo)" || return

    for executable in "$node_executable" "$npm_executable" "$rust_executable" "$cargo_executable"; do
        directory="$(dirname "$executable")"
        installation="$(dirname "$directory")"

        if [[ "$directory" == / || "$installation" == / ]]; then
            echo "Refusing filesystem-root toolchain mount: $executable" >&2
            return 1
        fi

        printf '%s\n' --executable-search-directory "$directory" --read-only-directory "$installation"
    done

    [[ "$rust_sysroot" != / ]] || return 1
    printf '%s\n' --read-only-directory "$rust_sysroot"
}

verify_rust_versions() {
    python3 - "$1" <<'PYTHON'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as log:
    for line in log:
        record = json.loads(line)
        if record.get("kind") == "outcome":
            outcome = record["result"].get("Ok", {})
            records = outcome.get("response", {}).get("tool_executions", [])
            outputs = []
            for execution in records:
                output = execution["output"]
                if output.get("outcome") != "success":
                    continue
                result = output.get("content", {}).get("result", {})
                if result.get("status") == "succeeded":
                    outputs.extend(result.get("terminal_logs", {}).get("standard_output", "").splitlines())
            if not all(any(line.startswith(prefix) for line in outputs) for prefix in ("rustc ", "cargo ")):
                sys.exit("Stage 1 did not record both successful Rust toolchain version checks")
            sys.exit(0)
sys.exit("Stage 1 has no completed outcome")
PYTHON
}

main() {
    local script_directory repository_directory release_directory release_executable workspace logs
    local model_identifier judge_model server_log_path
    run_directory=""
    server_process_identifier=""
    script_directory="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
    repository_directory="$(cd -- "$script_directory/../../../.." && pwd)"
    cd "$repository_directory"

    if [[ "${OLLATOM_BENCHMARK_ACTIVATED:-}" != 1 ]]; then
        exec mise exec -- env OLLATOM_BENCHMARK_ACTIVATED=1 "$script_directory/run-real.sh" "$@"
    fi

    command -v ollama >/dev/null || { echo "ollama CLI is required" >&2; return 1; }
    command -v python3 >/dev/null || { echo "python3 is required for scenario verification" >&2; return 1; }
    export OLLATOM_INSPECTION_NODE="$(command -v node)"
    if [[ -d "$repository_directory/apps/desktop/node_modules/playwright" ]]; then
        export OLLATOM_INSPECTION_PLAYWRIGHT="$repository_directory/apps/desktop/node_modules/playwright"
    fi
    local toolchain_output
    toolchain_output="$(toolchain_directories)" || return
    local toolchain_options=()

    while IFS= read -r toolchain_option; do
        toolchain_options+=("$toolchain_option")
    done <<< "$toolchain_output"

    release_directory="$repository_directory/target/release"
    release_executable="$release_directory/ollama-benchmark"
    mkdir -p "$release_directory"
    cargo build --release --manifest-path "$script_directory/Cargo.toml" --target-dir "$repository_directory/target"
    run_directory="$(mktemp -d "$release_directory/ollama-run.XXXXXXXX")"
    workspace="$run_directory/workspace"
    logs="$run_directory/logs"
    mkdir -p "$workspace" "$logs"
    server_log_path="$logs/ollama-server.log"
    model_identifier="${OLLAMA_BENCHMARK_MODEL:-gemma4:e2b}"
    judge_model="${OLLAMA_BENCHMARK_JUDGE_MODEL:-}"

    cleanup() {
        local status=$?
        trap - EXIT INT TERM

        if [[ -n "$server_process_identifier" ]]; then
            stop_process "$server_process_identifier" 10
        fi

        printf 'Benchmark artifacts: %s\n' "$run_directory" >&2

        exit "$status"
    }
    trap cleanup EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM

    if ! run_with_timeout 5 ollama list >"$logs/discovery.txt" 2>&1; then
        if ! is_local_ollama_host "${OLLAMA_HOST:-}"; then
            echo "Configured remote Ollama server is unavailable" >&2
            return 1
        fi

        ollama serve >"$server_log_path" 2>&1 &
        server_process_identifier=$!
        local ready=0 attempt

        for ((attempt=0; attempt<60; attempt+=1)); do
            if run_with_timeout 5 ollama list >"$logs/discovery.txt" 2>&1; then
                ready=1
                break
            fi

            if ! kill -0 "$server_process_identifier" 2>/dev/null; then
                break
            fi

            sleep 1
        done

        if ((ready == 0)); then
            echo "Ollama server did not become ready" >&2
            tail -n 40 "$server_log_path" >&2 || true

            return 1
        fi
    fi

    ollama pull "$model_identifier"
    ollama show "$model_identifier" >"$logs/model-info.txt"

    if [[ -n "$judge_model" && "$judge_model" != "$model_identifier" ]]; then
        ollama pull "$judge_model"
    fi

    local stage
    for stage in 1 2 3 4; do
        local stage_options=()
        local system_prompt="$script_directory/prompts/system.md"

        if [[ "$stage" == 1 ]]; then
            stage_options+=(--read-only-files --allow-command 'rustc --version' --allow-command 'cargo --version')
        else
            stage_options+=(--allow-command 'npm run build' --allow-command 'npm install' --allow-network)

            if [[ "$stage" == 2 ]]; then
                stage_options+=(--allow-command 'npm create vite@9\.2\.1 \. -- --template react-ts --no-interactive')
            fi

            stage_options+=(--verify-program npm --verify-arg run --verify-arg build --clear-path dist
                            --require-file package.json --require-file dist/index.html)

            if ((stage >= 3)); then
                system_prompt="$logs/system-$stage.md"
                cat "$script_directory/prompts/system.md" "$script_directory/prompts/live-verification.md" >"$system_prompt"
                stage_options+=(--require-file src/components/TodoItem.tsx
                    --enable-live-verification --allow-local-port 5173
                    --allow-command 'npm run dev -- --host 127\.0\.0\.1 --port 5173 --strictPort')
            fi

            if ((stage >= 4)); then
                stage_options+=(--overall-timeout-secs "${OLLAMA_BENCHMARK_TIMEOUT_SECS:-1800}")
            fi

            if ((stage >= 4)); then stage_options+=(--require-file src/components/TodoPage.tsx --require-file src/App.tsx); fi
        fi

        if ! "$release_executable" --workspace "$workspace" --prompt "$script_directory/prompts/stage-$stage.md" \
            --system-prompt "$system_prompt" --log "$logs/stage-$stage.jsonl" \
            --model "$model_identifier" --sampling precise --exclude-directory node_modules \
            "${toolchain_options[@]}" "${stage_options[@]}"; then
            echo "Stage $stage failed; inspect $logs/stage-$stage.jsonl" >&2
            return 1
        fi

        if [[ "$stage" == 1 ]]; then
            verify_rust_versions "$logs/stage-1.jsonl"
        elif [[ -n "$judge_model" ]]; then
            local judge_files=(--context-file package.json --context-file src/App.tsx)
            if ((stage >= 3)); then judge_files+=(--context-file src/components/TodoItem.tsx); fi
            if ((stage >= 4)); then judge_files+=(--context-file src/components/TodoPage.tsx); fi
            "$release_executable" --workspace "$workspace" --prompt "$script_directory/prompts/stage-$stage.md" \
                --system-prompt "$script_directory/prompts/judge-system.md" --log "$logs/judge-$stage.jsonl" \
                --model "$judge_model" --sampling precise --no-tools --expected-text PASS "${judge_files[@]}"
        fi
    done
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
