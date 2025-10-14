use std::path::{Path, PathBuf};

use anyhow::Context;
use deadpool_postgres::{ManagerConfig, Pool, RecyclingMethod};
use thiserror::Error;
use tokio_postgres::NoTls;

use crate::config::DatabaseConfig;

pub type DbPool = Pool;

#[derive(Debug, Error)]
pub enum DbPoolError {
    #[error("database configuration error: {0}")]
    Config(#[from] anyhow::Error),
    #[error("failed to build database pool: {0}")]
    Pool(#[from] deadpool_postgres::CreatePoolError),
}

pub async fn create_pool(cfg: &DatabaseConfig) -> Result<DbPool, DbPoolError> {
    let url = cfg.connection_string().map_err(DbPoolError::Config)?;
    let mut dp_cfg = deadpool_postgres::Config::new();
    dp_cfg.url = Some(url);
    let mgr_config = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };
    dp_cfg.manager = Some(mgr_config);

    let pool = dp_cfg
        .create_pool(Some(deadpool_postgres::Runtime::Tokio1), NoTls)
        .map_err(DbPoolError::Pool)?;
    Ok(pool)
}

#[derive(Debug, Clone)]
pub struct Migrator {
    pool: DbPool,
    migrations_dir: PathBuf,
}

impl Migrator {
    pub fn new<P: AsRef<Path>>(pool: DbPool, migrations_dir: P) -> Self {
        Self {
            pool,
            migrations_dir: migrations_dir.as_ref().to_path_buf(),
        }
    }

    pub async fn migrate(&self) -> anyhow::Result<()> {
        let migration_files = self.collect_migrations()?;
        let client = self.pool.get().await?;
        for path in migration_files {
            let sql = std::fs::read_to_string(&path)
                .with_context(|| format!("failed to read migration {}", path.display()))?;
            tracing::info!(migration = %path.display(), "applying migration");
            client
                .batch_execute(&sql)
                .await
                .with_context(|| format!("failed to execute migration {}", path.display()))?;
        }
        Ok(())
    }

    pub async fn reset(&self) -> anyhow::Result<()> {
        let client = self.pool.get().await?;
        client
            .batch_execute(
                "DROP SCHEMA IF EXISTS public CASCADE;
                 CREATE SCHEMA public;
                 GRANT ALL ON SCHEMA public TO postgres;
                 GRANT ALL ON SCHEMA public TO PUBLIC;",
            )
            .await
            .context("failed to reset schema")?;
        self.migrate().await?;
        Ok(())
    }

    fn collect_migrations(&self) -> anyhow::Result<Vec<PathBuf>> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&self.migrations_dir)
            .with_context(|| {
                format!(
                    "failed to read migrations dir {}",
                    self.migrations_dir.display()
                )
            })?
            .filter_map(|entry| {
                entry.ok().and_then(|e| {
                    let path = e.path();
                    if path.extension().map(|ext| ext == "sql").unwrap_or(false) {
                        Some(path)
                    } else {
                        None
                    }
                })
            })
            .collect();
        files.sort();
        Ok(files)
    }
}
