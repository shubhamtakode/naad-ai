use chrono::Utc;
use naad_core::{
    CalendarEvent, DailySummary, Store, SummaryKind, TaskItem, TaskStatus, TranscriptSegment,
};
use naad_providers::LanguageModel;
use uuid::Uuid;

pub struct SummaryDraft {
    pub day: String,
    pub kind: SummaryKind,
    pub markdown: String,
}

pub async fn generate_evening_digest(
    store: &Store,
    llm: &dyn LanguageModel,
) -> anyhow::Result<DailySummary> {
    let end = Utc::now();
    let start = end - chrono::Duration::hours(24);
    finalize_summary(store, llm, SummaryKind::EveningDigest, start, end).await
}

pub async fn generate_morning_briefing(
    store: &Store,
    llm: &dyn LanguageModel,
) -> anyhow::Result<DailySummary> {
    let start = Utc::now() - chrono::Duration::hours(12);
    let end = Utc::now() + chrono::Duration::hours(24);
    finalize_summary(store, llm, SummaryKind::MorningBriefing, start, end).await
}

async fn finalize_summary(
    store: &Store,
    llm: &dyn LanguageModel,
    kind: SummaryKind,
    start: chrono::DateTime<Utc>,
    end: chrono::DateTime<Utc>,
) -> anyhow::Result<DailySummary> {
    let draft = gather_draft(store, kind, start, end)?;
    let system = "You are Naad, a local-first personal assistant. Produce concise markdown with sections: Highlights, Decisions, Action items, Tomorrow priorities.";
    let enriched = llm
        .complete(system, &draft.markdown)
        .await
        .unwrap_or(draft.markdown);

    let summary = DailySummary {
        id: Uuid::new_v4(),
        day: draft.day,
        kind: draft.kind,
        content_md: enriched,
        generated_at: Utc::now(),
    };
    store.insert_summary(&summary)?;
    Ok(summary)
}

pub fn gather_draft(
    store: &Store,
    kind: SummaryKind,
    start: chrono::DateTime<Utc>,
    end: chrono::DateTime<Utc>,
) -> anyhow::Result<SummaryDraft> {
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let transcripts = store.list_transcripts_since(start)?;
    let tasks = store.list_tasks(false)?;
    let events = store.list_events(start, end)?;
    let markdown = render_markdown(&day, kind, &transcripts, &tasks, &events);
    Ok(SummaryDraft {
        day,
        kind,
        markdown,
    })
}

/// Sync path for callers that already hold provider + store locks separately.
pub fn gather_and_insert_summary(
    store: &Store,
    kind: SummaryKind,
    content_md: String,
) -> anyhow::Result<DailySummary> {
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let summary = DailySummary {
        id: Uuid::new_v4(),
        day,
        kind,
        content_md,
        generated_at: Utc::now(),
    };
    store.insert_summary(&summary)?;
    Ok(summary)
}

fn render_markdown(
    day: &str,
    kind: SummaryKind,
    transcripts: &[TranscriptSegment],
    tasks: &[TaskItem],
    events: &[CalendarEvent],
) -> String {
    let title = match kind {
        SummaryKind::MorningBriefing => "Morning briefing",
        SummaryKind::EveningDigest => "Evening digest",
        SummaryKind::OnDemand => "Daily summary",
    };
    let mut md = format!("# {title} — {day}\n\n## Highlights\n");
    for t in transcripts.iter().take(8) {
        md.push_str(&format!(
            "- [{}] {}\n",
            t.started_at.format("%H:%M"),
            t.text.chars().take(140).collect::<String>()
        ));
    }
    md.push_str("\n## Action items\n");
    for task in tasks.iter().take(12) {
        let mark = match task.status {
            TaskStatus::Completed => "x",
            _ => " ",
        };
        md.push_str(&format!("- [{mark}] {}\n", task.title));
    }
    md.push_str("\n## Schedule\n");
    for ev in events.iter().take(12) {
        md.push_str(&format!(
            "- {} — {}\n",
            ev.starts_at.format("%a %H:%M"),
            ev.title
        ));
    }
    md
}
