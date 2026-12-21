use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::models::{ProxyMode, SystemProxyState};
use crate::proxy_win::{parse_proxy_server, read_system_proxy, sanitize_host};
use crate::updater::version::{
    build_download_url, official_asset_url, parse_sha256_sums, parse_stable_semver,
    DEFAULT_RELEASES_URL, GITHUB_API_LATEST_URL, GITHUB_OWNER, GITHUB_REPO,
};

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub html_url: String,
    pub body: String,
    pub published_at: Option<String>,
    pub asset_urls: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct GithubAssetDto {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseDto {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GithubAssetDto>,
}

fn format_host_port(raw_host: &str, port: u16) -> Option<String> {
    let host = sanitize_host(raw_host);
    if host.is_empty() || port == 0 {
        return None;
    }
    if host.contains(':') && !host.starts_with('[') {
        Some(format!("[{}]:{}", host, port))
    } else {
        Some(format!("{}:{}", host, port))
    }
}

/// Resolve the currently active OS proxy into a reqwest-compatible proxy URL.
/// Ignores stale startup environment variables by reading `SystemProxyState` directly.
pub fn resolve_live_proxy_url(sys: &SystemProxyState) -> Option<String> {
    if sys.effective_mode != ProxyMode::Manual {
        return None;
    }
    let cfg = parse_proxy_server(&sys.proxy_server, &sys.proxy_override);
    if !cfg.per_protocol {
        let hp = format_host_port(&cfg.host, cfg.port)?;
        return Some(format!("http://{}", hp));
    }
    if let Some(hp) = cfg
        .https_port
        .and_then(|p| format_host_port(&cfg.https_host, p))
    {
        return Some(format!("http://{}", hp));
    }
    if let Some(hp) = cfg
        .http_port
        .and_then(|p| format_host_port(&cfg.http_host, p))
    {
        return Some(format!("http://{}", hp));
    }
    if let Some(hp) = cfg
        .socks_port
        .and_then(|p| format_host_port(&cfg.socks_host, p))
    {
        return Some(format!("socks5h://{}", hp));
    }
    None
}

pub fn current_system_proxy_mode() -> ProxyMode {
    read_system_proxy()
        .map(|s| s.effective_mode)
        .unwrap_or(ProxyMode::Direct)
}

pub fn build_http_client(
    total_timeout_secs: Option<u64>,
    read_timeout_secs: Option<u64>,
) -> Result<(reqwest::Client, bool), String> {
    let sys = read_system_proxy().ok();
    let proxy_url = sys.as_ref().and_then(resolve_live_proxy_url);
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .user_agent(format!("ProxySwitch/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15));

    if let Some(secs) = total_timeout_secs {
        builder = builder.timeout(Duration::from_secs(secs));
    }
    if let Some(secs) = read_timeout_secs {
        builder = builder.read_timeout(Duration::from_secs(secs));
    }

    let used_proxy = proxy_url.is_some();
    if let Some(url) = proxy_url {
        let proxy = reqwest::Proxy::all(&url).map_err(|e| format!("代理地址无效 ({}): {}", url, e))?;
        builder = builder.proxy(proxy);
    }

    let client = builder
        .build()
        .map_err(|e| format!("初始化 HTTP 客户端失败: {}", e))?;
    Ok((client, used_proxy))
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let idx = url.find("/releases/tag/")?;
    let rest = &url[idx + "/releases/tag/".len()..];
    let tag = rest.split(['/', '?', '#']).next()?.trim();
    if tag.is_empty() {
        return None;
    }
    Some(tag.to_string())
}

async fn fetch_release_via_redirect(
    client: &reqwest::Client,
    url: &str,
) -> Result<ReleaseInfo, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("请求 GitHub Release 跳转失败: {}", e))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("GitHub Release 页面返回 HTTP {}", status));
    }
    let final_url = resp.url().as_str().to_string();
    let tag_name = extract_tag_from_release_url(&final_url)
        .ok_or_else(|| format!("无法从跳转地址解析版本号: {}", final_url))?;
    let (maj, min, pat) = parse_stable_semver(&tag_name)
        .ok_or_else(|| format!("最新标签不是正式稳定版本: {}", tag_name))?;
    let version = format!("{}.{}.{}", maj, min, pat);
    let html_url = format!(
        "https://github.com/{}/{}/releases/tag/{}",
        GITHUB_OWNER, GITHUB_REPO, tag_name
    );
    Ok(ReleaseInfo {
        version,
        tag_name,
        html_url,
        body: String::new(),
        published_at: None,
        asset_urls: HashMap::new(),
    })
}

/// Fetch the latest stable release from GitHub API, falling back to the `/releases/latest`
/// redirect URL if the API is rate-limited or unreachable.
pub async fn fetch_latest_release(
    mirror_prefix: Option<&str>,
) -> Result<(ReleaseInfo, bool), String> {
    let (client, used_proxy) = build_http_client(Some(20), Some(15))?;

    let api_result: Result<ReleaseInfo, String> = async {
        let resp = client
            .get(GITHUB_API_LATEST_URL)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|e| format!("连接 GitHub API 失败: {}", e))?;
        let status = resp.status();
        if status.as_u16() == 403 || status.as_u16() == 429 {
            return Err(format!("GitHub API 触发频率限制 (HTTP {})", status));
        }
        if !status.is_success() {
            return Err(format!("GitHub API 返回 HTTP {}", status));
        }
        let dto: GithubReleaseDto = resp
            .json()
            .await
            .map_err(|e| format!("解析 GitHub Release JSON 失败: {}", e))?;
        if dto.draft || dto.prerelease {
            return Err("最新 Release 为草稿或预发布版本，已忽略".to_string());
        }
        let (maj, min, pat) = parse_stable_semver(&dto.tag_name)
            .ok_or_else(|| format!("最新标签不是正式稳定版本: {}", dto.tag_name))?;
        let version = format!("{}.{}.{}", maj, min, pat);
        let asset_urls = dto
            .assets
            .into_iter()
            .map(|a| (a.name, a.browser_download_url))
            .collect();
        Ok(ReleaseInfo {
            version,
            tag_name: dto.tag_name,
            html_url: dto.html_url,
            body: dto.body,
            published_at: dto.published_at,
            asset_urls,
        })
    }
    .await;

    if let Ok(info) = api_result {
        return Ok((info, used_proxy));
    }
    let api_err = api_result.err().unwrap_or_default();

    // Fallback to HTML redirect parsing (avoids GitHub API rate limits on shared VPN IPs).
    if let Ok(info) = fetch_release_via_redirect(&client, DEFAULT_RELEASES_URL).await {
        return Ok((info, used_proxy));
    }
    if let Some(prefix) = mirror_prefix {
        let mirrored = build_download_url(DEFAULT_RELEASES_URL, Some(prefix));
        if let Ok(info) = fetch_release_via_redirect(&client, &mirrored).await {
            return Ok((info, used_proxy));
        }
    }

    Err(api_err)
}

/// Download and parse `SHA256SUMS.txt`. Always tries official GitHub first; only falls back
/// to the configured mirror if official fails. Returns `(map, from_mirror)`.
pub async fn fetch_sha256_sums(
    release: &ReleaseInfo,
    mirror_prefix: Option<&str>,
) -> Result<(HashMap<String, String>, bool), String> {
    let (client, _) = build_http_client(Some(25), Some(15))?;
    let official_url = release
        .asset_urls
        .get("SHA256SUMS.txt")
        .filter(|u| u.starts_with("https://github.com/"))
        .cloned()
        .unwrap_or_else(|| official_asset_url(&release.tag_name, "SHA256SUMS.txt"));

    async fn fetch_and_parse(
        client: &reqwest::Client,
        url: &str,
    ) -> Result<HashMap<String, String>, String> {
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("下载 SHA256SUMS.txt 失败: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("下载 SHA256SUMS.txt 返回 HTTP {}", resp.status()));
        }
        let text = resp
            .text()
            .await
            .map_err(|e| format!("读取 SHA256SUMS.txt 内容失败: {}", e))?;
        let map = parse_sha256_sums(&text);
        if map.is_empty() {
            return Err("SHA256SUMS.txt 为空或格式无效".to_string());
        }
        Ok(map)
    }

    match fetch_and_parse(&client, &official_url).await {
        Ok(map) => Ok((map, false)),
        Err(official_err) => {
            if let Some(prefix) = mirror_prefix {
                let mirrored = build_download_url(&official_url, Some(prefix));
                match fetch_and_parse(&client, &mirrored).await {
                    Ok(map) => Ok((map, true)),
                    Err(mirror_err) => Err(format!(
                        "获取校验文件失败（官方: {}；镜像: {}）",
                        official_err, mirror_err
                    )),
                }
            } else {
                Err(official_err)
            }
        }
    }
}

/// Stream-download `url` to `<dest_path>.part` while computing SHA-256, verify digest,
/// and atomically rename to `dest_path`.
pub async fn download_and_verify_file(
    url: &str,
    dest_path: &Path,
    expected_sha256: &str,
    on_progress: impl Fn(u64, Option<u64>),
) -> Result<(), String> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建更新缓存目录失败: {}", e))?;
    }
    let (client, _) = build_http_client(None, Some(45))?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("连接下载地址失败: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("下载更新包返回 HTTP {}", resp.status()));
    }
    let total_bytes = resp.content_length();
    let part_path = dest_path.with_extension(
        dest_path
            .extension()
            .map(|e| format!("{}.part", e.to_string_lossy()))
            .unwrap_or_else(|| "part".to_string()),
    );
    let _ = fs::remove_file(&part_path);

    let result: Result<(), String> = async {
        let mut file =
            File::create(&part_path).map_err(|e| format!("创建临时下载文件失败: {}", e))?;
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_report = Instant::now();
        let mut bytes_since_report: u64 = 0;

        on_progress(0, total_bytes);
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("下载更新包中断: {}", e))?
        {
            file.write_all(&chunk)
                .map_err(|e| format!("写入更新包失败: {}", e))?;
            hasher.update(&chunk);
            let len = chunk.len() as u64;
            downloaded += len;
            bytes_since_report += len;
            if bytes_since_report >= 262_144 || last_report.elapsed() >= Duration::from_millis(150) {
                on_progress(downloaded, total_bytes);
                last_report = Instant::now();
                bytes_since_report = 0;
            }
        }
        file.flush()
            .map_err(|e| format!("刷新临时更新包失败: {}", e))?;
        drop(file);
        on_progress(downloaded, total_bytes.or(Some(downloaded)));

        let actual = hex_lower(&hasher.finalize());
        let expected = expected_sha256.trim().to_ascii_lowercase();
        if actual != expected {
            return Err(format!(
                "SHA-256 校验失败（期望 {}，实际 {}）",
                &expected[..expected.len().min(12)],
                &actual[..actual.len().min(12)]
            ));
        }

        if dest_path.exists() {
            let _ = fs::remove_file(dest_path);
        }
        fs::rename(&part_path, dest_path)
            .map_err(|e| format!("保存已校验更新包失败: {}", e))?;
        Ok(())
    }
    .await;

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

/// Verify an existing local file against an expected lowercase/uppercase hex SHA-256 digest.
pub fn verify_existing_file_sha256(path: &Path, expected_sha256: &str) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let actual = hex_lower(&hasher.finalize());
    actual == expected_sha256.trim().to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn sys_state(mode: ProxyMode, server: &str) -> SystemProxyState {
        SystemProxyState {
            proxy_enable: mode == ProxyMode::Manual,
            proxy_server: server.to_string(),
            proxy_override: String::new(),
            auto_config_url: String::new(),
            effective_mode: mode,
        }
    }

    #[test]
    fn resolves_live_proxy_for_direct_unified_and_per_protocol() {
        assert_eq!(
            resolve_live_proxy_url(&sys_state(ProxyMode::Direct, "127.0.0.1:7890")),
            None
        );
        assert_eq!(
            resolve_live_proxy_url(&sys_state(ProxyMode::Pac, "")),
            None
        );
        assert_eq!(
            resolve_live_proxy_url(&sys_state(ProxyMode::Manual, "127.0.0.1:7897")),
            Some("http://127.0.0.1:7897".to_string())
        );
        assert_eq!(
            resolve_live_proxy_url(&sys_state(
                ProxyMode::Manual,
                "http=127.0.0.1:10809;https=127.0.0.1:10810;socks=127.0.0.1:10808"
            )),
            Some("http://127.0.0.1:10810".to_string())
        );
        assert_eq!(
            resolve_live_proxy_url(&sys_state(
                ProxyMode::Manual,
                "http=127.0.0.1:10809;socks=127.0.0.1:10808"
            )),
            Some("http://127.0.0.1:10809".to_string())
        );
        assert_eq!(
            resolve_live_proxy_url(&sys_state(ProxyMode::Manual, "socks=127.0.0.1:10808")),
            Some("socks5h://127.0.0.1:10808".to_string())
        );
    }

    #[test]
    fn extracts_tag_from_github_and_mirror_redirect_urls() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/RE-666/ProxySwitch/releases/tag/v0.3.0"
            ),
            Some("v0.3.0".to_string())
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://mirror.example.com/https://github.com/RE-666/ProxySwitch/releases/tag/v0.3.1?ref=1"
            ),
            Some("v0.3.1".to_string())
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/RE-666/ProxySwitch/releases"),
            None
        );
    }

    #[test]
    fn verifies_existing_file_sha256_digest() {
        let dir = std::env::temp_dir().join(format!("proxyswitch_sha_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.bin");
        fs::write(&file, b"hello proxyswitch").unwrap();
        let mut hasher = Sha256::new();
        hasher.update(b"hello proxyswitch");
        let digest = hex_lower(&hasher.finalize());
        assert!(verify_existing_file_sha256(&file, &digest));
        assert!(verify_existing_file_sha256(&file, &digest.to_ascii_uppercase()));
        assert!(!verify_existing_file_sha256(&file, &"0".repeat(64)));
        let _ = fs::remove_dir_all(&dir);
    }
}
