use std::io::Read;
use std::path::Path;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use flate2::read::GzDecoder;
use naad_core::{
    hydrate_setup_defaults, models_dir, save_config, setup_status, speech_assets_ready,
    validate_ollama_model_name, DEFAULT_OLLAMA_MODEL, DEFAULT_SPEECH_MODEL_GZ,
    DEFAULT_VAD_MODEL_GZ,
};
use naad_providers::ProviderRegistry;
use reqwest::Client;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

use crate::api::{ensure_mutate_token, AppError, AppState};

#[derive(serde::Serialize)]
pub struct SetupStatusResponse {
    #[serde(flatten)]
    pub base: naad_core::SetupStatus,
    pub stt_ready: bool,
    pub llm_ready: bool,
    pub warnings: Vec<String>,
}

pub async fn get_setup_status(State(st): State<AppState>) -> impl IntoResponse {
    let cfg = st.runtime.config.read().await.clone();
    let providers = st.runtime.providers.read().await;
    let health = providers.assess_health(&cfg).await;
    let base = setup_status(&cfg, &st.runtime.data_dir);
    Json(SetupStatusResponse {
        base,
        stt_ready: health.stt_ready,
        llm_ready: health.llm_ready,
        warnings: health.warnings,
    })
}

#[derive(serde::Deserialize)]
pub struct FinishSetupBody {
    pub skip_ollama: Option<bool>,
}

pub async fn finish_setup(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<FinishSetupBody>,
) -> Result<impl IntoResponse, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let mut cfg = st.runtime.config.write().await.clone();
    hydrate_setup_defaults(&mut cfg, &st.runtime.data_dir);
    cfg.general.onboarding_complete = true;
    let _skip = body.skip_ollama;
    save_config(&st.runtime.data_dir, &cfg)?;
    *st.runtime.config.write().await = cfg.clone();
    let mut reg = ProviderRegistry::from_config(&cfg, &st.runtime.data_dir);
    reg.refresh_offline_flag(&cfg).await;
    *st.runtime.providers.write().await = reg;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn download_speech_models(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let data_dir = st.runtime.data_dir.clone();
    download_speech_pack(&data_dir).await?;

    let mut cfg = st.runtime.config.write().await.clone();
    hydrate_setup_defaults(&mut cfg, &st.runtime.data_dir);
    save_config(&st.runtime.data_dir, &cfg)?;
    *st.runtime.config.write().await = cfg.clone();
    let mut reg = ProviderRegistry::from_config(&cfg, &st.runtime.data_dir);
    reg.refresh_offline_flag(&cfg).await;
    *st.runtime.providers.write().await = reg;

    Ok(Json(serde_json::json!({
        "speech_assets_ready": speech_assets_ready(&st.runtime.data_dir),
    })))
}

async fn download_speech_pack(data_dir: &Path) -> anyhow::Result<()> {
    if speech_assets_ready(data_dir) {
        return Ok(());
    }
    let dest = models_dir(data_dir);
    tokio::fs::create_dir_all(&dest).await?;
    let client = Client::builder().user_agent("naad-setup/0.1").build()?;
    fetch_gunzip(&client, DEFAULT_SPEECH_MODEL_GZ, &dest.join("en-ru-uk.tzf")).await?;
    fetch_gunzip(&client, DEFAULT_VAD_MODEL_GZ, &dest.join("silero_vad.onnx")).await?;
    Ok(())
}

async fn fetch_gunzip(client: &Client, url: &str, out_path: &Path) -> anyhow::Result<()> {
    if out_path.is_file() {
        return Ok(());
    }
    let bytes = client
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let mut decoder = GzDecoder::new(&bytes[..]);
    let mut decoded = Vec::new();
    decoder.read_to_end(&mut decoded)?;
    let tmp = out_path.with_extension("part");
    let mut file = tokio::fs::File::create(&tmp).await?;
    file.write_all(&decoded).await?;
    file.sync_all().await?;
    drop(file);
    tokio::fs::rename(&tmp, out_path).await?;
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct OllamaPullBody {
    pub model: Option<String>,
}

pub async fn ollama_pull(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<OllamaPullBody>,
) -> Result<Json<serde_json::Value>, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let model = body
        .model
        .unwrap_or_else(|| DEFAULT_OLLAMA_MODEL.to_string());
    if let Err(e) = validate_ollama_model_name(&model) {
        return Ok(Json(serde_json::json!({
            "ok": false,
            "error": e.to_string(),
        })));
    }
    let mut cfg = st.runtime.config.write().await.clone();
    hydrate_setup_defaults(&mut cfg, &st.runtime.data_dir);
    cfg.providers.ollama_model = Some(model.clone());
    save_config(&st.runtime.data_dir, &cfg)?;

    let base = cfg
        .providers
        .ollama_base_url
        .clone()
        .unwrap_or_else(|| "http://127.0.0.1:11434".into());
    match pull_ollama_model_http(&base, &model).await {
        Ok(()) => {
            *st.runtime.config.write().await = cfg.clone();
            let mut reg = ProviderRegistry::from_config(&cfg, &st.runtime.data_dir);
            reg.refresh_offline_flag(&cfg).await;
            *st.runtime.providers.write().await = reg;
            Ok(Json(serde_json::json!({ "ok": true, "model": model })))
        }
        Err(e) => Ok(Json(serde_json::json!({
            "ok": false,
            "model": model,
            "error": e.to_string(),
            "hint": "Install Ollama from https://ollama.com/download and ensure it is running"
        }))),
    }
}

async fn pull_ollama_model_http(base_url: &str, model: &str) -> anyhow::Result<()> {
    validate_ollama_model_name(model)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(900))
        .build()?;
    let url = format!("{}/api/pull", base_url.trim_end_matches('/'));
    let resp = client
        .post(url)
        .json(&serde_json::json!({
            "name": model,
            "stream": false,
        }))
        .send()
        .await?;
    if resp.status().is_success() {
        Ok(())
    } else {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("ollama pull failed ({status}): {body}");
    }
}
