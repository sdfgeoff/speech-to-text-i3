mod app;

use app::{config::AppConfig, history::HistoryStore};
use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "speech-to-text")]
#[command(about = "Local tray speech-to-text daemon")]
struct Cli {
    /// Enable verbose logging for this run
    #[arg(short = 'v', long = "verbose")]
    verbose: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let bootstrap = app::paths::bootstrap()?;
    let config = AppConfig::load_or_create(&bootstrap.config_file)?;
    let history = HistoryStore::load_or_create(&bootstrap.history_file, config.history_limit)?;

    println!(
        "Initialized speech-to-text: verbose={}, hotkey={}, history_items={}",
        cli.verbose,
        config.hotkey,
        history.entries().len()
    );

    Ok(())
}
