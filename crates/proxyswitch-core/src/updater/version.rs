use std::collections::HashMap;

pub const GITHUB_OWNER: &str = "RE-666";
pub const GITHUB_REPO: &str = "ProxySwitch";
pub const GITHUB_REPO_PREFIX: &str = "https://github.com/RE-666/ProxySwitch/";
pub const GITHUB_API_LATEST_URL: &str =
    "https://api.github.com/repos/RE-666/ProxySwitch/releases/latest";
pub const DEFAULT_RELEASES_URL: &str = "https://github.com/RE-666/ProxySwitch/releases/latest";

/// Parse a strict stable three-part semver string (`X.Y.Z` or `vX.Y.Z`).
/// Pre-release (`-beta`, `-rc`) and build metadata (`+build`) are rejected.
pub fn parse_stable_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let core = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if core.is_empty() || core.contains('-') || core.contains('+') {
        return None;
    }
    let mut parts = core.split('.');
    let major_str = parts.next()?;
    let minor_str = parts.next()?;
    let patch_str = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if [major_str, minor_str, patch_str]
        .iter()
        .any(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let major = major_str.parse::<u64>().ok()?;
    let minor = minor_str.parse::<u64>().ok()?;
    let patch = patch_str.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Return true if `candidate` is a valid stable semver strictly newer than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_stable_semver(current), parse_stable_semver(candidate))
    else {
        return false;
    };
    cand > cur
}

/// Parse standard `sha256sum` output (`<64-hex>  [*]<filename>`).
pub fn parse_sha256_sums(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut split = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
        let Some(hash_raw) = split.next() else {
            continue;
        };
        let Some(rest) = split.next() else {
            continue;
        };
        let hash = hash_raw.trim().to_ascii_lowercase();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let filename = rest.trim().trim_start_matches('*').trim();
        if filename.is_empty() {
            continue;
        }
        // Keep only the basename if a checksum line includes a path prefix.
        let basename = filename
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(filename)
            .trim();
        if !basename.is_empty() {
            map.insert(basename.to_string(), hash);
        }
    }
    map
}

/// Validate and normalize an optional GitHub download mirror URL prefix.
/// Empty input returns `Ok(None)`. Non-empty input must be http/https with a host
/// and no whitespace/control characters, and is returned with a single trailing `/`.
pub fn normalize_mirror_prefix(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("镜像前缀不能包含空格或换行符".to_string());
    }
    let rest = if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else {
        return Err("镜像前缀必须以 https:// 或 http:// 开头".to_string());
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err("镜像前缀缺少有效的域名或主机地址".to_string());
    }
    let normalized = format!("{}/", trimmed.trim_end_matches('/'));
    Ok(Some(normalized))
}

/// Build the effective download URL from an official GitHub URL and optional mirror prefix.
pub fn build_download_url(official_url: &str, mirror_prefix: Option<&str>) -> String {
    match mirror_prefix {
        Some(prefix) if !prefix.is_empty() => format!("{}{}", prefix, official_url),
        _ => official_url.to_string(),
    }
}

/// Build the official release asset download URL for a specific tag and filename.
pub fn official_asset_url(tag: &str, asset_name: &str) -> String {
    format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        GITHUB_OWNER, GITHUB_REPO, tag, asset_name
    )
}

/// Validate that a URL opened in the OS browser belongs to this repository on GitHub.
pub fn validate_release_page_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if !trimmed.starts_with(GITHUB_REPO_PREFIX) {
        return Err("仅允许打开本项目的 GitHub Release 页面".to_string());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '`' | '$' | ';' | '|' | '&' | '<' | '>'))
    {
        return Err("Release 链接包含非法字符".to_string());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stable_semver_and_rejects_prerelease() {
        assert_eq!(parse_stable_semver("0.2.1"), Some((0, 2, 1)));
        assert_eq!(parse_stable_semver("v0.3.0"), Some((0, 3, 0)));
        assert_eq!(parse_stable_semver("  V1.10.2  "), Some((1, 10, 2)));
        assert_eq!(parse_stable_semver("0.3.0-beta.1"), None);
        assert_eq!(parse_stable_semver("0.3.0-rc1"), None);
        assert_eq!(parse_stable_semver("0.3.0+build.1"), None);
        assert_eq!(parse_stable_semver("0.3"), None);
        assert_eq!(parse_stable_semver("0.3.0.1"), None);
        assert_eq!(parse_stable_semver(""), None);
    }

    #[test]
    fn compares_versions_correctly() {
        assert!(is_newer_version("0.2.1", "v0.3.0"));
        assert!(is_newer_version("0.2.1", "0.2.2"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.3.0", "0.3.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.2.1", "0.3.0-rc.1"));
    }

    #[test]
    fn parses_sha256sums_lines() {
        let sample = "\
960007A23F1F33C2B20A06452E7D5B6B54468FA3F569557500CE26D39C0E98D9  ProxySwitch.exe
cb578de1cd2cf528613bf1d8fd9412a9bca8aceba784ea0f58687b325a952b3c *ProxySwitch_setup.exe
# comment
invalid line
short  bad.exe
";
        let map = parse_sha256_sums(sample);
        assert_eq!(map.len(), 2);
        assert_eq!(
            map.get("ProxySwitch.exe").map(String::as_str),
            Some("960007a23f1f33c2b20a06452e7d5b6b54468fa3f569557500ce26d39c0e98d9")
        );
        assert_eq!(
            map.get("ProxySwitch_setup.exe").map(String::as_str),
            Some("cb578de1cd2cf528613bf1d8fd9412a9bca8aceba784ea0f58687b325a952b3c")
        );
    }

    #[test]
    fn normalizes_mirror_prefix_and_builds_url() {
        assert_eq!(normalize_mirror_prefix("").unwrap(), None);
        assert_eq!(normalize_mirror_prefix("   ").unwrap(), None);
        assert_eq!(
            normalize_mirror_prefix("https://ghproxy.example.com").unwrap(),
            Some("https://ghproxy.example.com/".to_string())
        );
        assert_eq!(
            normalize_mirror_prefix("https://ghproxy.example.com/prefix/").unwrap(),
            Some("https://ghproxy.example.com/prefix/".to_string())
        );
        assert!(normalize_mirror_prefix("ftp://example.com").is_err());
        assert!(normalize_mirror_prefix("https://").is_err());
        assert!(normalize_mirror_prefix("https://bad host.com").is_err());

        let official = "https://github.com/RE-666/ProxySwitch/releases/download/v0.3.0/ProxySwitch.exe";
        assert_eq!(
            build_download_url(official, Some("https://ghproxy.example.com/")),
            "https://ghproxy.example.com/https://github.com/RE-666/ProxySwitch/releases/download/v0.3.0/ProxySwitch.exe"
        );
        assert_eq!(build_download_url(official, None), official);
    }

    #[test]
    fn validates_release_page_url() {
        assert!(validate_release_page_url(DEFAULT_RELEASES_URL).is_ok());
        assert!(validate_release_page_url("https://github.com/RE-666/ProxySwitch/releases/tag/v0.3.0").is_ok());
        assert!(validate_release_page_url("https://evil.example.com/RE-666/ProxySwitch/releases").is_err());
        assert!(validate_release_page_url("https://github.com/RE-666/ProxySwitch/releases;calc").is_err());
    }
}
