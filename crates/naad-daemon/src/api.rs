use std::sync::Arc;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use naad_core::{
    export::export_snapshot, save_config, validate_config, ListeningState, SummaryKind, TaskStatus,
};
use naad_extract::ask_naad;
use naad_pipeline::{NaadRuntime, SttNotReady};
use naad_providers::ProviderRegistry;
use serde::{Deserialize, Serialize};
use tower_http::services::ServeDir;
use uuid::Uuid;

use crate::auth::token_matches;

#[derive(Clone)]
pub struct AppState {
    pub runtime: Arc<NaadRuntime>,
    pub api_token: Arc<String>,
}

pub fn router(runtime: NaadRuntime, api_token: String) -> Router {
    let state = AppState {
        runtime: Arc::new(runtime),
        api_token: Arc::new(api_token),
    };
    let dev_ui = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui/dist");
    let ui_dir = naad_core::resolve_ui_dir(&dev_ui);
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route("/api/timeline", get(timeline))
        .route("/api/tasks", get(tasks))
        .route("/api/events", get(events))
        .route("/api/summaries/latest", get(latest_summary))
        .route("/api/config", get(get_config).post(update_config))
        .route("/api/listen/start", post(listen_start))
        .route("/api/listen/pause", post(listen_pause))
        .route("/api/listen/resume", post(listen_resume))
        .route("/api/listen/stop", post(listen_stop))
        .route("/api/tasks/:id/complete", post(complete_task))
        .route("/api/summaries/generate", post(generate_summary))
        .route("/api/ask", post(ask))
        .route("/api/privacy/delete-recent", post(delete_recent))
        .route("/api/export", post(export_data))
        .route("/api/setup/status", get(crate::setup::get_setup_status))
        .route("/api/setup/bootstrap", get(crate::setup::setup_bootstrap))
        .route(
            "/api/setup/download-speech",
            post(crate::setup::download_speech_models),
        )
        .route("/api/setup/finish", post(crate::setup::finish_setup))
        .route("/api/setup/ollama-pull", post(crate::setup::ollama_pull))
        .nest_service(
            "/",
            ServeDir::new(ui_dir).append_index_html_on_directories(true),
        )
        .with_state(state)
}

pub(crate) fn ensure_mutate_token(st: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    if token_matches(st.api_token.as_str(), headers) {
        Ok(())
    } else {
        Err(AppError::unauthorized())
    }
}

async fn ensure_read_token(st: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    let agents_open = st.runtime.config.read().await.api.enable_local_agents_api;
    if agents_open || token_matches(st.api_token.as_str(), headers) {
        Ok(())
    } else {
        Err(AppError::unauthorized())
    }
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({"ok": true, "service": "naad"}))
}

async fn status(State(st): State<AppState>, headers: HeaderMap) -> impl IntoResponse {
    let listening = *st.runtime.listening.read().await;
    let degraded_mode = *st.runtime.degraded_mode.read().await;
    let providers = st.runtime.providers.read().await;
    let cfg = st.runtime.config.read().await.clone();
    let agents_api = cfg.api.enable_local_agents_api;
    let health = providers.assess_health(&cfg).await;
    let mut body = serde_json::json!({
        "listening": listening,
        "offline_local_mode": providers.offline_local_mode,
        "degraded_mode": degraded_mode,
        "stt_ready": health.stt_ready,
        "llm_ready": health.llm_ready,
        "stt": providers.stt.id(),
        "llm": providers.llm.id(),
        "warnings": health.warnings,
        "enable_local_agents_api": agents_api,
    });
    if token_matches(st.api_token.as_str(), &headers) {
        body["api_token"] = serde_json::json!(st.api_token.as_str());
    }
    Json(body)
}

async fn listen_start(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ListenStartError> {
    ensure_mutate_token(&st, &headers).map_err(|e| ListenStartError::Other(e.0))?;
    st.runtime.start_listening().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_pause(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
    st.runtime.pause_listening()?;
    let mut l = st.runtime.listening.write().await;
    *l = ListeningState::Paused;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_resume(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
    st.runtime.resume_listening()?;
    let mut l = st.runtime.listening.write().await;
    *l = ListeningState::Listening;
    Ok(StatusCode::NO_CONTENT)
}

async fn listen_stop(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
    st.runtime.stop_listening().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn timeline(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<naad_core::TranscriptSegment>>, AppError> {
    ensure_read_token(&st, &headers).await?;
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.list_timeline(100)?))
}

async fn tasks(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<naad_core::TaskItem>>, AppError> {
    ensure_read_token(&st, &headers).await?;
    let store = st.runtime.store.lock().unwrap();
    Ok(Json(store.list_tasks(false)?))
}

async fn complete_task(
    State(st): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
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
    headers: HeaderMap,
    Query(q): Query<EventsQuery>,
) -> Result<Json<Vec<naad_core::CalendarEvent>>, AppError> {
    ensure_read_token(&st, &headers).await?;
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
    headers: HeaderMap,
    Query(q): Query<SummaryQuery>,
) -> Result<Json<Option<naad_core::DailySummary>>, AppError> {
    ensure_read_token(&st, &headers).await?;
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
    headers: HeaderMap,
    Json(body): Json<GenerateSummaryBody>,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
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

async fn ask(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<AskBody>,
) -> Result<Json<naad_extract::AskResponse>, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let store = st.runtime.store.lock().unwrap();
    let resp = ask_naad(&store, &body.question)?;
    Ok(Json(resp))
}

async fn get_config(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<naad_core::NaadConfig>, AppError> {
    ensure_read_token(&st, &headers).await?;
    Ok(Json(st.runtime.config.read().await.clone()))
}

async fn update_config(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(cfg): Json<naad_core::NaadConfig>,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
    validate_config(&cfg)?;
    save_config(&st.runtime.data_dir, &cfg)?;
    *st.runtime.config.write().await = cfg.clone();
    let mut reg = ProviderRegistry::from_config(&cfg, &st.runtime.data_dir);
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
    headers: HeaderMap,
    Json(body): Json<DeleteRecentBody>,
) -> Result<Json<serde_json::Value>, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let store = st.runtime.store.lock().unwrap();
    let n = store.delete_recent_audio(body.hours as i64)?;
    Ok(Json(serde_json::json!({"deleted_segments": n})))
}

async fn export_data(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    ensure_mutate_token(&st, &headers)?;
    let store = st.runtime.store.lock().unwrap();
    export_snapshot(&store, &st.runtime.data_dir)?;
    Ok(StatusCode::CREATED)
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

enum ListenStartError {
    SttNotReady(String),
    Other(anyhow::Error),
}

impl From<anyhow::Error> for ListenStartError {
    fn from(err: anyhow::Error) -> Self {
        if let Some(nr) = err.downcast_ref::<SttNotReady>() {
            return ListenStartError::SttNotReady(nr.message.clone());
        }
        ListenStartError::Other(err)
    }
}

impl IntoResponse for ListenStartError {
    fn into_response(self) -> axum::response::Response {
        match self {
            ListenStartError::SttNotReady(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(ErrorBody { error: msg }),
            )
                .into_response(),
            ListenStartError::Other(err) => {
                AppError(err, StatusCode::INTERNAL_SERVER_ERROR).into_response()
            }
        }
    }
}

pub struct AppError(pub anyhow::Error, pub StatusCode);

impl AppError {
    pub(crate) fn unauthorized() -> Self {
        Self(
            anyhow::anyhow!("missing or invalid X-Naad-Token"),
            StatusCode::UNAUTHORIZED,
        )
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        let msg = self.0.to_string();
        let status = if self.1 == StatusCode::UNAUTHORIZED {
            self.1
        } else if msg.contains("bind_addr") || msg.contains("whisper") {
            StatusCode::BAD_REQUEST
        } else {
            self.1
        };
        (status, Json(ErrorBody { error: msg })).into_response()
    }
}

impl<E> From<E> for AppError
where
    E: Into<anyhow::Error>,
{
    fn from(err: E) -> Self {
        Self(err.into(), StatusCode::INTERNAL_SERVER_ERROR)
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn task_complete_route_accepts_uuid_path() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = NaadRuntime::bootstrap(dir.path().to_path_buf()).unwrap();
        let token = {
            let store = runtime.store.lock().unwrap();
            naad_core::load_or_create_api_token(dir.path(), &store).unwrap()
        };
        let app = router(runtime, token.clone());
        let id = Uuid::new_v4();

        let req = Request::builder()
            .method("POST")
            .uri(format!("/api/tasks/{id}/complete"))
            .header("x-naad-token", "wrong")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        let req = Request::builder()
            .method("POST")
            .uri(format!("/api/tasks/{id}/complete"))
            .header("x-naad-token", &token)
            .body(Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
    }
}
