use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use naad_core::{
    export::export_snapshot, save_config, TaskStatus, ListeningState, SummaryKind,
};
use naad_extract::ask_naad;
use naad_pipeline::NaadRuntime;
use naad_providers::ProviderRegistry;
use serde::{Deserialize, Serialize};
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub runtime: Arc<NaadRuntime>,
}

pub fn router(runtime: NaadRuntime) -> Router {
    let state = AppState {
        runtime: Arc::new(runtime),
    };
    let ui_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist");
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route("/api/listen/start", post(listen_start))
        .route("/api/listen/pause", post(listen_pause))
        .route("/api/listen/resume", post(listen_resume))
        .route("/api/listen/stop", post(listen_stop))
        .route("/api/timeline", get(timeline))
        .route("/api/tasks", get(tasks))
        .route("/api/tasks/{id}/complete", post(complete_task))
        .route("/api/events", get(events))
        .route("/api/summaries/latest", get(latest_summary))
        .route("/api/summaries/generate", post(generate_summary))
        .route("/api/ask", post(ask))
        .route("/api/config", get(get_config).post(update_config))
        .route("/api/privacy/delete-recent", post(delete_recent))
        .route("/api/export", post(export_data))
        .nest_service("/", ServeDir::new(ui_dir).append_index_html_on_directories(true))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({"ok": true, "service": "naad"}))
}

async fn status(State(st): State<AppState>) -> impl IntoResponse {
    let listening = *st.runtime.listening.read().await;
    let providers = st.runtime.providers.read().await;
    Json(serde_json::json!({
        "listening": listening,
        "offline_local_mode": providers.offline_local_mode,
        "stt": providers.stt.id(),
        "llm": providers.llm.id(),
    }))
}

async fn listen_start(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    st.runtime.start_listening().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_pause(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    st.runtime.pause_listening()?;
    let mut l = st.runtime.listening.write().await;
    *l = ListeningState::Paused;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_resume(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    st.runtime.resume_listening()?;
    let mut l = st.runtime.listening.write().await;
    *l = ListeningState::Listening;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_stop(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    st.runtime.stop_listening().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn timeline(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.list_timeline(100)?))
}

async fn tasks(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.list_tasks(false)?))
}

async fn complete_task(
    State(st): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    store.update_task_status(id, TaskStatus::Completed)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct EventsQuery {
    hours: Option<i64>,
}

async fn events(
    State(st): State<AppState>,
    Query(q): Query<EventsQuery>,
) -> Result<impl IntoResponse, AppError> {
    let hours = q.hours.unwrap_or(48);
    let from = chrono::Utc::now() - chrono::Duration::hours(hours);
    let to = chrono::Utc::now() + chrono::Duration::hours(hours);
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.list_events(from, to)?))
}

#[derive(Deserialize)]
struct SummaryQuery {
    kind: Option<String>,
}

async fn latest_summary(
    State(st): State<AppState>,
    Query(q): Query<SummaryQuery>,
) -> Result<impl IntoResponse, AppError> {
    let kind = match q.kind.as_deref() {
        Some("morning") => SummaryKind::MorningBriefing,
        Some("evening") => SummaryKind::EveningDigest,
        _ => SummaryKind::EveningDigest,
    };
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.latest_summary(kind)?))
}

#[derive(Deserialize)]
struct GenerateSummaryBody {
    kind: Option<String>,
}

async fn generate_summary(
    State(st): State<AppState>,
    Json(body): Json<GenerateSummaryBody>,
) -> Result<impl IntoResponse, AppError> {
    let kind = match body.kind.as_deref() {
        Some("morning") => SummaryKind::MorningBriefing,
        _ => SummaryKind::EveningDigest,
    };
    st.runtime.run_summary(kind).await?;
    Ok(StatusCode::ACCEPTED)
}

#[derive(Deserialize)]
struct AskBody {
    question: String,
}

async fn ask(State(st): State<AppState>, Json(body): Json<AskBody>) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    let resp = ask_naad(&store, &body.question)?;
    Ok(Json(resp))
}

async fn get_config(State(st): State<AppState>) -> impl IntoResponse {
    Json(st.runtime.config.read().await.clone())
}

async fn update_config(
    State(st): State<AppState>,
    Json(cfg): Json<naad_core::NaadConfig>,
) -> Result<impl IntoResponse, AppError> {
    save_config(&st.runtime.data_dir, &cfg)?;
    *st.runtime.config.write().await = cfg.clone();
    let mut reg = ProviderRegistry::from_config(&cfg);
    reg.refresh_offline_flag(&cfg).await;
    *st.runtime.providers.write().await = reg;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct DeleteRecentBody {
    hours: u64,
}

async fn delete_recent(
    State(st): State<AppState>,
    Json(body): Json<DeleteRecentBody>,
) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    let n = store.delete_recent_audio(body.hours as i64)?;
    Ok(Json(serde_json::json!({"deleted_segments": n})))
}

async fn export_data(State(st): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let store = st.runtime.store.lock().unwrap();
    export_snapshot(&store, &st.runtime.data_dir)?;
    Ok(StatusCode::CREATED)
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

struct AppError(anyhow::Error);

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: self.0.to_string(),
            }),
        )
            .into_response()
    }
}

impl<E> From<E> for AppError
where
    E: Into<anyhow::Error>,
{
    fn from(err: E) -> Self {
        Self(err.into())
    }
}