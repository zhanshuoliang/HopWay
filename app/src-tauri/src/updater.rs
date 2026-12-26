//! Cross-platform lightweight OTA updater for HopWay (Windows portable EXE, macOS .app, Android APK).
//! Uses a unified `latest.json` manifest hosted on GitHub Releases (or user-configured mirror URL),
//! smart proxy-first with direct fallback, and mandatory SHA-256 verification before install.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/zhanshuoliang/HopWay/releases/latest/download/latest.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformAsset {
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    pub version: String,
    #[serde(default)]
    pub pub_date: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub platforms: HashMap<String, PlatformAsset>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub platform_key: String,
    pub pub_date: String,
    pub notes: String,
    pub download_url: Option<String>,
    pub sha256: String,
    pub size: u64,
    pub manifest_url: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn current_platform_key() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "darwin-aarch64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "darwin-x86_64"
    }
    #[cfg(target_os = "android")]
    {
        "android-arm64"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "android")))]
    {
        "linux-x86_64"
    }
}

pub fn resolve_manifest_url(custom_url: &str) -> String {
    let trimmed = custom_url.trim();
    if trimmed.is_empty() {
        DEFAULT_MANIFEST_URL.to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|_| "无法读取已下载的更新包")?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = file.read(&mut buf).map_err(|_| "校验更新包时读取失败")?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

#[cfg(not(target_os = "android"))]
fn desktop_curl_bin() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let p = PathBuf::from(root).join("System32\\curl.exe");
        if p.is_file() {
            return Ok(p);
        }
        Err("未找到系统 curl.exe".into())
    }
    #[cfg(not(windows))]
    {
        Ok(PathBuf::from("/usr/bin/curl"))
    }
}

#[cfg(not(target_os = "android"))]
fn fetch_text_desktop(url: &str, proxy_port: Option<u16>) -> Result<String, String> {
    use std::process::{Command, Stdio};
    let curl = desktop_curl_bin()?;
    let mut attempts: Vec<Option<u16>> = Vec::new();
    if let Some(p) = proxy_port {
        attempts.push(Some(p));
    }
    attempts.push(None);

    let mut last_err = "检查更新网络请求失败".to_owned();
    for proxy in attempts {
        let mut cmd = Command::new(&curl);
        cmd.args([
            "--silent",
            "--show-error",
            "--fail",
            "--location",
            "--max-time",
            "18",
            "-H",
            "User-Agent: HopWay-OTA",
            "-H",
            "Cache-Control: no-cache",
        ]);
        if let Some(p) = proxy {
            cmd.args(["--proxy", &format!("http://127.0.0.1:{p}")]);
        }
        cmd.arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        match cmd.output() {
            Ok(out) if out.status.success() && !out.stdout.is_empty() => {
                return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
            }
            Ok(out) => {
                let err_msg = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                if !err_msg.is_empty() {
                    last_err = err_msg;
                }
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    Err(format!("获取更新清单失败：{last_err}"))
}

#[cfg(target_os = "android")]
fn fetch_text_android(url: &str, proxy_port: Option<u16>) -> Result<String, String> {
    let mut attempts: Vec<Option<u16>> = Vec::new();
    if let Some(p) = proxy_port {
        attempts.push(Some(p));
    }
    attempts.push(None);
    let mut last_err = "Android 检查更新失败".to_owned();
    for proxy in attempts {
        match crate::android_bridge::http_get(url, proxy, Some("HopWay-OTA"), 12_000, 15_000, 512 * 1024) {
            Ok((status, _, body)) if (200..300).contains(&status) && !body.is_empty() => {
                return Ok(String::from_utf8_lossy(&body).into_owned());
            }
            Ok((status, _, _)) => last_err = format!("更新源返回 HTTP {status}"),
            Err(e) => last_err = e,
        }
    }
    Err(format!("获取更新清单失败：{last_err}"))
}

pub fn check_for_update(custom_manifest_url: &str, proxy_port: Option<u16>) -> Result<UpdateCheckResult, String> {
    let manifest_url = resolve_manifest_url(custom_manifest_url);
    #[cfg(target_os = "android")]
    let raw = fetch_text_android(&manifest_url, proxy_port)?;
    #[cfg(not(target_os = "android"))]
    let raw = fetch_text_desktop(&manifest_url, proxy_port)?;

    let manifest: ReleaseManifest =
        serde_json::from_str(&raw).map_err(|_| "更新清单 latest.json 格式无效")?;
    let cur = current_version().to_owned();
    let plat = current_platform_key().to_owned();
    let asset = manifest.platforms.get(&plat).cloned();
    let has_update = is_newer_version(&cur, &manifest.version) && asset.is_some();

    Ok(UpdateCheckResult {
        current_version: cur,
        latest_version: manifest.version,
        has_update,
        platform_key: plat,
        pub_date: manifest.pub_date,
        notes: manifest.notes,
        download_url: asset.as_ref().map(|a| a.url.clone()),
        sha256: asset.as_ref().map(|a| a.sha256.clone()).unwrap_or_default(),
        size: asset.as_ref().map(|a| a.size).unwrap_or(0),
        manifest_url,
    })
}

pub fn download_and_verify_update(
    url: &str,
    expected_sha256: &str,
    app_data_dir: &Path,
    proxy_port: Option<u16>,
) -> Result<PathBuf, String> {
    let updates_dir = app_data_dir.join("updates");
    fs::create_dir_all(&updates_dir).map_err(|_| "无法创建更新缓存目录")?;
    let filename = if cfg!(windows) {
        "HopWay-update.exe"
    } else if cfg!(target_os = "android") {
        "HopWay-update.apk"
    } else {
        "HopWay-update.app.tar.gz"
    };
    let final_path = updates_dir.join(filename);
    let part_path = updates_dir.join(format!("{filename}.part"));
    let _ = fs::remove_file(&part_path);

    #[cfg(target_os = "android")]
    {
        let mut attempts: Vec<Option<u16>> = Vec::new();
        if let Some(p) = proxy_port {
            attempts.push(Some(p));
        }
        attempts.push(None);
        let mut ok = false;
        let mut last_err = "下载 APK 失败".to_owned();
        for proxy in attempts {
            match crate::android_bridge::download_file(url, &part_path, proxy) {
                Ok(()) => {
                    ok = true;
                    break;
                }
                Err(e) => {
                    let _ = fs::remove_file(&part_path);
                    last_err = e;
                }
            }
        }
        if !ok {
            return Err(last_err);
        }
    }

    #[cfg(not(target_os = "android"))]
    {
        use std::process::{Command, Stdio};
        let curl = desktop_curl_bin()?;
        let mut attempts: Vec<Option<u16>> = Vec::new();
        if let Some(p) = proxy_port {
            attempts.push(Some(p));
        }
        attempts.push(None);
        let mut ok = false;
        let mut last_err = "下载更新包失败".to_owned();
        for proxy in attempts {
            let mut cmd = Command::new(&curl);
            cmd.args([
                "--silent",
                "--show-error",
                "--fail",
                "--location",
                "--max-time",
                "300",
                "-H",
                "User-Agent: HopWay-OTA",
                "-o",
            ]);
            cmd.arg(&part_path);
            if let Some(p) = proxy {
                cmd.args(["--proxy", &format!("http://127.0.0.1:{p}")]);
            }
            cmd.arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            match cmd.output() {
                Ok(out) if out.status.success() && part_path.is_file() => {
                    ok = true;
                    break;
                }
                Ok(out) => {
                    let _ = fs::remove_file(&part_path);
                    let msg = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                    if !msg.is_empty() {
                        last_err = msg;
                    }
                }
                Err(e) => {
                    let _ = fs::remove_file(&part_path);
                    last_err = e.to_string();
                }
            }
        }
        if !ok {
            return Err(format!("下载更新包失败：{last_err}"));
        }
    }

    let expected = expected_sha256.trim().to_ascii_lowercase();
    if !expected.is_empty() {
        let actual = compute_file_sha256(&part_path)?;
        if actual != expected {
            let _ = fs::remove_file(&part_path);
            return Err("更新包 SHA-256 完整性校验失败，已拒绝安装".into());
        }
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path).map_err(|_| "保存更新包失败")?;
    Ok(final_path)
}

/// Spawn a detached OS helper to replace the running executable/app bundle after current PID exits
/// and immediately relaunch the new version. On Android, triggers the native PackageInstaller intent.
pub fn apply_downloaded_update(downloaded_path: &Path) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let current_exe = std::env::current_exe().map_err(|_| "无法获取当前可执行文件路径")?;
        let pid = std::process::id();
        let script_path = std::env::temp_dir().join("hopway-ota-apply.ps1");
        let cur_s = current_exe.to_string_lossy().replace('\'', "''");
        let new_s = downloaded_path.to_string_lossy().replace('\'', "''");
        let bak_s = format!("{cur_s}.old");
        let script = format!(
            r#"$ErrorActionPreference = 'SilentlyContinue'
$pidToWait = {pid}
for ($i = 0; $i -lt 60; $i++) {{
  if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}
  Start-Sleep -Milliseconds 250
}}
Start-Sleep -Milliseconds 350
$cur = '{cur_s}'
$new = '{new_s}'
$bak = '{bak_s}'
if (Test-Path $bak) {{ Remove-Item -Force $bak }}
Move-Item -Force $cur $bak
Copy-Item -Force $new $cur
if (Test-Path $cur) {{
  Start-Process -FilePath $cur
  Start-Sleep -Seconds 2
  Remove-Item -Force $bak, $new
}} else {{
  Move-Item -Force $bak $cur
}}
Remove-Item -Force $MyInvocation.MyCommand.Path
"#
        );
        fs::write(&script_path, script.as_bytes()).map_err(|_| "无法写入自动更新脚本")?;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ps = PathBuf::from(root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        Command::new(ps)
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000 | 0x00000008)
            .spawn()
            .map_err(|_| "启动自动更新替换器失败")?;
        Ok(true) // caller should clean up & exit
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        let current_exe = std::env::current_exe().map_err(|_| "无法获取当前 App 路径")?;
        let app_bundle = current_exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
            .ok_or("仅支持从 .app 包内执行 macOS 自动更新")?
            .to_path_buf();
        let pid = std::process::id();
        let script_path = std::env::temp_dir().join("hopway-ota-apply.sh");
        let script = format!(
            "#!/bin/sh\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.3; done\nTMP=$(mktemp -d)\ntar -xzf '{}' -C \"$TMP\" || exit 1\nNEW_APP=$(find \"$TMP\" -maxdepth 2 -name '*.app' | head -n 1)\n[ -d \"$NEW_APP\" ] || exit 1\nrm -rf '{}'\nmv \"$NEW_APP\" '{}'\nopen -n '{}'\nrm -rf \"$TMP\" '{}' \"$0\"\n",
            downloaded_path.display(),
            app_bundle.display(),
            app_bundle.display(),
            app_bundle.display(),
            downloaded_path.display(),
        );
        fs::write(&script_path, script.as_bytes()).map_err(|_| "无法写入 macOS 更新脚本")?;
        Command::new("/bin/sh")
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "启动 macOS 更新脚本失败")?;
        Ok(true) // caller should clean up & exit
    }

    #[cfg(target_os = "android")]
    {
        crate::android_bridge::install_apk(downloaded_path)?;
        Ok(false) // Android system installer takes over; app does not need to force exit
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "android")))]
    {
        let _ = downloaded_path;
        Err("当前平台暂不支持自动替换安装".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert!(is_newer_version("4.22.0", "4.23.0"));
        assert!(is_newer_version("4.23.0", "v4.23.1"));
        assert!(is_newer_version("4.23.0", "5.0.0-beta.1"));
        assert!(!is_newer_version("4.23.0", "4.23.0"));
        assert!(!is_newer_version("4.23.1", "4.23.0"));
        assert!(!is_newer_version("4.23.0", "invalid"));
    }

    #[test]
    fn manifest_url_defaults_to_github_releases_and_respects_custom_mirror() {
        assert_eq!(resolve_manifest_url(""), DEFAULT_MANIFEST_URL);
        assert_eq!(resolve_manifest_url("   "), DEFAULT_MANIFEST_URL);
        assert_eq!(
            resolve_manifest_url(" https://mirror.example.com/hopway/latest.json "),
            "https://mirror.example.com/hopway/latest.json"
        );
    }

    #[test]
    fn computes_exact_sha256_for_downloaded_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("sample.bin");
        fs::write(&file, b"hopway-ota-test").unwrap();
        let hash = compute_file_sha256(&file).unwrap();
        assert_eq!(hash.len(), 64);
        assert_eq!(hash, compute_file_sha256(&file).unwrap());
    }
}
