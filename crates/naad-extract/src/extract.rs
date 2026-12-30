use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use naad_core::{
    CalendarEvent, Reminder, TaskItem, TaskStatus, TranscriptSegment,
};
use naad_providers::{extract_task_phrases, LanguageModel};
use regex::Regex;
use serde::Deserialize;
use tracing::warn;
use uuid::Uuid;

#[derive(Debug, Default, Clone)]
pub struct ExtractionResult {
    pub tasks: Vec<TaskItem>,
    pub events: Vec<CalendarEvent>,
    pub reminders: Vec<Reminder>,
}

#[derive(Debug, Clone)]
pub struct ExtractionOutcome {
    pub result: ExtractionResult,
    pub degraded: bool,
}

const EXTRACTION_SYSTEM: &str = r#"You extract structured data from speech transcripts for a personal assistant.
Reply with JSON only (no markdown fences). Schema:
{
  "tasks": [{"title": string, "owner": string|null, "due": string|null}],
  "reminders": [{"message": string, "fire_at": string}],
  "events": [{"title": string, "starts_at": string, "ends_at": string|null}]
}
Rules:
- "due", "fire_at", "starts_at", "ends_at" must be ISO-8601 UTC (e.g. 2026-12-30T15:00:00Z) or null if unknown.
- Use the transcript anchor time as context for relative phrases like "tomorrow at 3pm".
- Only include items clearly stated; do not invent.
- Empty arrays are fine."#;

#[derive(Debug, Deserialize)]
struct LlmExtractionPayload {
    #[serde(default)]
    tasks: Vec<LlmTask>,
    #[serde(default)]
    reminders: Vec<LlmReminder>,
    #[serde(default)]
    events: Vec<LlmEvent>,
}

#[derive(Debug, Deserialize)]
struct LlmTask {
    title: String,
    owner: Option<String>,
    due: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LlmReminder {
    message: String,
    fire_at: String,
}

#[derive(Debug, Deserialize)]
struct LlmEvent {
    title: String,
    starts_at: String,
    ends_at: Option<String>,
}

/// Primary path: structured extraction via local LLM (Ollama).
pub async fn extract_transcript(
    llm: &dyn LanguageModel,
    t: &TranscriptSegment,
) -> ExtractionOutcome {
    if t.text.trim().is_empty() {
        return ExtractionOutcome {
            result: ExtractionResult::default(),
            degraded: false,
        };
    }

    if llm.id() == "heuristic" {
        warn!("LLM is heuristic — using regex extraction (degraded)");
        return ExtractionOutcome {
            result: extract_from_transcript_heuristic(t),
            degraded: true,
        };
    }

    let user = format!(
        "Anchor time (UTC): {}\nTranscript:\n{}",
        t.started_at.to_rfc3339(),
        t.text
    );

    match llm.complete(EXTRACTION_SYSTEM, &user).await {
        Ok(raw) => match parse_llm_payload(&raw, t) {
            Ok(result) => ExtractionOutcome {
                result,
                degraded: false,
            },
            Err(err) => {
                warn!(%err, "LLM JSON parse failed — falling back to regex extraction");
                ExtractionOutcome {
                    result: extract_from_transcript_heuristic(t),
                    degraded: true,
                }
            }
        },
        Err(err) => {
            warn!(%err, "LLM extraction failed — falling back to regex extraction");
            ExtractionOutcome {
                result: extract_from_transcript_heuristic(t),
                degraded: true,
            }
        }
    }
}

/// Regex/heuristic extraction — fallback only.
pub fn extract_from_transcript(t: &TranscriptSegment) -> ExtractionResult {
    extract_from_transcript_heuristic(t)
}

fn extract_from_transcript_heuristic(t: &TranscriptSegment) -> ExtractionResult {
    let mut out = ExtractionResult::default();
    let text = t.text.as_str();
    if text.is_empty() {
        return out;
    }

    for title in extract_task_phrases(text) {
        out.tasks.push(TaskItem {
            id: Uuid::new_v4(),
            title,
            owner: Some("me".into()),
            due_at: parse_relative_due(text),
            status: TaskStatus::Pending,
            source_transcript_id: Some(t.id),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        });
    }

    if let Some(re) = reminder_regex().ok() {
        for cap in re.captures_iter(text) {
            let msg = cap.get(1).map(|m| m.as_str().trim().to_string());
            let time = cap.get(2).map(|m| m.as_str());
            if let (Some(message), Some(when)) = (msg, time) {
                if let Some(fire_at) = parse_reminder_time(when, t.started_at) {
                    out.reminders.push(Reminder {
                        id: Uuid::new_v4(),
                        message,
                        fire_at,
                        fired: false,
                        source_transcript_id: Some(t.id),
                        created_at: Utc::now(),
                    });
                }
            }
        }
    }

    if let Some(re) = meeting_regex().ok() {
        for cap in re.captures_iter(text) {
            let title = cap
                .get(1)
                .map(|m| m.as_str().trim().to_string())
                .unwrap_or_else(|| "Meeting".into());
            let when = cap.get(2).map(|m| m.as_str()).unwrap_or("");
            let starts_at = parse_reminder_time(when, t.started_at).unwrap_or(t.started_at);
            out.events.push(CalendarEvent {
                id: Uuid::new_v4(),
                title,
                starts_at,
                ends_at: Some(starts_at + Duration::hours(1)),
                location: None,
                source_transcript_id: Some(t.id),
                created_at: Utc::now(),
            });
        }
    }

    out
}

pub fn parse_llm_payload(raw: &str, t: &TranscriptSegment) -> anyhow::Result<ExtractionResult> {
    let json_str = strip_json_fences(raw);
    let payload: LlmExtractionPayload = serde_json::from_str(json_str)?;
    let now = Utc::now();
    let mut out = ExtractionResult::default();

    for task in payload.tasks {
        let title = task.title.trim();
        if title.is_empty() {
            continue;
        }
        out.tasks.push(TaskItem {
            id: Uuid::new_v4(),
            title: title.into(),
            owner: task.owner.filter(|o| !o.trim().is_empty()),
            due_at: parse_iso_datetime(task.due.as_deref())?,
            status: TaskStatus::Pending,
            source_transcript_id: Some(t.id),
            created_at: now,
            updated_at: now,
        });
    }

    for rem in payload.reminders {
        let message = rem.message.trim();
        if message.is_empty() {
            continue;
        }
        let fire_at = parse_iso_datetime(Some(&rem.fire_at))?
            .ok_or_else(|| anyhow::anyhow!("reminder missing valid fire_at"))?;
        out.reminders.push(Reminder {
            id: Uuid::new_v4(),
            message: message.into(),
            fire_at,
            fired: false,
            source_transcript_id: Some(t.id),
            created_at: now,
        });
    }

    for ev in payload.events {
        let title = ev.title.trim();
        if title.is_empty() {
            continue;
        }
        let starts_at = parse_iso_datetime(Some(&ev.starts_at))?
            .ok_or_else(|| anyhow::anyhow!("event missing valid starts_at"))?;
        let ends_at = parse_iso_datetime(ev.ends_at.as_deref())?
            .or_else(|| Some(starts_at + Duration::hours(1)));
        out.events.push(CalendarEvent {
            id: Uuid::new_v4(),
            title: title.into(),
            starts_at,
            ends_at,
            location: None,
            source_transcript_id: Some(t.id),
            created_at: now,
        });
    }

    Ok(out)
}

fn strip_json_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.starts_with("```") {
        let inner = trimmed
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim();
        return inner
            .trim_end_matches("```")
            .trim();
    }
    trimmed
}

fn parse_iso_datetime(s: Option<&str>) -> anyhow::Result<Option<DateTime<Utc>>> {
    let Some(s) = s else {
        return Ok(None);
    };
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let parsed = DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .or_else(|_| {
            s.parse::<DateTime<Utc>>()
                .map_err(|e| anyhow::anyhow!("{e}"))
        });
    Ok(Some(parsed?))
}

fn reminder_regex() -> Result<Regex, regex::Error> {
    Regex::new(
        "(?i)remind me (?:to|at)\\s+(.+?)(?:\\s+at\\s+|\\s+by\\s+)([0-9]{1,2}(?::[0-9]{2})?\\s*(?:am|pm)?|tomorrow|friday|monday)",
    )
}

fn meeting_regex() -> Result<Regex, regex::Error> {
    Regex::new(
        "(?i)(?:meeting|call|sync)\\s+(?:with\\s+)?(.+?)(?:\\s+at\\s+|\\s+on\\s+)([0-9]{1,2}(?::[0-9]{2})?\\s*(?:am|pm)?|tomorrow|today|friday)",
    )
}

fn parse_relative_due(text: &str) -> Option<DateTime<Utc>> {
    let lower = text.to_lowercase();
    let now = Utc::now();
    if lower.contains("tomorrow") {
        return Some(now + Duration::days(1));
    }
    if lower.contains("friday") {
        return Some(now + Duration::days(2));
    }
    None
}

fn parse_reminder_time(token: &str, anchor: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let token = token.trim().to_lowercase();
    if token == "tomorrow" {
        return Some(anchor + Duration::days(1));
    }
    if let Ok(t) = NaiveTime::parse_from_str(&token, "%I:%M %p") {
        let date = anchor.date_naive();
        return Some(Utc.from_utc_datetime(&date.and_time(t)));
    }
    if let Ok(t) = NaiveTime::parse_from_str(&token, "%H:%M") {
        let date = anchor.date_naive();
        return Some(Utc.from_utc_datetime(&date.and_time(t)));
    }
    if token.contains("pm") || token.contains("am") {
        let cleaned = token.replace(' ', "");
        if let Ok(t) = NaiveTime::parse_from_str(&cleaned, "%I%p") {
            let date = anchor.date_naive();
            return Some(Utc.from_utc_datetime(&date.and_time(t)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use naad_core::AudioSource;

    struct MockLlm {
        response: String,
    }

    #[async_trait]
    impl LanguageModel for MockLlm {
        fn id(&self) -> &'static str {
            "mock"
        }

        async fn complete(&self, _system: &str, _user: &str) -> anyhow::Result<String> {
            Ok(self.response.clone())
        }

        async fn is_reachable(&self) -> bool {
            true
        }
    }

    #[test]
    fn extracts_task_phrase_heuristic() {
        let t = TranscriptSegment {
            id: Uuid::new_v4(),
            audio_segment_id: Uuid::new_v4(),
            source: AudioSource::Me,
            text: "I'll send the proposal by Friday".into(),
            started_at: Utc::now(),
            confidence: None,
        };
        let ex = extract_from_transcript(&t);
        assert!(!ex.tasks.is_empty());
    }

    #[test]
    fn parses_llm_json_fixture() {
        let t = TranscriptSegment {
            id: Uuid::new_v4(),
            audio_segment_id: Uuid::new_v4(),
            source: AudioSource::Me,
            text: "ignored".into(),
            started_at: Utc::now(),
            confidence: None,
        };
        let raw = r#"{"tasks":[{"title":"Ship report","owner":"me","due":"2026-12-31T17:00:00Z"}],"reminders":[],"events":[]}"#;
        let ex = parse_llm_payload(raw, &t).unwrap();
        assert_eq!(ex.tasks.len(), 1);
        assert_eq!(ex.tasks[0].title, "Ship report");
        assert!(ex.tasks[0].due_at.is_some());
    }

    #[tokio::test]
    async fn llm_path_uses_mock_response() {
        let t = TranscriptSegment {
            id: Uuid::new_v4(),
            audio_segment_id: Uuid::new_v4(),
            source: AudioSource::Me,
            text: "Remind me to call the client".into(),
            started_at: Utc::now(),
            confidence: None,
        };
        let llm = MockLlm {
            response: r#"{"tasks":[],"reminders":[{"message":"call the client","fire_at":"2026-12-30T20:00:00Z"}],"events":[]}"#.into(),
        };
        let out = extract_transcript(&llm, &t).await;
        assert!(!out.degraded);
        assert_eq!(out.result.reminders.len(), 1);
    }
}