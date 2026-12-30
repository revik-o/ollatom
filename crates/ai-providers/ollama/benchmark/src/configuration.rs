use crate::{BenchmarkResult, DEFAULT_MODEL_IDENTIFIER};
use llm::{BasicToolDomains, CommandPattern, LlmOptions, ModelId, SamplingProfile};
use os::{SandboxNetworkPolicy, SandboxedCommandOptions};
use std::{collections::BTreeSet, env, ffi::OsString, path::PathBuf, thread};

pub const HELP: &str =
    "Usage: ollama-benchmark --workspace DIR --prompt FILE --system-prompt FILE --log FILE [--model ID]
Options:
  --num-ctx TOKENS                  Runtime context size (default 16384)
  --cpu-usage-percent PERCENT       Target CPU thread percentage 1-100 (default 90)
  --gpu-usage-percent PERCENT       Target GPU layer percentage 0-100 (default 90)
  --json-stdout                     Emit raw JSONL to stdout instead of formatted thinking/assistant text
  --optimize-context                Enable context compaction (default)
  --no-optimize-context             Disable context compaction
  --reasoning MODE                  auto, enabled, disabled, or a model-supported level (default auto)
  --sampling PROFILE                Sampling style: auto, precise, balanced, creative (default precise)
  --max-rounds COUNT                Maximum provider rounds (default 32)
  --overall-timeout-secs SECONDS    Overall model run timeout (default 1200)
  --temperature VALUE               Override sampling temperature
  --top-p VALUE                     Nucleus sampling threshold
  --top-k COUNT                     Maximum sampling candidates
  --min-p VALUE                     Minimum relative token probability
  --repeat-penalty VALUE            Repetition penalty
  --presence-penalty VALUE          Presence penalty (-2 to 2)
  --allow-command PATTERN           Repeat for authorized local commands
  --executable-search-directory DIR Repeat for trusted executable locations
  --read-only-directory DIR         Repeat for explicit read-only toolchain mounts
  --exclude-directory NAME          Repeat for directories omitted from file listings
  --allow-network                   Enable network access for authorized agent commands
  --enable-live-verification        Advertise managed background and local inspection tools
  --allow-local-port PORT           Explicitly authorize a local application port
  --read-only-files                 Advertise only filesystem read, list, and search tools
  --no-tools                        Run a tool-free model evaluation
  --context-file RELATIVE_PATH      Include a bounded workspace file as input
  --verify-program PROGRAM          Run an independent sandboxed verification command
  --verify-arg ARG                  Repeat for verification arguments
  --clear-path RELATIVE_PATH        Clear a workspace entry before verification
  --require-file RELATIVE_PATH      Require a nonempty workspace file after verification
  --expected-text TEXT              Require the final assistant text to match exactly
  --help                            Show this message";

#[derive(Debug)]
pub struct StageConfiguration {
    pub workspace: PathBuf,
    pub prompt: PathBuf,
    pub system_prompt: PathBuf,
    pub log: PathBuf,
    pub model: String,
    pub options: LlmOptions,
    pub max_rounds: u16,
    pub domains: BasicToolDomains,
    pub read_only_files: bool,
    pub enable_live_verification: bool,
    pub authorized_local_ports: BTreeSet<u16>,
    pub command_patterns: Vec<String>,
    pub command_options: SandboxedCommandOptions,
    pub excluded_directories: Vec<String>,
    pub context_files: Vec<PathBuf>,
    pub verification_program: Option<OsString>,
    pub verification_arguments: Vec<OsString>,
    pub clear_paths: Vec<PathBuf>,
    pub required_files: Vec<PathBuf>,
    pub expected_text: Option<String>,
    pub json_stdout: bool,
}

impl StageConfiguration {
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> BenchmarkResult<Self> {
        let mut arguments = arguments.into_iter();
        let mut workspace = None;
        let mut prompt = None;
        let mut system_prompt = None;
        let mut log = None;
        let mut model = None;
        let mut options = LlmOptions::default();

        options.context.optimization = true;
        options.generation.profile = SamplingProfile::Precise;
        options.transport.overall_timeout_ms = Some(1_200_000);

        let mut max_rounds = 32;

        options.local.context_size = Some(16_384);
        options.local.threads = threads_for_cpu_usage_percentage(90);
        options.local.gpu_usage_percentage = Some(90);

        let mut command_patterns = Vec::new();
        let mut command_options = SandboxedCommandOptions::new();
        let mut excluded_directories = Vec::new();
        let mut context_files = Vec::new();
        let mut verification_program = None;
        let mut verification_arguments = Vec::new();
        let mut clear_paths = Vec::new();
        let mut required_files = Vec::new();
        let mut expected_text = None;
        let mut no_tools = false;
        let mut read_only_files = false;
        let mut enable_live_verification = false;
        let mut json_stdout = false;
        let mut authorized_local_ports = BTreeSet::new();

        while let Some(argument) = arguments.next() {
            let flag = argument.into_string().map_err(|_| "option names must be UTF-8")?;

            match flag.as_str() {
                "--optimize-context" => {
                    options.context.optimization = true;
                    continue;
                }
                "--no-optimize-context" => {
                    options.context.optimization = false;
                    continue;
                }
                "--read-only-files" => {
                    read_only_files = true;
                    continue;
                }
                "--no-tools" => {
                    no_tools = true;
                    continue;
                }
                "--enable-live-verification" => {
                    enable_live_verification = true;
                    continue;
                }
                "--allow-network" => {
                    command_options = command_options.network_policy(SandboxNetworkPolicy::Allowed);
                    continue;
                }
                "--json-stdout" => {
                    json_stdout = true;
                    continue;
                }
                _ => {}
            }

            let value = arguments.next().ok_or_else(|| format!("missing value for {flag}"))?;

            match flag.as_str() {
                "--workspace" => workspace = Some(PathBuf::from(value)),
                "--prompt" => prompt = Some(PathBuf::from(value)),
                "--system-prompt" => system_prompt = Some(PathBuf::from(value)),
                "--log" => log = Some(PathBuf::from(value)),
                "--model" => model = Some(utf8_value(value, &flag)?),
                "--num-ctx" => options.local.context_size = Some(utf8_value(value, &flag)?.parse()?),
                "--cpu-usage-percent" => {
                    let percentage: u8 = utf8_value(value, &flag)?.parse()?;

                    if percentage == 0 || percentage > 100 {
                        return Err("--cpu-usage-percent must be between 1 and 100".into());
                    }

                    options.local.threads = threads_for_cpu_usage_percentage(percentage);
                }
                "--gpu-usage-percent" => {
                    let percentage: u8 = utf8_value(value, &flag)?.parse()?;

                    if percentage > 100 {
                        return Err("--gpu-usage-percent must be between 0 and 100".into());
                    }

                    options.local.gpu_usage_percentage = Some(percentage);
                }
                "--max-rounds" => {
                    max_rounds = utf8_value(value, &flag)?.parse()?;

                    if max_rounds == 0 {
                        return Err("--max-rounds must be positive".into());
                    }
                }
                "--overall-timeout-secs" => {
                    let seconds: u64 = utf8_value(value, &flag)?.parse()?;

                    options.transport.overall_timeout_ms = Some(
                        seconds
                            .checked_mul(1000)
                            .filter(|milliseconds| *milliseconds > 0)
                            .ok_or("--overall-timeout-secs must be positive and fit in milliseconds")?,
                    );
                }
                "--reasoning" => options.reasoning.mode = utf8_value(value, &flag)?.parse()?,
                "--sampling" => options.generation.profile = utf8_value(value, &flag)?.parse()?,
                "--temperature" => options.generation.temperature = Some(utf8_value(value, &flag)?.parse()?),
                "--top-p" => options.generation.diversity_threshold = Some(utf8_value(value, &flag)?.parse()?),
                "--top-k" => options.generation.max_token_choices = Some(utf8_value(value, &flag)?.parse()?),
                "--min-p" => options.generation.min_probability = Some(utf8_value(value, &flag)?.parse()?),
                "--repeat-penalty" => options.generation.repeat_penalty = Some(utf8_value(value, &flag)?.parse()?),
                "--presence-penalty" => options.generation.presence_penalty = Some(utf8_value(value, &flag)?.parse()?),
                "--allow-local-port" => {
                    let port: u16 = utf8_value(value, &flag)?.parse()?;

                    if port == 0 {
                        return Err("--allow-local-port must be nonzero".into());
                    }

                    authorized_local_ports.insert(port);
                }
                "--allow-command" => {
                    let pattern = utf8_value(value, &flag)?;
                    CommandPattern::new(&pattern)?;
                    command_patterns.push(pattern);
                }
                "--executable-search-directory" => command_options = command_options.executable_search_directory(value),
                "--read-only-directory" => command_options = command_options.additional_read_only_directory(value),
                "--exclude-directory" => excluded_directories.push(utf8_value(value, &flag)?),
                "--context-file" => context_files.push(PathBuf::from(value)),
                "--verify-program" => verification_program = Some(value),
                "--verify-arg" => verification_arguments.push(value),
                "--clear-path" => clear_paths.push(PathBuf::from(value)),
                "--require-file" => required_files.push(PathBuf::from(value)),
                "--expected-text" => expected_text = Some(utf8_value(value, &flag)?),
                _ => return Err(format!("unknown option: {flag}").into()),
            }
        }

        if enable_live_verification
            && (no_tools
                || read_only_files
                || command_patterns.is_empty()
                || authorized_local_ports.is_empty()
                || command_options.network_policy != SandboxNetworkPolicy::Allowed)
        {
            return Err("--enable-live-verification requires writable files, --allow-network, authorized commands and at least one --allow-local-port".into());
        }

        if !enable_live_verification && !authorized_local_ports.is_empty() {
            return Err("--allow-local-port requires --enable-live-verification".into());
        }

        if no_tools && !command_patterns.is_empty() {
            return Err("--no-tools cannot be combined with --allow-command".into());
        }

        if command_patterns.is_empty() && command_options.network_policy == SandboxNetworkPolicy::Allowed {
            return Err("--allow-network requires an explicitly authorized command".into());
        }

        if verification_program.is_none() && (!verification_arguments.is_empty() || !clear_paths.is_empty()) {
            return Err("verification arguments and clear paths require --verify-program".into());
        }

        let domains = if no_tools {
            BasicToolDomains::NONE
        } else if command_patterns.is_empty() {
            BasicToolDomains::FILESYSTEM
        } else {
            BasicToolDomains::LOCAL
        };

        Ok(Self {
            workspace: workspace.ok_or("--workspace is required")?,
            prompt: prompt.ok_or("--prompt is required")?,
            system_prompt: system_prompt.ok_or("--system-prompt is required")?,
            log: log.ok_or("--log is required")?,
            model: normalize_model(model.as_deref())?,
            options,
            max_rounds,
            domains,
            read_only_files,
            enable_live_verification,
            authorized_local_ports,
            command_patterns,
            command_options,
            excluded_directories,
            context_files,
            verification_program,
            verification_arguments,
            clear_paths,
            required_files,
            expected_text,
            json_stdout,
        })
    }
}

fn threads_for_cpu_usage_percentage(percentage: u8) -> Option<u32> {
    let available_threads = thread::available_parallelism().ok()?.get();
    let scaled_threads = available_threads
        .saturating_mul(usize::from(percentage))
        .checked_div(100)?
        .max(1);
    u32::try_from(scaled_threads).ok().or(Some(u32::MAX))
}

fn utf8_value(value: OsString, option: &str) -> BenchmarkResult<String> {
    value
        .into_string()
        .map_err(|_| format!("{option} requires UTF-8 text").into())
}

fn normalize_model(value: Option<&str>) -> BenchmarkResult<String> {
    let environment_model = env::var("OLLAMA_BENCHMARK_MODEL").ok();

    let model = value
        .or(environment_model.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(DEFAULT_MODEL_IDENTIFIER);

    let model = if model.rsplit('/').next().is_some_and(|name| name.contains(':')) {
        model.to_owned()
    } else {
        format!("{model}:latest")
    };

    Ok(ModelId::new(model)?.as_str().to_owned())
}
