use std::path::PathBuf;
use std::process::Stdio;

use clap::{Parser, Subcommand};
use naad_core::{default_data_dir, load_config, ListeningState};
use naad_extract::ask_naad;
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
            let rt = NaadRuntime::bootstrap(data_dir)?;
            match action {
                ListenAction::Start => rt.start_listening().await?,
                ListenAction::Pause => {
                    rt.pause_listening()?;
                    *rt.listening.blocking_write() = ListeningState::Paused;
                }
                ListenAction::Resume => {
                    rt.resume_listening()?;
                    *rt.listening.blocking_write() = ListeningState::Listening;
                }
                ListenAction::Stop => rt.stop_listening().await?,
            }
            println!("ok");
        }
        Commands::Ask { question } => {
            let rt = NaadRuntime::bootstrap(data_dir)?;
            let store = rt.store.lock().unwrap();
            let resp = ask_naad(&store, &question)?;
            println!("{}", resp.answer);
        }
        Commands::Summary { kind } => {
            let rt = NaadRuntime::bootstrap(data_dir)?;
            let summary_kind = if kind == "morning" {
                naad_core::SummaryKind::MorningBriefing
            } else {
                naad_core::SummaryKind::EveningDigest
            };
            rt.run_summary(summary_kind).await?;
            println!("summary generated");
        }
        Commands::Export => {
            let rt = NaadRuntime::bootstrap(data_dir)?;
            let store = rt.store.lock().unwrap();
            naad_core::export::export_snapshot(&store, &rt.data_dir)?;
            println!("export written to {}/export/", rt.data_dir.display());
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