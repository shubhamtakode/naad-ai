use std::path::Path;

use chrono::Utc;

use crate::store::Store;

/// Writes human-readable JSON exports under `data_dir/export/` for user ownership and tooling.
pub fn export_snapshot(store: &Store, data_dir: &Path) -> anyhow::Result<()> {
    let export_dir = data_dir.join("export");
    std::fs::create_dir_all(&export_dir)?;
    let day = Utc::now().format("%Y-%m-%d").to_string();
    let tasks = store.list_tasks(true)?;
    let transcripts = store.list_timeline(500)?;
    let payload = serde_json::json!({
        "exported_at": Utc::now().to_rfc3339(),
        "tasks": tasks,
        "transcripts": transcripts,
    });
    std::fs::write(
        export_dir.join(format!("naad-export-{day}.json")),
        serde_json::to_string_pretty(&payload)?,
    )?;
    Ok(())
}
