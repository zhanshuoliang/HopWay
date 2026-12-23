//! Fail-Closed safe launcher for caged applications:
//! - Official Claude Desktop (`%LOCALAPPDATA%\AnthropicClaude\claude.exe`)
//! - Isolated Clean Browser (Edge/Chrome with dedicated `--user-data-dir` + anti-leak flags)
//! - Arbitrary user-added Windows `.exe` binaries
//!
//! Injects proxy & anti-leak settings ONLY into the spawned child process environment/args
//! without polluting Windows user-wide environment variables or system settings.
use crate::firewall;
use crate::store::CagedAppConfig;
use serde::Serialize;
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, OnceLock},
};

#[cfg(windows)]
#[derive(Debug)]
struct Win32ProcessHandle(isize);

#[cfg(windows)]
impl Drop for Win32ProcessHandle {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != -1 {
            unsafe {
                win32::CloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug)]
enum ChildHandle {
    Std(Child),
    #[cfg(windows)]
    Win32 { handle: Win32ProcessHandle, pid: u32 },
}

impl ChildHandle {
    fn pid(&self) -> u32 {
        match self {
            ChildHandle::Std(c) => c.id(),
            #[cfg(windows)]
            ChildHandle::Win32 { pid, .. } => *pid,
        }
    }

    fn is_running(&mut self) -> bool {
        match self {
            ChildHandle::Std(c) => matches!(c.try_wait(), Ok(None)),
            #[cfg(windows)]
            ChildHandle::Win32 { handle, .. } => unsafe {
                win32::WaitForSingleObject(handle.0, 0) == win32::WAIT_TIMEOUT
            },
        }
    }
}

#[derive(Debug)]
pub struct TrackedCagedProcess {
    pub app_id: String,
    pub app_name: String,
    child: ChildHandle,
}

impl TrackedCagedProcess {
    pub fn pid(&self) -> u32 {
        self.child.pid()
    }

    pub fn is_running(&mut self) -> bool {
        self.child.is_running()
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedPaths {
    pub antigravity_found: bool,
    pub antigravity_exes: Vec<String>,
    pub claude_desktop_found: bool,
    pub claude_desktop_exes: Vec<String>,
    pub codex_desktop_found: bool,
    pub codex_desktop_exes: Vec<String>,
    pub devin_desktop_found: bool,
    pub devin_desktop_exes: Vec<String>,
    pub orca_desktop_found: bool,
    pub orca_desktop_exes: Vec<String>,
    pub app_icons: HashMap<String, String>,
    pub clean_browser_path: Option<String>,
    pub clean_browser_name: Option<String>,
}

/// Auto-locate Edge / Chrome / Brave / Arc on Windows or macOS for the Isolated Clean Browser.
pub fn find_browser_binary() -> Option<(String, PathBuf)> {
    #[cfg(windows)]
    {
        let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let pf = env::var_os("ProgramFiles").map(PathBuf::from);
        let pf86 = env::var_os("ProgramFiles(x86)").map(PathBuf::from);

        let candidates: Vec<(&str, Option<PathBuf>)> = vec![
            ("Microsoft Edge", pf86.as_ref().map(|p| p.join("Microsoft\\Edge\\Application\\msedge.exe"))),
            ("Microsoft Edge", pf.as_ref().map(|p| p.join("Microsoft\\Edge\\Application\\msedge.exe"))),
            ("Google Chrome", pf.as_ref().map(|p| p.join("Google\\Chrome\\Application\\chrome.exe"))),
            ("Google Chrome", pf86.as_ref().map(|p| p.join("Google\\Chrome\\Application\\chrome.exe"))),
            ("Google Chrome", local.as_ref().map(|p| p.join("Google\\Chrome\\Application\\chrome.exe"))),
        ];
        for (name, opt) in candidates {
            if let Some(path) = opt {
                if path.is_file() {
                    return Some((name.to_owned(), path));
                }
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            ("Google Chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
            ("Microsoft Edge", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"),
            ("Brave Browser", "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"),
            ("Arc", "/Applications/Arc.app/Contents/MacOS/Arc"),
        ];
        for (name, raw) in candidates {
            let p = PathBuf::from(raw);
            if p.is_file() {
                return Some((name.to_owned(), p));
            }
        }
        None
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// On macOS, if a path points to a `.app` directory bundle, resolve the primary binary inside `Contents/MacOS/`.
fn resolve_bundle_or_file(p: PathBuf) -> Option<PathBuf> {
    if p.is_file() {
        return Some(p);
    }
    #[cfg(target_os = "macos")]
    if p.is_dir() && p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("app")).unwrap_or(false) {
        let macos_dir = p.join("Contents/MacOS");
        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            let exact = macos_dir.join(stem);
            if exact.is_file() {
                return Some(exact);
            }
        }
        if let Ok(entries) = fs::read_dir(&macos_dir) {
            for e in entries.flatten() {
                let candidate = e.path();
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// Extract OS-native application icon as a cached `data:image/png;base64,...` data URI.
/// Batch-cached in memory so repeated overview refreshes incur 0ms overhead.
fn extract_icons_batch(targets: &[(&str, Option<PathBuf>)]) -> HashMap<String, String> {
    static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let mut out = HashMap::new();
    let mut missing: Vec<(String, PathBuf)> = Vec::new();
    {
        let g = cache.lock().unwrap();
        for (id, path_opt) in targets {
            let Some(path) = path_opt.as_ref().filter(|p| p.is_file()) else { continue };
            let key = path.to_string_lossy().to_string();
            if let Some(cached) = g.get(&key) {
                if let Some(uri) = cached {
                    out.insert((*id).to_owned(), uri.clone());
                }
            } else {
                missing.push(((*id).to_owned(), path.clone()));
            }
        }
    }

    if missing.is_empty() {
        return out;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let system = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ps = PathBuf::from(system).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");

        let mut script = String::from("Add-Type -AssemblyName System.Drawing\n");
        for (idx, (_, path)) in missing.iter().enumerate() {
            let escaped = path.to_string_lossy().replace('\'', "''");
            script.push_str(&format!(
                "try {{ $ic = [System.Drawing.Icon]::ExtractAssociatedIcon('{escaped}'); if ($ic) {{ $bmp = $ic.ToBitmap(); $ms = New-Object System.IO.MemoryStream; $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png); Write-Output ('{idx}|' + [Convert]::ToBase64String($ms.ToArray())); $ms.Dispose(); $bmp.Dispose(); $ic.Dispose() }} }} catch {{}}\n"
            ));
        }

        let mut extracted: HashMap<usize, String> = HashMap::new();
        if let Ok(output) = Command::new(ps)
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .output()
        {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                if let Some((idx_s, b64)) = line.trim().split_once('|') {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        if !b64.is_empty() {
                            extracted.insert(idx, format!("data:image/png;base64,{b64}"));
                        }
                    }
                }
            }
        }

        let mut g = cache.lock().unwrap();
        for (idx, (id, path)) in missing.into_iter().enumerate() {
            let key = path.to_string_lossy().to_string();
            let val = extracted.remove(&idx);
            if let Some(uri) = &val {
                out.insert(id, uri.clone());
            }
            g.insert(key, val);
        }
    }

    #[cfg(target_os = "macos")]
    {
        use base64::Engine;
        let mut g = cache.lock().unwrap();
        for (id, path) in missing {
            let key = path.to_string_lossy().to_string();
            // Walk up from Contents/MacOS/<bin> to *.app/Contents/Resources/*.icns
            let app_bundle = path.ancestors().find(|a| {
                a.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("app")).unwrap_or(false)
            });
            let mut val = None;
            if let Some(bundle) = app_bundle {
                let res_dir = bundle.join("Contents/Resources");
                if let Ok(entries) = fs::read_dir(&res_dir) {
                    let icns = entries
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("icns")).unwrap_or(false));
                    if let Some(icns_path) = icns {
                        if let Ok(tmp) = tempfile::tempdir() {
                            let png_path = tmp.path().join("icon.png");
                            let ok = Command::new("/usr/bin/sips")
                                .args(["-s", "format", "png", "-z", "64", "64"])
                                .arg(&icns_path)
                                .arg("--out")
                                .arg(&png_path)
                                .stdin(Stdio::null())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .status()
                                .map(|s| s.success())
                                .unwrap_or(false);
                            if ok {
                                if let Ok(bytes) = fs::read(&png_path) {
                                    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                                    val = Some(format!("data:image/png;base64,{b64}"));
                                }
                            }
                        }
                    }
                }
            }
            if let Some(uri) = &val {
                out.insert(id, uri.clone());
            }
            g.insert(key, val);
        }
    }

    out
}

pub fn detect_environment() -> DetectedPaths {
    let anti_exes = firewall::discover_antigravity_exes();
    let claude_exes = firewall::discover_claude_desktop_exes();
    let codex_exes = firewall::discover_codex_exes();
    let devin_exes = firewall::discover_devin_exes();
    let orca_exes = firewall::discover_orca_exes();
    let browser = find_browser_binary();

    let pick_main = |exes: &[PathBuf], preferred: &[&str]| -> Option<PathBuf> {
        exes.iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| preferred.iter().any(|pref| s.eq_ignore_ascii_case(pref)))
                    .unwrap_or(false)
            })
            .cloned()
            .or_else(|| exes.first().cloned())
    };
    let app_icons = extract_icons_batch(&[
        ("antigravity", pick_main(&anti_exes, &["Antigravity.exe", "Antigravity"])),
        ("claude-desktop", pick_main(&claude_exes, &["claude.exe", "Claude"])),
        ("codex-desktop", pick_main(&codex_exes, &["Codex.exe", "Codex", "ChatGPT.exe", "ChatGPT"])),
        ("devin-desktop", pick_main(&devin_exes, &["Devin.exe", "Devin"])),
        ("orca-desktop", pick_main(&orca_exes, &["Orca.exe", "Orca", "orca.exe", "orca"])),
    ]);

    DetectedPaths {
        antigravity_found: !anti_exes.is_empty(),
        antigravity_exes: anti_exes.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        claude_desktop_found: !claude_exes.is_empty(),
        claude_desktop_exes: claude_exes.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        codex_desktop_found: !codex_exes.is_empty(),
        codex_desktop_exes: codex_exes.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        devin_desktop_found: !devin_exes.is_empty(),
        devin_desktop_exes: devin_exes.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        orca_desktop_found: !orca_exes.is_empty(),
        orca_desktop_exes: orca_exes.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        app_icons,
        clean_browser_path: browser.as_ref().map(|(_, p)| p.to_string_lossy().into_owned()),
        clean_browser_name: browser.as_ref().map(|(n, _)| n.clone()),
    }
}

/// Resolve the single launch binary for a CagedAppConfig.
pub(crate) fn resolve_launch_exe(app: &CagedAppConfig) -> Result<PathBuf, String> {
    match app.kind.as_str() {
        "antigravity" => {
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            let exes = firewall::discover_antigravity_exes();
            if let Some(main_bin) = exes.iter().find(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.eq_ignore_ascii_case("Antigravity.exe") || s.eq_ignore_ascii_case("Antigravity")).unwrap_or(false)) {
                return Ok(main_bin.clone());
            }
            if let Some(first) = exes.first() {
                return Ok(first.clone());
            }
            Err("未检测到 Antigravity 安装路径，请确认已安装或点击编辑手动指定路径".into())
        }
        "claude_desktop" => {
            let exes = firewall::discover_claude_desktop_exes();
            // Track the real Squirrel client. The top-level stub exits after handing off.
            #[cfg(windows)]
            if let Some(versioned) = exes.iter()
                .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude.exe"))
                    && p.parent().and_then(Path::file_name).is_some_and(|d| d.to_string_lossy().starts_with("app-")))
                .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
            {
                return Ok(versioned.clone());
            }
            if let Some(top) = exes.iter().find(|p| p.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()).map(|s| s.eq_ignore_ascii_case("AnthropicClaude")).unwrap_or(false)) {
                return Ok(top.clone());
            }
            if let Some(main_bin) = exes.iter().find(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.eq_ignore_ascii_case("claude.exe") || s.eq_ignore_ascii_case("Claude")).unwrap_or(false)) {
                return Ok(main_bin.clone());
            }
            #[cfg(windows)]
            if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                let alias = local.join("Microsoft\\WindowsApps\\claude-desktop.exe");
                if alias.is_file() {
                    return Ok(alias);
                }
            }
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            Err("未检测到 Claude Desktop 安装路径，请确认已安装或手动指定路径".into())
        }
        "codex_desktop" => {
            let exes = firewall::discover_codex_exes();
            if let Some(main_bin) = exes.iter().find(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s == "Codex.exe" || s == "Codex" || s == "ChatGPT").unwrap_or(false)) {
                return Ok(main_bin.clone());
            }
            #[cfg(windows)]
            if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
                let alias = local.join("Microsoft\\WindowsApps\\chatgpt-desktop.exe");
                if alias.is_file() {
                    return Ok(alias);
                }
            }
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            Err("未检测到 Codex Desktop 安装路径，请确认已安装或点击编辑手动指定路径".into())
        }
        "devin_desktop" => {
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            let exes = firewall::discover_devin_exes();
            if let Some(main_bin) = exes.iter().find(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.eq_ignore_ascii_case("Devin.exe") || s == "Devin").unwrap_or(false)) {
                return Ok(main_bin.clone());
            }
            if let Some(first) = exes.first() {
                return Ok(first.clone());
            }
            Err("未检测到 Devin 安装路径，请确认已安装或点击编辑手动指定路径".into())
        }
        "orca_desktop" => {
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            let exes = firewall::discover_orca_exes();
            if let Some(main_bin) = exes.iter().find(|p| p.file_name().and_then(|n| n.to_str()).map(|s| s.eq_ignore_ascii_case("Orca.exe") || s.eq_ignore_ascii_case("Orca")).unwrap_or(false)) {
                return Ok(main_bin.clone());
            }
            if let Some(first) = exes.first() {
                return Ok(first.clone());
            }
            Err("未检测到 Orca 安装路径，请确认已安装或点击编辑手动指定路径".into())
        }
        "clean_browser" => {
            if !app.exe_path.trim().is_empty() {
                if let Some(manual) = resolve_bundle_or_file(firewall::expand_windows_env(&app.exe_path)) {
                    return Ok(manual);
                }
            }
            find_browser_binary()
                .map(|(_, p)| p)
                .ok_or_else(|| "未找到本机 Edge 或 Chrome 浏览器，请手动指定浏览器路径".into())
        }
        _ => {
            let raw = firewall::expand_windows_env(&app.exe_path);
            resolve_bundle_or_file(raw.clone())
                .ok_or_else(|| format!("找不到程序文件：{}", raw.display()))
        }
    }
}

/// Map ISO-2 region codes to representative IANA timezones for clean-browser alignment.
pub fn timezone_for_region(region: &str) -> Option<&'static str> {
    match region.trim().to_ascii_lowercase().as_str() {
        "jp" => Some("Asia/Tokyo"),
        "kr" => Some("Asia/Seoul"),
        "tw" => Some("Asia/Taipei"),
        "hk" => Some("Asia/Hong_Kong"),
        "sg" => Some("Asia/Singapore"),
        "us" => Some("America/Los_Angeles"),
        "ca" => Some("America/Toronto"),
        "gb" => Some("Europe/London"),
        "de" => Some("Europe/Berlin"),
        "fr" => Some("Europe/Paris"),
        "nl" => Some("Europe/Amsterdam"),
        "au" => Some("Australia/Sydney"),
        _ => None,
    }
}

/// Harden Chromium/Edge `Default/Preferences` so WebRTC never leaks real non-proxied UDP IP
/// (modern Chromium ignores the old CLI flag and reads these keys from Preferences instead),
/// and align browser Accept-Language with the target region.
fn harden_chromium_preferences(profile_dir: &Path, lang: &str, timezone: &str) {
    let default_dir = profile_dir.join("Default");
    let _ = fs::create_dir_all(&default_dir);
    let pref_path = default_dir.join("Preferences");

    let mut root = fs::read_to_string(&pref_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));

    if let Some(obj) = root.as_object_mut() {
        let webrtc = obj
            .entry("webrtc")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(w) = webrtc.as_object_mut() {
            w.insert("ip_handling_policy".into(), serde_json::json!("disable_non_proxied_udp"));
            w.insert("multiple_routes_enabled".into(), serde_json::json!(false));
            w.insert("nonproxied_udp_enabled".into(), serde_json::json!(false));
        }

        let tz_lower = timezone.to_ascii_lowercase();
        let trimmed_lang = lang.trim();
        let use_region_primary = trimmed_lang.is_empty() || trimmed_lang.eq_ignore_ascii_case("en-us");
        let accept_lang = if !use_region_primary {
            format!("{trimmed_lang},en-US,en")
        } else if tz_lower.contains("tokyo") {
            "ja-JP,ja,en-US,en".to_string()
        } else if tz_lower.contains("seoul") {
            "ko-KR,ko,en-US,en".to_string()
        } else if tz_lower.contains("taipei") {
            "zh-TW,zh,en-US,en".to_string()
        } else if tz_lower.contains("hong_kong") {
            "zh-HK,zh,en-US,en".to_string()
        } else if tz_lower.contains("berlin") {
            "de-DE,de,en-US,en".to_string()
        } else if tz_lower.contains("paris") {
            "fr-FR,fr,en-US,en".to_string()
        } else if tz_lower.contains("amsterdam") {
            "nl-NL,nl,en-US,en".to_string()
        } else if tz_lower.contains("london") {
            "en-GB,en-US,en".to_string()
        } else {
            "en-US,en".to_string()
        };
        let intl = obj
            .entry("intl")
            .or_insert_with(|| serde_json::json!({}));
        if let Some(i) = intl.as_object_mut() {
            i.insert("accept_languages".into(), serde_json::json!(accept_lang));
        }
    }

    if let Ok(serialized) = serde_json::to_string(&root) {
        let _ = fs::write(&pref_path, serialized.as_bytes());
    }
}

/// Electron single-instance clients forward a second launch to the original process,
/// which would keep its original proxy. Leave ordinary sessions under the user's control.
fn ai_client_is_running(exe: &Path, app: &CagedAppConfig) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut paths = vec![exe.to_owned()];
        // A Squirrel launcher can have a versioned main process behind its top-level stub.
        if app.kind == "claude_desktop" {
            paths.extend(firewall::discover_claude_desktop_exes().into_iter().filter(|p|
                p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude.exe"))));
        }
        let paths = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
        let script = r#"$ErrorActionPreference = 'Stop'
$targets = @($env:HOPWAY_LAUNCH_PATHS -split '\n' | ForEach-Object { [IO.Path]::GetFullPath($_) })
$name = [IO.Path]::GetFileNameWithoutExtension($targets[0])
$running = Get-Process -Name ([System.Management.Automation.WildcardPattern]::Escape($name)) -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $targets -contains $_.Path } | Select-Object -First 1
if ($running) { 'running' } else { 'idle' }"#;
        let output = Command::new(firewall::powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script])
            .env("HOPWAY_LAUNCH_PATHS", paths)
            .creation_flags(0x08000000)
            .output().map_err(|_| "无法检查应用是否已在运行")?;
        match (output.status.success(), String::from_utf8_lossy(&output.stdout).trim()) {
            (true, "running") => Ok(true),
            (true, "idle") => Ok(false),
            _ => Err("无法检查应用是否已在运行".into()),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        let output = Command::new("/bin/ps").args(["-axo", "comm="]).output()
            .map_err(|_| "无法检查应用是否已在运行")?;
        if !output.status.success() { return Err("无法检查应用是否已在运行".into()); }
        Ok(String::from_utf8_lossy(&output.stdout).lines().any(|p| Path::new(p.trim()) == exe))
    }
}

fn configure_proxy(cmd: &mut Command, app: &CagedAppConfig, cage_port: u16) {
    let http_proxy = format!("http://127.0.0.1:{cage_port}");

    // Scoped process-level environment variables (inherited by Electron, Rust reqwest/Codex, Go/Antigravity language_server, Node/MCP)
    cmd.env("HTTP_PROXY", &http_proxy)
        .env("HTTPS_PROXY", &http_proxy)
        .env("http_proxy", &http_proxy)
        .env("https_proxy", &http_proxy)
        .env("ALL_PROXY", &http_proxy)
        .env("all_proxy", &http_proxy)
        .env("NO_PROXY", "127.0.0.1,localhost,::1")
        .env("no_proxy", "127.0.0.1,localhost,::1")
        .env("NODE_USE_ENV_PROXY", "1");

    if !app.timezone.trim().is_empty() {
        cmd.env("TZ", app.timezone.trim());
    }

    let is_chromium_based = matches!(
        app.kind.as_str(),
        "antigravity" | "claude_desktop" | "codex_desktop" | "devin_desktop" | "orca_desktop" | "clean_browser"
    );
    if app.inject_chromium_flags || is_chromium_based {
        cmd.arg(format!("--proxy-server={http_proxy}"));
        if app.is_ai_app() {
            // Desktop clients reach their language server and login callbacks over loopback.
            // Do NOT pass `--host-resolver-rules` to AI desktop clients: newer Electron builds
            // (e.g. Claude Desktop 19.39+) refuse to start when that network-override switch is present.
            // DNS stays leak-free because `--proxy-server` forwards raw hostnames over HTTP CONNECT
            // to Gatekeeper -> Mihomo remote DoH / static SOCKS5, reinforced by TUN Fake-IP.
            cmd.arg("--proxy-bypass-list=<-loopback>;localhost;127.0.0.1;[::1]");
        } else {
            cmd.arg("--proxy-bypass-list=<-loopback>")
                .arg("--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1");
        }
        cmd.arg("--force-webrtc-ip-handling-policy=disable_non_proxied_udp")
            .arg("--enforce-webrtc-ip-permission-check")
            .arg("--disable-quic");
        if !app.lang.trim().is_empty() {
            cmd.arg(format!("--lang={}", app.lang.trim()));
        }
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    pub const WAIT_TIMEOUT: u32 = 0x0000_0102;
    pub const PROCESS_CREATE_PROCESS: u32 = 0x0080;
    pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const SYNCHRONIZE: u32 = 0x0010_0000;
    pub const TOKEN_DUPLICATE: u32 = 0x0002;
    pub const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
    pub const TOKEN_QUERY: u32 = 0x0008;
    pub const TOKEN_ADJUST_DEFAULT: u32 = 0x0080;
    pub const TOKEN_ADJUST_SESSIONID: u32 = 0x0100;
    pub const SECURITY_IMPERSONATION: i32 = 2;
    pub const TOKEN_PRIMARY: i32 = 1;
    pub const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
    pub const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    pub const PROC_THREAD_ATTRIBUTE_PARENT_PROCESS: usize = 0x0002_0000;
    pub const SW_RESTORE: i32 = 9;

    #[repr(C)]
    pub struct STARTUPINFOW {
        pub cb: u32,
        pub lp_reserved: *mut u16,
        pub lp_desktop: *mut u16,
        pub lp_title: *mut u16,
        pub dw_x: u32,
        pub dw_y: u32,
        pub dw_x_size: u32,
        pub dw_y_size: u32,
        pub dw_x_count_chars: u32,
        pub dw_y_count_chars: u32,
        pub dw_fill_attribute: u32,
        pub dw_flags: u32,
        pub w_show_window: u16,
        pub cb_reserved2: u16,
        pub lp_reserved2: *mut u8,
        pub h_std_input: isize,
        pub h_std_output: isize,
        pub h_std_error: isize,
    }

    #[repr(C)]
    pub struct STARTUPINFOEXW {
        pub startup_info: STARTUPINFOW,
        pub lp_attribute_list: *mut c_void,
    }

    #[repr(C)]
    pub struct PROCESS_INFORMATION {
        pub h_process: isize,
        pub h_thread: isize,
        pub dw_process_id: u32,
        pub dw_thread_id: u32,
    }

    pub type WndEnumProc = extern "system" fn(isize, isize) -> i32;

    #[link(name = "user32")]
    extern "system" {
        pub fn GetShellWindow() -> isize;
        pub fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        pub fn EnumWindows(lp_enum_func: WndEnumProc, lparam: isize) -> i32;
        pub fn IsWindowVisible(hwnd: isize) -> i32;
        pub fn IsIconic(hwnd: isize) -> i32;
        pub fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        pub fn SetForegroundWindow(hwnd: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        pub fn InitializeProcThreadAttributeList(
            lp_attribute_list: *mut c_void,
            dw_attribute_count: u32,
            dw_flags: u32,
            lp_size: *mut usize,
        ) -> i32;
        pub fn UpdateProcThreadAttribute(
            lp_attribute_list: *mut c_void,
            dw_flags: u32,
            attribute: usize,
            lp_value: *const c_void,
            cb_size: usize,
            lp_previous_value: *mut c_void,
            lp_return_size: *mut usize,
        ) -> i32;
        pub fn DeleteProcThreadAttributeList(lp_attribute_list: *mut c_void);
        pub fn CreateProcessW(
            lp_application_name: *const u16,
            lp_command_line: *mut u16,
            lp_process_attributes: *const c_void,
            lp_thread_attributes: *const c_void,
            b_inherit_handles: i32,
            dw_creation_flags: u32,
            lp_environment: *const c_void,
            lp_current_directory: *const u16,
            lp_startup_info: *mut STARTUPINFOW,
            lp_process_information: *mut PROCESS_INFORMATION,
        ) -> i32;
        pub fn WaitForSingleObject(h_handle: isize, dw_milliseconds: u32) -> u32;
        pub fn CloseHandle(h_object: isize) -> i32;
        pub fn GetLastError() -> u32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn OpenProcessToken(process_handle: isize, desired_access: u32, token_handle: *mut isize) -> i32;
        pub fn DuplicateTokenEx(
            h_existing_token: isize,
            dw_desired_access: u32,
            lp_token_attributes: *const c_void,
            impersonation_level: i32,
            token_type: i32,
            ph_new_token: *mut isize,
        ) -> i32;
        pub fn CreateProcessWithTokenW(
            h_token: isize,
            dw_logon_flags: u32,
            lp_application_name: *const u16,
            lp_command_line: *mut u16,
            dw_creation_flags: u32,
            lp_environment: *const c_void,
            lp_current_directory: *const u16,
            lp_startup_info: *mut STARTUPINFOW,
            lp_process_information: *mut PROCESS_INFORMATION,
        ) -> i32;
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Quote a single Windows argv token according to MSVCRT / `CommandLineToArgvW` rules.
#[cfg(windows)]
fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"')) {
        return arg.to_owned();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(windows)]
fn build_windows_command_line(program: &str, args: &[String]) -> String {
    let mut line = quote_windows_arg(program);
    for a in args {
        line.push(' ');
        line.push_str(&quote_windows_arg(a));
    }
    line
}

#[cfg(windows)]
fn build_windows_env_block(cmd: &Command) -> Vec<u16> {
    use std::collections::BTreeMap;
    use std::os::windows::ffi::OsStrExt;

    // Case-insensitive merge keyed by uppercase name on Windows
    let mut map: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (k, v) in env::vars_os() {
        let ks = k.to_string_lossy().into_owned();
        let vs = v.to_string_lossy().into_owned();
        map.insert(ks.to_ascii_uppercase(), (ks, vs));
    }
    for (k, v_opt) in cmd.get_envs() {
        let ks = k.to_string_lossy().into_owned();
        let key_up = ks.to_ascii_uppercase();
        match v_opt {
            Some(v) => {
                map.insert(key_up, (ks, v.to_string_lossy().into_owned()));
            }
            None => {
                map.remove(&key_up);
            }
        }
    }

    let mut block: Vec<u16> = Vec::new();
    for (_, (k, v)) in map {
        if k.is_empty() || k.contains('=') {
            continue;
        }
        block.extend(std::ffi::OsStr::new(&format!("{k}={v}")).encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

/// Spawn a child process de-elevated under the interactive desktop shell (`explorer.exe`) token
/// so MSIX Desktop AppX Container apps (Claude Desktop, Codex Desktop) run at Medium IL instead of
/// being immediately terminated by Windows AppModel when HopWay itself runs as Administrator for TUN.
#[cfg(windows)]
fn spawn_unelevated_from_shell(cmd: &mut Command) -> Result<ChildHandle, String> {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};

    let program = cmd.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    let prog_w = to_wide_null(&program);
    let mut cmdline_w = to_wide_null(&build_windows_command_line(&program, &args));
    let env_w = build_windows_env_block(cmd);

    let shell_hwnd = unsafe { win32::GetShellWindow() };
    if shell_hwnd == 0 {
        return Err("找不到桌面 Shell 窗口".into());
    }
    let mut explorer_pid: u32 = 0;
    unsafe {
        win32::GetWindowThreadProcessId(shell_hwnd, &mut explorer_pid);
    }
    if explorer_pid == 0 {
        return Err("无法定位 explorer.exe 进程".into());
    }

    // Primary path: PROC_THREAD_ATTRIBUTE_PARENT_PROCESS -> inherits explorer.exe's Medium IL token & identity cleanly
    let h_explorer = unsafe {
        win32::OpenProcess(
            win32::PROCESS_CREATE_PROCESS | win32::PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            explorer_pid,
        )
    };
    if h_explorer != 0 {
        let mut attr_size: usize = 0;
        unsafe {
            win32::InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut attr_size);
        }
        if attr_size > 0 {
            let mut attr_buf: Vec<u8> = vec![0u8; attr_size];
            let attr_ptr = attr_buf.as_mut_ptr() as *mut c_void;
            let init_ok = unsafe { win32::InitializeProcThreadAttributeList(attr_ptr, 1, 0, &mut attr_size) };
            if init_ok != 0 {
                let mut parent_handle = h_explorer;
                let upd_ok = unsafe {
                    win32::UpdateProcThreadAttribute(
                        attr_ptr,
                        0,
                        win32::PROC_THREAD_ATTRIBUTE_PARENT_PROCESS,
                        (&mut parent_handle as *mut isize) as *const c_void,
                        size_of::<isize>(),
                        null_mut(),
                        null_mut(),
                    )
                };
                if upd_ok != 0 {
                    let mut si_ex: win32::STARTUPINFOEXW = unsafe { zeroed() };
                    si_ex.startup_info.cb = size_of::<win32::STARTUPINFOEXW>() as u32;
                    si_ex.lp_attribute_list = attr_ptr;
                    let mut pi: win32::PROCESS_INFORMATION = unsafe { zeroed() };
                    let created = unsafe {
                        win32::CreateProcessW(
                            prog_w.as_ptr(),
                            cmdline_w.as_mut_ptr(),
                            null(),
                            null(),
                            0,
                            win32::EXTENDED_STARTUPINFO_PRESENT | win32::CREATE_UNICODE_ENVIRONMENT,
                            env_w.as_ptr() as *const c_void,
                            null(),
                            &mut si_ex.startup_info,
                            &mut pi,
                        )
                    };
                    unsafe {
                        win32::DeleteProcThreadAttributeList(attr_ptr);
                        win32::CloseHandle(h_explorer);
                    }
                    if created != 0 {
                        if pi.h_thread != 0 {
                            unsafe {
                                win32::CloseHandle(pi.h_thread);
                            }
                        }
                        return Ok(ChildHandle::Win32 {
                            handle: Win32ProcessHandle(pi.h_process),
                            pid: pi.dw_process_id,
                        });
                    }
                } else {
                    unsafe {
                        win32::DeleteProcThreadAttributeList(attr_ptr);
                        win32::CloseHandle(h_explorer);
                    }
                }
            } else {
                unsafe {
                    win32::CloseHandle(h_explorer);
                }
            }
        } else {
            unsafe {
                win32::CloseHandle(h_explorer);
            }
        }
    }

    // Secondary fallback: DuplicateTokenEx + CreateProcessWithTokenW from explorer.exe
    let h_proc = unsafe { win32::OpenProcess(win32::PROCESS_QUERY_INFORMATION, 0, explorer_pid) };
    let h_proc = if h_proc == 0 {
        unsafe { win32::OpenProcess(win32::PROCESS_QUERY_LIMITED_INFORMATION, 0, explorer_pid) }
    } else {
        h_proc
    };
    if h_proc == 0 {
        return Err("无法打开桌面 Shell 进程".into());
    }
    let mut h_tok: isize = 0;
    let tok_ok = unsafe { win32::OpenProcessToken(h_proc, win32::TOKEN_DUPLICATE, &mut h_tok) };
    unsafe {
        win32::CloseHandle(h_proc);
    }
    if tok_ok == 0 || h_tok == 0 {
        return Err("无法获取桌面令牌".into());
    }
    let mut h_primary: isize = 0;
    let access = win32::TOKEN_ASSIGN_PRIMARY
        | win32::TOKEN_DUPLICATE
        | win32::TOKEN_QUERY
        | win32::TOKEN_ADJUST_DEFAULT
        | win32::TOKEN_ADJUST_SESSIONID;
    let dup_ok = unsafe {
        win32::DuplicateTokenEx(
            h_tok,
            access,
            null(),
            win32::SECURITY_IMPERSONATION,
            win32::TOKEN_PRIMARY,
            &mut h_primary,
        )
    };
    unsafe {
        win32::CloseHandle(h_tok);
    }
    if dup_ok == 0 || h_primary == 0 {
        return Err("无法复制桌面令牌".into());
    }

    let mut si: win32::STARTUPINFOW = unsafe { zeroed() };
    si.cb = size_of::<win32::STARTUPINFOW>() as u32;
    let mut pi: win32::PROCESS_INFORMATION = unsafe { zeroed() };
    let mut cmdline_w2 = to_wide_null(&build_windows_command_line(&program, &args));
    let created = unsafe {
        win32::CreateProcessWithTokenW(
            h_primary,
            0,
            prog_w.as_ptr(),
            cmdline_w2.as_mut_ptr(),
            win32::CREATE_UNICODE_ENVIRONMENT,
            env_w.as_ptr() as *const c_void,
            null(),
            &mut si,
            &mut pi,
        )
    };
    let last_err = unsafe { win32::GetLastError() };
    unsafe {
        win32::CloseHandle(h_primary);
    }
    if created == 0 {
        return Err(format!("降权启动失败 (Win32 error {last_err})"));
    }
    if pi.h_thread != 0 {
        unsafe {
            win32::CloseHandle(pi.h_thread);
        }
    }
    Ok(ChildHandle::Win32 {
        handle: Win32ProcessHandle(pi.h_process),
        pid: pi.dw_process_id,
    })
}

/// If a launcher stub exits shortly after handing off to a surviving process (e.g. Squirrel `claude.exe`),
/// look up the live matching PID and return a tracked handle. Returns `None` if no matching process exists.
pub fn adopt_running_ai_process(app: &CagedAppConfig) -> Option<TrackedCagedProcess> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe = resolve_launch_exe(app).ok()?;
        let mut paths = vec![exe.clone()];
        if app.kind == "claude_desktop" {
            paths.extend(
                firewall::discover_claude_desktop_exes()
                    .into_iter()
                    .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("claude.exe"))),
            );
        }
        let stem = exe.file_stem()?.to_string_lossy().into_owned();
        let paths_env = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
        let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$targets = @($env:HOPWAY_LAUNCH_PATHS -split '\n' | ForEach-Object { [IO.Path]::GetFullPath($_) })
$name = [IO.Path]::GetFileNameWithoutExtension($targets[0])
$proc = Get-Process -Name ([System.Management.Automation.WildcardPattern]::Escape($name)) | Where-Object { $_.Path -and $targets -contains $_.Path } | Sort-Object StartTime -Descending | Select-Object -First 1
if ($proc) { $proc.Id }"#;
        let output = Command::new(firewall::powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script])
            .env("HOPWAY_LAUNCH_PATHS", paths_env)
            .env("HOPWAY_LAUNCH_STEM", stem)
            .creation_flags(0x08000000)
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let pid: u32 = String::from_utf8_lossy(&output.stdout).trim().parse().ok()?;
        let h = unsafe {
            win32::OpenProcess(win32::SYNCHRONIZE | win32::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)
        };
        if h == 0 {
            return None;
        }
        Some(TrackedCagedProcess {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            child: ChildHandle::Win32 {
                handle: Win32ProcessHandle(h),
                pid,
            },
        })
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        None
    }
}

#[cfg(windows)]
struct FocusWindowCtx {
    target_pid: u32,
    focused: bool,
}

#[cfg(windows)]
extern "system" fn enum_focus_window_proc(hwnd: isize, lparam: isize) -> i32 {
    unsafe {
        let ctx = &mut *(lparam as *mut FocusWindowCtx);
        if win32::IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        win32::GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.target_pid {
            if win32::IsIconic(hwnd) != 0 {
                win32::ShowWindow(hwnd, win32::SW_RESTORE);
            }
            win32::SetForegroundWindow(hwnd);
            ctx.focused = true;
            return 0;
        }
    }
    1
}

/// Focus a visible window belonging to an already-running caged app, or send an unelevated
/// second-instance wakeup if the app is hidden in the system tray.
pub fn focus_or_wake_caged_app(app: &CagedAppConfig, tracked_pid: u32, cage_port: u16) {
    #[cfg(windows)]
    {
        let mut ctx = FocusWindowCtx {
            target_pid: tracked_pid,
            focused: false,
        };
        unsafe {
            win32::EnumWindows(enum_focus_window_proc, (&mut ctx as *mut FocusWindowCtx) as isize);
        }
        if !ctx.focused {
            if let Ok(exe) = resolve_launch_exe(app) {
                let mut cmd = Command::new(&exe);
                configure_proxy(&mut cmd, app, cage_port);
                if firewall::is_elevated() {
                    let _ = spawn_unelevated_from_shell(&mut cmd);
                } else {
                    let _ = cmd.spawn();
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app, tracked_pid, cage_port);
    }
}

pub fn launch_caged_app(
    app: &CagedAppConfig,
    cage_port: u16,
    app_data_dir: &Path,
    target_url: Option<&str>,
) -> Result<(TrackedCagedProcess, String), String> {
    let exe = resolve_launch_exe(app)?;
    if app.is_ai_app() && ai_client_is_running(&exe, app)? {
        return Err(format!("「{}」已在运行。请先保存工作并退出，再从 AI Cage 打开，以使用门卫代理。", app.name));
    }
    let mut cmd = Command::new(&exe);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    configure_proxy(&mut cmd, app, cage_port);

    if app.kind == "clean_browser" {
        let profile_dir = app_data_dir.join("clean-browser-profile");
        harden_chromium_preferences(&profile_dir, &app.lang, &app.timezone);
        cmd.arg(format!("--user-data-dir={}", profile_dir.to_string_lossy()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-sync");
        if let Some(url) = target_url.map(str::trim).filter(|u| u.starts_with("https://") || u.starts_with("http://")) {
            cmd.arg(url);
        }
    }

    #[cfg(windows)]
    let child = if firewall::is_elevated() {
        spawn_unelevated_from_shell(&mut cmd)
            .or_else(|_| cmd.spawn().map(ChildHandle::Std))
            .map_err(|e| format!("启动 {} 失败：{e}", app.name))?
    } else {
        cmd.spawn()
            .map(ChildHandle::Std)
            .map_err(|e| format!("启动 {} 失败：{e}", app.name))?
    };

    #[cfg(not(windows))]
    let child = cmd
        .spawn()
        .map(ChildHandle::Std)
        .map_err(|e| format!("启动 {} 失败：{e}", app.name))?;

    let tracked = TrackedCagedProcess {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        child,
    };
    Ok((tracked, format!("已使用门卫代理 127.0.0.1:{cage_port} 启动「{}」", app.name)))
}

/// Only terminate live processes started by this HopWay session. A later ordinary
/// launch of the same executable belongs to the user.
pub fn terminate_caged_processes(tracked: &mut [TrackedCagedProcess]) -> usize {
    let mut closed = 0;
    for process in tracked {
        if !process.is_running() { continue; }
        let pid = process.pid().to_string();
        #[cfg(windows)]
        let result = {
            use std::os::windows::process::CommandExt;
            let system = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\\\Windows".into());
            Command::new(PathBuf::from(system).join("System32").join("taskkill.exe"))
                .args(["/T", "/F", "/PID", &pid])
                .creation_flags(0x08000000)
                .output()
        };
        #[cfg(not(windows))]
        let result = Command::new("/bin/kill").args(["-TERM", &format!("-{pid}")]).output();
        if result.is_ok_and(|out| out.status.success()) { closed += 1; }
    }
    closed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn detects_an_existing_ordinary_desktop_process_before_launch() {
        let cfg = crate::store::HopWayConfig::default();
        let app = cfg.caged_apps.iter().find(|a| a.kind == "antigravity").unwrap();
        let current = std::env::current_exe().unwrap();
        assert!(ai_client_is_running(&current, app).unwrap());
        assert!(!ai_client_is_running(&current.with_file_name("hopway-absent-test-client.exe"), app).unwrap());
    }

    #[test]
    fn ai_launch_sets_the_gate_proxy_and_keeps_loopback_ipc_local() {
        let cfg = crate::store::HopWayConfig::default();
        for app in cfg.caged_apps.iter().filter(|a| a.is_ai_app()) {
            let mut cmd = Command::new("test");
            configure_proxy(&mut cmd, app, 23456);
            let args: Vec<_> = cmd.get_args().map(|a| a.to_str().unwrap()).collect();
            assert!(args.contains(&"--proxy-server=http://127.0.0.1:23456"));
            assert!(args.contains(&"--proxy-bypass-list=<-loopback>;localhost;127.0.0.1;[::1]"));
            assert!(args.contains(&"--force-webrtc-ip-handling-policy=disable_non_proxied_udp"));
            assert!(args.contains(&"--disable-quic"));
            assert!(!args.iter().any(|a| a.starts_with("--host-resolver-rules=")));
            for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
                assert!(cmd.get_envs().any(|(k, v)| k.eq_ignore_ascii_case(name) && v == Some("http://127.0.0.1:23456".as_ref())));
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_command_line_quoting_roundtrips_complex_chromium_flags() {
        #[link(name = "shell32")]
        extern "system" {
            fn CommandLineToArgvW(lp_cmd_line: *const u16, p_num_args: *mut i32) -> *mut *mut u16;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn LocalFree(h_mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        }

        let program = r"C:\Program Files\WindowsApps\Claude_19.39161.7.0_x64__pzs8sxrjxfjjc\app\claude.exe";
        let args = vec![
            "--proxy-server=http://127.0.0.1:17899".to_owned(),
            "--proxy-bypass-list=<-loopback>;localhost;127.0.0.1;[::1]".to_owned(),
            "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1, EXCLUDE [::1]".to_owned(),
            "--lang=en-US".to_owned(),
        ];
        let cmdline = build_windows_command_line(program, &args);
        let wide = to_wide_null(&cmdline);
        let mut argc: i32 = 0;
        let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut argc) };
        assert!(!argv.is_null());
        let mut parsed = Vec::new();
        unsafe {
            for i in 0..argc {
                let p = *argv.offset(i as isize);
                let mut len = 0usize;
                while *p.add(len) != 0 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(p, len);
                parsed.push(String::from_utf16_lossy(slice));
            }
            LocalFree(argv as *mut core::ffi::c_void);
        }
        assert_eq!(parsed[0], program);
        assert_eq!(&parsed[1..], args.as_slice());
    }
}
