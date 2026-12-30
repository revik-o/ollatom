# Ollama benchmark

The benchmark runs one local development stage per invocation. Each run starts a fresh conversation, works in the explicitly selected workspace and writes a JSONL log outside that workspace.

## Run a stage

```sh
ollama-benchmark \
  --workspace ./work \
  --prompt ./prompts/stage.md \
  --system-prompt ./prompts/system.md \
  --log ./logs/stage.jsonl \
  --model gemma4:e2b
```

The default context is 16,384 tokens, context compaction is enabled, and reasoning mode is auto, and sampling is precise. Use `--num-ctx` and `--no-optimize-context` for context controls. Select reasoning mode with `--reasoning auto|enabled|disabled|<level>` and sampling style with `--sampling auto|precise|balanced|creative`. With auto sampling, the model's native sampling defaults apply. The `--temperature`, `--top-p`, `--top-k`, `--min-p`, `--repeat-penalty`, and `--presence-penalty` flags override the selected sampling profile individually. Each model run is limited to 32 provider rounds and 1,200 seconds by default. Override these limits with `--max-rounds` and `--overall-timeout-secs`. Requested options and the round limit are recorded in the stage log.

Create the workspace and log directories first. The default tool domain is workspace filesystem operations. Command execution requires an explicit `--allow-command` pattern for each authorized command. Patterns use the runtime's anchored command-matching syntax. Additional executable directories and read-only toolchain directories can be supplied with `--executable-search-directory` and `--read-only-directory`; only supply the directories required by the stage. Commands have network access denied by default. `--allow-network` enables it for authorized agent commands, such as installing benchmark dependencies.

Use `--read-only-files` to advertise only file listing, search and reading tools within the filesystem domain. Select `--no-tools` for an evaluation-only run. Use repeated `--context-file` options to include bounded workspace files in the prompt. A judge can require an exact final verdict using `--expected-text`.

An independent verification command can be supplied with `--verify-program` and repeated `--verify-arg`. It runs through the same OS sandbox with network access denied. Repeated `--require-file` arguments verify nonempty regular files. `--clear-path` clears explicitly named workspace outputs before independent verification. No stage-specific language, framework or output path is built into the runner.

Logs contain all received run stream items, the serialized run result, elapsed time, token usage and independent verification results. A run exits successfully only after a normal assistant stop and all configured checks pass. Ctrl+C requests cancellation.

## Run the bundled React scenario

```sh
./run-real.sh
```

The launcher uses the tool versions from the repository's mise configuration. It locates Node and the actual Rust toolchain executables, supplies their installation directories read-only and builds the benchmark binary. Each run creates a fresh private directory under `target/release/ollama-run.*` for its workspace and logs, so previous runs remain available.

It starts a local Ollama daemon only if the configured local endpoint is unavailable; it stops only the daemon it launched. An unavailable remote endpoint fails immediately. Set `OLLAMA_BENCHMARK_MODEL` to select another model. The default is `gemma4:e2b`.

The external scenario runs the Rust version check and three React stages in separate fresh model conversations against the same workspace. The generator is pinned to create-vite 9.2.1. Each React stage runs an independent build and verifies the expected output files. If a stage fails, the launcher stops and prints the artifact directory.

Set `OLLAMA_BENCHMARK_JUDGE_MODEL` to an optional separate model for tool-free semantic evaluation of each React stage after deterministic verification. The judge receives the relevant bounded file contents and must return PASS. Failed or unavailable judges stop the scenario, with their logs retained for review.

Enable managed background tools with `--enable-live-verification`, `--allow-network`, an explicit command pattern and one or more `--allow-local-port PORT` options. The runtime restricts local inspection to explicitly authorized loopback ports. The bundled React scenario authorizes Vite on port 5173 with strict port binding in stages 3 and 4 and checks port availability before and after each run. Set `OLLAMA_BENCHMARK_TIMEOUT_SECS` to override the stage 4 timeout (default 1,800 seconds).

The browser inspector uses a trusted Node installation, Playwright package and Chromium executable when available. The launcher configures the installed desktop Playwright package. Set `OLLATOM_INSPECTION_NODE`, `OLLATOM_INSPECTION_PLAYWRIGHT`, and `OLLATOM_INSPECTION_CHROMIUM` to absolute trusted paths for other installations. Browser rendering only retrieves resources from the authorized local origin. When browser rendering is unavailable, inspection returns bounded HTTP evidence. Screenshot artifacts are stored in `logs/screenshots` with metadata in JSONL logs.
