use std::path::PathBuf;

use anyhow::Result;
use app_core::{create_pool, AppConfig, Migrator};
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "app-db", about = "Database migration utility", version)]
struct Cli {
    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Apply all outstanding migrations
    Migrate,
    /// Reset database schema and optionally seed data
    Reset {
        /// Apply seed data after reset
        #[arg(long)]
        seed: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    init_tracing();
    let cli = Cli::parse();
    let cfg = if let Some(path) = cli.config {
        AppConfig::load_from_path(path)
    } else {
        AppConfig::load_default()
    }?;

    let pool = create_pool(&cfg.database).await?;
    let migrator = Migrator::new(pool, migrations_dir());

    match cli.command {
        Commands::Migrate => migrator.migrate().await?,
        Commands::Reset { seed } => {
            migrator.reset().await?;
            if seed {
                migrator.migrate().await?;
            }
        }
    }

    Ok(())
}

fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .try_init();
}

fn migrations_dir() -> PathBuf {
    std::env::current_dir()
        .expect("working directory")
        .join("migrations")
        .join("sql")
}
