use std::path::Path;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::edition::AppEdition;
use crate::updater::network::verify_existing_file_sha256;
use crate::updater::version::validate_release_page_url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    WindowsPortable,
    WindowsNsis,
    MacosDmg,
    LinuxAppImage,
    LinuxDeb,
    ManualOnly,
}

#[derive(Debug, Clone)]
pub enum ApplyOutcome {
    ExitApp,
    #[cfg_attr(not(any(target_os = "macos", target_os = "linux")), allow(dead_code))]
    StayOpen { hint: String },
}

#[cfg(target_os = "windows")]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".ps_write_probe_{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn detect_install_kind(edition: AppEdition) -> InstallKind {
    #[cfg(target_os = "windows")]
    {
        let _ = edition;
        let Ok(exe) = std::env::current_exe() else {
            return InstallKind::ManualOnly;
        };
        let Some(parent) = exe.parent() else {
            return InstallKind::ManualOnly;
        };
        if parent.join("uninstall.exe").is_file() || !is_dir_writable(parent) {
            return InstallKind::WindowsNsis;
        }
        InstallKind::WindowsPortable
    }

    #[cfg(target_os = "macos")]
    {
        if edition == AppEdition::Lite {
            return InstallKind::ManualOnly;
        }
        if cfg!(target_arch = "aarch64") || cfg!(target_arch = "x86_64") {
            InstallKind::MacosDmg
        } else {
            InstallKind::ManualOnly
        }
    }

    #[cfg(target_os = "linux")]
    {
        if edition == AppEdition::Lite {
            return InstallKind::ManualOnly;
        }
        if cfg!(target_arch = "x86_64") {
            if std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty()) {
                InstallKind::LinuxAppImage
            } else {
                InstallKind::LinuxDeb
            }
        } else {
            InstallKind::ManualOnly
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = edition;
        InstallKind::ManualOnly
    }
}

pub fn expected_asset_name(
    edition: AppEdition,
    kind: InstallKind,
    version: &str,
) -> Option<String> {
    let stem = edition.binary_stem();
    match (edition, kind) {
        (_, InstallKind::WindowsPortable) => Some(format!("{}.exe", stem)),
        (_, InstallKind::WindowsNsis) => Some(format!("{}_setup.exe", stem)),
        (AppEdition::Classic, InstallKind::MacosDmg) => {
            if cfg!(target_arch = "aarch64") {
                Some(format!("ProxySwitch_{}_aarch64.dmg", version))
            } else if cfg!(target_arch = "x86_64") {
                Some(format!("ProxySwitch_{}_x64.dmg", version))
            } else {
                None
            }
        }
        (AppEdition::Classic, InstallKind::LinuxAppImage) => {
            Some(format!("ProxySwitch_{}_amd64.AppImage", version))
        }
        (AppEdition::Classic, InstallKind::LinuxDeb) => {
            Some(format!("ProxySwitch_{}_amd64.deb", version))
        }
        _ => None,
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn copy_to_downloads_or_keep(staged_path: &Path) -> PathBuf {
    let Some(filename) = staged_path.file_name() else {
        return staged_path.to_path_buf();
    };
    let Some(home) = std::env::var_os("HOME") else {
        return staged_path.to_path_buf();
    };
    let downloads = PathBuf::from(home).join("Downloads");
    if !downloads.is_dir() {
        return staged_path.to_path_buf();
    }
    let dest = downloads.join(filename);
    if std::fs::copy(staged_path, &dest).is_ok() {
        dest
    } else {
        staged_path.to_path_buf()
    }
}

#[cfg(any(target_os = "windows", test))]
const WINDOWS_POWERSHELL_EXES: [&str; 2] = ["pwsh.exe", "powershell.exe"];

#[cfg(target_os = "windows")]
fn spawn_windows_powershell<F>(configure: F) -> std::io::Result<std::process::Child>
where
    F: Fn(&mut std::process::Command),
{
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut last_err = None;
    for exe in WINDOWS_POWERSHELL_EXES {
        let mut cmd = std::process::Command::new(exe);
        cmd.creation_flags(CREATE_NO_WINDOW);
        configure(&mut cmd);
        match cmd.spawn() {
            Ok(child) => return Ok(child),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "No PowerShell executable (pwsh.exe / powershell.exe) found",
        )
    }))
}

#[cfg(target_os = "windows")]
fn apply_windows_portable(downloaded_path: &Path) -> Result<ApplyOutcome, String> {
    let current_exe =
        std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {}", e))?;
    let backup_exe = current_exe.with_extension("exe.bak");
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join(format!("proxyswitch-update-{}.ps1", pid));

    let script = r#"param(
  [int]$WaitPid,
  [string]$TargetExe,
  [string]$StagedExe,
  [string]$BackupExe
)
$ErrorActionPreference = 'Stop'
$scriptSelf = $MyInvocation.MyCommand.Path
try {
  for ($i = 0; $i -lt 60; $i++) {
    $proc = Get-Process -Id $WaitPid -ErrorAction SilentlyContinue
    if (-not $proc) { break }
    Start-Sleep -Milliseconds 500
  }
  Start-Sleep -Milliseconds 300
  if (-not (Test-Path -LiteralPath $StagedExe)) {
    throw "Staged update binary missing"
  }
  $backedUp = $false
  for ($attempt = 1; $attempt -le 5; $attempt++) {
    try {
      if (Test-Path -LiteralPath $BackupExe) {
        Remove-Item -LiteralPath $BackupExe -Force -ErrorAction SilentlyContinue
      }
      Copy-Item -LiteralPath $TargetExe -Destination $BackupExe -Force
      $backedUp = $true
      break
    } catch {
      Start-Sleep -Milliseconds 400
    }
  }
  $replaced = $false
  for ($attempt = 1; $attempt -le 5; $attempt++) {
    try {
      Copy-Item -LiteralPath $StagedExe -Destination $TargetExe -Force
      $replaced = $true
      break
    } catch {
      Start-Sleep -Milliseconds 400
    }
  }
  if (-not $replaced) {
    if ($backedUp -and (Test-Path -LiteralPath $BackupExe)) {
      Copy-Item -LiteralPath $BackupExe -Destination $TargetExe -Force -ErrorAction SilentlyContinue
    }
    throw "Failed to replace target executable"
  }
  Remove-Item -LiteralPath $StagedExe -Force -ErrorAction SilentlyContinue
  $workDir = Split-Path -Parent $TargetExe
  Start-Process -FilePath $TargetExe -WorkingDirectory $workDir | Out-Null
} finally {
  if ($scriptSelf -and (Test-Path -LiteralPath $scriptSelf)) {
    Remove-Item -LiteralPath $scriptSelf -Force -ErrorAction SilentlyContinue
  }
}
"#;
    let mut bytes = Vec::with_capacity(script.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(script.as_bytes());
    std::fs::write(&script_path, bytes)
        .map_err(|e| format!("写入更新脚本失败: {}", e))?;

    spawn_windows_powershell(|cmd| {
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .args(["-WaitPid", &pid.to_string(), "-TargetExe"])
        .arg(&current_exe)
        .arg("-StagedExe")
        .arg(downloaded_path)
        .arg("-BackupExe")
        .arg(&backup_exe);
    })
    .map_err(|e| format!("启动更新替换脚本失败: {}", e))?;

    Ok(ApplyOutcome::ExitApp)
}

#[cfg(target_os = "windows")]
fn apply_windows_nsis(downloaded_path: &Path) -> Result<ApplyOutcome, String> {
    spawn_windows_powershell(|cmd| {
        cmd.env("PROXYSWITCH_INSTALLER_PATH", downloaded_path)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "Start-Process -FilePath $env:PROXYSWITCH_INSTALLER_PATH",
            ]);
    })
    .map_err(|e| format!("启动安装程序失败: {}", e))?;

    Ok(ApplyOutcome::ExitApp)
}

#[cfg(target_os = "macos")]
fn apply_macos_dmg(downloaded_path: &Path) -> Result<ApplyOutcome, String> {
    let final_path = copy_to_downloads_or_keep(downloaded_path);
    std::process::Command::new("open")
        .arg(&final_path)
        .spawn()
        .map_err(|e| format!("打开 DMG 安装镜像失败: {}", e))?;
    Ok(ApplyOutcome::StayOpen {
        hint: format!(
            "已打开安装镜像（{}），请将 ProxySwitch.app 拖入「应用程序」替换。如系统提示“无法验证开发者”，请在终端执行：\nxattr -cr /Applications/ProxySwitch.app",
            final_path.display()
        ),
    })
}

#[cfg(target_os = "linux")]
fn apply_linux_appimage(downloaded_path: &Path) -> Result<ApplyOutcome, String> {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Stdio;

    let appimage_raw = std::env::var_os("APPIMAGE")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "未检测到 APPIMAGE 环境变量".to_string())?;
    let target = PathBuf::from(appimage_raw);
    let parent = target
        .parent()
        .ok_or_else(|| "无法定位 AppImage 所在目录".to_string())?;
    let sibling_new = parent.join(".ProxySwitch.AppImage.new");
    let backup = target.with_extension("AppImage.bak");

    std::fs::copy(downloaded_path, &sibling_new)
        .map_err(|e| format!("复制新版本 AppImage 失败: {}", e))?;
    let perms = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&sibling_new, perms)
        .map_err(|e| format!("设置 AppImage 可执行权限失败: {}", e))?;

    let backed_up = std::fs::copy(&target, &backup).is_ok();
    if let Err(e) = std::fs::rename(&sibling_new, &target) {
        let _ = std::fs::remove_file(&sibling_new);
        if backed_up {
            let _ = std::fs::rename(&backup, &target);
        }
        return Err(format!("替换 AppImage 失败: {}", e));
    }

    let _ = std::fs::remove_file(downloaded_path);
    std::process::Command::new(&target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("重启新版本 AppImage 失败: {}", e))?;

    Ok(ApplyOutcome::ExitApp)
}

#[cfg(target_os = "linux")]
fn apply_linux_deb(downloaded_path: &Path) -> Result<ApplyOutcome, String> {
    let final_path = copy_to_downloads_or_keep(downloaded_path);
    if let Some(parent) = final_path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
    }
    Ok(ApplyOutcome::StayOpen {
        hint: format!(
            "安装包已保存至下载目录，请在终端执行安装：\nsudo apt install \"{}\"",
            final_path.display()
        ),
    })
}

pub fn apply_downloaded_update(
    kind: InstallKind,
    downloaded_path: &Path,
    expected_sha256: &str,
) -> Result<ApplyOutcome, String> {
    if !downloaded_path.is_file() {
        return Err("已下载的更新包不存在，请重新检查并下载".to_string());
    }
    if !verify_existing_file_sha256(downloaded_path, expected_sha256) {
        let _ = std::fs::remove_file(downloaded_path);
        return Err("本地更新包 SHA-256 复核失败，已删除损坏文件，请重试".to_string());
    }

    match kind {
        #[cfg(target_os = "windows")]
        InstallKind::WindowsPortable => apply_windows_portable(downloaded_path),
        #[cfg(target_os = "windows")]
        InstallKind::WindowsNsis => apply_windows_nsis(downloaded_path),
        #[cfg(target_os = "macos")]
        InstallKind::MacosDmg => apply_macos_dmg(downloaded_path),
        #[cfg(target_os = "linux")]
        InstallKind::LinuxAppImage => apply_linux_appimage(downloaded_path),
        #[cfg(target_os = "linux")]
        InstallKind::LinuxDeb => apply_linux_deb(downloaded_path),
        _ => Err("当前平台或安装形态暂不支持自动应用，请前往 GitHub Release 页面手动下载".to_string()),
    }
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    let safe_url = validate_release_page_url(url)?;

    #[cfg(target_os = "windows")]
    {
        spawn_windows_powershell(|cmd| {
            cmd.env("PROXYSWITCH_OPEN_URL", &safe_url).args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "Start-Process -FilePath $env:PROXYSWITCH_OPEN_URL",
            ]);
        })
        .map_err(|e| format!("打开浏览器失败: {}", e))?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&safe_url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {}", e))?;
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&safe_url)
            .spawn()
            .map_err(|e| format!("打开浏览器失败: {}", e))?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = safe_url;
        Err("当前系统不支持自动打开浏览器".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_pwsh_before_windows_powershell_fallback() {
        assert_eq!(WINDOWS_POWERSHELL_EXES, ["pwsh.exe", "powershell.exe"]);
    }

    #[test]
    fn maps_expected_asset_names_for_classic_and_lite_editions() {
        assert_eq!(
            expected_asset_name(AppEdition::Classic, InstallKind::WindowsPortable, "0.4.0"),
            Some("ProxySwitch.exe".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Classic, InstallKind::WindowsNsis, "0.4.0"),
            Some("ProxySwitch_setup.exe".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Lite, InstallKind::WindowsPortable, "0.4.0"),
            Some("ProxySwitch-Lite.exe".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Lite, InstallKind::WindowsNsis, "0.4.0"),
            Some("ProxySwitch-Lite_setup.exe".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Lite, InstallKind::MacosDmg, "0.4.0"),
            None
        );
        assert_eq!(
            expected_asset_name(AppEdition::Lite, InstallKind::LinuxAppImage, "0.4.0"),
            None
        );
        assert_eq!(
            expected_asset_name(AppEdition::Classic, InstallKind::LinuxAppImage, "0.4.0"),
            Some("ProxySwitch_0.4.0_amd64.AppImage".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Classic, InstallKind::LinuxDeb, "0.4.0"),
            Some("ProxySwitch_0.4.0_amd64.deb".to_string())
        );
        assert_eq!(
            expected_asset_name(AppEdition::Classic, InstallKind::ManualOnly, "0.4.0"),
            None
        );
        if cfg!(target_arch = "aarch64") {
            assert_eq!(
                expected_asset_name(AppEdition::Classic, InstallKind::MacosDmg, "0.4.0"),
                Some("ProxySwitch_0.4.0_aarch64.dmg".to_string())
            );
        } else if cfg!(target_arch = "x86_64") {
            assert_eq!(
                expected_asset_name(AppEdition::Classic, InstallKind::MacosDmg, "0.4.0"),
                Some("ProxySwitch_0.4.0_x64.dmg".to_string())
            );
        }
    }
}
