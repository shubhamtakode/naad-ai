use chrono::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use naad_core::{
    CalendarEvent, Reminder, TaskItem, TaskStatus, TranscriptSegment,
};
use naad_providers::extract_task_phrases;
use regex::Regex;
use uuid::Uuid;

#[derive(Debug, Default, Clone)]
pub struct ExtractionResult {
    pub tasks: Vec<TaskItem>,
    pub events: Vec<CalendarEvent>,
    pub reminders: Vec<Reminder>,
}

pub fn extract_from_transcript(t: &TranscriptSegment) -> ExtractionResult {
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
    use naad_core::AudioSource;

    #[test]
    fn extracts_task_phrase() {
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
}