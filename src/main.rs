use clap::{Parser, Subcommand};

#[allow(dead_code)] // ponytail: drop this allow in Task 3, when `index` uses the client
mod llm;

/// Free legal information assistant for India: retrieves the rule and its exceptions, with sources.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Build the vector index from the source units
    Index,
    /// Ask one question on the command line
    Ask { question: String },
    /// Serve the web UI and API
    Serve,
    /// Run the three-mode evaluation
    Eval,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Index => anyhow::bail!("`index` arrives in Task 3"),
        Command::Ask { .. } => anyhow::bail!("`ask` arrives in Task 5"),
        Command::Serve => anyhow::bail!("`serve` arrives in Task 6"),
        Command::Eval => anyhow::bail!("`eval` arrives in Task 8"),
    }
}
