use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn mime_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn walk_dir(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, &'static str)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_dir(root, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let web_path = rel.to_string_lossy().replace('\\', "/");
                out.push((web_path, path.clone(), mime_type(&path)));
            }
        }
    }
}

fn generate_embedded_dist() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist_dir = manifest_dir.join("..").join("dist");
    println!("cargo:rerun-if-changed={}", dist_dir.display());

    let mut assets = Vec::new();
    if dist_dir.is_dir() {
        walk_dir(&dist_dir, &dist_dir, &mut assets);
        assets.sort_by(|a, b| a.0.cmp(&b.0));
    }

    let mut code = String::new();
    code.push_str("pub fn get_asset(path: &str) -> Option<(&'static [u8], &'static str)> {\n");
    code.push_str("    let trimmed = path.trim_start_matches('/');\n");
    code.push_str("    let key = if trimmed.is_empty() { \"index.html\" } else { trimmed };\n");
    code.push_str("    match key {\n");
    for (web_path, abs_path, mime) in assets {
        let escaped_path = abs_path.to_string_lossy().replace('\\', "\\\\");
        code.push_str(&format!(
            "        {:?} => Some((include_bytes!(\"{}\"), {:?})),\n",
            web_path, escaped_path, mime
        ));
    }
    code.push_str("        _ => None,\n");
    code.push_str("    }\n");
    code.push_str("}\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join("embedded_dist.rs"), code).expect("write embedded_dist.rs");
}

fn embed_windows_resources() {
    #[cfg(target_os = "windows")]
    {
        if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
            return;
        }
        let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
        let icon_path = manifest_dir
            .join("..")
            .join("src-tauri")
            .join("icons")
            .join("icon.ico");
        println!("cargo:rerun-if-changed={}", icon_path.display());
        let mut res = tauri_winres::WindowsResource::new();
        if icon_path.is_file() {
            res.set_icon(&icon_path.to_string_lossy());
        }
        let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.4.0".to_string());
        res.set("ProductName", "ProxySwitch-Lite");
        res.set(
            "FileDescription",
            "ProxySwitch-Lite - Low-Memory System Proxy Switcher",
        );
        res.set("CompanyName", "ProxySwitch");
        res.set("ProductVersion", &version);
        res.set("FileVersion", &version);
        res.set("OriginalFilename", "ProxySwitch-Lite.exe");
        res.compile().expect("compile Windows resources");
    }
}

fn main() {
    generate_embedded_dist();
    embed_windows_resources();
}
