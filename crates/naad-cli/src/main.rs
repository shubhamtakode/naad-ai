use std::path::PathBuf;
use std::process::Stdio;

use clap::{Parser, Subcommand};
use naad_core::{default_data_dir, load_config, read_api_token, NaadConfig};
use naad_pipeline::NaadRuntime;

#[derive(Parser)]
#[command(name = "naad", about = "Local-first personal AI assistant")]
struct Cli {
    #[arg(long, env = "NAAD_DATA_DIR")]
    data_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run background daemon (API + capture orchestration)
    Daemon,
    /// Open dashboard URL and optionally start daemon
    Ui {
        #[arg(long)]
        no_spawn: bool,
    },
    Status,
    Listen {
        #[command(subcommand)]
        action: ListenAction,
    },
    Ask {
        question: String,
    },
    Summary {
        #[arg(long, default_value = "evening")]
        kind: String,
    },
    Export,
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ListenAction {
    Start,
    Pause,
    Resume,
    Stop,
}

#[derive(Subcommand)]
enum ConfigAction {
    Show,
}

fn resolve_data_dir(cli: &Cli) -> anyhow::Result<PathBuf> {
    if let Some(dir) = &cli.data_dir {
        return Ok(dir.clone());
    }
    default_data_dir()
}

struct DaemonClient {
    base: String,
    token: String,
    http: reqwest::Client,
}

impl DaemonClient {
    async fn connect(data_dir: &PathBuf, cfg: &NaadConfig) -> anyhow::Result<Self> {
        let base = format!("http://{}", cfg.api.bind_addr);
        let http = reqwest::Client::new();
        if http
            .get(format!("{base}/api/health"))
            .send()
            .await
            .is_err()
        {
            anyhow::bail!(
                "Naad daemon is not running. Start it first: `naad daemon` (or run naad-daemon with NAAD_DATA_DIR set)."
            );
        }
        let token = read_api_token(data_dir)?;
        Ok(Self { base, token, http })
    }

    fn auth_headers(&self) -> reqwest::header::HeaderMap {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "X-Naad-Token",
            reqwest::header::HeaderValue::from_str(&self.token).expect("api token"),
        );
        headers.insert(
            reqwest::header::CONTENT_TYPE,
            reqwest::header::HeaderValue::from_static("application/json"),
        );
        headers
    }

    async fn post_empty(&self, path: &str) -> anyhow::Result<()> {
        let res = self
            .http
            .post(format!("{}{}", self.base, path))
            .headers(self.auth_headers())
            .send()
            .await?;
        if !res.status().is_success() && res.status() != reqwest::StatusCode::NO_CONTENT {
            let text = res.text().await.unwrap_or_default();
            anyhow::bail!("API error: {text}");
        }
        Ok(())
    }

    async fn post_json(&self, path: &str, body: serde_json::Value) -> anyhow::Result<serde_json::Value> {
        let res = self
            .http
            .post(format!("{}{}", self.base, path))
            .headers(self.auth_headers())
            .json(&body)
            .send()
            .await?;
        if !res.status().is_success() {
            let text = res.text().await.unwrap_or_default();
            anyhow::bail!("API error: {text}");
        }
        if res.status() == reqwest::StatusCode::NO_CONTENT {
            return Ok(serde_json::json!(null));
        }
        Ok(res.json().await?)
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .init();
    let cli = Cli::parse();
    let data_dir = resolve_data_dir(&cli)?;

    match cli.command {
        Commands::Daemon => {
            let exe = std::env::current_exe()?
                .parent()
                .unwrap()
                .join("naad-daemon");
            if exe.exists() {
                let status = std::process::Command::new(exe)
                    .env("NAAD_DATA_DIR", &data_dir)
                    .status()?;
                if !status.success() {
                    anyhow::bail!("daemon exited with {status}");
                }
            } else {
                anyhow::bail!("naad-daemon binary not found next to naad CLI; run `cargo install --path crates/naad-daemon`");
            }
        }
        Commands::Ui { no_spawn } => {
            let cfg = load_config(&data_dir)?;
            let addr = cfg.api.bind_addr;
            if !no_spawn {
                spawn_daemon_if_needed(&data_dir)?;
            }
            println!("Naad dashboard: http://{addr}/");
            open_url(&format!("http://{addr}/"))?;
        }
        Commands::Status => {
            let cfg = load_config(&data_dir)?;
            let client = reqwest::Client::new();
            let url = format!("http://{}/api/status", cfg.api.bind_addr);
            match client.get(url).send().await {
                Ok(resp) => println!("{}", resp.text().await?),
                Err(_) => {
                    let rt = NaadRuntime::bootstrap(data_dir)?;
                    let listen = *rt.listening.blocking_read();
                    println!("daemon offline — local state: {listen:?}");
                }
            }
        }
        Commands::Listen { action } => {
            let cfg = load_config(&data_dir)?;
            let api = DaemonClient::connect(&data_dir, &cfg).await?;
            match action {
                ListenAction::Start => api.post_empty("/api/listen/start").await?,
                ListenAction::Pause => api.post_empty("/api/listen/pause").await?,
                ListenAction::Resume => api.post_empty("/api/listen/resume").await?,
                ListenAction::Stop => api.post_empty("/api/listen/stop").await?,
            }
            println!("ok");
        }
        Commands::Ask { question } => {
            let cfg = load_config(&data_dir)?;
            let api = DaemonClient::connect(&data_dir, &cfg).await?;
            let resp = api
                .post_json("/api/ask", serde_json::json!({ "question": question }))
                .await?;
            println!(
                "{}",
                resp.get("answer")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
            );
        }
        Commands::Summary { kind } => {
            let cfg = load_config(&data_dir)?;
            let api = DaemonClient::connect(&data_dir, &cfg).await?;
            api.post_json(
                "/api/summaries/generate",
                serde_json::json!({ "kind": kind }),
            )
            .await?;
            println!("summary generated");
        }
        Commands::Export => {
            let cfg = load_config(&data_dir)?;
            let api = DaemonClient::connect(&data_dir, &cfg).await?;
            api.post_empty("/api/export").await?;
            println!("export written to {}/export/", data_dir.display());
        }
        Commands::Config { action } => {
            match action {
                ConfigAction::Show => {
                    let cfg = load_config(&data_dir)?;
                    println!("{}", toml::to_string_pretty(&cfg)?);
                }
            }
        }
    }
    Ok(())
}

fn spawn_daemon_if_needed(data_dir: &PathBuf) -> anyhow::Result<()> {
    let cfg = load_config(data_dir)?;
    let client = reqwest::blocking::Client::new();
    let health = format!("http://{}/api/health", cfg.api.bind_addr);
    if client.get(&health).send().is_ok() {
        return Ok(());
    }
    let exe = std::env::current_exe()?
        .parent()
        .unwrap()
        .join("naad-daemon");
    std::process::Command::new(exe)
        .env("NAAD_DATA_DIR", data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(())
}

fn open_url(url: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", url])
            .spawn();
    }
    Ok(())
}