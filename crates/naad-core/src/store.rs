use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::models::*;

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(data_dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(data_dir.join("audio"))?;
        std::fs::create_dir_all(data_dir.join("summaries"))?;
        let db_path = data_dir.join("naad.db");
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA foreign_keys=ON;",
        )?;
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> anyhow::Result<()> {
        self.conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS capture_sessions (
                id TEXT PRIMARY KEY NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                title TEXT
            );

            CREATE TABLE IF NOT EXISTS audio_segments (
                id TEXT PRIMARY KEY NOT NULL,
                session_id TEXT NOT NULL REFERENCES capture_sessions(id),
                source TEXT NOT NULL,
                kind TEXT NOT NULL,
                started_at TEXT NOT NULL,
                ended_at TEXT NOT NULL,
                wav_path TEXT NOT NULL,
                duration_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS transcript_segments (
                id TEXT PRIMARY KEY NOT NULL,
                audio_segment_id TEXT NOT NULL REFERENCES audio_segments(id) ON DELETE CASCADE,
                source TEXT NOT NULL,
                text TEXT NOT NULL,
                started_at TEXT NOT NULL,
                confidence REAL
            );

            CREATE TABLE IF NOT EXISTS tasks (
                id TEXT PRIMARY KEY NOT NULL,
                title TEXT NOT NULL,
                owner TEXT,
                due_at TEXT,
                status TEXT NOT NULL,
                source_transcript_id TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS calendar_events (
                id TEXT PRIMARY KEY NOT NULL,
                title TEXT NOT NULL,
                starts_at TEXT NOT NULL,
                ends_at TEXT,
                location TEXT,
                source_transcript_id TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS reminders (
                id TEXT PRIMARY KEY NOT NULL,
                message TEXT NOT NULL,
                fire_at TEXT NOT NULL,
                fired INTEGER NOT NULL DEFAULT 0,
                source_transcript_id TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS daily_summaries (
                id TEXT PRIMARY KEY NOT NULL,
                day TEXT NOT NULL,
                kind TEXT NOT NULL,
                content_md TEXT NOT NULL,
                generated_at TEXT NOT NULL
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS transcript_fts USING fts5(
                transcript_id UNINDEXED,
                audio_segment_id UNINDEXED,
                source UNINDEXED,
                occurred_at UNINDEXED,
                body,
                tokenize='porter unicode61'
            );

            CREATE TABLE IF NOT EXISTS app_state (
                key TEXT PRIMARY KEY NOT NULL,
                value TEXT NOT NULL
            );
            ",
        )?;
        Ok(())
    }

    pub fn get_state(&self, key: &str) -> anyhow::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM app_state WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(Into::into)
    }

    pub fn set_state(&self, key: &str, value: &str) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO app_state(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn open_session(&self, title: Option<String>) -> anyhow::Result<CaptureSession> {
        let session = CaptureSession {
            id: Uuid::new_v4(),
            started_at: Utc::now(),
            ended_at: None,
            title,
        };
        self.conn.execute(
            "INSERT INTO capture_sessions(id, started_at, ended_at, title) VALUES(?1, ?2, NULL, ?3)",
            params![
                session.id.to_string(),
                session.started_at.to_rfc3339(),
                session.title
            ],
        )?;
        Ok(session)
    }

    pub fn close_session(&self, id: Uuid) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE capture_sessions SET ended_at = ?1 WHERE id = ?2",
            params![Utc::now().to_rfc3339(), id.to_string()],
        )?;
        Ok(())
    }

    pub fn active_session(&self) -> anyhow::Result<Option<CaptureSession>> {
        self.conn
            .query_row(
                "SELECT id, started_at, ended_at, title FROM capture_sessions
                 WHERE ended_at IS NULL ORDER BY started_at DESC LIMIT 1",
                [],
                |row| {
                    Ok(CaptureSession {
                        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                        started_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(1)?)
                            .unwrap()
                            .with_timezone(&Utc),
                        ended_at: row.get::<_, Option<String>>(2)?.map(|s| {
                            DateTime::parse_from_rfc3339(&s)
                                .unwrap()
                                .with_timezone(&Utc)
                        }),
                        title: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn insert_audio_segment(&self, seg: &AudioSegment) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO audio_segments(id, session_id, source, kind, started_at, ended_at, wav_path, duration_ms)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                seg.id.to_string(),
                seg.session_id.to_string(),
                seg.source.as_str(),
                match seg.kind {
                    SegmentKind::VoiceNote => "voice_note",
                    SegmentKind::Meeting => "meeting",
                    SegmentKind::Manual => "manual",
                },
                seg.started_at.to_rfc3339(),
                seg.ended_at.to_rfc3339(),
                seg.wav_path,
                seg.duration_ms
            ],
        )?;
        Ok(())
    }

    pub fn insert_transcript(&self, t: &TranscriptSegment) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO transcript_segments(id, audio_segment_id, source, text, started_at, confidence)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                t.id.to_string(),
                t.audio_segment_id.to_string(),
                t.source.as_str(),
                t.text,
                t.started_at.to_rfc3339(),
                t.confidence
            ],
        )?;
        self.conn.execute(
            "INSERT INTO transcript_fts(transcript_id, audio_segment_id, source, occurred_at, body)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![
                t.id.to_string(),
                t.audio_segment_id.to_string(),
                t.source.as_str(),
                t.started_at.to_rfc3339(),
                t.text
            ],
        )?;
        Ok(())
    }

    pub fn list_transcripts_since(
        &self,
        since: DateTime<Utc>,
    ) -> anyhow::Result<Vec<TranscriptSegment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, audio_segment_id, source, text, started_at, confidence
             FROM transcript_segments WHERE started_at >= ?1 ORDER BY started_at ASC",
        )?;
        let rows = stmt.query_map([since.to_rfc3339()], |row| {
            Ok(TranscriptSegment {
                id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                audio_segment_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
                source: AudioSource::from_str(&row.get::<_, String>(2)?).unwrap(),
                text: row.get(3)?,
                started_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                    .unwrap()
                    .with_timezone(&Utc),
                confidence: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn list_timeline(&self, limit: usize) -> anyhow::Result<Vec<TranscriptSegment>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, audio_segment_id, source, text, started_at, confidence
             FROM transcript_segments ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |row| {
            Ok(TranscriptSegment {
                id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                audio_segment_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
                source: AudioSource::from_str(&row.get::<_, String>(2)?).unwrap(),
                text: row.get(3)?,
                started_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                    .unwrap()
                    .with_timezone(&Utc),
                confidence: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn search_memory(&self, query: &str, limit: usize) -> anyhow::Result<Vec<MemoryHit>> {
        let fts_query = query
            .split_whitespace()
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");
        if fts_query.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT transcript_id, audio_segment_id, source, occurred_at, snippet(transcript_fts, 4, '[[', ']]', '…', 12), bm25(transcript_fts) as rank
             FROM transcript_fts WHERE transcript_fts MATCH ?1
             ORDER BY rank LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![fts_query, limit as i64], |row| {
            Ok(MemoryHit {
                transcript_id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                audio_segment_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
                source: AudioSource::from_str(&row.get::<_, String>(2)?).unwrap(),
                occurred_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                    .unwrap()
                    .with_timezone(&Utc),
                snippet: row.get(4)?,
                rank: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn insert_task(&self, task: &TaskItem) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO tasks(id, title, owner, due_at, status, source_transcript_id, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                task.id.to_string(),
                task.title,
                task.owner,
                task.due_at.map(|d| d.to_rfc3339()),
                match task.status {
                    TaskStatus::Pending => "pending",
                    TaskStatus::Completed => "completed",
                    TaskStatus::Snoozed => "snoozed",
                },
                task.source_transcript_id.map(|u| u.to_string()),
                task.created_at.to_rfc3339(),
                task.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_tasks(&self, include_completed: bool) -> anyhow::Result<Vec<TaskItem>> {
        let sql = if include_completed {
            "SELECT id, title, owner, due_at, status, source_transcript_id, created_at, updated_at FROM tasks ORDER BY created_at DESC"
        } else {
            "SELECT id, title, owner, due_at, status, source_transcript_id, created_at, updated_at FROM tasks WHERE status != 'completed' ORDER BY created_at DESC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], |row| parse_task_row(row))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn update_task_status(&self, id: Uuid, status: TaskStatus) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE tasks SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                match status {
                    TaskStatus::Pending => "pending",
                    TaskStatus::Completed => "completed",
                    TaskStatus::Snoozed => "snoozed",
                },
                Utc::now().to_rfc3339(),
                id.to_string()
            ],
        )?;
        Ok(())
    }

    pub fn insert_event(&self, ev: &CalendarEvent) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO calendar_events(id, title, starts_at, ends_at, location, source_transcript_id, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                ev.id.to_string(),
                ev.title,
                ev.starts_at.to_rfc3339(),
                ev.ends_at.map(|d| d.to_rfc3339()),
                ev.location,
                ev.source_transcript_id.map(|u| u.to_string()),
                ev.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_events(
        &self,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> anyhow::Result<Vec<CalendarEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, starts_at, ends_at, location, source_transcript_id, created_at
             FROM calendar_events WHERE starts_at >= ?1 AND starts_at <= ?2 ORDER BY starts_at ASC",
        )?;
        let rows = stmt.query_map(params![from.to_rfc3339(), to.to_rfc3339()], |row| {
            Ok(CalendarEvent {
                id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                title: row.get(1)?,
                starts_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .unwrap()
                    .with_timezone(&Utc),
                ends_at: row.get::<_, Option<String>>(3)?.map(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .unwrap()
                        .with_timezone(&Utc)
                }),
                location: row.get(4)?,
                source_transcript_id: row
                    .get::<_, Option<String>>(5)?
                    .map(|s| Uuid::parse_str(&s).unwrap()),
                created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                    .unwrap()
                    .with_timezone(&Utc),
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn insert_reminder(&self, r: &Reminder) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO reminders(id, message, fire_at, fired, source_transcript_id, created_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                r.id.to_string(),
                r.message,
                r.fire_at.to_rfc3339(),
                if r.fired { 1 } else { 0 },
                r.source_transcript_id.map(|u| u.to_string()),
                r.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn due_reminders(&self, now: DateTime<Utc>) -> anyhow::Result<Vec<Reminder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message, fire_at, fired, source_transcript_id, created_at
             FROM reminders WHERE fired = 0 AND fire_at <= ?1 ORDER BY fire_at ASC",
        )?;
        let rows = stmt.query_map([now.to_rfc3339()], |row| parse_reminder_row(row))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn mark_reminder_fired(&self, id: Uuid) -> anyhow::Result<()> {
        self.conn.execute(
            "UPDATE reminders SET fired = 1 WHERE id = ?1",
            [id.to_string()],
        )?;
        Ok(())
    }

    pub fn insert_summary(&self, s: &DailySummary) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO daily_summaries(id, day, kind, content_md, generated_at)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![
                s.id.to_string(),
                s.day,
                match s.kind {
                    SummaryKind::MorningBriefing => "morning",
                    SummaryKind::EveningDigest => "evening",
                    SummaryKind::OnDemand => "on_demand",
                },
                s.content_md,
                s.generated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn latest_summary(&self, kind: SummaryKind) -> anyhow::Result<Option<DailySummary>> {
        let kind_s = match kind {
            SummaryKind::MorningBriefing => "morning",
            SummaryKind::EveningDigest => "evening",
            SummaryKind::OnDemand => "on_demand",
        };
        self.conn
            .query_row(
                "SELECT id, day, kind, content_md, generated_at FROM daily_summaries
                 WHERE kind = ?1 ORDER BY generated_at DESC LIMIT 1",
                [kind_s],
                |row| parse_summary_row(row),
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn delete_recent_audio(&self, hours: i64) -> anyhow::Result<u64> {
        let cutoff = (Utc::now() - chrono::Duration::hours(hours)).to_rfc3339();
        let tx = self.conn.unchecked_transaction()?;
        let mut segment_ids: Vec<String> = Vec::new();
        let mut wav_paths: Vec<String> = Vec::new();
        {
            let mut stmt =
                tx.prepare("SELECT id, wav_path FROM audio_segments WHERE started_at >= ?1")?;
            let rows = stmt.query_map([&cutoff], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows.flatten() {
                segment_ids.push(row.0);
                wav_paths.push(row.1);
            }
        }
        for id in &segment_ids {
            tx.execute(
                "DELETE FROM transcript_fts WHERE audio_segment_id = ?1",
                [id],
            )?;
        }
        tx.execute(
            "DELETE FROM transcript_segments WHERE audio_segment_id IN (
                SELECT id FROM audio_segments WHERE started_at >= ?1
             )",
            [&cutoff],
        )?;
        let deleted = tx.execute(
            "DELETE FROM audio_segments WHERE started_at >= ?1",
            [&cutoff],
        )? as u64;
        tx.commit()?;
        for path in wav_paths {
            let _ = std::fs::remove_file(path);
        }
        Ok(deleted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    #[test]
    fn delete_recent_audio_removes_transcripts_and_wav() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let session = store.open_session(None).unwrap();
        let wav_path = dir.path().join("audio").join("seg.wav");
        std::fs::write(&wav_path, b"fake-wav").unwrap();

        let audio_id = Uuid::new_v4();
        let now = Utc::now();
        let seg = AudioSegment {
            id: audio_id,
            session_id: session.id,
            source: AudioSource::Me,
            kind: SegmentKind::VoiceNote,
            started_at: now,
            ended_at: now,
            wav_path: wav_path.to_string_lossy().into_owned(),
            duration_ms: 100,
        };
        store.insert_audio_segment(&seg).unwrap();

        let transcript = TranscriptSegment {
            id: Uuid::new_v4(),
            audio_segment_id: audio_id,
            source: AudioSource::Me,
            text: "remember the budget".into(),
            started_at: now,
            confidence: Some(0.9),
        };
        store.insert_transcript(&transcript).unwrap();
        assert_eq!(store.list_timeline(10).unwrap().len(), 1);

        let deleted = store.delete_recent_audio(1).unwrap();
        assert_eq!(deleted, 1);
        assert_eq!(store.list_timeline(10).unwrap().len(), 0);
        assert!(!wav_path.exists());
    }
}

fn parse_task_row(row: &rusqlite::Row) -> rusqlite::Result<TaskItem> {
    Ok(TaskItem {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
        title: row.get(1)?,
        owner: row.get(2)?,
        due_at: row.get::<_, Option<String>>(3)?.map(|s| {
            DateTime::parse_from_rfc3339(&s)
                .unwrap()
                .with_timezone(&Utc)
        }),
        status: match row.get::<_, String>(4)?.as_str() {
            "completed" => TaskStatus::Completed,
            "snoozed" => TaskStatus::Snoozed,
            _ => TaskStatus::Pending,
        },
        source_transcript_id: row
            .get::<_, Option<String>>(5)?
            .map(|s| Uuid::parse_str(&s).unwrap()),
        created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
            .unwrap()
            .with_timezone(&Utc),
        updated_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(7)?)
            .unwrap()
            .with_timezone(&Utc),
    })
}

fn parse_reminder_row(row: &rusqlite::Row) -> rusqlite::Result<Reminder> {
    Ok(Reminder {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
        message: row.get(1)?,
        fire_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
            .unwrap()
            .with_timezone(&Utc),
        fired: row.get::<_, i64>(3)? != 0,
        source_transcript_id: row
            .get::<_, Option<String>>(4)?
            .map(|s| Uuid::parse_str(&s).unwrap()),
        created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
            .unwrap()
            .with_timezone(&Utc),
    })
}

fn parse_summary_row(row: &rusqlite::Row) -> rusqlite::Result<DailySummary> {
    Ok(DailySummary {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
        day: row.get(1)?,
        kind: match row.get::<_, String>(2)?.as_str() {
            "morning" => SummaryKind::MorningBriefing,
            "evening" => SummaryKind::EveningDigest,
            _ => SummaryKind::OnDemand,
        },
        content_md: row.get(3)?,
        generated_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
            .unwrap()
            .with_timezone(&Utc),
    })
}
