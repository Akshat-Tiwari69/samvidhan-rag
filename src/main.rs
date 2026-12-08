use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Parser, Subcommand};

// ponytail: these allows go as later tasks call the rest (Task 4 search, Task 5 chat).
#[allow(dead_code)]
mod answer;
#[allow(dead_code)]
mod index;
#[allow(dead_code)]
mod llm;
#[allow(dead_code)]
mod retrieve;
#[allow(dead_code)]
mod source;
mod web;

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
    Index {
        /// Units file; defaults to data/constitution.json, or data/seed.json until that exists.
        /// data/coverage.json is always included.
        #[arg(long)]
        units: Option<PathBuf>,
    },
    /// Ask one question on the command line
    Ask {
        question: String,
        /// Retrieval mode (the model-alone baseline is eval-only)
        #[arg(long, default_value = "expanded", value_parser = ["flat", "expanded"])]
        mode: String,
    },
    /// Serve the web UI and API on 127.0.0.1
    Serve {
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
    /// Run the three-mode evaluation
    Eval,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Index { units } => run_index(units).await,
        Command::Ask { question, mode } => run_ask(&question, &mode).await,
        Command::Serve { port } => run_serve(port).await,
        Command::Eval => anyhow::bail!("`eval` arrives in Task 8"),
    }
}

async fn run_index(units: Option<PathBuf>) -> anyhow::Result<()> {
    let started = Instant::now();
    let units_path = units.unwrap_or_else(|| {
        let full = PathBuf::from("data/constitution.json");
        if full.exists() {
            full
        } else {
            PathBuf::from("data/seed.json")
        }
    });
    let sources = source::load_sources(Path::new("data/sources.json"))?;
    let units = source::load_units(&[&units_path, Path::new("data/coverage.json")], &sources)?;
    source::load_links(Path::new("data/links.json"), &units)?; // fail before embedding, not after
    let segs: Vec<String> = units.iter().flat_map(source::segments).collect();
    let longest = segs.iter().map(|s| s.chars().count()).max().unwrap_or(0);
    let llm = llm::Llm::from_env()?;
    let unit_count = units.len();
    let idx = index::Index::build(units, &llm).await?;
    let out = index_path();
    idx.save(&out)?;
    println!(
        "Indexed {unit_count} units from {} + data/coverage.json: {} segments, longest {longest} chars, embedded with {} in {:.1} s. Saved to {}.",
        units_path.display(),
        segs.len(),
        llm.embed_model(),
        started.elapsed().as_secs_f64(),
        out.display()
    );
    Ok(())
}

fn index_path() -> PathBuf {
    PathBuf::from(std::env::var("INDEX_PATH").unwrap_or_else(|_| "data/index.json".into()))
}

async fn run_serve(port: u16) -> anyhow::Result<()> {
    let llm = llm::Llm::from_env()?;
    let sources = source::load_sources(Path::new("data/sources.json"))?;
    let index = index::Index::load(&index_path(), llm.embed_model())?;
    answer::check_sources(&index, &sources)?;
    let links = source::load_links(Path::new("data/links.json"), &index.units)?;
    let help = web::load_help(Path::new("data/help.json"))?;
    let state = web::AppState {
        index,
        links,
        sources,
        llm,
        help,
    };
    web::serve(std::sync::Arc::new(state), port).await
}

async fn run_ask(question: &str, mode: &str) -> anyhow::Result<()> {
    let llm = llm::Llm::from_env()?;
    let sources = source::load_sources(Path::new("data/sources.json"))?;
    let idx = index::Index::load(&index_path(), llm.embed_model())?;
    answer::check_sources(&idx, &sources)?;
    let links = source::load_links(Path::new("data/links.json"), &idx.units)?;
    let mode = if mode == "flat" {
        answer::Mode::Flat
    } else {
        answer::Mode::Expanded
    };
    let a = answer::answer(&idx, &links, &sources, &llm, question, mode).await?;
    println!("{}", answer::render_text(&a, &idx));
    Ok(())
}
