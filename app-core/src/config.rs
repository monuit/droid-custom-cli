use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use dirs::home_dir;
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub workspace: WorkspaceConfig,
    #[serde(default)]
    pub external_cli: ExternalCliConfig,
    #[serde(default)]
    pub policies: PolicyConfig,
    #[serde(default)]
    pub sandbox: SandboxConfig,
}

impl AppConfig {
    pub fn load_from_path<P: AsRef<Path>>(path: P) -> Result<Self> {
        let mut builder = config::Config::builder();
        builder = builder.add_source(config::File::from(path.as_ref()).required(true));
        builder = builder.add_source(config::Environment::with_prefix("APP").separator("__"));
        let cfg = builder
            .build()
            .context("failed to build configuration")?
            .try_deserialize::<AppConfig>()
            .context("failed to deserialize configuration")?;
        Ok(cfg)
    }

    pub fn load_default() -> Result<Self> {
        let mut builder = config::Config::builder();

        if let Some(home) = home_dir() {
            let default_path = home.join(".droid-guard").join("config.yml");
            if default_path.exists() {
                builder = builder.add_source(config::File::from(default_path));
            }
        }

        if let Ok(root_path) = std::env::var("APP_CONFIG") {
            let file = config::File::with_name(&root_path);
            builder = builder.add_source(file);
        }

        builder = builder.add_source(config::Environment::with_prefix("APP").separator("__"));

        let cfg = builder
            .build()
            .context("failed to build configuration")?
            .try_deserialize::<AppConfig>()
            .context("failed to deserialize configuration")?;

        Ok(cfg)
    }

    pub fn database_url(&self) -> Result<String> {
        self.database.connection_string()
    }

    pub fn ensure_workspace(&self) -> Result<()> {
        std::fs::create_dir_all(&self.workspace.root).with_context(|| {
            format!(
                "failed to create workspace at {}",
                self.workspace.root.display()
            )
        })?;
        std::fs::create_dir_all(&self.workspace.artifacts_dir).with_context(|| {
            format!(
                "failed to create artifacts dir at {}",
                self.workspace.artifacts_dir.display()
            )
        })?;
        Ok(())
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            database: DatabaseConfig::default(),
            workspace: WorkspaceConfig::default(),
            external_cli: ExternalCliConfig::default(),
            policies: PolicyConfig::default(),
            sandbox: SandboxConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    pub uri: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub user: Option<String>,
    pub password: Option<String>,
    pub name: Option<String>,
    #[serde(default = "DatabaseConfig::default_ssl_mode")]
    pub ssl_mode: String,
}

impl DatabaseConfig {
    fn default_ssl_mode() -> String {
        "prefer".to_string()
    }

    pub fn connection_string(&self) -> Result<String> {
        if let Some(uri) = &self.uri {
            return Ok(uri.clone());
        }

        let host = self.host.clone().unwrap_or_else(|| "127.0.0.1".to_string());
        let port = self.port.unwrap_or(5433);
        let user = self.user.clone().unwrap_or_else(|| "guardian".to_string());
        let password = self
            .password
            .clone()
            .unwrap_or_else(|| "guardian".to_string());
        let name = self.name.clone().unwrap_or_else(|| "guardian".to_string());

        Ok(format!(
            "postgres://{user}:{password}@{host}:{port}/{name}?sslmode={ssl}",
            user = urlencoding::encode(&user),
            password = urlencoding::encode(&password),
            host = host,
            port = port,
            name = name,
            ssl = self.ssl_mode
        ))
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            uri: None,
            host: Some("127.0.0.1".into()),
            port: Some(5433),
            user: Some("guardian".into()),
            password: Some("guardian".into()),
            name: Some("guardian".into()),
            ssl_mode: Self::default_ssl_mode(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    #[serde(default = "WorkspaceConfig::default_root")]
    pub root: PathBuf,
    #[serde(default = "WorkspaceConfig::default_artifacts")]
    pub artifacts_dir: PathBuf,
}

impl WorkspaceConfig {
    fn default_root() -> PathBuf {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    fn default_artifacts() -> PathBuf {
        Self::default_root().join("artifacts")
    }
}

impl Default for WorkspaceConfig {
    fn default() -> Self {
        Self {
            root: Self::default_root(),
            artifacts_dir: Self::default_artifacts(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalCliConfig {
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub default_args: Vec<String>,
    #[serde(default)]
    pub working_dir: Option<PathBuf>,
    #[serde(default)]
    pub default_mode: Option<String>,
}

impl Default for ExternalCliConfig {
    fn default() -> Self {
        Self {
            command: "droid.exe".to_string(),
            default_args: Vec::new(),
            working_dir: None,
            default_mode: Some("assist".to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyConfig {
    #[serde(default)]
    pub default_path: Option<PathBuf>,
    #[serde(default)]
    pub approvals_required: bool,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            default_path: None,
            approvals_required: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    #[serde(default)]
    pub service_url: Option<Url>,
    #[serde(default = "SandboxConfig::default_network_allowed")]
    pub network_allowed: bool,
}

impl SandboxConfig {
    const fn default_network_allowed() -> bool {
        false
    }
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            service_url: None,
            network_allowed: false,
        }
    }
}
