//! Pure path portability rules for workspace sharing and cross-OS resources.
//!
//! Kept free of database and Tauri types so every path shape and mode is
//! unit-testable on any host. Production code carries no `#[cfg(target_os)]` —
//! native-path recognition delegates to [`crate::platform::is_absolute_native_path`].

use serde::{Deserialize, Serialize};

use crate::models::Resource;
use crate::platform;

/// Controls how local resources (folders and `file:` links) are represented in
/// an exported `.orionpack` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalPathExportMode {
    /// Strip directories, drive letters, and usernames; keep bare folder name
    /// or `file:<filename>` so shared packs stay privacy-safe.
    #[default]
    PortableStubs,
    /// Preserve stored local paths unchanged (for moving between one's own machines).
    FullPaths,
    /// Omit local folders and `file:` links entirely (web links only).
    Exclude,
}

/// True when a resource points at local storage (any folder, or a `file:` link).
pub fn is_local_resource(resource_type: &str, target_path: &str) -> bool {
    if resource_type == "folder" {
        return true;
    }
    if resource_type == "link" {
        return target_path
            .trim()
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"));
    }
    false
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn is_bare_drive_segment(seg: &str) -> bool {
    let b = seg.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn extract_last_segment(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    let last = trimmed
        .rsplit(['/', '\\'])
        .find(|seg| !seg.is_empty())?
        .trim();
    if last.is_empty() || last == "." || last == ".." || is_bare_drive_segment(last) {
        return None;
    }
    Some(last.to_string())
}

/// Extracts the bare folder or file name for a local resource target, stripped
/// of directories, drive letters, UNC hosts, and usernames.
pub fn bare_name(resource_type: &str, target_path: &str) -> Option<String> {
    if !is_local_resource(resource_type, target_path) {
        return None;
    }
    let trimmed = target_path.trim();
    if resource_type == "folder" {
        return extract_last_segment(trimmed);
    }

    // `file:` link (either full `file://...` URL or an existing `file:<name>` stub).
    let after_scheme = trimmed.get(5..)?;
    if let Some(after_slashes) = after_scheme.strip_prefix("//") {
        let decoded = percent_decode(after_slashes).unwrap_or_else(|| after_slashes.to_string());
        extract_last_segment(&decoded)
    } else {
        let decoded = percent_decode(after_scheme).unwrap_or_else(|| after_scheme.to_string());
        extract_last_segment(&decoded)
    }
}

/// Transforms a resource for `.orionpack` export according to `mode`, or
/// returns `None` when excluded.
pub fn transform_resource_for_export(
    resource: &Resource,
    mode: LocalPathExportMode,
) -> Option<Resource> {
    if !is_local_resource(&resource.resource_type, &resource.target_path) {
        return Some(resource.clone());
    }

    match mode {
        LocalPathExportMode::Exclude => None,
        LocalPathExportMode::FullPaths => Some(resource.clone()),
        LocalPathExportMode::PortableStubs => {
            let fallback_title = resource.title.trim();
            let raw_name = bare_name(&resource.resource_type, &resource.target_path)
                .or_else(|| (!fallback_title.is_empty()).then(|| fallback_title.to_string()))
                .unwrap_or_else(|| {
                    if resource.resource_type == "folder" {
                        "folder".to_string()
                    } else {
                        "file".to_string()
                    }
                });
            let clean_name: String = raw_name
                .chars()
                .filter(|c| *c != '"' && *c != '\0')
                .collect();
            let final_name = if clean_name.trim().is_empty() {
                if resource.resource_type == "folder" {
                    "folder".to_string()
                } else {
                    "file".to_string()
                }
            } else {
                clean_name
            };
            let stub = if resource.resource_type == "folder" {
                final_name
            } else {
                format!("file:{final_name}")
            };

            let mut cloned = resource.clone();
            cloned.target_path = stub;
            Some(cloned)
        }
    }
}

fn native_path_from_file_url(target_path: &str) -> Option<String> {
    let trimmed = target_path.trim();
    let prefix = trimmed.get(..7)?;
    if !prefix.eq_ignore_ascii_case("file://") {
        return None;
    }
    let decoded = percent_decode(&trimmed[7..])?;
    if decoded.is_empty() || decoded == "/" {
        return None;
    }

    if let Some(after_slash) = decoded.strip_prefix('/') {
        let bytes = after_slash.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Some(after_slash.to_string());
        }
        return Some(decoded);
    }

    // Non-empty authority (`file://host/share/...`): Windows UNC path.
    // Formatted with backslashes so `platform::is_absolute_native_path` accepts
    // it on Windows and rejects it on macOS without any `cfg(target_os)` here.
    if !decoded.contains('/') {
        return None;
    }
    Some(format!(r"\\{}", decoded.replace('/', "\\")))
}

/// True when a local resource target is in portable-stub form (bare folder
/// name without directory separators, or `file:<filename>` without `file://`).
pub fn is_portable_stub(resource_type: &str, target_path: &str) -> bool {
    let trimmed = target_path.trim();
    if trimmed.is_empty() {
        return false;
    }
    if resource_type == "folder" {
        return !trimmed.contains('/')
            && !trimmed.contains('\\')
            && !is_bare_drive_segment(trimmed)
            && bare_name("folder", trimmed).is_some();
    }
    if resource_type == "link" {
        let starts_file = trimmed
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"));
        let starts_file_url = trimmed
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file://"));
        return starts_file && !starts_file_url && bare_name("link", trimmed).is_some();
    }
    false
}

/// True when a local resource cannot be launched as-is on this OS — either
/// because it is a portable stub or because it carries a foreign-OS path.
pub fn is_unlinked_resource(resource_type: &str, target_path: &str) -> bool {
    let trimmed = target_path.trim();
    if resource_type == "folder" {
        return !platform::is_absolute_native_path(trimmed);
    }
    if resource_type == "link" && is_local_resource("link", trimmed) {
        return match native_path_from_file_url(trimmed) {
            Some(native) => !platform::is_absolute_native_path(&native),
            None => true,
        };
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_resource(resource_type: &str, title: &str, target_path: &str) -> Resource {
        Resource {
            id: "r1".to_string(),
            workspace_id: "w1".to_string(),
            resource_type: resource_type.to_string(),
            title: title.to_string(),
            target_path: target_path.to_string(),
            preferred_app: "default".to_string(),
            profile_name: None,
            sort_order: 0,
            created_at: "2026-01-01 00:00:00".to_string(),
        }
    }

    #[test]
    fn portable_stubs_strip_directories_drive_letters_and_usernames_for_windows_and_macos() {
        let cases = [
            ("folder", "Orion", r"C:\Users\alice\Projects\orion", "orion"),
            ("folder", "Orion", r"C:\Users\alice\Projects\orion\", "orion"),
            ("folder", "Docs", "C:/Users/alice/My Docs/", "My Docs"),
            ("folder", "Team", r"\\nas\share\alice\roadmap", "roadmap"),
            ("folder", "Repo", "/Users/alice/code/orion", "orion"),
            ("folder", "Repo", "/Users/alice/code/orion/", "orion"),
            ("folder", "Stub", "orion", "orion"),
            // Drive roots and bare slashes must fall back to title rather than leaking C:
            ("folder", "Root Drive", r"C:\", "Root Drive"),
            ("folder", "Root Posix", "/", "Root Posix"),
            (
                "link",
                "Resume",
                "file:///C:/Users/alice/Downloads/cv.pdf",
                "file:cv.pdf",
            ),
            (
                "link",
                "Draft",
                "file:///C:/Users/alice/My%20Docs/draft%20%232.pdf",
                "file:draft #2.pdf",
            ),
            (
                "link",
                "Spec",
                "file://nas/share/alice/spec.pdf",
                "file:spec.pdf",
            ),
            (
                "link",
                "Notes",
                "file:///Users/alice/Documents/notes.md",
                "file:notes.md",
            ),
            ("link", "Already Stub", "file:notes.md", "file:notes.md"),
        ];

        for (kind, title, input, expected) in cases {
            let res = make_resource(kind, title, input);
            let out = transform_resource_for_export(&res, LocalPathExportMode::PortableStubs)
                .unwrap_or_else(|| panic!("expected stub for {input}"));
            assert_eq!(out.target_path, expected, "input={input}");
            assert!(!out.target_path.contains("alice"), "leaked username for {input}");
            assert!(!out.target_path.contains("C:"), "leaked drive letter for {input}");
        }

        // Web links pass through untouched in portable stub mode.
        let web = make_resource("link", "Docs", "https://example.com/alice/guide");
        let web_out =
            transform_resource_for_export(&web, LocalPathExportMode::PortableStubs).unwrap();
        assert_eq!(web_out.target_path, "https://example.com/alice/guide");
    }

    #[test]
    fn full_paths_preserves_local_and_web_targets_and_exclude_drops_only_local() {
        let folder = make_resource("folder", "Repo", r"C:\Users\alice\orion");
        let file_link = make_resource("link", "CV", "file:///C:/Users/alice/cv.pdf");
        let stub_link = make_resource("link", "Stub", "file:cv.pdf");
        let web_link = make_resource("link", "Web", "https://orion.dev");

        assert_eq!(
            transform_resource_for_export(&folder, LocalPathExportMode::FullPaths)
                .unwrap()
                .target_path,
            r"C:\Users\alice\orion"
        );
        assert_eq!(
            transform_resource_for_export(&file_link, LocalPathExportMode::FullPaths)
                .unwrap()
                .target_path,
            "file:///C:/Users/alice/cv.pdf"
        );
        assert_eq!(
            transform_resource_for_export(&web_link, LocalPathExportMode::FullPaths)
                .unwrap()
                .target_path,
            "https://orion.dev"
        );

        assert!(transform_resource_for_export(&folder, LocalPathExportMode::Exclude).is_none());
        assert!(transform_resource_for_export(&file_link, LocalPathExportMode::Exclude).is_none());
        assert!(transform_resource_for_export(&stub_link, LocalPathExportMode::Exclude).is_none());
        assert_eq!(
            transform_resource_for_export(&web_link, LocalPathExportMode::Exclude)
                .unwrap()
                .target_path,
            "https://orion.dev"
        );
    }

    #[test]
    fn stubs_are_unlinked_and_web_links_are_always_linked() {
        assert!(!is_unlinked_resource("link", "https://example.com"));
        assert!(!is_unlinked_resource("link", "http://localhost:3000"));
        assert!(is_unlinked_resource("folder", "orion"));
        assert!(is_unlinked_resource("folder", ""));
        assert!(is_unlinked_resource("link", "file:cv.pdf"));
        assert!(is_unlinked_resource("link", "file:///"));
        assert!(is_unlinked_resource("link", "file://"));
    }

    #[test]
    fn portable_stub_detection_distinguishes_stubs_from_full_paths_and_web_links() {
        assert!(is_portable_stub("folder", "orion"));
        assert!(is_portable_stub("folder", "My Docs"));
        assert!(is_portable_stub("link", "file:cv.pdf"));
        assert!(is_portable_stub("link", "FILE:scales #1.pdf"));

        assert!(!is_portable_stub("folder", r"C:\Users\alice\orion"));
        assert!(!is_portable_stub("folder", "/Users/alice/orion"));
        assert!(!is_portable_stub("folder", "C:"));
        assert!(!is_portable_stub("folder", ""));
        assert!(!is_portable_stub("link", "file:///C:/Users/alice/cv.pdf"));
        assert!(!is_portable_stub("link", "file:///Users/alice/cv.pdf"));
        assert!(!is_portable_stub("link", "file://nas/share/cv.pdf"));
        assert!(!is_portable_stub("link", "file:"));
        assert!(!is_portable_stub("link", "https://example.com/cv.pdf"));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_native_paths_are_linked_and_macos_paths_are_unlinked() {
        assert!(!is_unlinked_resource("folder", r"C:\Users\alice\orion"));
        assert!(!is_unlinked_resource("folder", r"\\nas\share\orion"));
        assert!(!is_unlinked_resource("link", "file:///C:/Users/alice/cv.pdf"));
        assert!(!is_unlinked_resource("link", "file://nas/share/cv.pdf"));

        assert!(is_unlinked_resource("folder", "/Users/alice/orion"));
        assert!(is_unlinked_resource("link", "file:///Users/alice/cv.pdf"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_native_paths_are_linked_and_windows_paths_are_unlinked() {
        assert!(!is_unlinked_resource("folder", "/Users/alice/orion"));
        assert!(!is_unlinked_resource("link", "file:///Users/alice/cv.pdf"));

        assert!(is_unlinked_resource("folder", r"C:\Users\alice\orion"));
        assert!(is_unlinked_resource("folder", r"\\nas\share\orion"));
        assert!(is_unlinked_resource("link", "file:///C:/Users/alice/cv.pdf"));
        assert!(is_unlinked_resource("link", "file://nas/share/cv.pdf"));
    }
}
