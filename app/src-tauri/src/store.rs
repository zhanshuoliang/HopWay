//! DPAPI-encrypted local configuration store for HopWay v2 (Independent Mihomo + Net Cage).
//!
//! Both Hop 1 (Relays: multiple subscriptions + custom nodes) and Hop 2 (Exits: multiple
//! subscriptions + custom SOCKS5 / share-link / YAML nodes) are 100% user-editable and
//! never pre-seeded with any private server addresses or credentials.
//! All secrets remain encrypted on disk and are masked in every `StoreView` sent to the UI.
use serde::{Deserialize, Serialize};
use serde_yaml::Value;
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    net::IpAddr,
    path::Path,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_DOWNLOAD: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUserInfo {
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub expire: Option<u64>,
}

fn default_source_kind() -> String { "url".into() }
fn default_auto_update_hours() -> u32 { 24 }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub proxies: Vec<Value>,
    pub updated_at: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_source_kind")]
    pub source_kind: String,
    #[serde(default = "default_auto_update_hours")]
    pub auto_update_hours: u32,
    #[serde(default)]
    pub use_proxy: bool,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub sub_info: Option<SubscriptionUserInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomProxyEntry {
    pub id: String,
    pub name: String,
    pub proxy: Value,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CagedAppConfig {
    pub id: String,
    pub name: String,
    /// Built-in AI client, ai_custom, clean_browser or custom process protection entry.
    pub kind: String,
    pub exe_path: String,
    #[serde(default = "default_true")]
    pub inject_chromium_flags: bool,
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default = "default_tz")]
    pub timezone: String,
}

pub const BUILTIN_AI_IDS: &[&str] = &[
    "antigravity",
    "claude-desktop",
    "codex-desktop",
    "devin-desktop",
    "orca-desktop",
];

impl CagedAppConfig {
    pub fn is_ai_app(&self) -> bool {
        BUILTIN_AI_IDS.contains(&self.id.as_str()) || matches!(self.kind.as_str(),
            "antigravity" | "claude_desktop" | "codex_desktop" | "devin_desktop" | "orca_desktop" | "ai_custom")
    }

    pub fn supports_firewall_lock(&self) -> bool {
        self.kind == "custom" && !self.is_ai_app()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HopWayConfig {
    pub version: u32,
    // Hop 1: Relay pool (airport subscriptions + optional custom relay nodes)
    #[serde(default)]
    pub relay_subscriptions: Vec<SubscriptionEntry>,
    #[serde(default)]
    pub relay_customs: Vec<CustomProxyEntry>,
    #[serde(default)]
    pub active_relay: Option<String>,
    #[serde(default = "default_true")]
    pub fallback_enabled: bool,
    /// Automatically refresh URL subscriptions and speed-test relays when failover cannot connect.
    #[serde(default = "default_true")]
    pub auto_refresh_on_fail: bool,
    #[serde(default)]
    pub fallback_pool: Vec<String>,
    /// Relays whose exit-leg probe recently succeeded, most-recent first; auto-rotation prefers these.
    #[serde(default)]
    pub relay_good: Vec<String>,

    // Hop 2: Exit pool (custom static ISP nodes + optional exit subscriptions)
    #[serde(default)]
    pub exit_subscriptions: Vec<SubscriptionEntry>,
    #[serde(default)]
    pub exit_customs: Vec<CustomProxyEntry>,
    /// Selected exit node reference: `"custom:<id>"` or `"sub:<sub_id>::<node_name>"`
    #[serde(default)]
    pub active_exit_ref: Option<String>,
    /// Optional explicit IP pin (auto-inferred from exit node `server` when it is an IP literal).
    #[serde(default)]
    pub pinned_exit_ip: Option<String>,

    // Network & Net Cage engine settings
    #[serde(default = "default_cage_port")]
    pub cage_port: u16,
    #[serde(default = "default_mihomo_cage_port")]
    pub mihomo_cage_port: u16,
    #[serde(default = "default_daily_port")]
    pub daily_port: u16,
    #[serde(default = "default_controller_port")]
    pub controller_port: u16,
    /// `"rule"` | `"global"` | `"direct"` (Daily port only; Net Cage is always strict static)
    #[serde(default = "default_daily_mode")]
    pub daily_mode: String,
    #[serde(default)]
    pub tun_enabled: bool,
    #[serde(default = "default_true")]
    pub system_proxy_enabled: bool,
    #[serde(default = "default_probe_interval")]
    pub probe_interval_secs: u64,
    #[serde(default = "default_recovery_threshold")]
    pub recovery_threshold: u8,
    #[serde(default)]
    pub custom_daily_rules: Vec<String>,
    #[serde(default)]
    pub core_binary_override: Option<String>,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub auto_start_core: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_true")]
    pub show_widget_on_start: bool,
    #[serde(default = "default_android_vpn_mode")]
    pub android_vpn_mode: String,
    #[serde(default = "default_android_ai_packages")]
    pub android_ai_packages: Vec<String>,
    #[serde(default)]
    pub android_bypass_packages: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_check_update: bool,
    #[serde(default)]
    pub update_manifest_url: String,
    #[serde(default = "default_caged_apps")]
    pub caged_apps: Vec<CagedAppConfig>,
}

fn default_true() -> bool { true }
fn default_android_vpn_mode() -> String { "ai_only".into() }
fn default_android_ai_packages() -> Vec<String> {
    crate::android_bridge::DEFAULT_ANDROID_AI_PACKAGES
        .iter()
        .map(|s| (*s).to_owned())
        .collect()
}
fn default_cage_port() -> u16 { 17899 }
fn default_mihomo_cage_port() -> u16 { 17891 }
fn default_daily_port() -> u16 { 7897 }
fn default_controller_port() -> u16 { 19097 }
fn default_daily_mode() -> String { "rule".into() }
fn default_probe_interval() -> u64 { 15 }
fn default_recovery_threshold() -> u8 { 2 }
fn default_theme() -> String { "dark".into() }
fn default_lang() -> String { "en-US".into() }
fn default_tz() -> String { "Asia/Tokyo".into() }

fn default_caged_apps() -> Vec<CagedAppConfig> {
    #[cfg(target_os = "macos")]
    let (ag_path, cl_path, cx_path, dv_path, oc_path) = (
        "/Applications/Antigravity.app",
        "/Applications/Claude.app",
        "/Applications/Codex.app",
        "/Applications/Devin.app",
        "/Applications/Orca.app",
    );
    #[cfg(not(target_os = "macos"))]
    let (ag_path, cl_path, cx_path, dv_path, oc_path) = (
        "%LOCALAPPDATA%\\Programs\\Antigravity\\Antigravity.exe",
        "%LOCALAPPDATA%\\AnthropicClaude\\claude.exe",
        "",
        "",
        "",
    );
    vec![
        CagedAppConfig {
            id: "antigravity".into(),
            name: "Antigravity".into(),
            kind: "antigravity".into(),
            exe_path: ag_path.into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
        CagedAppConfig {
            id: "claude-desktop".into(),
            name: "Claude Desktop".into(),
            kind: "claude_desktop".into(),
            exe_path: cl_path.into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
        CagedAppConfig {
            id: "codex-desktop".into(),
            name: "Codex (OpenAI)".into(),
            kind: "codex_desktop".into(),
            exe_path: cx_path.into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
        CagedAppConfig {
            id: "devin-desktop".into(),
            name: "Devin".into(),
            kind: "devin_desktop".into(),
            exe_path: dv_path.into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
        CagedAppConfig {
            id: "orca-desktop".into(),
            name: "Orca".into(),
            kind: "orca_desktop".into(),
            exe_path: oc_path.into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
        CagedAppConfig {
            id: "clean-browser".into(),
            name: "Net Cage 隔离纯净浏览器".into(),
            kind: "clean_browser".into(),
            exe_path: String::new(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        },
    ]
}

impl Default for HopWayConfig {
    fn default() -> Self {
        Self {
            version: 2,
            relay_subscriptions: Vec::new(),
            relay_customs: Vec::new(),
            active_relay: None,
            fallback_enabled: true,
            auto_refresh_on_fail: true,
            fallback_pool: Vec::new(),
            relay_good: Vec::new(),
            exit_subscriptions: Vec::new(),
            exit_customs: Vec::new(),
            active_exit_ref: None,
            pinned_exit_ip: None,
            cage_port: default_cage_port(),
            mihomo_cage_port: default_mihomo_cage_port(),
            daily_port: default_daily_port(),
            controller_port: default_controller_port(),
            daily_mode: default_daily_mode(),
            tun_enabled: false,
            system_proxy_enabled: true,
            probe_interval_secs: default_probe_interval(),
            recovery_threshold: default_recovery_threshold(),
            custom_daily_rules: Vec::new(),
            core_binary_override: None,
            theme: default_theme(),
            auto_start_core: true,
            start_minimized: false,
            show_widget_on_start: true,
            android_vpn_mode: default_android_vpn_mode(),
            android_ai_packages: default_android_ai_packages(),
            android_bypass_packages: Vec::new(),
            auto_check_update: true,
            update_manifest_url: String::new(),
            caged_apps: default_caged_apps(),
        }
    }
}

// ---------------- Safe Masked Views (sent to React UI) ----------------

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyItemView {
    pub name: String,
    pub protocol: String,
    pub region: Option<String>,
    pub source_id: String,
    pub source_name: String,
    pub source_kind: String, // "subscription" | "custom"
    pub ref_key: String,     // unique reference key
    pub starred: bool,
    /// Masked host hint (e.g. IP literal or domain head; never credentials)
    pub host_hint: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionSummary {
    pub id: String,
    pub name: String,
    pub node_count: usize,
    pub updated_at: u64,
    pub enabled: bool,
    pub url_hint: String,
    pub source_kind: String,
    pub auto_update_hours: u32,
    pub use_proxy: bool,
    pub user_agent: Option<String>,
    pub sub_info: Option<SubscriptionUserInfo>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreView {
    pub relay_subscriptions: Vec<SubscriptionSummary>,
    pub relay_nodes: Vec<ProxyItemView>,
    pub active_relay: Option<String>,
    pub fallback_enabled: bool,
    pub auto_refresh_on_fail: bool,
    pub fallback_pool: Vec<String>,

    pub exit_subscriptions: Vec<SubscriptionSummary>,
    pub exit_nodes: Vec<ProxyItemView>,
    pub active_exit_ref: Option<String>,
    pub active_exit_name: Option<String>,
    pub active_exit_protocol: Option<String>,
    pub active_exit_region: Option<String>,
    pub effective_pinned_ip: Option<String>,
    pub manual_pinned_ip: Option<String>,

    pub cage_port: u16,
    pub mihomo_cage_port: u16,
    pub daily_port: u16,
    pub controller_port: u16,
    pub daily_mode: String,
    pub tun_enabled: bool,
    pub probe_interval_secs: u64,
    pub recovery_threshold: u8,
    pub custom_daily_rules: Vec<String>,
    pub core_binary_override: Option<String>,
    pub theme: String,
    pub auto_start_core: bool,
    pub start_minimized: bool,
    pub show_widget_on_start: bool,
    pub android_vpn_mode: String,
    pub android_ai_packages: Vec<String>,
    pub android_bypass_packages: Vec<String>,
    pub auto_check_update: bool,
    pub update_manifest_url: String,
    pub caged_apps: Vec<CagedAppConfig>,
}

// ---------------- Inputs from Frontend ----------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionInput {
    pub id: Option<String>,
    /// `"relay"` or `"exit"`
    pub hop: String,
    pub name: String,
    #[serde(default)]
    pub url: String,
    /// Optional raw file / clipboard content when importing local file or pasted text (`sourceKind`: `"file"` | `"text"`).
    #[serde(default)]
    pub raw_content: String,
    #[serde(default)]
    pub source_kind: Option<String>,
    pub auto_update_hours: Option<u32>,
    pub use_proxy: Option<bool>,
    pub user_agent: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomProxyInput {
    pub id: Option<String>,
    /// `"relay"` or `"exit"`
    pub hop: String,
    pub name: String,
    /// Optional share link / `IP:Port:User:Pass` / YAML. When empty, uses SOCKS5 form fields.
    #[serde(default)]
    pub raw_config: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub server: String,
    pub port: Option<u16>,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub daily_mode: Option<String>,
    pub tun_enabled: Option<bool>,
    pub fallback_enabled: Option<bool>,
    pub auto_refresh_on_fail: Option<bool>,
    pub probe_interval_secs: Option<u64>,
    pub recovery_threshold: Option<u8>,
    pub pinned_exit_ip: Option<String>,
    pub clear_pinned_exit_ip: Option<bool>,
    pub custom_daily_rules: Option<Vec<String>>,
    pub theme: Option<String>,
    pub daily_port: Option<u16>,
    pub auto_start_core: Option<bool>,
    pub start_minimized: Option<bool>,
    pub show_widget_on_start: Option<bool>,
    pub android_vpn_mode: Option<String>,
    pub android_ai_packages: Option<Vec<String>>,
    pub android_bypass_packages: Option<Vec<String>>,
    pub auto_check_update: Option<bool>,
    pub update_manifest_url: Option<String>,
}

// ---------------- Helpers ----------------

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", &uuid::Uuid::new_v4().simple().to_string()[..12])
}

pub fn is_info_placeholder(name: &str) -> bool {
    let lower = name.to_lowercase();
    const KEYWORDS: &[&str] = &[
        "剩余流量", "套餐到期", "到期时间", "距离下次", "下次重置", "重置剩余",
        "最新网址", "官网", "失联", "更新订阅", "过期", "公告", "通知", "客服",
        "群组", "频道", "节点异常", "流量重置", "expire", "traffic", "website",
    ];
    KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn valid_name(name: &str) -> bool { !name.trim().is_empty() && name.chars().count() <= 120 && !name.chars().any(char::is_control) }

pub fn node_name(node: &Value) -> Option<&str> {
    node.get("name")?.as_str()
}

pub fn node_protocol(node: &Value) -> String {
    node.get("type").and_then(Value::as_str).unwrap_or("unknown").to_owned()
}

pub fn node_server(node: &Value) -> Option<&str> {
    node.get("server")?.as_str()
}

fn mask_url(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(u) => format!("{}://{}/•••", u.scheme(), u.host_str().unwrap_or("?")),
        Err(_) => "已加密保存".into(),
    }
}

fn mask_host_hint(node: &Value) -> String {
    let Some(server) = node_server(node) else { return "•••".into() };
    let port = node.get("port").and_then(Value::as_u64);
    if server.parse::<IpAddr>().is_ok() {
        if port.is_some() { format!("{server}:••••") } else { server.to_owned() }
    } else {
        let parts: Vec<&str> = server.split('.').collect();
        if parts.len() >= 2 {
            format!("•••.{}", parts[parts.len() - 2..].join("."))
        } else {
            "•••".into()
        }
    }
}

#[cfg(windows)]
fn protect(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let size = u32::try_from(data.len()).map_err(|_| "保存内容过大")?;
    let input = CRYPT_INTEGER_BLOB { cbData: size, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let ok = unsafe {
        if encrypt {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        }
    };
    if ok == 0 || output.pbData.is_null() {
        return Err("无法使用当前 Windows 账户加解密配置".into());
    }
    let result = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe { LocalFree(output.pbData as *mut _); }
    Ok(result)
}

/// macOS / Android / Unix local vault encryption backed by Keychain (macOS) or random per-install key file.
#[cfg(not(windows))]
fn vault_master_key(vault_dir: Option<&Path>) -> Result<[u8; 32], String> {
    #[cfg(target_os = "macos")]
    {
        use base64::Engine;
        if let Ok(out) = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-a", "hopway", "-s", "com.kuaige.hopway.vault", "-w"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&raw) {
                    if bytes.len() == 32 {
                        let mut key = [0u8; 32];
                        key.copy_from_slice(&bytes);
                        return Ok(key);
                    }
                }
            }
        }
        let mut raw_key = [0u8; 32];
        let a = uuid::Uuid::new_v4();
        let b = uuid::Uuid::new_v4();
        raw_key[..16].copy_from_slice(a.as_bytes());
        raw_key[16..].copy_from_slice(b.as_bytes());
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw_key);
        if let Ok(st) = Command::new("/usr/bin/security")
            .args(["add-generic-password", "-U", "-a", "hopway", "-s", "com.kuaige.hopway.vault", "-w", &encoded])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st.success() {
                return Ok(raw_key);
            }
        }
    }

    // Android / Unix per-install random 32-byte key stored inside private app_data_dir
    if let Some(dir) = vault_dir {
        let key_path = dir.join(".hopway-vault.key");
        if let Ok(existing) = fs::read(&key_path) {
            if existing.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&existing);
                return Ok(key);
            }
        }
        let _ = fs::create_dir_all(dir);
        let mut raw_key = [0u8; 32];
        raw_key[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
        raw_key[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
        if let Ok(mut tmp) = tempfile::NamedTempFile::new_in(dir) {
            if tmp.write_all(&raw_key).is_ok() && tmp.persist(&key_path).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
                }
                return Ok(raw_key);
            }
        }
    }

    // Fallback (headless CI or locked keychain): deterministic per-user key derived from HOME + salt
    use sha2::{Digest, Sha256};
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let mut h = Sha256::new();
    h.update(b"hopway-vault-v2:");
    h.update(home.as_bytes());
    let digest = h.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    Ok(key)
}

#[cfg(not(windows))]
fn protect(data: &[u8], encrypt: bool, vault_dir: Option<&Path>) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    const MAGIC: &[u8; 4] = b"HWK1";
    let key = vault_master_key(vault_dir)?;

    let apply_stream = |buf: &[u8], nonce: &[u8; 16]| -> Vec<u8> {
        let mut out = Vec::with_capacity(buf.len());
        for (blk_idx, chunk) in buf.chunks(32).enumerate() {
            let mut h = Sha256::new();
            h.update(key);
            h.update(nonce);
            h.update((blk_idx as u64).to_be_bytes());
            let pad = h.finalize();
            for (i, b) in chunk.iter().enumerate() {
                out.push(b ^ pad[i]);
            }
        }
        out
    };
    let compute_mac = |nonce: &[u8; 16], cipher: &[u8]| -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"mac:");
        h.update(key);
        h.update(nonce);
        h.update(cipher);
        let d = h.finalize();
        let mut tag = [0u8; 32];
        tag.copy_from_slice(&d);
        tag
    };

    if encrypt {
        let nonce = *uuid::Uuid::new_v4().as_bytes();
        let cipher = apply_stream(data, &nonce);
        let tag = compute_mac(&nonce, &cipher);
        let mut out = Vec::with_capacity(4 + 16 + 32 + cipher.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&tag);
        out.extend_from_slice(&cipher);
        Ok(out)
    } else {
        if data.len() < 4 + 16 + 32 || &data[..4] != MAGIC {
            return Err("无法解密配置文件（格式不匹配）".into());
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&data[4..20]);
        let expected_tag = &data[20..52];
        let cipher = &data[52..];
        let actual_tag = compute_mac(&nonce, cipher);
        if expected_tag != actual_tag.as_slice() {
            return Err("无法使用当前 macOS 钥匙串解密配置".into());
        }
        Ok(apply_stream(cipher, &nonce))
    }
}

fn normalize_loaded_config(mut cfg: HopWayConfig) -> HopWayConfig {
    if cfg.caged_apps.is_empty() {
        cfg.caged_apps = default_caged_apps();
    } else {
        // Ensure core AI Cage built-ins (Antigravity, Claude, Codex, Devin, Orca) are present for existing users
        for builtin in default_caged_apps() {
            if BUILTIN_AI_IDS.contains(&builtin.id.as_str())
                && !cfg.caged_apps.iter().any(|a| a.id == builtin.id)
            {
                let insert_at = cfg
                    .caged_apps
                    .iter()
                    .position(|a| a.kind == "clean_browser" || a.kind == "custom" || a.kind == "ai_custom")
                    .unwrap_or(cfg.caged_apps.len());
                cfg.caged_apps.insert(insert_at, builtin);
            }
        }
    }
    // Strip any previously imported airport info placeholder nodes (e.g. 剩余流量/套餐到期)
    for sub in &mut cfg.relay_subscriptions {
        sub.proxies.retain(|p| node_name(p).map(|n| !is_info_placeholder(n)).unwrap_or(false));
    }
    cfg.reconcile_selections();
    cfg
}

pub fn load(path: &Path) -> Result<HopWayConfig, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HopWayConfig::default()),
        Err(_) => return Err("无法读取 HopWay 配置文件".into()),
    };
    #[cfg(windows)]
    let plain = protect(&bytes, false)?;
    #[cfg(not(windows))]
    let plain = protect(&bytes, false, path.parent())?;
    let cfg: HopWayConfig = serde_json::from_slice(&plain).map_err(|_| "HopWay 配置文件格式无效")?;
    Ok(normalize_loaded_config(cfg))
}

pub fn save(path: &Path, cfg: &HopWayConfig) -> Result<(), String> {
    let plain = serde_json::to_vec(cfg).map_err(|_| "无法序列化配置")?;
    let parent = path.parent().ok_or("无法定位配置目录")?;
    fs::create_dir_all(parent).map_err(|_| "无法创建配置目录")?;
    #[cfg(windows)]
    let encrypted = protect(&plain, true)?;
    #[cfg(not(windows))]
    let encrypted = protect(&plain, true, Some(parent))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法写入临时配置")?;
    temp.write_all(&encrypted)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| "无法刷写配置")?;
    temp.persist(path).map_err(|_| "保存配置失败，请重试")?;
    Ok(())
}

/// Cross-machine authenticated encryption for portable bundle seeds (`config/hopway-seed.dat`).
/// Allows packaging HopWay with a ready-to-run config for another machine where Windows DPAPI
/// (per-user SID) cannot decrypt the source machine's `hopway-v2.dat` directly.
pub fn protect_portable(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use sha2::{Digest, Sha256};
    const MAGIC: &[u8; 4] = b"HWP1";

    let key: [u8; 32] = {
        let mut h = Sha256::new();
        h.update(b"hopway-portable-seed-v1:com.kuaige.hopway");
        let d = h.finalize();
        let mut k = [0u8; 32];
        k.copy_from_slice(&d);
        k
    };

    let apply_stream = |buf: &[u8], nonce: &[u8; 16]| -> Vec<u8> {
        let mut out = Vec::with_capacity(buf.len());
        for (blk_idx, chunk) in buf.chunks(32).enumerate() {
            let mut h = Sha256::new();
            h.update(key);
            h.update(nonce);
            h.update((blk_idx as u64).to_be_bytes());
            let pad = h.finalize();
            for (i, b) in chunk.iter().enumerate() {
                out.push(b ^ pad[i]);
            }
        }
        out
    };
    let compute_mac = |nonce: &[u8; 16], cipher: &[u8]| -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"portable-mac:");
        h.update(key);
        h.update(nonce);
        h.update(cipher);
        let d = h.finalize();
        let mut tag = [0u8; 32];
        tag.copy_from_slice(&d);
        tag
    };

    if encrypt {
        let nonce = *uuid::Uuid::new_v4().as_bytes();
        let cipher = apply_stream(data, &nonce);
        let tag = compute_mac(&nonce, &cipher);
        let mut out = Vec::with_capacity(4 + 16 + 32 + cipher.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&tag);
        out.extend_from_slice(&cipher);
        Ok(out)
    } else {
        if data.len() < 4 + 16 + 32 || &data[..4] != MAGIC {
            return Err("便携配置种子格式不匹配".into());
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&data[4..20]);
        let expected_tag = &data[20..52];
        let cipher = &data[52..];
        let actual_tag = compute_mac(&nonce, cipher);
        if expected_tag != actual_tag.as_slice() {
            return Err("便携配置种子完整性校验失败".into());
        }
        Ok(apply_stream(cipher, &nonce))
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    let digest = h.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn generalize_user_env_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('%') {
        return trimmed.to_owned();
    }
    for (env_key, placeholder) in [("LOCALAPPDATA", "%LOCALAPPDATA%"), ("APPDATA", "%APPDATA%")] {
        if let Some(val) = std::env::var_os(env_key) {
            let prefix = val.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
            if !prefix.is_empty() && trimmed.len() > prefix.len() {
                let head = &trimmed[..prefix.len()];
                let next = trimmed.as_bytes().get(prefix.len()).copied();
                if head.eq_ignore_ascii_case(&prefix) && matches!(next, Some(b'\\') | Some(b'/')) {
                    return format!("{placeholder}{}", &trimmed[prefix.len()..]);
                }
            }
        }
    }
    trimmed.to_owned()
}

/// Export a sanitized, cross-machine portable seed file (`config/hopway-seed.dat`).
pub fn export_portable_seed(cfg: &HopWayConfig, out_path: &Path) -> Result<(), String> {
    let mut portable = cfg.clone();
    // Let the target machine use its own bundled `core/mihomo.exe` rather than a host-specific absolute path
    portable.core_binary_override = None;
    for app in &mut portable.caged_apps {
        app.exe_path = generalize_user_env_path(&app.exe_path);
    }
    portable.reconcile_selections();

    let plain = serde_json::to_vec(&portable).map_err(|_| "无法序列化便携配置")?;
    let encrypted = protect_portable(&plain, true)?;
    let parent = out_path.parent().ok_or("无法定位便携配置输出目录")?;
    fs::create_dir_all(parent).map_err(|_| "无法创建便携配置输出目录")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法写入临时便携配置")?;
    temp.write_all(&encrypted)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| "无法刷写便携配置")?;
    temp.persist(out_path).map_err(|_| "保存便携配置种子失败")?;
    Ok(())
}

/// Import `config/hopway-seed.dat` (or `hopway-seed.dat`) from `bundle_dir` once per unique seed digest,
/// re-encrypting it with the target machine's own OS vault (`hopway-v2.dat`).
pub fn seed_bundled_config_from_dir(bundle_dir: &Path, app_data_dir: &Path, cfg_path: &Path) -> bool {
    let seed_path = [
        bundle_dir.join("config").join("hopway-seed.dat"),
        bundle_dir.join("hopway-seed.dat"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    let Some(seed_path) = seed_path else {
        return false;
    };
    let Ok(bytes) = fs::read(&seed_path) else {
        return false;
    };
    let digest = sha256_hex(&bytes);
    let marker_path = app_data_dir.join("applied-seed.sha256");
    let already_applied = fs::read_to_string(&marker_path)
        .map(|s| s.trim() == digest)
        .unwrap_or(false);
    let existing_ok = cfg_path.is_file() && load(cfg_path).is_ok();
    if already_applied && existing_ok {
        return false;
    }

    let Ok(plain) = protect_portable(&bytes, false) else {
        return false;
    };
    let Ok(raw_cfg) = serde_json::from_slice::<HopWayConfig>(&plain) else {
        return false;
    };
    let mut seeded = normalize_loaded_config(raw_cfg);
    if let Some(ov) = seeded.core_binary_override.as_deref().map(str::trim) {
        if ov.is_empty() || !Path::new(ov).is_file() {
            seeded.core_binary_override = None;
        }
    }

    let _ = fs::create_dir_all(app_data_dir);
    if cfg_path.is_file() {
        let _ = fs::copy(cfg_path, app_data_dir.join("hopway-v2.bak.dat"));
    }
    if save(cfg_path, &seeded).is_ok() {
        let _ = fs::write(&marker_path, format!("{digest}\n"));
        true
    } else {
        false
    }
}

/// Decrypt an in-memory portable seed (`hopway-seed.dat`), re-encrypt it with the local OS vault,
/// and mark its SHA-256 digest as applied.
pub fn decode_and_apply_portable_seed(bytes: &[u8], app_data_dir: &Path, cfg_path: &Path) -> Result<HopWayConfig, String> {
    let digest = sha256_hex(bytes);
    let plain = protect_portable(bytes, false)?;
    let raw_cfg: HopWayConfig = serde_json::from_slice(&plain).map_err(|_| "便携配置种子内容无效")?;
    let mut seeded = normalize_loaded_config(raw_cfg);
    if let Some(ov) = seeded.core_binary_override.as_deref().map(str::trim) {
        if ov.is_empty() || !Path::new(ov).is_file() {
            seeded.core_binary_override = None;
        }
    }
    let _ = fs::create_dir_all(app_data_dir);
    if cfg_path.is_file() {
        let _ = fs::copy(cfg_path, app_data_dir.join("hopway-v2.bak.dat"));
    }
    save(cfg_path, &seeded)?;
    let _ = fs::write(app_data_dir.join("applied-seed.sha256"), format!("{digest}\n"));
    Ok(seeded)
}

/// Check next to `HopWay.exe` for a bundled `config/hopway-seed.dat` and auto-import on first launch.
pub fn seed_bundled_config(app_data_dir: &Path, cfg_path: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(parent) = exe.parent() else { return false };
    seed_bundled_config_from_dir(parent, app_data_dir, cfg_path)
}

/// Parse Clash YAML (`proxies:`) OR Base64/plain share link list.
pub fn parse_subscription(data: &[u8]) -> Result<Vec<Value>, String> {
    if data.len() > MAX_DOWNLOAD as usize {
        return Err("订阅内容过大".into());
    }
    let nodes = serde_yaml::from_slice::<Value>(data)
        .ok()
        .and_then(|doc| doc.get("proxies").and_then(Value::as_sequence).cloned())
        .or_else(|| super::node_uri::parse_link_list(data).ok())
        .ok_or("订阅不是有效的 Clash YAML 或节点分享链接列表")?;
    if nodes.is_empty() || nodes.len() > 2000 {
        return Err("订阅节点为空或数量过多".into());
    }
    let mut seen = HashSet::new();
    let mut clean = Vec::with_capacity(nodes.len());
    for mut node in nodes {
        let Some(raw_name) = node_name(&node).map(str::to_owned) else { continue };
        let kind = node_protocol(&node);
        if !valid_name(&raw_name) || kind.is_empty() || is_info_placeholder(&raw_name) {
            continue;
        }
        // Deduplicate gracefully if a subscription contains duplicate names
        let mut final_name = raw_name.clone();
        let mut suffix = 2usize;
        while !seen.insert(final_name.clone()) {
            final_name = format!("{raw_name} ({suffix})");
            suffix += 1;
        }
        if final_name != raw_name {
            if let Some(m) = node.as_mapping_mut() {
                m.insert(Value::String("name".into()), Value::String(final_name));
            }
        }
        clean.push(node);
    }
    if clean.is_empty() {
        return Err("订阅中没有有效节点".into());
    }
    Ok(clean)
}

pub struct FetchedSubscription {
    pub proxies: Vec<Value>,
    pub sub_info: Option<SubscriptionUserInfo>,
}

/// Parse standard Clash / FlClash `subscription-userinfo: upload=..; download=..; total=..; expire=..` header.
pub fn parse_subscription_userinfo(headers_text: &str) -> Option<SubscriptionUserInfo> {
    let mut found_val: Option<&str> = None;
    for line in headers_text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("subscription-userinfo") {
                found_val = Some(v.trim());
            }
        }
    }
    let raw = found_val?;
    let mut info = SubscriptionUserInfo::default();
    let mut any = false;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val_str = v.trim();
            // Some airports send float or integer seconds/bytes
            let parsed_u64 = val_str.parse::<u64>().ok().or_else(|| val_str.parse::<f64>().ok().filter(|f| *f >= 0.0).map(|f| f as u64));
            if let Some(num) = parsed_u64 {
                match key.as_str() {
                    "upload" => { info.upload = num; any = true; }
                    "download" => { info.download = num; any = true; }
                    "total" => { info.total = num; any = true; }
                    "expire" if num > 0 => { info.expire = Some(num); any = true; }
                    _ => {}
                }
            }
        }
    }
    if any { Some(info) } else { None }
}

/// Download subscription via Android `HttpURLConnection` bridge on Android, or system `curl` on desktop.
pub fn fetch_subscription_once(raw_url: &str, proxy_port: Option<u16>, custom_ua: Option<&str>) -> Result<FetchedSubscription, String> {
    let parsed = url::Url::parse(raw_url.trim()).map_err(|_| "订阅地址无效")?;
    if !["http", "https"].contains(&parsed.scheme()) || parsed.host_str().is_none() {
        return Err("订阅地址必须以 http:// 或 https:// 开头".into());
    }
    let ua_clean = custom_ua
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .unwrap_or("FlClash/0.8.80 clash-verge/v2.2.3 mihomo/1.19");

    #[cfg(target_os = "android")]
    {
        let (status, headers_text, body) = crate::android_bridge::http_get(
            parsed.as_str(),
            proxy_port,
            Some(ua_clean),
            8000,
            15000,
            MAX_DOWNLOAD as usize,
        )?;
        if !(200..300).contains(&status) {
            return Err(format!("订阅下载失败 (HTTP {status})"));
        }
        let proxies = parse_subscription(&body)?;
        let sub_info = parse_subscription_userinfo(&headers_text);
        return Ok(FetchedSubscription { proxies, sub_info });
    }

    #[cfg(not(target_os = "android"))]
    {
        let encoded = parsed.as_str().replace('\\', "\\\\").replace('"', "\\\"");
        let ua_encoded = ua_clean.replace('\\', "\\\\").replace('"', "\\\"");

        #[cfg(windows)]
        let curl = {
            let system = std::env::var_os("SystemRoot").ok_or("无法启动订阅下载")?;
            Path::new(&system).join("System32").join("curl.exe")
        };
        #[cfg(not(windows))]
        let curl = std::path::PathBuf::from("/usr/bin/curl");

        let hdr_path = std::env::temp_dir().join(format!("hopway-sub-hdr-{}.txt", uuid::Uuid::new_v4().simple()));
        let mut args = vec![
            "--silent".to_string(),
            "--fail".to_string(),
            "--location".to_string(),
            "--proto".to_string(),
            "=http,https".to_string(),
            "--proto-redir".to_string(),
            "=http,https".to_string(),
            "--connect-timeout".to_string(),
            "8".to_string(),
            "--max-time".to_string(),
            "15".to_string(),
            "--max-filesize".to_string(),
            MAX_DOWNLOAD.to_string(),
            "--dump-header".to_string(),
            hdr_path.to_string_lossy().to_string(),
            "--config".to_string(),
            "-".to_string(),
        ];
        if let Some(port) = proxy_port {
            args.push("--proxy".to_string());
            args.push(format!("http://127.0.0.1:{port}"));
        } else {
            args.push("--noproxy".to_string());
            args.push("*".to_string());
        }
        let mut cmd = Command::new(curl);
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn().map_err(|_| "无法启动订阅下载")?;
        let input = format!("url = \"{encoded}\"\nuser-agent = \"{ua_encoded}\"\n");
        if child.stdin.take().ok_or("无法启动订阅下载")?.write_all(input.as_bytes()).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&hdr_path);
            return Err("订阅下载失败".into());
        }
        let mut body = Vec::new();
        let res = child.stdout.take().ok_or("无法读取订阅")?.take(MAX_DOWNLOAD + 1).read_to_end(&mut body);
        if res.is_err() || body.len() as u64 > MAX_DOWNLOAD {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&hdr_path);
            return Err("订阅下载失败或内容过大".into());
        }
        let status = child.wait().map_err(|_| "订阅下载失败")?;
        let headers_text = fs::read_to_string(&hdr_path).unwrap_or_default();
        let _ = fs::remove_file(&hdr_path);
        if !status.success() {
            return Err("订阅下载失败，请检查地址和网络".into());
        }
        let proxies = parse_subscription(&body)?;
        let sub_info = parse_subscription_userinfo(&headers_text);
        Ok(FetchedSubscription { proxies, sub_info })
    }
}

/// FlClash-style smart subscription fetch: tries preferred route (direct or proxy),
/// and automatically falls back to the alternate route when Mihomo's daily port is available.
pub fn fetch_subscription_smart(
    raw_url: &str,
    prefer_proxy: bool,
    daily_port: Option<u16>,
    custom_ua: Option<&str>,
) -> Result<FetchedSubscription, String> {
    let first_proxy = if prefer_proxy { daily_port } else { None };
    match fetch_subscription_once(raw_url, first_proxy, custom_ua) {
        Ok(res) => Ok(res),
        Err(first_err) => {
            let alt_proxy = if prefer_proxy { None } else { daily_port };
            if alt_proxy != first_proxy {
                fetch_subscription_once(raw_url, alt_proxy, custom_ua).map_err(|_| first_err)
            } else {
                Err(first_err)
            }
        }
    }
}

/// Build one custom proxy node from either raw URI/quad/YAML or SOCKS5/HTTP form fields.
pub fn build_custom_proxy(input: &CustomProxyInput, existing: Option<&Value>) -> Result<(String, Value), String> {
    let name = input.name.trim();
    if !valid_name(name) {
        return Err("请填写有效的节点名称".into());
    }
    let mut proxy = if !input.raw_config.trim().is_empty() {
        super::node_uri::parse_node(&input.raw_config)?
    } else {
        let server = input.server.trim();
        let port = input.port.unwrap_or(0);
        if server.is_empty() && existing.is_some() {
            // Keep existing proxy mapping if user only renamed the node
            existing.unwrap().clone()
        } else {
            if server.is_empty() || server.len() > 253 || server.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '/' | '\\' | '@')) || port == 0 {
                return Err("请完整填写服务器地址和端口，或粘贴节点链接 / IP:Port:User:Pass".into());
            }
            let proto = match input.protocol.trim().to_ascii_lowercase().as_str() {
                "http" => "http",
                _ => "socks5",
            };
            let mut map = serde_yaml::Mapping::new();
            map.insert(Value::String("type".into()), Value::String(proto.into()));
            map.insert(Value::String("server".into()), Value::String(server.into()));
            map.insert(Value::String("port".into()), Value::Number(port.into()));
            if !input.username.is_empty() {
                map.insert(Value::String("username".into()), Value::String(input.username.clone()));
            } else if let Some(prev_u) = existing.and_then(|v| v.get("username")).cloned() {
                map.insert(Value::String("username".into()), prev_u);
            }
            if !input.password.is_empty() {
                map.insert(Value::String("password".into()), Value::String(input.password.clone()));
            } else if let Some(prev_p) = existing.and_then(|v| v.get("password")).cloned() {
                map.insert(Value::String("password".into()), prev_p);
            }
            if proto == "socks5" {
                map.insert(Value::String("udp".into()), Value::Bool(false));
            }
            Value::Mapping(map)
        }
    };

    if let Some(m) = proxy.as_mapping_mut() {
        m.insert(Value::String("name".into()), Value::String(name.to_owned()));
    }
    Ok((name.to_owned(), proxy))
}

impl HopWayConfig {
    /// Collect all enabled Hop-1 relay nodes with globally unique names.
    pub fn collect_relay_proxies(&self) -> Vec<(String, Value, ProxyItemView)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let multi_sub = self.relay_subscriptions.iter().filter(|s| s.enabled).count() > 1;

        for sub in &self.relay_subscriptions {
            if !sub.enabled { continue; }
            for raw in &sub.proxies {
                let Some(orig_name) = node_name(raw) else { continue };
                let base = if multi_sub { format!("{} · {}", sub.name, orig_name) } else { orig_name.to_owned() };
                let mut uniq = base.clone();
                let mut idx = 2usize;
                while !seen.insert(uniq.clone()) {
                    uniq = format!("{base} #{idx}");
                    idx += 1;
                }
                let mut cloned = raw.clone();
                if let Some(m) = cloned.as_mapping_mut() {
                    m.insert(Value::String("name".into()), Value::String(uniq.clone()));
                }
                let view = ProxyItemView {
                    name: uniq.clone(),
                    protocol: node_protocol(&cloned),
                    region: super::region_from_node_name(&uniq),
                    source_id: sub.id.clone(),
                    source_name: sub.name.clone(),
                    source_kind: "subscription".into(),
                    ref_key: uniq.clone(),
                    starred: self.fallback_pool.contains(&uniq),
                    host_hint: mask_host_hint(&cloned),
                };
                out.push((uniq, cloned, view));
            }
        }

        for item in &self.relay_customs {
            let mut uniq = item.name.clone();
            let mut idx = 2usize;
            while !seen.insert(uniq.clone()) {
                uniq = format!("{} #{idx}", item.name);
                idx += 1;
            }
            let mut cloned = item.proxy.clone();
            if let Some(m) = cloned.as_mapping_mut() {
                m.insert(Value::String("name".into()), Value::String(uniq.clone()));
            }
            let view = ProxyItemView {
                name: uniq.clone(),
                protocol: node_protocol(&cloned),
                region: super::region_from_node_name(&uniq),
                source_id: item.id.clone(),
                source_name: "自建中转".into(),
                source_kind: "custom".into(),
                ref_key: uniq.clone(),
                starred: self.fallback_pool.contains(&uniq),
                host_hint: mask_host_hint(&cloned),
            };
            out.push((uniq, cloned, view));
        }

        out
    }

    /// Collect all Hop-2 exit candidates (custom static exits + optional exit subscriptions).
    pub fn collect_exit_candidates(&self) -> Vec<(String, Value, ProxyItemView)> {
        let mut out = Vec::new();
        for item in &self.exit_customs {
            let ref_key = format!("custom:{}", item.id);
            let view = ProxyItemView {
                name: item.name.clone(),
                protocol: node_protocol(&item.proxy),
                region: super::region_from_node_name(&item.name),
                source_id: item.id.clone(),
                source_name: "静态/自定义出口".into(),
                source_kind: "custom".into(),
                ref_key: ref_key.clone(),
                starred: false,
                host_hint: mask_host_hint(&item.proxy),
            };
            out.push((ref_key, item.proxy.clone(), view));
        }
        for sub in &self.exit_subscriptions {
            if !sub.enabled { continue; }
            for raw in &sub.proxies {
                let Some(n) = node_name(raw) else { continue };
                let ref_key = format!("sub:{}::{}", sub.id, n);
                let view = ProxyItemView {
                    name: n.to_owned(),
                    protocol: node_protocol(raw),
                    region: super::region_from_node_name(n),
                    source_id: sub.id.clone(),
                    source_name: sub.name.clone(),
                    source_kind: "subscription".into(),
                    ref_key: ref_key.clone(),
                    starred: false,
                    host_hint: mask_host_hint(raw),
                };
                out.push((ref_key, raw.clone(), view));
            }
        }
        out
    }

    /// Resolve the active Hop-2 exit node (or fallback to first available exit if none selected).
    pub fn resolve_active_exit(&self) -> Option<(String, Value, ProxyItemView)> {
        let all = self.collect_exit_candidates();
        if let Some(ref_key) = &self.active_exit_ref {
            if let Some(found) = all.iter().find(|(k, _, _)| k == ref_key) {
                return Some(found.clone());
            }
        }
        all.into_iter().next()
    }

    /// Resolve effective pinned egress IP: explicit manual pin takes precedence,
    /// otherwise auto-extract IP literal from the active exit node's `server` field.
    pub fn effective_pinned_ip(&self) -> Option<String> {
        if let Some(manual) = self.pinned_exit_ip.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if manual.parse::<IpAddr>().is_ok() {
                return Some(manual.to_owned());
            }
        }
        let (_, proxy, _) = self.resolve_active_exit()?;
        let server = node_server(&proxy)?;
        server.parse::<IpAddr>().ok().map(|ip| ip.to_string())
    }

    pub fn upsert_subscription_ex(
        &mut self,
        hop: &str,
        id: Option<String>,
        name: String,
        url: String,
        proxies: Vec<Value>,
        source_kind: Option<String>,
        auto_update_hours: Option<u32>,
        use_proxy: Option<bool>,
        user_agent: Option<String>,
        sub_info: Option<SubscriptionUserInfo>,
    ) -> Result<String, String> {
        let name = name.trim().to_owned();
        if !valid_name(&name) {
            return Err("请填写有效的订阅名称".into());
        }
        let list = match hop {
            "relay" => &mut self.relay_subscriptions,
            "exit" => &mut self.exit_subscriptions,
            _ => return Err("订阅类型无效".into()),
        };
        let now = now_unix();
        if let Some(existing_id) = id {
            let sub = list.iter_mut().find(|s| s.id == existing_id).ok_or("订阅不存在")?;
            sub.name = name;
            if !url.trim().is_empty() {
                sub.url = url.trim().to_owned();
                sub.source_kind = "url".into();
            } else if let Some(sk) = source_kind {
                sub.source_kind = sk;
            }
            if let Some(hrs) = auto_update_hours {
                sub.auto_update_hours = hrs;
            }
            if let Some(up) = use_proxy {
                sub.use_proxy = up;
            }
            if let Some(ua) = user_agent {
                let clean = ua.trim().to_owned();
                sub.user_agent = if clean.is_empty() { None } else { Some(clean) };
            }
            if sub_info.is_some() {
                sub.sub_info = sub_info;
            }
            if !proxies.is_empty() {
                sub.proxies = proxies;
                sub.updated_at = now;
            }
            Ok(existing_id)
        } else {
            if list.len() >= 20 {
                return Err("最多添加 20 个订阅".into());
            }
            let new_id = new_id(if hop == "relay" { "rsub" } else { "esub" });
            let sk = source_kind.unwrap_or_else(|| if url.trim().is_empty() { "file".into() } else { "url".into() });
            let hrs = auto_update_hours.unwrap_or(if sk == "url" { 24 } else { 0 });
            let ua_clean = user_agent.and_then(|u| {
                let t = u.trim().to_owned();
                if t.is_empty() { None } else { Some(t) }
            });
            list.push(SubscriptionEntry {
                id: new_id.clone(),
                name,
                url: url.trim().to_owned(),
                proxies,
                updated_at: now,
                enabled: true,
                source_kind: sk,
                auto_update_hours: hrs,
                use_proxy: use_proxy.unwrap_or(false),
                user_agent: ua_clean,
                sub_info,
            });
            // Auto-select first relay/exit if none selected yet
            if hop == "relay" && self.active_relay.is_none() {
                if let Some((first_name, _, _)) = self.collect_relay_proxies().first() {
                    self.active_relay = Some(first_name.clone());
                }
            }
            if hop == "exit" && self.active_exit_ref.is_none() {
                if let Some((first_ref, _, _)) = self.collect_exit_candidates().first() {
                    self.active_exit_ref = Some(first_ref.clone());
                }
            }
            Ok(new_id)
        }
    }

    #[allow(dead_code)]
    pub fn upsert_subscription(&mut self, hop: &str, id: Option<String>, name: String, url: String, proxies: Vec<Value>) -> Result<String, String> {
        self.upsert_subscription_ex(hop, id, name, url, proxies, None, None, None, None, None)
    }

    pub fn toggle_subscription_enabled(&mut self, hop: &str, id: &str, enabled: bool) -> Result<(), String> {
        let list = match hop {
            "relay" => &mut self.relay_subscriptions,
            "exit" => &mut self.exit_subscriptions,
            _ => return Err("订阅类型无效".into()),
        };
        let sub = list.iter_mut().find(|s| s.id == id).ok_or("订阅不存在")?;
        sub.enabled = enabled;
        self.reconcile_selections();
        Ok(())
    }

    pub fn remove_subscription(&mut self, hop: &str, id: &str) -> Result<(), String> {
        let list = match hop {
            "relay" => &mut self.relay_subscriptions,
            "exit" => &mut self.exit_subscriptions,
            _ => return Err("订阅类型无效".into()),
        };
        let before = list.len();
        list.retain(|s| s.id != id);
        if list.len() == before {
            return Err("订阅不存在".into());
        }
        self.reconcile_selections();
        Ok(())
    }

    pub fn upsert_custom_proxy(&mut self, input: &CustomProxyInput) -> Result<String, String> {
        let list = match input.hop.as_str() {
            "relay" => &mut self.relay_customs,
            "exit" => &mut self.exit_customs,
            _ => return Err("节点位置无效".into()),
        };
        let existing_val = input.id.as_deref().and_then(|id| list.iter().find(|c| c.id == id)).map(|c| c.proxy.clone());
        let (name, proxy) = build_custom_proxy(input, existing_val.as_ref())?;
        let now = now_unix();
        let entry_id = if let Some(id) = input.id.clone() {
            let item = list.iter_mut().find(|c| c.id == id).ok_or("节点不存在")?;
            item.name = name;
            item.proxy = proxy;
            item.updated_at = now;
            id
        } else {
            let id = new_id(if input.hop == "relay" { "rnode" } else { "enode" });
            list.push(CustomProxyEntry { id: id.clone(), name, proxy, updated_at: now });
            id
        };
        if input.hop == "exit" && self.active_exit_ref.is_none() {
            self.active_exit_ref = Some(format!("custom:{entry_id}"));
        }
        if input.hop == "relay" && self.active_relay.is_none() {
            if let Some((first, _, _)) = self.collect_relay_proxies().first() {
                self.active_relay = Some(first.clone());
            }
        }
        Ok(entry_id)
    }

    pub fn remove_custom_proxy(&mut self, hop: &str, id: &str) -> Result<(), String> {
        let list = match hop {
            "relay" => &mut self.relay_customs,
            "exit" => &mut self.exit_customs,
            _ => return Err("节点位置无效".into()),
        };
        let before = list.len();
        list.retain(|c| c.id != id);
        if list.len() == before {
            return Err("节点不存在".into());
        }
        self.reconcile_selections();
        Ok(())
    }

    pub fn reconcile_selections(&mut self) {
        let relays = self.collect_relay_proxies();
        let relay_names: HashSet<&str> = relays.iter().map(|(n, _, _)| n.as_str()).collect();
        if let Some(cur) = &self.active_relay {
            if !relay_names.contains(cur.as_str()) {
                self.active_relay = relays.first().map(|(n, _, _)| n.clone());
            }
        } else {
            self.active_relay = relays.first().map(|(n, _, _)| n.clone());
        }
        self.fallback_pool.retain(|n| relay_names.contains(n.as_str()));
        self.relay_good.retain(|n| relay_names.contains(n.as_str()));

        let exits = self.collect_exit_candidates();
        if let Some(cur) = &self.active_exit_ref {
            if !exits.iter().any(|(k, _, _)| k == cur) {
                self.active_exit_ref = exits.first().map(|(k, _, _)| k.clone());
            }
        } else {
            self.active_exit_ref = exits.first().map(|(k, _, _)| k.clone());
        }
    }

    pub fn to_view(&self) -> StoreView {
        let relay_nodes: Vec<ProxyItemView> = self.collect_relay_proxies().into_iter().map(|(_, _, v)| v).collect();
        let exit_nodes: Vec<ProxyItemView> = self.collect_exit_candidates().into_iter().map(|(_, _, v)| v).collect();
        let active_exit = self.resolve_active_exit();
        StoreView {
            relay_subscriptions: self.relay_subscriptions.iter().map(|s| SubscriptionSummary {
                id: s.id.clone(),
                name: s.name.clone(),
                node_count: s.proxies.len(),
                updated_at: s.updated_at,
                enabled: s.enabled,
                url_hint: if s.url.trim().is_empty() {
                    if s.source_kind == "text" { "文本 / 剪贴板导入".into() } else { "本地文件导入".into() }
                } else {
                    mask_url(&s.url)
                },
                source_kind: s.source_kind.clone(),
                auto_update_hours: s.auto_update_hours,
                use_proxy: s.use_proxy,
                user_agent: s.user_agent.clone(),
                sub_info: s.sub_info.clone(),
            }).collect(),
            relay_nodes,
            active_relay: self.active_relay.clone(),
            fallback_enabled: self.fallback_enabled,
            auto_refresh_on_fail: self.auto_refresh_on_fail,
            fallback_pool: self.fallback_pool.clone(),

            exit_subscriptions: self.exit_subscriptions.iter().map(|s| SubscriptionSummary {
                id: s.id.clone(),
                name: s.name.clone(),
                node_count: s.proxies.len(),
                updated_at: s.updated_at,
                enabled: s.enabled,
                url_hint: if s.url.trim().is_empty() {
                    if s.source_kind == "text" { "文本 / 剪贴板导入".into() } else { "本地文件导入".into() }
                } else {
                    mask_url(&s.url)
                },
                source_kind: s.source_kind.clone(),
                auto_update_hours: s.auto_update_hours,
                use_proxy: s.use_proxy,
                user_agent: s.user_agent.clone(),
                sub_info: s.sub_info.clone(),
            }).collect(),
            exit_nodes,
            active_exit_ref: active_exit.as_ref().map(|(k, _, _)| k.clone()),
            active_exit_name: active_exit.as_ref().map(|(_, _, v)| v.name.clone()),
            active_exit_protocol: active_exit.as_ref().map(|(_, _, v)| v.protocol.clone()),
            active_exit_region: active_exit.as_ref().and_then(|(_, _, v)| v.region.clone()),
            effective_pinned_ip: self.effective_pinned_ip(),
            manual_pinned_ip: self.pinned_exit_ip.clone(),

            cage_port: self.cage_port,
            mihomo_cage_port: self.mihomo_cage_port,
            daily_port: self.daily_port,
            controller_port: self.controller_port,
            daily_mode: self.daily_mode.clone(),
            tun_enabled: self.tun_enabled,
            probe_interval_secs: self.probe_interval_secs,
            recovery_threshold: self.recovery_threshold,
            custom_daily_rules: self.custom_daily_rules.clone(),
            core_binary_override: self.core_binary_override.clone(),
            theme: self.theme.clone(),
            auto_start_core: self.auto_start_core,
            start_minimized: self.start_minimized,
            show_widget_on_start: self.show_widget_on_start,
            android_vpn_mode: self.android_vpn_mode.clone(),
            android_ai_packages: self.android_ai_packages.clone(),
            android_bypass_packages: self.android_bypass_packages.clone(),
            auto_check_update: self.auto_check_update,
            update_manifest_url: self.update_manifest_url.clone(),
            caged_apps: self.caged_apps.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_ai_firewall_preferences_do_not_enable_process_protection() {
        let old = serde_json::json!({
            "id": "antigravity", "name": "Antigravity", "kind": "antigravity",
            "exePath": "client.exe", "firewallLocked": true
        });
        let mut app: CagedAppConfig = serde_json::from_value(old).unwrap();
        assert!(app.is_ai_app());
        assert!(!app.supports_firewall_lock());
        assert!(serde_json::to_value(&app).unwrap().get("firewallLocked").is_none());
        app.id = "app-test".into();
        app.kind = "ai_custom".into();
        assert!(!app.supports_firewall_lock());
        app.kind = "custom".into();
        assert!(app.supports_firewall_lock());
    }

    #[test]
    fn both_relay_and_exit_subscriptions_are_editable_and_never_leak_secrets() {
        let mut cfg = HopWayConfig::default();
        let relay_nodes = parse_subscription(b"proxies:\n  - {name: 'HK-01', type: vless, server: r.example.com, port: 443, uuid: secret-uuid}\n").unwrap();
        cfg.upsert_subscription("relay", None, "良心云".into(), "https://sub.example.com/token=SECRET123".into(), relay_nodes).unwrap();

        let exit_input = CustomProxyInput {
            id: None,
            hop: "exit".into(),
            name: "LinkStatic 东京".into(),
            raw_config: "203.0.113.10:10808:myuser:SUPERSECRET".into(),
            protocol: String::new(),
            server: String::new(),
            port: None,
            username: String::new(),
            password: String::new(),
        };
        cfg.upsert_custom_proxy(&exit_input).unwrap();

        let view = cfg.to_view();
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("SECRET123"));
        assert!(!json.contains("SUPERSECRET"));
        assert!(!json.contains("secret-uuid"));
        assert_eq!(view.effective_pinned_ip.as_deref(), Some("203.0.113.10"));
        assert_eq!(view.active_relay.as_deref(), Some("HK-01"));
    }

    #[test]
    fn parses_flclash_subscription_userinfo_header() {
        let hdr = "HTTP/2 200\r\ncontent-type: text/yaml\r\nSubscription-Userinfo: upload=1073741824; download=2147483648; total=107374182400; expire=1797206400\r\n";
        let info = parse_subscription_userinfo(hdr).expect("parsed userinfo");
        assert_eq!(info.upload, 1073741824);
        assert_eq!(info.download, 2147483648);
        assert_eq!(info.total, 107374182400);
        assert_eq!(info.expire, Some(1797206400));
    }

    #[test]
    fn portable_seed_roundtrips_once_without_overwriting_subsequent_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle_dir = tmp.path().join("bundle");
        let data_dir = tmp.path().join("appdata");
        let cfg_path = data_dir.join("hopway-v2.dat");
        let seed_path = bundle_dir.join("config").join("hopway-seed.dat");

        let mut src = HopWayConfig::default();
        let relay_nodes = parse_subscription(b"proxies:\n  - {name: 'HK-01', type: vless, server: r.example.com, port: 443, uuid: u1}\n").unwrap();
        src.upsert_subscription("relay", None, "RelaySub".into(), "https://sub.example.com/a".into(), relay_nodes).unwrap();
        src.upsert_custom_proxy(&CustomProxyInput {
            id: None,
            hop: "exit".into(),
            name: "TokyoStatic".into(),
            raw_config: "198.51.100.7:10808:u:p".into(),
            protocol: String::new(),
            server: String::new(),
            port: None,
            username: String::new(),
            password: String::new(),
        }).unwrap();
        src.tun_enabled = true;
        src.core_binary_override = Some("C:\\nonexistent\\verge-mihomo.exe".into());

        export_portable_seed(&src, &seed_path).unwrap();
        let raw_seed = fs::read(&seed_path).unwrap();
        assert!(&raw_seed[..4] == b"HWP1");
        assert!(!String::from_utf8_lossy(&raw_seed).contains("sub.example.com"));

        // First launch on target machine imports seed into OS-encrypted hopway-v2.dat
        assert!(seed_bundled_config_from_dir(&bundle_dir, &data_dir, &cfg_path));
        let mut loaded = load(&cfg_path).unwrap();
        assert_eq!(loaded.active_relay.as_deref(), Some("HK-01"));
        assert_eq!(loaded.effective_pinned_ip().as_deref(), Some("198.51.100.7"));
        assert!(loaded.tun_enabled);
        assert!(loaded.core_binary_override.is_none());

        // Subsequent user edit on target machine must NOT be overwritten by same seed
        loaded.daily_mode = "global".into();
        save(&cfg_path, &loaded).unwrap();
        assert!(!seed_bundled_config_from_dir(&bundle_dir, &data_dir, &cfg_path));
        assert_eq!(load(&cfg_path).unwrap().daily_mode, "global");
    }
}
