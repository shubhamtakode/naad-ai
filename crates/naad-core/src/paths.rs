use std::path::{Component, Path, PathBuf};

/// True when the path contains a parent-directory (`..`) component.
pub fn provider_path_has_traversal(p: &Path) -> bool {
    p.components().any(|c| matches!(c, Component::ParentDir))
}

/// Rebuild a path from its components, rejecting `..`. Breaks taint chains from config strings.
pub fn rebuild_path_without_traversal(p: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in p.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => return None,
            Component::Normal(s) => out.push(s),
            Component::RootDir => out.push(component.as_os_str()),
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
        }
    }
    Some(out)
}

/// Resolve a provider model/asset path from user config. Relative paths are confined under
/// `data_dir` without `..` traversal. Absolute paths are rebuilt without `..`.
pub fn resolve_provider_asset_path(data_dir: &Path, configured: &Path) -> PathBuf {
    let combined = if configured.is_absolute() {
        configured.to_path_buf()
    } else {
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
    };
    rebuild_path_without_traversal(&combined)
        .unwrap_or_else(|| data_dir.join(".invalid-provider-path"))
}

/// Check whether a resolved provider asset path exists and is a regular file.
pub fn provider_asset_is_file(path: &Path) -> bool {
    rebuild_path_without_traversal(path).is_some_and(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_dir_in_config_path() {
        assert!(provider_path_has_traversal(Path::new("../etc/passwd")));
        assert!(provider_path_has_traversal(Path::new(
            "models/../../secret"
        )));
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

    #[test]
    fn rebuild_drops_parent_dir() {
        assert!(rebuild_path_without_traversal(Path::new("/good/models/x.tzf")).is_some());
        assert!(rebuild_path_without_traversal(Path::new("/bad/../x")).is_none());
    }
}
