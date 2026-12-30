use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::store::Store;

pub fn api_token_path(data_dir: &Path) -> PathBuf {
    data_dir.join("api_token")
}

/// Load the localhost API token, creating `api_token` in `data_dir` on first use.
pub fn load_or_create_api_token(data_dir: &Path, store: &Store) -> anyhow::Result<String> {
    let path = api_token_path(data_dir);
    if path.exists() {
        let token = std::fs::read_to_string(&path)?.trim().to_string();
        if !token.is_empty() {
            return Ok(token);
        }
    }
    if let Some(existing) = store.get_state("api_token")? {
        if !existing.is_empty() {
            write_token_file(data_dir, &existing)?;
            return Ok(existing);
        }
    }

    let token = Uuid::new_v4().to_string();
    write_token_file(data_dir, &token)?;
    store.set_state("api_token", &token)?;
    Ok(token)
}

pub fn read_api_token(data_dir: &Path) -> anyhow::Result<String> {
    let path = api_token_path(data_dir);
    if !path.exists() {
        anyhow::bail!(
            "API token not found at {}. Start `naad daemon` first.",
            path.display()
        );
    }
    let token = std::fs::read_to_string(&path)?.trim().to_string();
    if token.is_empty() {
        anyhow::bail!("API token file is empty");
    }
    Ok(token)
}

fn write_token_file(data_dir: &Path, token: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let path = api_token_path(data_dir);
    std::fs::write(&path, format!("{token}\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}
