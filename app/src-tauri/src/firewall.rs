//! Application discovery and optional OS firewall rules for custom Net Cage processes.
//! Built-in AI Cage clients use the Gatekeeper proxy. Their legacy rules can be removed.
use serde::Serialize;
use std::{
    env, fs,
    path::PathBuf,
    process::{Command, Stdio},
    sync::OnceLock,
};

pub const RULE_PREFIX: &str = "HopWay-NetCage-";
const RULE_GROUP: &str = "HopWay Net Cage";

/// Cached check whether the current HopWay process is running with elevated admin/root privilege.
pub fn is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let system = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            let whoami = PathBuf::from(system).join("System32").join("whoami.exe");
            Command::new(whoami)
                .args(["/groups"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(0x08000000)
                .output()
                .map(|o| {
                    let s = String::from_utf8_lossy(&o.stdout);
                    s.contains("S-1-16-12288") || s.contains("S-1-16-16384")
                })
                .unwrap_or(false)
        }
        #[cfg(target_os = "android")]
        {
            true
        }
        #[cfg(not(any(windows, target_os = "android")))]
        {
            Command::new("/usr/bin/id")
                .arg("-u")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
                .unwrap_or(false)
        }
    })
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallRuleInfo {
    pub name: String,
    pub display_name: String,
    pub program: String,
    pub enabled: bool,
    pub action: String,
    pub direction: String,
    pub remote_address: String,
    pub remote_port: String,
}

fn sanitize_id(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    if s.is_empty() { "app".into() } else { s }
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
pub(crate) fn powershell_exe() -> PathBuf {
    let root = env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

/// Query installed MSIX package folder via PowerShell (cached per package name for fast UI polling).
#[cfg(windows)]
fn discover_appx_install_location(pkg_name: &str) -> Option<PathBuf> {
    use std::collections::HashMap;
    use std::os::windows::process::CommandExt;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().unwrap().get(pkg_name) {
        return hit.clone();
    }
    let cmd = format!(
        "(Get-AppxPackage -Name {} -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty InstallLocation)",
        ps_single_quote(pkg_name)
    );
    let found = Command::new(powershell_exe())
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x08000000)
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_owned();
            if s.is_empty() { None } else {
                let p = PathBuf::from(s);
                p.is_dir().then_some(p)
            }
        });
    cache.lock().unwrap().insert(pkg_name.to_owned(), found.clone());
    found
}

#[cfg(not(windows))]
fn discover_macos_app_bins(app_names: &[(&str, &[&str])]) -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join("Applications"));
    }
    let mut found = Vec::new();
    for root in roots {
        for (bundle, bins) in app_names {
            let app_dir = root.join(bundle);
            if !app_dir.is_dir() { continue; }
            for rel in *bins {
                let p = app_dir.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Discover all official Claude Desktop executable paths (Windows Squirrel/MSIX or macOS `/Applications/Claude.app`).
pub fn discover_claude_desktop_exes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
            let base = PathBuf::from(local_app_data).join("AnthropicClaude");
            if base.is_dir() {
                let top_exe = base.join("claude.exe");
                if top_exe.is_file() {
                    found.push(top_exe);
                }
                if let Ok(entries) = fs::read_dir(&base) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                if name.to_ascii_lowercase().starts_with("app-") {
                                    let candidate = path.join("claude.exe");
                                    if candidate.is_file() {
                                        found.push(candidate);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(loc) = discover_appx_install_location("Claude") {
            for rel in ["app\\claude.exe", "app\\resources\\cowork-svc.exe"] {
                let p = loc.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        discover_macos_app_bins(&[("Claude.app", &["Contents/MacOS/Claude"])])
    }
}

/// Discover all OpenAI Codex Desktop executable paths.
pub fn discover_codex_exes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        if let Some(loc) = discover_appx_install_location("OpenAI.Codex") {
            for rel in [
                "app\\Codex.exe",
                "app\\resources\\codex.exe",
                "app\\ChatGPT.exe",
                "app\\resources\\cua_node\\bin\\node.exe",
            ] {
                let p = loc.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for rel in [
                "Programs\\Codex\\Codex.exe",
                "Programs\\OpenAI Codex\\Codex.exe",
                "OpenAI\\Codex\\Codex.exe",
            ] {
                let p = local.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        discover_macos_app_bins(&[
            ("Codex.app", &["Contents/MacOS/Codex", "Contents/Resources/codex"]),
            ("ChatGPT.app", &["Contents/MacOS/ChatGPT"]),
        ])
    }
}

/// Discover Antigravity Desktop & Language Server executables.
pub fn discover_antigravity_exes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut found = Vec::new();
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for dir_name in ["Antigravity", "Antigravity IDE"] {
                let base = local.join("Programs").join(dir_name);
                if !base.is_dir() { continue; }
                for rel in ["Antigravity.exe", "resources\\bin\\language_server.exe"] {
                    let p = base.join(rel);
                    if p.is_file() {
                        found.push(p);
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        discover_macos_app_bins(&[
            ("Antigravity.app", &["Contents/MacOS/Antigravity", "Contents/Resources/bin/language_server"]),
            ("Antigravity IDE.app", &["Contents/MacOS/Antigravity"]),
        ])
    }
}

/// Resolve a Windows app install directory via Uninstall registry keys or Start Menu `.lnk` shortcuts
/// (handles custom install drives such as `D:\Users\...\Programs\Devin\Devin.exe`).
#[cfg(windows)]
fn discover_windows_app_via_registry_or_shortcut(keyword: &str, exe_name: &str) -> Vec<PathBuf> {
    use std::collections::HashMap;
    use std::os::windows::process::CommandExt;
    use std::sync::Mutex;
    use winreg::{enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ}, RegKey};

    static CACHE: OnceLock<Mutex<HashMap<String, Vec<PathBuf>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cache_key = format!("{keyword}:{exe_name}");
    if let Some(hit) = cache.lock().unwrap().get(&cache_key) {
        return hit.clone();
    }

    let mut found = Vec::new();
    let kw_low = keyword.to_ascii_lowercase();
    let subkeys = [
        (HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
        (HKEY_LOCAL_MACHINE, "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
        (HKEY_LOCAL_MACHINE, "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"),
    ];
    for (hive, sub) in subkeys {
        let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(sub, KEY_READ) else { continue };
        for key_name in root.enum_keys().flatten() {
            let Ok(entry) = root.open_subkey_with_flags(&key_name, KEY_READ) else { continue };
            let display: String = entry.get_value("DisplayName").unwrap_or_default();
            if !display.to_ascii_lowercase().contains(&kw_low) {
                continue;
            }
            let loc: String = entry.get_value("InstallLocation").unwrap_or_default();
            if !loc.trim().is_empty() {
                let p = PathBuf::from(loc.trim().trim_matches('"')).join(exe_name);
                if p.is_file() {
                    found.push(p);
                }
            }
            let icon: String = entry.get_value("DisplayIcon").unwrap_or_default();
            if let Some(raw_path) = icon.split(',').next().map(|s| s.trim().trim_matches('"')) {
                if !raw_path.is_empty() {
                    let p = PathBuf::from(raw_path);
                    if p.is_file() && p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("exe")).unwrap_or(false) {
                        found.push(p);
                    }
                }
            }
        }
    }

    if found.is_empty() {
        // Fallback: inspect Start Menu shortcuts (handles Inno/Squirrel apps installed to non-C drives)
        let ps_cmd = format!(
            "$sh = New-Object -ComObject WScript.Shell; \
             @(\"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\", \"$env:ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\") | \
             ForEach-Object {{ if (Test-Path $_) {{ Get-ChildItem $_ -Recurse -Filter '*.lnk' -ErrorAction SilentlyContinue }} }} | \
             Where-Object {{ $_.Name -like '*{}*' }} | \
             ForEach-Object {{ try {{ $t = $sh.CreateShortcut($_.FullName).TargetPath; if ($t -and (Test-Path $t)) {{ $t }} }} catch {{}} }} | \
             Select-Object -Unique",
            keyword.replace('\'', "")
        );
        if let Ok(out) = Command::new(powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .output()
        {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let p = PathBuf::from(line.trim());
                if p.is_file() {
                    found.push(p);
                }
            }
        }
    }

    found.sort();
    found.dedup();
    cache.lock().unwrap().insert(cache_key, found.clone());
    found
}

/// Discover Devin (Cognition AI) Desktop & helper executables across custom drives / standard paths.
pub fn discover_devin_exes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut found = discover_windows_app_via_registry_or_shortcut("Devin", "Devin.exe");
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for rel in [
                "Programs\\Devin\\Devin.exe",
                "Devin\\Devin.exe",
                "devin\\Devin.exe",
                "devin\\devin.exe",
            ] {
                let p = local.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        if let Some(pf) = env::var_os("ProgramFiles").map(PathBuf::from) {
            let p = pf.join("Devin\\Devin.exe");
            if p.is_file() {
                found.push(p);
            }
        }
        if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
            for rel in [".local\\bin\\devin.exe", ".devin\\devin.exe"] {
                let p = home.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        // Include sibling updater / helper exe inside discovered Devin install folders
        let bases: Vec<PathBuf> = found.iter().filter_map(|p| p.parent().map(PathBuf::from)).collect();
        for base in bases {
            for helper in ["tools\\inno_updater.exe", "resources\\bin\\devin.exe"] {
                let hp = base.join(helper);
                if hp.is_file() {
                    found.push(hp);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        let mut found = discover_macos_app_bins(&[
            ("Devin.app", &["Contents/MacOS/Devin"]),
            ("Cognition Devin.app", &["Contents/MacOS/Devin"]),
        ]);
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            for p in [
                home.join(".local/bin/devin"),
                PathBuf::from("/opt/homebrew/bin/devin"),
                PathBuf::from("/usr/local/bin/devin"),
            ] {
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
}

/// Discover Orca AI agent workspace / CLI executables across custom drives and standard paths.
pub fn discover_orca_exes() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut found = discover_windows_app_via_registry_or_shortcut("Orca", "Orca.exe");
        if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            for rel in [
                "Programs\\Orca\\Orca.exe",
                "Programs\\orca\\Orca.exe",
                "Programs\\orca\\orca.exe",
                "Orca\\Orca.exe",
                "orca\\Orca.exe",
                "orca\\orca.exe",
            ] {
                let p = local.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        if let Some(pf) = env::var_os("ProgramFiles").map(PathBuf::from) {
            for rel in ["Orca\\Orca.exe", "Orca\\orca.exe"] {
                let p = pf.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
            for rel in [
                ".local\\bin\\orca.exe",
                ".orca\\bin\\orca.exe",
                ".orca\\orca.exe",
                "scoop\\shims\\orca.exe",
            ] {
                let p = home.join(rel);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
    #[cfg(not(windows))]
    {
        let mut found = discover_macos_app_bins(&[
            ("Orca.app", &["Contents/MacOS/Orca", "Contents/MacOS/orca", "Contents/Resources/bin/orca"]),
        ]);
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            for p in [
                home.join(".local/bin/orca"),
                home.join(".orca/bin/orca"),
                PathBuf::from("/opt/homebrew/bin/orca"),
                PathBuf::from("/usr/local/bin/orca"),
            ] {
                if p.is_file() {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
}

/// Build the outbound block rules for an explicitly protected custom process.
fn build_lock_script(
    app_id: &str,
    app_name: &str,
    exe_paths: &[PathBuf],
    cage_port: u16,
) -> Result<String, String> {
    if crate::store::BUILTIN_AI_IDS.iter().any(|id| id.eq_ignore_ascii_case(&sanitize_id(app_id))) {
        return Err("AI Cage 使用门卫代理，无需防火墙规则".into());
    }
    if exe_paths.is_empty() {
        return Err("未找到可锁定的可执行文件路径".into());
    }
    if cage_port == 0 {
        return Err("Net Cage 门卫端口无效".into());
    }
    let tag = sanitize_id(app_id);
    let prefix = format!("{RULE_PREFIX}{tag}-");
    let mut port_ranges = Vec::new();
    if cage_port > 1 {
        port_ranges.push(format!("1-{}", cage_port - 1));
    }
    if cage_port < u16::MAX {
        port_ranges.push(format!("{}-65535", cage_port + 1));
    }
    let blocked_loopback_ports = port_ranges
        .iter()
        .map(|r| ps_single_quote(r))
        .collect::<Vec<_>>()
        .join(", ");

    let mut lines = vec![build_unlock_script(&[app_id])];

    for (idx, path) in exe_paths.iter().enumerate() {
        let p = path.to_string_lossy();
        let pub_rule = format!("{prefix}Ext-{idx}");
        let loop_tcp = format!("{prefix}LoopTcp-{idx}");
        let loop_udp = format!("{prefix}LoopUdp-{idx}");
        let disp_pub = format!("HopWay Net Cage: {app_name} (禁止所有公网与IPv6直连 #{idx})");
        let disp_ltcp = format!("HopWay Net Cage: {app_name} (仅放行本机门卫TCP:{cage_port} #{idx})");
        let disp_ludp = format!("HopWay Net Cage: {app_name} (禁止本机UDP绕过 #{idx})");

        lines.push(format!(
            "New-NetFirewallRule -Name {} -DisplayName {} -Group {} -Direction Outbound -Action Block -Program {} -Protocol Any -Profile Any -RemoteAddress @('1.0.0.0-126.255.255.255','128.0.0.0-223.255.255.255','2000::/3','fc00::/7','fe80::/10','64:ff9b::/96') | Out-Null",
            ps_single_quote(&pub_rule),
            ps_single_quote(&disp_pub),
            ps_single_quote(RULE_GROUP),
            ps_single_quote(&p),
        ));
        if !blocked_loopback_ports.is_empty() {
            lines.push(format!(
                "New-NetFirewallRule -Name {} -DisplayName {} -Group {} -Direction Outbound -Action Block -Program {} -Protocol TCP -Profile Any -RemotePort @({}) | Out-Null",
                ps_single_quote(&loop_tcp),
                ps_single_quote(&disp_ltcp),
                ps_single_quote(RULE_GROUP),
                ps_single_quote(&p),
                blocked_loopback_ports,
            ));
        }
        lines.push(format!(
            "New-NetFirewallRule -Name {} -DisplayName {} -Group {} -Direction Outbound -Action Block -Program {} -Protocol UDP -Profile Any | Out-Null",
            ps_single_quote(&loop_udp),
            ps_single_quote(&disp_ludp),
            ps_single_quote(RULE_GROUP),
            ps_single_quote(&p),
        ));
    }

    Ok(lines.join("\r\n"))
}

fn build_unlock_script(app_ids: &[&str]) -> String {
    // sanitize_id only emits ASCII alphanumerics, hyphens and underscores.
    let ids = app_ids.iter().map(|id| sanitize_id(id)).collect::<Vec<_>>().join("|");
    let pattern = format!("^{RULE_PREFIX}({ids})-(Ext|LoopTcp|LoopUdp)-[0-9]+$");
    format!(
        "$ErrorActionPreference = 'Stop'\r\nGet-NetFirewallRule -PolicyStore PersistentStore | Where-Object {{ $_.Group -eq '{}' -and $_.Name -match {} -and $_.Action -eq 'Block' -and $_.Direction -eq 'Outbound' }} | Remove-NetFirewallRule -ErrorAction Stop",
        RULE_GROUP, ps_single_quote(&pattern)
    )
}

fn build_clear_all_script() -> String {
    format!(
        "$ErrorActionPreference = 'Stop'\r\nGet-NetFirewallRule -PolicyStore PersistentStore | Where-Object {{ $_.Group -eq '{}' -and $_.Name -like '{}*' }} | Remove-NetFirewallRule -ErrorAction Stop",
        RULE_GROUP, RULE_PREFIX
    )
}

/// Execute an elevated PowerShell script via Windows UAC (`Start-Process -Verb RunAs -Wait`),
/// capturing exit code & error message through a temp status file.
#[cfg(windows)]
fn run_elevated_script(script_body: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let dir = tempfile::tempdir().map_err(|_| "无法创建临时防火墙脚本目录")?;
    let script_path = dir.path().join("hopway-fw.ps1");
    let result_path = dir.path().join("result.txt");
    let wrapped = format!(
        "try {{\r\n{script_body}\r\nSet-Content -Path {} -Value 'OK' -Encoding UTF8\r\n}} catch {{\r\nSet-Content -Path {} -Value $_.Exception.Message -Encoding UTF8\r\nexit 1\r\n}}",
        ps_single_quote(&result_path.to_string_lossy()),
        ps_single_quote(&result_path.to_string_lossy()),
    );
    // Windows PowerShell 5 uses the system code page for scripts without a BOM.
    fs::write(&script_path, format!("\u{feff}{wrapped}")).map_err(|_| "无法写入防火墙脚本")?;

    let status = if is_elevated() {
        Command::new(powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .status()
            .map_err(|_| "无法执行防火墙规则脚本")?
    } else {
        let launcher = format!(
            "$p = Start-Process -FilePath {} -ArgumentList @('-NoProfile','-ExecutionPolicy','Bypass','-WindowStyle','Hidden','-File',{}) -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps_single_quote(&powershell_exe().to_string_lossy()),
            ps_single_quote(&format!("\"{}\"", script_path.display())),
        );
        Command::new(powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &launcher])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .status()
            .map_err(|_| "无法启动管理员提权窗口（UAC）")?
    };

    let result = fs::read_to_string(&result_path).unwrap_or_default();
    let trimmed = result.trim().trim_start_matches('\u{feff}');
    if status.success() && trimmed == "OK" {
        Ok(())
    } else if trimmed.is_empty() {
        Err("管理员权限（UAC）已取消或防火墙更新失败".into())
    } else {
        Err(format!("防火墙规则操作失败：{trimmed}"))
    }
}

#[cfg(not(windows))]
mod mac_pf {
    use super::*;
    const ANCHOR_PATH: &str = "/etc/pf.anchors/com.kuaige.hopway";
    const ANCHOR_NAME: &str = "com.kuaige.hopway";

    pub fn read_locked_apps() -> Vec<(String, String, String)> {
        let Ok(content) = fs::read_to_string(ANCHOR_PATH) else { return Vec::new() };
        let mut out = Vec::new();
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("# hopway-app:") {
                let parts: Vec<&str> = rest.splitn(3, '|').collect();
                if parts.len() == 3 {
                    out.push((parts[0].to_owned(), parts[1].to_owned(), parts[2].to_owned()));
                }
            }
        }
        out
    }

    fn write_anchor_elevated(entries: &[(String, String, String)]) -> Result<(), String> {
        let mut anchor = String::new();
        if !entries.is_empty() {
            anchor.push_str("# HopWay Net Cage macOS pf anti-leak anchor\n");
            for (id, name, prog) in entries {
                anchor.push_str(&format!("# hopway-app:{id}|{name}|{prog}\n"));
            }
            // Block WebRTC STUN UDP & external IPv6 leaks system-wide while Net Cage pf anchor is active
            anchor.push_str("block drop out quick proto udp to any port { 3478, 3479, 5349, 19302, 19305, 19307 }\n");
            anchor.push_str("block drop out quick inet6 from any to ! ::1\n");
        }
        let dir = tempfile::tempdir().map_err(|_| "无法创建临时 pf 规则文件")?;
        let tmp_anchor = dir.path().join("hopway.pf");
        fs::write(&tmp_anchor, anchor.as_bytes()).map_err(|_| "无法写入临时 pf 规则")?;
        let tmp_s = tmp_anchor.to_string_lossy().replace('\'', "'\\''");
        let shell_cmd = if entries.is_empty() {
            format!("rm -f '{ANCHOR_PATH}' && /sbin/pfctl -a '{ANCHOR_NAME}' -F all >/dev/null 2>&1 || true")
        } else {
            format!(
                "mkdir -p /etc/pf.anchors && cp '{tmp_s}' '{ANCHOR_PATH}' && chmod 644 '{ANCHOR_PATH}' && (/sbin/pfctl -E >/dev/null 2>&1 || true) && /sbin/pfctl -a '{ANCHOR_NAME}' -f '{ANCHOR_PATH}'"
            )
        };
        let status = if is_elevated() {
            Command::new("/bin/sh")
                .args(["-c", &shell_cmd])
                .status()
                .map_err(|_| "无法应用 macOS pf 防火墙规则")?
        } else {
            let escaped = shell_cmd.replace('\\', "\\\\").replace('"', "\\\"");
            let apple = format!("do shell script \"{escaped}\" with administrator privileges");
            Command::new("/usr/bin/osascript")
                .args(["-e", &apple])
                .status()
                .map_err(|_| "无法弹出 macOS 管理员授权窗口")?
        };
        if status.success() {
            Ok(())
        } else {
            Err("管理员授权已取消或 macOS pf 规则更新失败".into())
        }
    }

    pub fn apply_entries(updates: &[(String, String, String)]) -> Result<(), String> {
        let mut cur = read_locked_apps();
        for (id, name, prog) in updates {
            let clean_id = sanitize_id(id);
            cur.retain(|(existing_id, _, _)| existing_id != &clean_id);
            cur.push((clean_id, name.replace('|', " "), prog.replace('|', " ")));
        }
        write_anchor_elevated(&cur)
    }

    pub fn remove_entries(app_ids: &[&str]) -> Result<(), String> {
        let ids: Vec<_> = app_ids.iter().map(|id| sanitize_id(id)).collect();
        let mut cur = read_locked_apps();
        let before = cur.len();
        cur.retain(|(id, _, _)| !ids.contains(id));
        if cur.len() == before { return Ok(()); }
        write_anchor_elevated(&cur)
    }

    pub fn clear_all() -> Result<(), String> {
        write_anchor_elevated(&[])
    }
}

pub fn apply_app_lock(app_id: &str, app_name: &str, exe_paths: &[PathBuf], cage_port: u16) -> Result<(), String> {
    #[cfg(windows)]
    {
        run_elevated_script(&build_lock_script(app_id, app_name, exe_paths, cage_port)?)
    }
    #[cfg(not(windows))]
    {
        let _ = cage_port;
        let first = exe_paths.first().ok_or("未找到可锁定的程序")?;
        mac_pf::apply_entries(&[(app_id.to_owned(), app_name.to_owned(), first.to_string_lossy().into_owned())])
    }
}

pub fn remove_app_locks(app_ids: &[&str]) -> Result<(), String> {
    #[cfg(windows)]
    {
        run_elevated_script(&build_unlock_script(app_ids))
    }
    #[cfg(not(windows))]
    {
        mac_pf::remove_entries(app_ids)
    }
}

pub fn clear_all_locks() -> Result<(), String> {
    #[cfg(windows)]
    {
        let script = build_clear_all_script();
        run_elevated_script(&script)
    }
    #[cfg(not(windows))]
    {
        mac_pf::clear_all()
    }
}

/// Read-only audit of all `HopWay-NetCage-*` firewall rules (does not require elevation).
pub fn list_rules() -> Result<Vec<FirewallRuleInfo>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let query = format!(
            "$ErrorActionPreference = 'Stop'; $rules = @(Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {{ $_.Group -eq '{RULE_GROUP}' -and $_.Name -like {} }}); \
             $out = foreach ($r in $rules) {{ \
               $app = Get-NetFirewallApplicationFilter -AssociatedNetFirewallRule $r -ErrorAction SilentlyContinue; \
               $addr = Get-NetFirewallAddressFilter -AssociatedNetFirewallRule $r -ErrorAction SilentlyContinue; \
               $port = Get-NetFirewallPortFilter -AssociatedNetFirewallRule $r -ErrorAction SilentlyContinue; \
               [PSCustomObject]@{{ \
                 name = [string]$r.Name; \
                 displayName = [string]$r.DisplayName; \
                 program = [string]$app.Program; \
                 enabled = ($r.Enabled -eq 'True' -or $r.Enabled -eq $true); \
                 action = [string]$r.Action; \
                 direction = [string]$r.Direction; \
                 remoteAddress = (@($addr.RemoteAddress) -join ','); \
                 remotePort = (@($port.RemotePort) -join ',') \
               }} \
             }}; \
             if ($out) {{ $out | ConvertTo-Json -Compress -Depth 3 }} else {{ '[]' }}",
            ps_single_quote(&format!("{RULE_PREFIX}*"))
        );

        let output = Command::new(powershell_exe())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &query])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .output()
            .map_err(|_| "无法查询 Windows 防火墙规则")?;

        if !output.status.success() {
            return Err("无法读取 HopWay 防火墙规则".into());
        }
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if text.is_empty() || text == "[]" {
            return Ok(Vec::new());
        }
        let val: serde_json::Value = serde_json::from_str(&text).map_err(|_| "无法解析防火墙规则列表")?;
        let items = match val {
            serde_json::Value::Array(arr) => arr,
            obj @ serde_json::Value::Object(_) => vec![obj],
            _ => vec![],
        };
        let mut rules = Vec::new();
        for item in items {
            rules.push(FirewallRuleInfo {
                name: item.get("name").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                display_name: item.get("displayName").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                program: item.get("program").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                enabled: item.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
                action: item.get("action").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                direction: item.get("direction").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                remote_address: item.get("remoteAddress").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
                remote_port: item.get("remotePort").and_then(|v| v.as_str()).unwrap_or("").to_owned(),
            });
        }
        Ok(rules)
    }
    #[cfg(not(windows))]
    {
        let entries = mac_pf::read_locked_apps();
        Ok(entries
            .into_iter()
            .map(|(id, name, prog)| FirewallRuleInfo {
                name: format!("{RULE_PREFIX}{id}-pf"),
                display_name: format!("HopWay macOS pf 防泄露锚点：{name}"),
                program: prog,
                enabled: true,
                action: "Block".into(),
                direction: "Outbound".into(),
                remote_address: "STUN UDP / IPv6".into(),
                remote_port: "3478,3479,5349,19302-19307".into(),
            })
            .collect())
    }
}

pub fn expand_windows_env(raw: &str) -> PathBuf {
    let mut out = raw.trim().to_owned();
    #[cfg(not(windows))]
    if let Some(rest) = out.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            return home.join(rest);
        }
    }
    for var in ["LOCALAPPDATA", "APPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "USERPROFILE", "SYSTEMROOT", "HOME"] {
        let token = format!("%{var}%");
        if out.to_ascii_uppercase().contains(&token) {
            if let Ok(val) = env::var(var) {
                let re_idx = out.to_ascii_uppercase().find(&token);
                if let Some(idx) = re_idx {
                    out.replace_range(idx..idx + token.len(), &val);
                }
            }
        }
    }
    PathBuf::from(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_complement_firewall_script_allowing_only_cage_port() {
        let script = build_lock_script(
            "app-test",
            "Custom app",
            &[PathBuf::from(r"C:\Apps\custom.exe")],
            17899,
        )
        .unwrap();
        assert!(script.contains("HopWay-NetCage-app-test-Ext-0"));
        assert!(script.contains("'1.0.0.0-126.255.255.255','128.0.0.0-223.255.255.255','2000::/3'"));
        assert!(!script.contains("'::/0'"));
        assert!(!script.contains("'ff00::/8'"));
        assert!(!script.contains("'::1'"));
        assert!(script.contains("'1-17898', '17900-65535'"));
        assert!(script.contains("-Protocol UDP -Profile Any | Out-Null"));
    }

    #[test]
    fn clear_all_only_targets_hopway_prefix() {
        let script = build_clear_all_script();
        assert!(script.contains("'HopWay-NetCage-*'"));
    }

    #[test]
    fn built_in_ai_rules_can_only_be_removed() {
        let ids = crate::store::BUILTIN_AI_IDS;
        for id in ids {
            assert!(build_lock_script(id, id, &[PathBuf::from("client.exe")], 17899).is_err());
        }
        let script = build_unlock_script(ids);
        assert!(script.contains("HopWay Net Cage"));
        assert!(script.contains("^HopWay-NetCage-(antigravity|claude-desktop|codex-desktop|devin-desktop|orca-desktop)-(Ext|LoopTcp|LoopUdp)-[0-9]+$"));
        assert!(script.contains("Remove-NetFirewallRule -ErrorAction Stop"));
        assert!(!script.contains("New-NetFirewallRule"));
    }
}
