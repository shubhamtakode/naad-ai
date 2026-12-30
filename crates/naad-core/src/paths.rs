use std::path::{Component, Path, PathBuf};

/// True when the path contains a parent-directory (`..`) component.
pub fn provider_path_has_traversal(p: &Path) -> bool {
    p.components()
        .any(|c| matches!(c, Component::ParentDir))
}

/// Resolve a provider model/asset path from user config. Relative paths are confined under
/// `data_dir` without `..` traversal. Absolute paths are returned unchanged (local-first installs).
pub fn resolve_provider_asset_path(data_dir: &Path, configured: &Path) -> PathBuf {
    if configured.is_absolute() {
        return configured.to_path_buf();
    }
    let mut out = data_dir.to_path_buf();
    for component in configured.components() {
        match component {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return data_dir.join(".invalid-provider-path");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_dir_in_config_path() {
        assert!(provider_path_has_traversal(Path::new("../etc/passwd")));
        assert!(provider_path_has_traversal(Path::new("models/../../secret")));
    }

    #[test]
    fn resolves_relative_under_data_dir() {
        let data = Path::new("/var/naad");
        let resolved = resolve_provider_asset_path(data, Path::new("models/en.tzf"));
        assert_eq!(resolved, Path::new("/var/naad/models/en.tzf"));
    }

    #[test]
    fn traversal_relative_becomes_sentinel() {
        let data = Path::new("/var/naad");
        let resolved = resolve_provider_asset_path(data, Path::new("../outside.tzf"));
        assert_eq!(resolved, Path::new("/var/naad/.invalid-provider-path"));
    }
}