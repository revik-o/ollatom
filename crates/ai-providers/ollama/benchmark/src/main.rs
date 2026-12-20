use ollama_benchmark::{BenchmarkResult, HELP, StageConfiguration, run_stage};

#[tokio::main]
async fn main() -> BenchmarkResult<()> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len() == 1 && arguments[0] == "--help" {
        println!("{HELP}");
        return Ok(());
    }
    run_stage(StageConfiguration::parse(arguments)?).await
}
