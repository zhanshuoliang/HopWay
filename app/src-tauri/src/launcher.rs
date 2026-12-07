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

#[derive(Debug)]
pub struct TrackedCagedProcess {
    pub app_id: String,
    pub app_name: String,
    child: Child,
}

impl TrackedCagedProcess {
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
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

        let is_jp_tz = timezone.to_ascii_lowercase().contains("tokyo");
        let accept_lang = if lang.trim().is_empty() {
            if is_jp_tz { "en-US,en,ja-JP,ja".to_string() } else { "en-US,en".to_string() }
        } else if lang.eq_ignore_ascii_case("ja") || lang.eq_ignore_ascii_case("ja-jp") {
            "ja-JP,ja,en-US,en".to_string()
        } else if is_jp_tz {
            format!("{},en,ja-JP,ja", lang.trim())
        } else {
            format!("{},en", lang.trim())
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
            cmd.arg("--proxy-bypass-list=<-loopback>;localhost;127.0.0.1;[::1]")
                .arg("--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost, EXCLUDE 127.0.0.1, EXCLUDE [::1]");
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

    let child = cmd
        .spawn()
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
        let pid = process.child.id().to_string();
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
            for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
                assert!(cmd.get_envs().any(|(k, v)| k.eq_ignore_ascii_case(name) && v == Some("http://127.0.0.1:23456".as_ref())));
            }
        }
    }
}
