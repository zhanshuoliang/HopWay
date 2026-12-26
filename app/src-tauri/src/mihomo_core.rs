//! Independent Mihomo (Clash.Meta) core lifecycle, clean dual-listener config generator,
//! local REST API controller, and official binary / MRS geodata downloader.
//!
//! Operates strictly inside HopWay's own `app_data_dir()` and never reads or modifies
//! any Clash Verge configuration files.
use crate::store::{HopWayConfig, node_protocol};
use http_body_util::{BodyExt, Full};
use hyper::{body::Bytes, Method, Request};
use hyper_util::rt::TokioIo;
use serde::Serialize;
use serde_yaml::{Mapping, Value};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Duration,
};
use tokio::net::TcpStream;

pub const GROUP_RELAY: &str = "HopWay-Relay";
pub const GROUP_RELAY_SELECT: &str = "HopWay-Relay-Select";
pub const GROUP_RELAY_AUTO: &str = "HopWay-Relay-Auto";
pub const GROUP_STATIC: &str = "HopWay-Static";
pub const GROUP_DAILY: &str = "HopWay-Daily";
pub const EXIT_NODE_NAME: &str = "HopWay-Exit-Node";

const CHINA_P2P_DIRECT_DOMAINS: &[&str] = &[
    "oray.com",
    "oray.net",
    "oray.cn",
    "orayimg.com",
    "sunlogin.com",
    "todesk.com",
    "kuaige.cloud",
    "kgiot.cc",
    // Huawei Developer / AppGallery Connect (AGC) / HarmonyOS / Huawei Cloud:
    // Upstream `geosite-cn` omits `developer.huawei.com` (`@!cn`), which otherwise forces DNS through
    // overseas DoH (stalling when relays hiccup, issuing Fake-IPs, or misrouting OAuth to `id5` regionCode=jp).
    "huawei.com",
    "hicloud.com",
    "huaweicloud.com",
    "myhuaweicloud.com",
    "myhuaweicloud.cn",
    "myhwclouds.com",
    "dbankcdn.com",
    "dbankcloud.cn",
    "dbankcloud.com",
    "dbankedge.cn",
    "hc-cdn.com",
    "hc-cdn.cn",
    "vmall.com",
    "harmonyos.com",
];

const CHINA_DIRECT_PROCESSES: &[&str] = &[
    "SunloginClient.exe",
    "SunloginService.exe",
    "OrayRemoteService.exe",
    "SunloginClient",
    "SunloginService",
    "ToDesk.exe",
    "ToDesk_Service.exe",
    "ToDesk",
    "ipc_webrtc_receiver.exe",
    "ipc_webrtc_receiver",
];

/// Built-in AI Cage desktop & CLI processes pinned to `HopWay-Static` (with UDP blocked) inside Mihomo,
/// providing zero-firewall kernel-level protection even if a child process ignores `HTTP_PROXY`
/// or the user launches the client directly from the desktop / terminal.
const AI_CAGE_PROCESSES: &[&str] = &[
    "Antigravity.exe",
    "language_server.exe",
    "claude.exe",
    "cowork-svc.exe",
    "Codex.exe",
    "codex.exe",
    "Devin.exe",
    "devin.exe",
    "Orca.exe",
    "orca.exe",
    "Antigravity",
    "language_server",
    "Claude",
    "claude",
    "Codex",
    "codex",
    "Devin",
    "devin",
    "Orca",
    "orca",
];

/// Core AI web, API, and clean-IP inspection domains that must NEVER degrade to 1st-hop airport
/// relays (e.g. Hong Kong datacenter IPs) when a static exit is configured—protecting regular
/// browsers (Chrome/Edge) and external Node/Python CLIs (`claude-code`, `gemini-cli`, `aider`) alike.
const AI_STATIC_LOCKED_DOMAINS: &[&str] = &[
    "claude.ai",
    "anthropic.com",
    "claudeusercontent.com",
    "chatgpt.com",
    "openai.com",
    "oaistatic.com",
    "oaiusercontent.com",
    "sora.com",
    "gemini.google.com",
    "aistudio.google.com",
    "makersuite.google.com",
    "notebooklm.google.com",
    "jules.google.com",
    "generativelanguage.googleapis.com",
    "alkalimakersuite-pa.clients6.google.com",
    "devin.ai",
    "cognition.ai",
    "cursor.com",
    "cursor.sh",
    "perplexity.ai",
    "grok.com",
    "x.ai",
    "poe.com",
    "ip.net.coffee",
    "ping0.cc",
    "ippure.com",
];

/// Social media platforms (Meta / Instagram / Threads) that aggressively rate-limit (HTTP 429)
/// commercial static ISP subnets. In `rule` mode, route them via `HopWay-Relay` so daily social
/// browsing works smoothly without polluting the dedicated AI static exit IP.
const SOCIAL_RELAY_DOMAINS: &[&str] = &[
    "instagram.com",
    "cdninstagram.com",
    "threads.net",
    "threads.com",
    "facebook.com",
    "fbcdn.net",
    "fbsbx.com",
    "meta.com",
];

/// Generic OS shells & language runtimes that must NEVER be pinned globally by `PROCESS-NAME`
/// even if a user creates a custom AI Cage launcher entry pointing at a terminal/interpreter.
const GENERIC_SYSTEM_PROCESSES: &[&str] = &[
    "cmd.exe", "powershell.exe", "pwsh.exe", "wt.exe", "conhost.exe", "explorer.exe",
    "node.exe", "python.exe", "python3.exe", "pythonw.exe", "java.exe", "javaw.exe",
    "curl.exe", "git.exe", "ssh.exe", "bash.exe", "wsl.exe",
    "bash", "zsh", "sh", "fish", "node", "python", "python3", "ruby", "perl",
    "curl", "git", "ssh", "osascript", "Terminal", "iTerm2",
];

fn direct_subscription_hosts(cfg: &HopWayConfig) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for sub in cfg.relay_subscriptions.iter().chain(cfg.exit_subscriptions.iter()) {
        if !sub.enabled || sub.use_proxy || sub.url.trim().is_empty() {
            continue;
        }
        let Ok(parsed) = url::Url::parse(sub.url.trim()) else { continue };
        let Some(host) = parsed.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase()) else {
            continue;
        };
        if host.is_empty() || host == "localhost" || host == "127.0.0.1" || host.contains(',') {
            continue;
        }
        if AI_STATIC_LOCKED_DOMAINS.iter().any(|d| host == *d || host.ends_with(&format!(".{d}"))) {
            continue;
        }
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts
}

fn collect_ai_cage_process_names(cfg: &HopWayConfig) -> Vec<String> {
    let mut out: Vec<String> = AI_CAGE_PROCESSES.iter().map(|s| (*s).to_owned()).collect();
    for app in cfg.caged_apps.iter().filter(|a| a.is_ai_app()) {
        let raw = app.exe_path.trim().trim_matches('"');
        if raw.is_empty() {
            continue;
        }
        let leaf = raw.rsplit(['\\', '/']).find(|seg| !seg.is_empty()).unwrap_or("");
        let proc_name = leaf.strip_suffix(".app").or_else(|| leaf.strip_suffix(".APP")).unwrap_or(leaf);
        if proc_name.is_empty() || proc_name.contains('%') || proc_name.contains('$') || proc_name.contains(',') {
            continue;
        }
        if GENERIC_SYSTEM_PROCESSES.iter().any(|g| g.eq_ignore_ascii_case(proc_name)) {
            continue;
        }
        if !out.iter().any(|existing| existing == proc_name) {
            out.push(proc_name.to_owned());
        }
    }
    out
}

const MRS_FILES: &[(&str, &[&str])] = &[
    (
        "geosite-private.mrs",
        &[
            "https://cdn.jsdelivr.net/gh/MetaCubeX/meta-rules-dat@meta/geo/geosite/private.mrs",
            "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/private.mrs",
        ],
    ),
    (
        "geosite-cn.mrs",
        &[
            "https://cdn.jsdelivr.net/gh/MetaCubeX/meta-rules-dat@meta/geo/geosite/cn.mrs",
            "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geosite/cn.mrs",
        ],
    ),
    (
        "geoip-cn.mrs",
        &[
            "https://cdn.jsdelivr.net/gh/MetaCubeX/meta-rules-dat@meta/geo/geoip/cn.mrs",
            "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/meta/geo/geoip/cn.mrs",
        ],
    ),
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreStatus {
    pub running: bool,
    pub binary_path: Option<String>,
    pub binary_source: String,
    pub geodata_ready: bool,
    pub geodata_files: Vec<String>,
    pub controller_port: u16,
    pub daily_port: u16,
    pub mihomo_cage_port: u16,
    pub last_error: Option<String>,
    pub config_ready: bool,
}

pub struct MihomoManager {
    child: Mutex<Option<Child>>,
    secret: Mutex<String>,
    controller_port: Mutex<u16>,
    last_error: Mutex<Option<String>>,
    runtime_config_path: Mutex<Option<PathBuf>>,
    static_gate_open: AtomicBool,
}

impl Default for MihomoManager {
    fn default() -> Self {
        Self {
            child: Mutex::new(None),
            secret: Mutex::new(uuid::Uuid::new_v4().simple().to_string()),
            controller_port: Mutex::new(19097),
            last_error: Mutex::new(None),
            runtime_config_path: Mutex::new(None),
            static_gate_open: AtomicBool::new(false),
        }
    }
}

fn k(s: &str) -> Value { Value::String(s.to_owned()) }
fn vs(s: &str) -> Value { Value::String(s.to_owned()) }

fn hide_cmd(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

fn curl_binary() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        let system = env::var_os("SystemRoot").ok_or("找不到系统目录")?;
        Ok(Path::new(&system).join("System32").join("curl.exe"))
    }
    #[cfg(not(windows))]
    {
        Ok(PathBuf::from("/usr/bin/curl"))
    }
}

pub fn flush_windows_dns_cache() {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("ipconfig");
        cmd.arg("/flushdns")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_cmd(&mut cmd);
        let _ = cmd.status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/dscacheutil")
            .arg("-flushcache")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .status();
        let _ = Command::new("/usr/bin/killall")
            .args(["-HUP", "mDNSResponder"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .status();
    }
}

pub fn core_dir(app_data_dir: &Path) -> PathBuf { app_data_dir.join("core") }
pub fn geodata_dir(app_data_dir: &Path) -> PathBuf { app_data_dir.join("geodata") }
pub fn runtime_dir(app_data_dir: &Path) -> PathBuf { app_data_dir.join("runtime") }

/// Discover a usable `mihomo` binary without touching any third-party config files.
pub fn find_core_binary(app_data_dir: &Path, override_path: Option<&str>) -> Option<(PathBuf, String)> {
    #[cfg(target_os = "android")]
    {
        if let Some(lib_dir) = crate::android_bridge::native_library_dir() {
            let p = lib_dir.join("libmihomo.so");
            if p.is_file() {
                return Some((p, "HopWay Android 内置内核 (Mihomo)".into()));
            }
        }
    }
    if let Some(ov) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(ov);
        if p.is_file() {
            return Some((p, "自定义内核".into()));
        }
    }
    #[cfg(windows)]
    let bin_name = "mihomo.exe";
    #[cfg(not(windows))]
    let bin_name = "mihomo";

    let managed = core_dir(app_data_dir).join(bin_name);
    if managed.is_file() {
        return Some((managed, "HopWay 独立内置内核".into()));
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            for rel in [bin_name, &format!("core/{bin_name}")] {
                let p = parent.join(rel);
                if p.is_file() {
                    return Some((p, "随程序附带内核".into()));
                }
            }
        }
    }
    #[cfg(windows)]
    for env_key in ["ProgramFiles", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(env_key) {
            let p = PathBuf::from(root).join("Clash Verge").join("verge-mihomo.exe");
            if p.is_file() {
                return Some((p, "复用本机 mihomo 二进制（独立运行）".into()));
            }
        }
    }
    #[cfg(target_os = "macos")]
    for candidate in [
        "/Applications/Clash Verge.app/Contents/MacOS/verge-mihomo",
        "/opt/homebrew/bin/mihomo",
        "/usr/local/bin/mihomo",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some((p, "复用本机 mihomo 二进制（独立运行）".into()));
        }
    }
    None
}

/// If portable `geodata/*.mrs` files sit next to `HopWay.exe`, copy any missing ones into `app_data_dir/geodata`
/// so a fresh offline/Mainland machine works out-of-the-box with zero GitHub downloads.
pub fn seed_bundled_geodata(app_data_dir: &Path) {
    let Ok(exe) = env::current_exe() else { return };
    let Some(parent) = exe.parent() else { return };
    let src_dir = parent.join("geodata");
    if !src_dir.is_dir() {
        return;
    }
    let dst_dir = geodata_dir(app_data_dir);
    for (name, _) in MRS_FILES {
        let dst = dst_dir.join(name);
        let src = src_dir.join(name);
        if !dst.is_file() && src.is_file() {
            let _ = fs::create_dir_all(&dst_dir);
            let _ = fs::copy(&src, &dst);
        }
    }
}

pub fn geodata_status(app_data_dir: &Path) -> (bool, Vec<String>) {
    seed_bundled_geodata(app_data_dir);
    let dir = geodata_dir(app_data_dir);
    let mut present = Vec::new();
    for (name, _) in MRS_FILES {
        if dir.join(name).is_file() {
            present.push((*name).to_owned());
        }
    }
    (present.len() == MRS_FILES.len(), present)
}

/// Generate a complete, leak-hardened, dual-listener Mihomo configuration YAML.
pub fn generate_config_yaml(cfg: &HopWayConfig, app_data_dir: &Path, secret: &str) -> Result<String, String> {
    generate_config_yaml_ext(cfg, app_data_dir, secret, None)
}

pub fn generate_config_yaml_ext(
    cfg: &HopWayConfig,
    app_data_dir: &Path,
    secret: &str,
    android_tun_fd: Option<i32>,
) -> Result<String, String> {
    let relays = cfg.collect_relay_proxies();
    let active_exit = cfg.resolve_active_exit();
    let (mrs_ready, _) = geodata_status(app_data_dir);
    let geo_dir = geodata_dir(app_data_dir);

    let tun_active = if cfg!(target_os = "android") || android_tun_fd.is_some() {
        android_tun_fd.is_some()
    } else {
        cfg.tun_enabled && crate::firewall::is_elevated()
    };

    let mut doc = Mapping::new();
    doc.insert(k("allow-lan"), Value::Bool(false));
    doc.insert(k("bind-address"), vs("127.0.0.1"));
    doc.insert(k("mode"), vs("rule"));
    doc.insert(k("log-level"), vs("warning"));
    // Enable top-level IPv6 on the TUN interface when TUN is active so Meta captures IPv6 routes
    // and IPv6 :53 DNS (preventing physical NIC IPv6 DNS / STUN bypass), while keeping `dns.ipv6: false`
    // and rejecting global IPv6 literals below for clean IPv4 Fake-IP routing.
    doc.insert(k("ipv6"), Value::Bool(tun_active));
    doc.insert(k("unified-delay"), Value::Bool(true));
    doc.insert(k("tcp-concurrent"), Value::Bool(true));
    doc.insert(k("keep-alive-idle"), Value::Number(15u64.into()));
    doc.insert(k("keep-alive-interval"), Value::Number(15u64.into()));
    doc.insert(
        k("find-process-mode"),
        vs(if cfg!(target_os = "android") { "off" } else { "strict" }),
    );
    doc.insert(k("external-controller"), vs(&format!("127.0.0.1:{}", cfg.controller_port)));
    doc.insert(k("secret"), vs(secret));

    // Persist selected proxies & Fake-IP mappings in runtime/cache.db across restarts so
    // Codex / Antigravity / browsers never hit stale Fake-IP blackholes after core reload.
    let mut profile = Mapping::new();
    profile.insert(k("store-selected"), Value::Bool(true));
    profile.insert(k("store-fake-ip"), Value::Bool(true));
    doc.insert(k("profile"), Value::Mapping(profile));

    // Dual isolated listeners:
    // 1. Daily port (:7897) — China direct + overseas proxy (replaces Clash Verge)
    // 2. Cage upstream port (:17891) — STRICT static exit only, udp: false
    let mut daily_listener = Mapping::new();
    daily_listener.insert(k("name"), vs("hopway-daily"));
    daily_listener.insert(k("type"), vs("mixed"));
    daily_listener.insert(k("port"), Value::Number(cfg.daily_port.into()));
    daily_listener.insert(k("listen"), vs("127.0.0.1"));
    daily_listener.insert(k("udp"), Value::Bool(true));

    let mut cage_listener = Mapping::new();
    cage_listener.insert(k("name"), vs("hopway-cage-upstream"));
    cage_listener.insert(k("type"), vs("mixed"));
    cage_listener.insert(k("port"), Value::Number(cfg.mihomo_cage_port.into()));
    cage_listener.insert(k("listen"), vs("127.0.0.1"));
    cage_listener.insert(k("udp"), Value::Bool(false));

    doc.insert(
        k("listeners"),
        Value::Sequence(vec![Value::Mapping(daily_listener), Value::Mapping(cage_listener)]),
    );

    let direct_sub_hosts = direct_subscription_hosts(cfg);

    // Leak-proof split DNS:
    // - proxy-server-nameserver resolves relay airport hostnames fast in China
    // - overseas & Net Cage domains resolve via encrypted remote DoH (respect-rules: true)
    // - domestic CN domains & direct subscription URLs resolve locally via 223.5.5.5 / 119.29.29.29
    let mut dns = Mapping::new();
    dns.insert(k("enable"), Value::Bool(true));
    dns.insert(k("ipv6"), Value::Bool(false));
    dns.insert(k("respect-rules"), Value::Bool(true));
    if tun_active {
        dns.insert(k("enhanced-mode"), vs("fake-ip"));
        dns.insert(k("fake-ip-range"), vs("198.18.0.1/16"));
        let mut fake_ip_filter = vec![
            vs("*.lan"),
            vs("*.local"),
            vs("localhost.ptlogin2.qq.com"),
            vs("+.msftconnecttest.com"),
            vs("+.msftncsi.com"),
            vs("time.*.com"),
            vs("ntp.*.com"),
        ];
        for d in CHINA_P2P_DIRECT_DOMAINS {
            fake_ip_filter.push(vs(&format!("+.{d}")));
        }
        for h in &direct_sub_hosts {
            if h.parse::<std::net::IpAddr>().is_err() {
                fake_ip_filter.push(vs(&format!("+.{h}")));
            }
        }
        if mrs_ready {
            fake_ip_filter.push(vs("rule-set:geosite-private"));
            fake_ip_filter.push(vs("rule-set:geosite-cn"));
        }
        dns.insert(k("fake-ip-filter"), Value::Sequence(fake_ip_filter));
    } else {
        dns.insert(k("enhanced-mode"), vs("redir-host"));
    }
    dns.insert(k("default-nameserver"), Value::Sequence(vec![vs("223.5.5.5"), vs("119.29.29.29")]));
    dns.insert(k("proxy-server-nameserver"), Value::Sequence(vec![vs("223.5.5.5"), vs("119.29.29.29")]));
    dns.insert(
        k("nameserver"),
        Value::Sequence(vec![
            vs("https://dns.google/dns-query"),
            vs("https://cloudflare-dns.com/dns-query"),
        ]),
    );
    let mut policy = Mapping::new();
    for d in CHINA_P2P_DIRECT_DOMAINS {
        policy.insert(
            k(&format!("+.{d}")),
            Value::Sequence(vec![vs("223.5.5.5"), vs("119.29.29.29")]),
        );
    }
    for h in &direct_sub_hosts {
        if h.parse::<std::net::IpAddr>().is_err() {
            policy.insert(
                k(&format!("+.{h}")),
                Value::Sequence(vec![vs("223.5.5.5"), vs("119.29.29.29")]),
            );
        }
    }
    if mrs_ready {
        policy.insert(
            k("rule-set:geosite-cn,geosite-private"),
            Value::Sequence(vec![vs("223.5.5.5"), vs("119.29.29.29")]),
        );
    }
    dns.insert(k("nameserver-policy"), Value::Mapping(policy));
    doc.insert(k("dns"), Value::Mapping(dns));

    // Optional Windows TUN virtual NIC mode (captures Antigravity, terminals, Git, Go/Rust apps)
    // Connections through the Gatekeeper use the dedicated static upstream independently of TUN.
    // NOTE: `strict-route` MUST be `false` on Windows so sing-tun does NOT install WFP firewall filters
    // that block native WebRTC/P2P receivers (`ipc_webrtc_receiver.exe`, Sunlogin, ToDesk) from binding
    // directly to the physical NIC via `IP_UNICAST_IF` for low-latency P2P hole-punching.
    if tun_active {
        let mut tun = Mapping::new();
        tun.insert(k("enable"), Value::Bool(true));
        if let Some(fd) = android_tun_fd {
            // Android VpnService owns routing & per-app UID filtering; hand the established tunFd
            // directly to Mihomo using the userspace gVisor stack.
            tun.insert(k("stack"), vs("gvisor"));
            tun.insert(k("file-descriptor"), Value::Number((fd as i64).into()));
            tun.insert(k("auto-route"), Value::Bool(false));
            tun.insert(k("auto-detect-interface"), Value::Bool(false));
            tun.insert(k("mtu"), Value::Number(1500u64.into()));
            tun.insert(k("dns-hijack"), Value::Sequence(vec![vs("any:53"), vs("tcp://any:53")]));
        } else {
            tun.insert(k("stack"), vs("mixed"));
            tun.insert(k("auto-route"), Value::Bool(true));
            tun.insert(k("auto-detect-interface"), Value::Bool(true));
            tun.insert(k("strict-route"), Value::Bool(false));
            tun.insert(k("endpoint-independent-nat"), Value::Bool(true));
            tun.insert(k("mtu"), Value::Number(1500u64.into()));
            tun.insert(
                k("route-exclude-address"),
                Value::Sequence(vec![
                    vs("10.0.0.0/8"),
                    vs("172.16.0.0/12"),
                    vs("192.168.0.0/16"),
                    vs("169.254.0.0/16"),
                    vs("224.0.0.0/4"),
                    vs("255.255.255.255/32"),
                    vs("fc00::/7"),
                    vs("fe80::/10"),
                    vs("ff00::/8"),
                ]),
            );
            tun.insert(k("dns-hijack"), Value::Sequence(vec![vs("any:53"), vs("tcp://any:53")]));
        }
        doc.insert(k("tun"), Value::Mapping(tun));
    }

    // Rule providers (local MRS files for fast offline-safe China direct routing)
    if mrs_ready {
        let mut providers = Mapping::new();
        for (id, file, behavior) in [
            ("geosite-private", "geosite-private.mrs", "domain"),
            ("geosite-cn", "geosite-cn.mrs", "domain"),
            ("geoip-cn", "geoip-cn.mrs", "ipcidr"),
        ] {
            let mut p = Mapping::new();
            p.insert(k("type"), vs("file"));
            p.insert(k("format"), vs("mrs"));
            p.insert(k("behavior"), vs(behavior));
            p.insert(k("path"), vs(&geo_dir.join(file).to_string_lossy()));
            providers.insert(k(id), Value::Mapping(p));
        }
        doc.insert(k("rule-providers"), Value::Mapping(providers));
    }

    // Build proxies list: all Hop-1 relays + Hop-2 exit chained via `dialer-proxy: HopWay-Relay`
    let mut proxies_seq: Vec<Value> = Vec::new();
    let mut relay_names: Vec<String> = Vec::new();
    for (name, mut proxy, _) in relays {
        if let Some(m) = proxy.as_mapping_mut() {
            m.remove(k("dialer-proxy"));
        }
        relay_names.push(name);
        proxies_seq.push(proxy);
    }

    // Place selected active_relay first so cold-start selects it immediately
    if let Some(active) = &cfg.active_relay {
        if let Some(pos) = relay_names.iter().position(|n| n == active) {
            let item = relay_names.remove(pos);
            relay_names.insert(0, item);
        }
    }

    let has_exit = if let Some((_, mut exit_proxy, _)) = active_exit {
        if let Some(m) = exit_proxy.as_mapping_mut() {
            m.insert(k("name"), vs(EXIT_NODE_NAME));
            if !relay_names.is_empty() {
                m.insert(k("dialer-proxy"), vs(GROUP_RELAY));
            } else {
                m.remove(k("dialer-proxy"));
            }
            if matches!(node_protocol(&Value::Mapping(m.clone())).as_str(), "socks5" | "http") {
                m.insert(k("udp"), Value::Bool(false));
            }
        }
        proxies_seq.push(exit_proxy);
        true
    } else {
        false
    };
    doc.insert(k("proxies"), Value::Sequence(proxies_seq));

    // Build Proxy Groups
    let mut groups: Vec<Value> = Vec::new();

    if !relay_names.is_empty() {
        // Manual select group (all relays, zero DIRECT, zero exit node)
        let mut g_select = Mapping::new();
        g_select.insert(k("name"), vs(GROUP_RELAY_SELECT));
        g_select.insert(k("type"), vs("select"));
        g_select.insert(k("proxies"), Value::Sequence(relay_names.iter().map(|n| vs(n)).collect()));
        groups.push(Value::Mapping(g_select));

        // Automatic fallback failover group (starred pool prioritized, active first)
        let mut fallback_members: Vec<String> = if !cfg.fallback_pool.is_empty() {
            cfg.fallback_pool.iter().filter(|n| relay_names.contains(n)).cloned().collect()
        } else {
            Vec::new()
        };
        if fallback_members.is_empty() {
            fallback_members = relay_names.clone();
        }
        if let Some(active) = &cfg.active_relay {
            if relay_names.contains(active) {
                fallback_members.retain(|n| n != active);
                fallback_members.insert(0, active.clone());
            }
        }
        let mut g_auto = Mapping::new();
        g_auto.insert(k("name"), vs(GROUP_RELAY_AUTO));
        g_auto.insert(k("type"), vs("fallback"));
        g_auto.insert(k("url"), vs("https://www.gstatic.com/generate_204"));
        g_auto.insert(k("interval"), Value::Number(30u64.into()));
        g_auto.insert(k("timeout"), Value::Number(3000u64.into()));
        g_auto.insert(k("proxies"), Value::Sequence(fallback_members.iter().map(|n| vs(n)).collect()));
        groups.push(Value::Mapping(g_auto));

        // Top-level Relay selector switching cleanly between manual & auto-failover
        let relay_order = if cfg.fallback_enabled {
            vec![vs(GROUP_RELAY_AUTO), vs(GROUP_RELAY_SELECT)]
        } else {
            vec![vs(GROUP_RELAY_SELECT), vs(GROUP_RELAY_AUTO)]
        };
        let mut g_relay = Mapping::new();
        g_relay.insert(k("name"), vs(GROUP_RELAY));
        g_relay.insert(k("type"), vs("select"));
        g_relay.insert(k("proxies"), Value::Sequence(relay_order));
        groups.push(Value::Mapping(g_relay));
    }

    // Fail-Closed Static Exit Gate — NEVER contains DIRECT!
    // Defaults to `REJECT` on cold start so Android TUN / AI Cage clients cannot leak a single
    // packet until the Watchdog verifies `egress_ip == pinned_exit_ip` and opens the gate via API.
    let mut g_static = Mapping::new();
    g_static.insert(k("name"), vs(GROUP_STATIC));
    g_static.insert(k("type"), vs("select"));
    g_static.insert(
        k("proxies"),
        Value::Sequence(if has_exit {
            vec![vs("REJECT"), vs(EXIT_NODE_NAME)]
        } else {
            vec![vs("REJECT")]
        }),
    );
    groups.push(Value::Mapping(g_static));

    // Daily Proxy Group (only used by daily :7897 port).
    // `fallback` instead of `select`: a dead exit chain (e.g. LinkStatic silently dropping the
    // current airport egress range) auto-degrades to relay-only (`HopWay-Relay`), while an empty
    // relay pool at bootstrap degrades to `DIRECT` so TUN-hijacked subscription fetches work.
    // When relays ARE present, `DIRECT` is intentionally omitted so overseas daily websites never
    // silently leak the user's home ISP IP during an airport hiccup.
    // Net Cage stays fail-closed because IN-PORT rules pin it to GROUP_STATIC above.
    let mut daily_members = Vec::new();
    if has_exit { daily_members.push(vs(GROUP_STATIC)); }
    if !relay_names.is_empty() {
        daily_members.push(vs(GROUP_RELAY));
    } else {
        daily_members.push(vs("DIRECT"));
    }
    let mut g_daily = Mapping::new();
    g_daily.insert(k("name"), vs(GROUP_DAILY));
    g_daily.insert(k("type"), vs("fallback"));
    g_daily.insert(k("url"), vs("https://www.gstatic.com/generate_204"));
    g_daily.insert(k("interval"), Value::Number(15u64.into()));
    g_daily.insert(k("timeout"), Value::Number(5000u64.into()));
    g_daily.insert(k("lazy"), Value::Bool(false));
    g_daily.insert(k("proxies"), Value::Sequence(daily_members));
    groups.push(Value::Mapping(g_daily));

    doc.insert(k("proxy-groups"), Value::Sequence(groups));

    // Rules: Net Cage rules ALWAYS sit at the very top so daily mode never affects Net Cage!
    // `IN-PORT,<mihomo_cage_port>` routes directly to `EXIT_NODE_NAME` so Gatekeeper (:17899,
    // which enforces its own Fail-Closed latch) and Watchdog probes always reach the exit chain
    // even while the kernel `HopWay-Static` gate is held at `REJECT`.
    let mut rules: Vec<Value> = vec![
        vs(&format!("AND,((IN-PORT,{}),(NETWORK,UDP)),REJECT", cfg.mihomo_cage_port)),
        vs(&format!("IN-PORT,{},{}", cfg.mihomo_cage_port, if has_exit { EXIT_NODE_NAME } else { "REJECT" })),
        // Always keep loopback & private LAN local BEFORE AI process pinning so language servers,
        // MCP servers, and local OAuth callbacks never get sent to HopWay-Static.
        vs("IP-CIDR,127.0.0.0/8,DIRECT,no-resolve"),
        vs("IP-CIDR,10.0.0.0/8,DIRECT,no-resolve"),
        vs("IP-CIDR,172.16.0.0/12,DIRECT,no-resolve"),
        vs("IP-CIDR,192.168.0.0/16,DIRECT,no-resolve"),
        vs("IP-CIDR,169.254.0.0/16,DIRECT,no-resolve"),
    ];

    // Process-level direct bypass whitelist (Sunlogin / ToDesk / IPC WebRTC receiver):
    // Placed BEFORE WebRTC/STUN UDP guards, AI rules, and daily_mode branching so their
    // TCP signaling and native WebRTC UDP/STUN/RTP media streams ALWAYS bypass the VPN (even in global mode).
    for proc_name in CHINA_DIRECT_PROCESSES {
        rules.push(vs(&format!("PROCESS-NAME,{proc_name},DIRECT")));
    }

    // Unconditional WebRTC STUN UDP leak guards (placed BEFORE `geoip-cn` / `geosite-cn` so
    // STUN servers like stun.l.google.com:19302 or stun.cloudflare.com:3478 never slip out via
    // China-IP DIRECT rules on either TUN or SOCKS5 :7897).
    rules.push(vs("AND,((NETWORK,UDP),(DOMAIN-KEYWORD,stun)),REJECT"));
    rules.push(vs("AND,((NETWORK,UDP),(DST-PORT,3478-3479)),REJECT"));
    rules.push(vs("AND,((NETWORK,UDP),(DST-PORT,5349)),REJECT"));
    rules.push(vs("AND,((NETWORK,UDP),(DST-PORT,19302-19309)),REJECT"));

    // Under TUN mode, keep IPv6 loopback/LAN local and reject global IPv6 literals so China Mobile
    // IPv6 never leaks or stalls on IPv4-only Hop-2 SOCKS5 exits (forces fast Happy-Eyalls IPv4 fallback).
    if tun_active {
        rules.push(vs("IP-CIDR6,::1/128,DIRECT,no-resolve"));
        rules.push(vs("IP-CIDR6,fc00::/7,DIRECT,no-resolve"));
        rules.push(vs("IP-CIDR6,fe80::/10,DIRECT,no-resolve"));
        rules.push(vs("IP-CIDR6,::/0,REJECT,no-resolve"));
    }

    let android_ai_only = android_tun_fd.is_some() && cfg.android_vpn_mode == "ai_only";
    if android_ai_only {
        // In Android AI-Only Escort mode, VpnService captures ONLY selected AI apps.
        // Skip all China DIRECT / daily rules so 100% of captured traffic stays Fail-Closed on HopWay-Static!
        for h in &direct_sub_hosts {
            if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
                rules.push(vs(&format!("IP-CIDR,{ip}/32,DIRECT,no-resolve")));
            } else if h.parse::<std::net::IpAddr>().is_err() {
                rules.push(vs(&format!("DOMAIN,{h},DIRECT")));
            }
        }
        if tun_active {
            rules.push(vs("AND,((NETWORK,UDP),(DST-PORT,443)),REJECT"));
        }
        rules.push(vs(&format!("MATCH,{}", if has_exit { GROUP_STATIC } else { "REJECT" })));
        doc.insert(k("rules"), Value::Sequence(rules));
        return serde_yaml::to_string(&Value::Mapping(doc)).map_err(|_| "生成 Mihomo 配置失败".into());
    }

    // Keep direct China IP literals (e.g. Remote-SSH to domestic Tencent/Aliyun servers like
    // 106.52.x.x:22, domestic DB/Redis/GitLab) DIRECT even when initiated from Antigravity/Codex/Devin!
    // Uses `,no-resolve` so domain-based overseas AI APIs incur zero DNS lookup here and still hit
    // `HopWay-Static` right below; also resolves port-22 SSH hostnames against `geoip-cn`.
    if mrs_ready && cfg.daily_mode != "global" {
        rules.push(vs("RULE-SET,geoip-cn,DIRECT,no-resolve"));
        rules.push(vs("AND,((DST-PORT,22),(RULE-SET,geoip-cn)),DIRECT"));
    }

    // Keep direct subscription servers (`use_proxy == false`) DIRECT even under TUN / global mode
    // so emergency auto-refresh never deadlocks when all existing airport relays are unreachable.
    for h in &direct_sub_hosts {
        if let Ok(ip) = h.parse::<std::net::Ipv4Addr>() {
            rules.push(vs(&format!("IP-CIDR,{ip}/32,DIRECT,no-resolve")));
        } else if h.parse::<std::net::IpAddr>().is_err() {
            rules.push(vs(&format!("DOMAIN,{h},DIRECT")));
        }
    }

    // Zero-firewall AI Cage kernel safety net: pin all built-in + custom AI client processes to
    // HopWay-Static (rejecting UDP/QUIC/WebRTC) regardless of daily_mode (even if daily_mode == "direct").
    for proc_name in collect_ai_cage_process_names(cfg) {
        rules.push(vs(&format!("AND,((PROCESS-NAME,{proc_name}),(NETWORK,UDP)),REJECT")));
        rules.push(vs(&format!("PROCESS-NAME,{proc_name},{GROUP_STATIC}")));
    }

    // Domain-level anti-ban lock: when a static exit is configured, pin core AI platforms & IP-risk
    // checkers directly to `HopWay-Static` (blocking UDP/QUIC) so ordinary browsers and Node/Python CLIs
    // never accidentally hit a 1st-hop Hong Kong relay during a transient daily-group fallback.
    if has_exit {
        for domain in AI_STATIC_LOCKED_DOMAINS {
            rules.push(vs(&format!("AND,((DOMAIN-SUFFIX,{domain}),(NETWORK,UDP)),REJECT")));
            rules.push(vs(&format!("DOMAIN-SUFFIX,{domain},{GROUP_STATIC}")));
        }
    }

    // Helper: block overseas QUIC (UDP:443) under TUN mode so clients fall back cleanly to TCP
    // instead of stalling on UDP-disabled static exits. Placed AFTER China DIRECT rules in `rule`
    // mode so domestic apps keep native low-latency China UDP QUIC.
    let push_tun_udp_guards = |rules: &mut Vec<Value>| {
        if tun_active {
            rules.push(vs("AND,((NETWORK,UDP),(DST-PORT,443)),REJECT"));
        }
    };

    match cfg.daily_mode.as_str() {
        "direct" => {
            rules.push(vs("MATCH,DIRECT"));
        }
        "global" => {
            for custom in &cfg.custom_daily_rules {
                let line = custom.trim();
                if !line.is_empty()
                    && !line.starts_with('#')
                    && !line.to_ascii_uppercase().starts_with("MATCH,")
                    && line.to_ascii_uppercase().ends_with(",DIRECT")
                {
                    rules.push(vs(line));
                }
            }
            push_tun_udp_guards(&mut rules);
            rules.push(vs(&format!("MATCH,{}", if has_exit { GROUP_STATIC } else { GROUP_DAILY })));
        }
        _ => {
            // Default: rule mode (China direct + LAN direct, overseas via HopWay-Daily)
            for custom in &cfg.custom_daily_rules {
                let line = custom.trim();
                if !line.is_empty() && !line.starts_with('#') && !line.to_ascii_uppercase().starts_with("MATCH,") {
                    rules.push(vs(line));
                }
            }
            for domain in CHINA_P2P_DIRECT_DOMAINS {
                rules.push(vs(&format!("DOMAIN-SUFFIX,{domain},DIRECT")));
            }
            if mrs_ready {
                rules.push(vs("RULE-SET,geosite-private,DIRECT"));
                rules.push(vs("RULE-SET,geosite-cn,DIRECT"));
                // Intentionally resolve domain -> IP against geoip-cn (via remote DoH, zero CN DNS leak)
                // so custom China-hosted domains not in geosite-cn (e.g. *.cloud / company SaaS) go DIRECT!
                rules.push(vs("RULE-SET,geoip-cn,DIRECT"));
            } else {
                // Graceful built-in fallback before MRS files finish auto-downloading
                for suffix in [
                    "cn", "lan", "local", "baidu.com", "qq.com", "weixin.qq.com", "taobao.com",
                    "tmall.com", "jd.com", "alipay.com", "bilibili.com", "163.com", "zhihu.com",
                    "douyin.com", "weibo.com", "meituan.com", "dingtalk.com", "feishu.cn",
                    "huawei.com", "huaweicloud.com", "aliyun.com", "aliyuncs.com", "tencent.com",
                    "qcloud.com", "bytedance.com", "xiaomi.com", "gitee.com",
                ] {
                    rules.push(vs(&format!("DOMAIN-SUFFIX,{suffix},DIRECT")));
                }
            }
            if !relay_names.is_empty() {
                for domain in SOCIAL_RELAY_DOMAINS {
                    rules.push(vs(&format!("DOMAIN-SUFFIX,{domain},{GROUP_RELAY}")));
                }
            }
            push_tun_udp_guards(&mut rules);
            rules.push(vs(&format!("MATCH,{GROUP_DAILY}")));
        }
    }
    doc.insert(k("rules"), Value::Sequence(rules));

    serde_yaml::to_string(&Value::Mapping(doc)).map_err(|_| "生成 Mihomo 配置失败".into())
}

/// Validate a YAML config using `mihomo -t` before deploying.
/// Uses `app_data_dir` as Mihomo's `-d` home dir AND sets `SAFE_PATHS` so local `geodata/*.mrs`
/// rule-providers always pass Mihomo v1.19+ strict path safety checks.
pub fn validate_config(binary: &Path, app_data_dir: &Path, config_path: &Path) -> Result<(), String> {
    let mut cmd = Command::new(binary);
    cmd.args(["-t", "-d"])
        .arg(app_data_dir)
        .arg("-f")
        .arg(config_path)
        .env("SAFE_PATHS", geodata_dir(app_data_dir))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_cmd(&mut cmd);
    let output = cmd.output().map_err(|e| format!("无法执行内核校验：{e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if !stderr.trim().is_empty() { stderr.trim() } else { stdout.trim() };
        let short: String = detail.chars().take(240).collect();
        Err(format!("Mihomo 配置校验未通过：{short}"))
    }
}

impl MihomoManager {
    pub fn is_running(&self) -> bool {
        let mut guard = self.child.lock().unwrap();
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => true,
                _ => {
                    *guard = None;
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn stop(&self) {
        let mut guard = self.child.lock().unwrap();
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
            drop(guard);
            flush_windows_dns_cache();
        } else {
            drop(guard);
        }
        #[cfg(target_os = "android")]
        crate::android_bridge::stop_vpn();
    }

    pub fn status(&self, cfg: &HopWayConfig, app_data_dir: &Path) -> CoreStatus {
        let bin = find_core_binary(app_data_dir, cfg.core_binary_override.as_deref());
        let (geodata_ready, geodata_files) = geodata_status(app_data_dir);
        let config_ready = cfg.resolve_active_exit().is_some() || !cfg.collect_relay_proxies().is_empty();
        CoreStatus {
            running: self.is_running(),
            binary_path: bin.as_ref().map(|(p, _)| p.to_string_lossy().into_owned()),
            binary_source: bin.map(|(_, s)| s).unwrap_or_else(|| "未安装内核".into()),
            geodata_ready,
            geodata_files,
            controller_port: cfg.controller_port,
            daily_port: cfg.daily_port,
            mihomo_cage_port: cfg.mihomo_cage_port,
            last_error: self.last_error.lock().unwrap().clone(),
            config_ready,
        }
    }

    /// Generate, validate with `mihomo -t`, and start (or restart) the managed Mihomo core.
    pub fn start_or_restart(&self, cfg: &HopWayConfig, app_data_dir: &Path) -> Result<CoreStatus, String> {
        let (binary, _) = find_core_binary(app_data_dir, cfg.core_binary_override.as_deref())
            .ok_or("尚未安装开源 Mihomo 内核，请点击「下载官方 Mihomo 内核」")?;

        let rdir = runtime_dir(app_data_dir);
        fs::create_dir_all(&rdir).map_err(|_| "无法创建运行时目录")?;

        let secret = self.secret.lock().unwrap().clone();
        #[cfg(target_os = "android")]
        let android_tun_fd = {
            self.stop();
            let fd = crate::android_bridge::establish_vpn(
                &cfg.android_vpn_mode,
                &cfg.android_ai_packages,
                &cfg.android_bypass_packages,
            )?;
            Some(fd)
        };
        #[cfg(not(target_os = "android"))]
        let android_tun_fd: Option<i32> = None;

        let yaml = match generate_config_yaml_ext(cfg, app_data_dir, &secret, android_tun_fd) {
            Ok(y) => y,
            Err(e) => {
                #[cfg(target_os = "android")]
                crate::android_bridge::stop_vpn();
                return Err(e);
            }
        };

        let candidate_path = rdir.join("config.candidate.yaml");
        let final_path = rdir.join("config.yaml");
        fs::write(&candidate_path, yaml.as_bytes()).map_err(|_| "无法写入候选配置")?;

        #[cfg(not(target_os = "android"))]
        if let Err(err) = validate_config(&binary, app_data_dir, &candidate_path) {
            *self.last_error.lock().unwrap() = Some(err.clone());
            let _ = fs::remove_file(&candidate_path);
            return Err(err);
        }

        fs::write(&final_path, yaml.as_bytes()).map_err(|_| "无法写入运行配置")?;
        let _ = fs::remove_file(&candidate_path);

        #[cfg(not(target_os = "android"))]
        self.stop();

        // Wait briefly for Windows to release previously bound local ports (prevents transient bind failures)
        let ports_to_check = [cfg.daily_port, cfg.mihomo_cage_port, cfg.controller_port];
        for _ in 0..20 {
            let any_busy = ports_to_check
                .iter()
                .any(|p| std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], *p)), Duration::from_millis(40)).is_ok());
            if !any_busy {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        // Explicitly detect external port conflict (most commonly Clash Verge still holding port 7897)
        let daily_v4 = std::net::SocketAddr::from(([127, 0, 0, 1], cfg.daily_port));
        let daily_v6 = std::net::SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], cfg.daily_port));
        if std::net::TcpStream::connect_timeout(&daily_v4, Duration::from_millis(60)).is_ok()
            || std::net::TcpStream::connect_timeout(&daily_v6, Duration::from_millis(60)).is_ok()
        {
            let msg = format!(
                "日常代理端口 {} 已被其他程序（如 Clash Verge）占用，请先完全退出 Clash Verge 后重启内核",
                cfg.daily_port
            );
            *self.last_error.lock().unwrap() = Some(msg.clone());
            #[cfg(target_os = "android")]
            crate::android_bridge::stop_vpn();
            return Err(msg);
        }

        let log_path = rdir.join("mihomo.log");
        let spawn_once = || -> Result<Child, String> {
            let log_file = fs::File::create(&log_path).ok();
            let stderr_cfg = log_file
                .as_ref()
                .and_then(|f| f.try_clone().ok())
                .map(Stdio::from)
                .unwrap_or_else(Stdio::null);
            let stdout_cfg = log_file.map(Stdio::from).unwrap_or_else(Stdio::null);
            let mut cmd = Command::new(&binary);
            cmd.args(["-d"])
                .arg(app_data_dir)
                .arg("-f")
                .arg(&final_path)
                .env("SAFE_PATHS", geodata_dir(app_data_dir))
                .stdin(Stdio::null())
                .stdout(stdout_cfg)
                .stderr(stderr_cfg);
            #[cfg(target_os = "android")]
            {
                cmd.env("HOME", app_data_dir);
                if let Some(fd) = android_tun_fd {
                    use std::os::unix::process::CommandExt;
                    unsafe {
                        cmd.pre_exec(move || {
                            let flags = libc::fcntl(fd, libc::F_GETFD);
                            if flags >= 0 {
                                libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC);
                            }
                            Ok(())
                        });
                    }
                }
            }
            hide_cmd(&mut cmd);
            cmd.spawn().map_err(|e| format!("启动 Mihomo 内核失败：{e}"))
        };

        let mut started_ok = false;
        for attempt in 0..2 {
            let child = spawn_once()?;
            *self.child.lock().unwrap() = Some(child);
            *self.controller_port.lock().unwrap() = cfg.controller_port;
            *self.runtime_config_path.lock().unwrap() = Some(final_path.clone());

            // Poll up to 2.5s for controller port to become reachable while verifying child stays alive
            let ctrl_addr = std::net::SocketAddr::from(([127, 0, 0, 1], cfg.controller_port));
            for _ in 0..25 {
                std::thread::sleep(Duration::from_millis(100));
                if !self.is_running() {
                    break;
                }
                if std::net::TcpStream::connect_timeout(&ctrl_addr, Duration::from_millis(60)).is_ok() {
                    started_ok = true;
                    break;
                }
            }
            if started_ok || self.is_running() {
                started_ok = true;
                break;
            }
            if attempt == 0 {
                std::thread::sleep(Duration::from_millis(500));
            }
        }

        if !started_ok {
            let log_tail = fs::read_to_string(&log_path)
                .ok()
                .and_then(|s| s.lines().rev().find(|l| !l.trim().is_empty()).map(str::to_owned))
                .unwrap_or_default();
            let msg = if log_tail.is_empty() {
                "Mihomo 内核启动后异常退出（请检查 7897 端口是否被 Clash Verge 占用）".to_string()
            } else {
                let short: String = log_tail.chars().take(180).collect();
                format!("Mihomo 启动失败：{short}")
            };
            *self.last_error.lock().unwrap() = Some(msg.clone());
            #[cfg(target_os = "android")]
            crate::android_bridge::stop_vpn();
            return Err(msg);
        }
        *self.last_error.lock().unwrap() = None;
        // Override any stale selection remembered in runtime/cache.db (`store-selected: true`)
        // so cold-start & reload always match `cfg.active_relay` and `cfg.fallback_enabled`.
        self.sync_relay_selection_blocking(cfg);
        // Always flush OS DNS cache on core start/restart (especially when toggling TUN off)
        // so stale 198.18.0.x Fake-IP entries never blackhole Antigravity/browsers.
        flush_windows_dns_cache();

        Ok(self.status(cfg, app_data_dir))
    }

    fn sync_relay_selection_blocking(&self, cfg: &HopWayConfig) {
        use std::io::{Read, Write};
        if cfg.collect_relay_proxies().is_empty() {
            return;
        }
        let (port, secret) = self.controller_info();
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let send_put = |group: &str, target_name: &str| {
            let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else { return };
            let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
            let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
            let body = serde_json::json!({ "name": target_name }).to_string();
            let req = format!(
                "PUT /proxies/{group} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {secret}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            if stream.write_all(req.as_bytes()).is_ok() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
            }
        };
        if let Some(active) = &cfg.active_relay {
            send_put(GROUP_RELAY_SELECT, active);
        }
        send_put(GROUP_RELAY, if cfg.fallback_enabled { GROUP_RELAY_AUTO } else { GROUP_RELAY_SELECT });
        let gate_open = self.static_gate_open.load(Ordering::SeqCst) && cfg.resolve_active_exit().is_some();
        send_put(GROUP_STATIC, if gate_open { EXIT_NODE_NAME } else { "REJECT" });
    }

    /// Flip the kernel-level Fail-Closed `HopWay-Static` gate (`REJECT` <-> `HopWay-Exit-Node`).
    /// On a hard trip (`open == false && sever_connections`), also calls `DELETE /connections` to
    /// immediately cut all active TUN sockets for Claude / ChatGPT / AI domains.
    pub async fn set_static_gate(&self, open: bool, sever_connections: bool) {
        self.static_gate_open.store(open, Ordering::SeqCst);
        if !self.is_running() {
            return;
        }
        let target = if open { EXIT_NODE_NAME } else { "REJECT" };
        let body = serde_json::json!({ "name": target }).to_string();
        let _ = self
            .api_request(Method::PUT, &format!("/proxies/{GROUP_STATIC}"), Some(body))
            .await;
        if !open && sever_connections {
            let _ = self.api_request(Method::DELETE, "/connections", None).await;
        }
    }

    fn controller_info(&self) -> (u16, String) {
        (*self.controller_port.lock().unwrap(), self.secret.lock().unwrap().clone())
    }

    async fn api_request(&self, method: Method, path: &str, body: Option<String>) -> Result<(u16, String), String> {
        let (port, secret) = self.controller_info();
        let addr = format!("127.0.0.1:{port}");
        let stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| "连接本地 Mihomo 控制接口超时")?
            .map_err(|_| "无法连接本地 Mihomo 控制接口")?;
        let io = TokioIo::new(stream);
        let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
            .await
            .map_err(|_| "控制接口握手失败")?;
        tokio::spawn(async move { let _ = conn.await; });

        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header("Host", &addr)
            .header("Authorization", format!("Bearer {secret}"));
        let payload = if let Some(b) = body {
            builder = builder.header("Content-Type", "application/json");
            Bytes::from(b)
        } else {
            Bytes::new()
        };
        let req = builder.body(Full::new(payload)).map_err(|_| "构造控制请求失败")?;
        let resp = tokio::time::timeout(Duration::from_secs(5), sender.send_request(req))
            .await
            .map_err(|_| "控制接口响应超时")?
            .map_err(|_| "控制接口请求失败")?;
        let status = resp.status().as_u16();
        let bytes = resp.into_body().collect().await.map_err(|_| "读取响应失败")?.to_bytes();
        Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// Hot-swap active relay node via Mihomo REST API without restarting the kernel.
    pub async fn hot_swap_relay(&self, relay_name: &str, fallback_enabled: bool) -> Result<(), String> {
        if !self.is_running() {
            return Ok(());
        }
        let body = serde_json::json!({ "name": relay_name }).to_string();
        let (status, _) = self.api_request(Method::PUT, &format!("/proxies/{GROUP_RELAY_SELECT}"), Some(body)).await?;
        if !(200..300).contains(&status) {
            return Err(format!("切换中转节点失败 (HTTP {status})"));
        }
        let target_group = if fallback_enabled { GROUP_RELAY_AUTO } else { GROUP_RELAY_SELECT };
        let mode_body = serde_json::json!({ "name": target_group }).to_string();
        let _ = self.api_request(Method::PUT, &format!("/proxies/{GROUP_RELAY}"), Some(mode_body)).await;
        Ok(())
    }

    pub async fn set_fallback_mode(&self, enabled: bool) -> Result<(), String> {
        if !self.is_running() {
            return Ok(());
        }
        let target = if enabled { GROUP_RELAY_AUTO } else { GROUP_RELAY_SELECT };
        let body = serde_json::json!({ "name": target }).to_string();
        let (status, _) = self.api_request(Method::PUT, &format!("/proxies/{GROUP_RELAY}"), Some(body)).await?;
        if !(200..300).contains(&status) {
            return Err(format!("切换故障转移模式失败 (HTTP {status})"));
        }
        Ok(())
    }

    /// Query total download/upload bytes and active connection count from Mihomo's `/connections` endpoint.
    pub async fn fetch_connections_summary(&self) -> Option<(u64, u64, u32)> {
        if !self.is_running() {
            return None;
        }
        let (status, text) = self.api_request(Method::GET, "/connections", None).await.ok()?;
        if status != 200 {
            return None;
        }
        let v = serde_json::from_str::<serde_json::Value>(&text).ok()?;
        let dl = v.get("downloadTotal").and_then(|x| x.as_u64()).unwrap_or(0);
        let ul = v.get("uploadTotal").and_then(|x| x.as_u64()).unwrap_or(0);
        let count = v
            .get("connections")
            .and_then(|x| x.as_array())
            .map(|a| a.len() as u32)
            .unwrap_or(0);
        Some((dl, ul, count))
    }

    /// Query the leaf Hop-1 relay node currently carrying traffic inside Mihomo
    /// (resolves through `HopWay-Relay` -> `HopWay-Relay-Auto` / `HopWay-Relay-Select` -> leaf node).
    pub async fn current_effective_relay(&self) -> Option<String> {
        if !self.is_running() {
            return None;
        }
        let (status, text) = self.api_request(Method::GET, &format!("/proxies/{GROUP_RELAY}"), None).await.ok()?;
        if status != 200 {
            return None;
        }
        let now = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("now").and_then(|n| n.as_str()).map(str::to_owned))?;
        if now == GROUP_RELAY_AUTO || now == GROUP_RELAY_SELECT {
            let (st2, text2) = self.api_request(Method::GET, &format!("/proxies/{now}"), None).await.ok()?;
            if st2 != 200 {
                return None;
            }
            return serde_json::from_str::<serde_json::Value>(&text2)
                .ok()
                .and_then(|v| v.get("now").and_then(|n| n.as_str()).map(str::to_owned));
        }
        Some(now)
    }

    /// Test latency for a single relay node via Mihomo REST API.
    pub async fn test_single_relay_delay(&self, name: &str) -> Option<u64> {
        if !self.is_running() {
            return None;
        }
        let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
        let path = format!("/proxies/{encoded}/delay?timeout=3500&url=https://www.gstatic.com/generate_204");
        match self.api_request(Method::GET, &path, None).await {
            Ok((200, text)) => serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| v.get("delay").and_then(|d| d.as_u64())),
            _ => None,
        }
    }

    /// Test latencies for all relay nodes concurrently (up to 12 in flight), invoking `on_result`
    /// immediately as each individual node completes so the UI displays delays progressively.
    pub async fn test_relay_delays_streaming<F>(
        self: &std::sync::Arc<Self>,
        names: Vec<String>,
        on_result: F,
    ) -> HashMap<String, Option<u64>>
    where
        F: Fn(&str, Option<u64>) + Send + Sync,
    {
        let mut results = HashMap::new();
        if !self.is_running() {
            return results;
        }
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(12));
        let mut set = tokio::task::JoinSet::new();
        for name in names.into_iter().take(120) {
            let sem_c = std::sync::Arc::clone(&sem);
            let mgr = std::sync::Arc::clone(self);
            set.spawn(async move {
                let _permit = sem_c.acquire_owned().await.ok();
                let delay = mgr.test_single_relay_delay(&name).await;
                (name, delay)
            });
        }
        while let Some(joined) = set.join_next().await {
            if let Ok((name, delay)) = joined {
                on_result(&name, delay);
                results.insert(name, delay);
            }
        }
        results
    }
}

/// Download official open-source Mihomo binary for the current OS/arch into `app_data_dir/core/`.
pub fn download_official_mihomo(app_data_dir: &Path, proxy_port: Option<u16>) -> Result<PathBuf, String> {
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (app_data_dir, proxy_port);
        Err("Android 版已内置官方 Mihomo 内核，无需单独下载".into())
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
    let dest_dir = core_dir(app_data_dir);
    fs::create_dir_all(&dest_dir).map_err(|_| "无法创建内核目录")?;
    let curl = curl_binary()?;

    // Fetch latest release metadata from MetaCubeX/mihomo
    let mut api_args = vec![
        "--silent", "--fail", "--location", "--max-time", "30",
        "-H", "User-Agent: HopWay",
        "https://api.github.com/repos/MetaCubeX/mihomo/releases/latest",
    ].into_iter().map(String::from).collect::<Vec<_>>();
    if let Some(p) = proxy_port {
        api_args.push("--proxy".into());
        api_args.push(format!("http://127.0.0.1:{p}"));
    }
    let mut api_cmd = Command::new(&curl);
    api_cmd.args(&api_args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    hide_cmd(&mut api_cmd);
    let out = api_cmd.output().map_err(|_| "无法访问 GitHub 获取最新 Mihomo 版本")?;
    if !out.status.success() {
        return Err("获取 GitHub Mihomo 发布信息失败，请检查网络或代理".into());
    }
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "解析 GitHub 版本信息失败")?;
    let assets = meta.get("assets").and_then(|a| a.as_array()).ok_or("找不到发布文件列表")?;

    #[cfg(windows)]
    let asset_url = assets
        .iter()
        .filter_map(|a| {
            let name = a.get("name")?.as_str()?;
            let url = a.get("browser_download_url")?.as_str()?;
            if name.starts_with("mihomo-windows-amd64-compatible") && name.ends_with(".zip") {
                Some((0, url.to_owned()))
            } else if name.starts_with("mihomo-windows-amd64-v") && name.ends_with(".zip") {
                Some((1, url.to_owned()))
            } else {
                None
            }
        })
        .min_by_key(|(prio, _)| *prio)
        .map(|(_, u)| u)
        .ok_or("未找到 Windows amd64 Mihomo 安装包")?;

    #[cfg(target_os = "macos")]
    let asset_url = {
        let arch_prefix = if cfg!(target_arch = "aarch64") {
            "mihomo-darwin-arm64-"
        } else {
            "mihomo-darwin-amd64-compatible-"
        };
        assets
            .iter()
            .filter_map(|a| {
                let name = a.get("name")?.as_str()?;
                let url = a.get("browser_download_url")?.as_str()?;
                if name.starts_with(arch_prefix) && name.ends_with(".gz") {
                    Some((0, url.to_owned()))
                } else if name.starts_with("mihomo-darwin-arm64") && cfg!(target_arch = "aarch64") && name.ends_with(".gz") {
                    Some((1, url.to_owned()))
                } else if name.starts_with("mihomo-darwin-amd64") && !cfg!(target_arch = "aarch64") && name.ends_with(".gz") {
                    Some((1, url.to_owned()))
                } else {
                    None
                }
            })
            .min_by_key(|(prio, _)| *prio)
            .map(|(_, u)| u)
            .ok_or("未找到 macOS Mihomo 安装包")?
    };

    let tmp = tempfile::tempdir().map_err(|_| "无法创建临时下载目录")?;
    let archive_name = if cfg!(windows) { "mihomo.zip" } else { "mihomo.gz" };
    let archive_path = tmp.path().join(archive_name);
    let mut dl_args = vec![
        "--silent".into(), "--fail".into(), "--location".into(), "--max-time".into(), "120".into(),
        "-o".into(), archive_path.to_string_lossy().into_owned(),
        asset_url,
    ];
    if let Some(p) = proxy_port {
        dl_args.push("--proxy".into());
        dl_args.push(format!("http://127.0.0.1:{p}"));
    }
    let mut dl_cmd = Command::new(&curl);
    dl_cmd.args(&dl_args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_cmd(&mut dl_cmd);
    let dl = dl_cmd.status().map_err(|_| "下载 Mihomo 失败")?;
    if !dl.success() {
        return Err("下载 Mihomo 压缩包失败，请重试".into());
    }

    #[cfg(windows)]
    {
        let system = env::var_os("SystemRoot").ok_or("找不到系统目录")?;
        let ps = Path::new(&system).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let extract_dir = tmp.path().join("extracted");
        let extract_cmd = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            archive_path.to_string_lossy().replace('\'', "''"),
            extract_dir.to_string_lossy().replace('\'', "''"),
        );
        let mut ex_cmd = Command::new(&ps);
        ex_cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &extract_cmd])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        hide_cmd(&mut ex_cmd);
        let ex = ex_cmd.status().map_err(|_| "解压 Mihomo 失败")?;
        if !ex.success() {
            return Err("解压 Mihomo 压缩包失败".into());
        }
        let exe_src = fs::read_dir(&extract_dir)
            .map_err(|_| "读取解压目录失败")?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().and_then(|e| e.to_str()).map(|s| s.eq_ignore_ascii_case("exe")).unwrap_or(false))
            .ok_or("压缩包中未找到 mihomo.exe")?;
        let dest = dest_dir.join("mihomo.exe");
        fs::copy(&exe_src, &dest).map_err(|_| "保存 mihomo.exe 失败")?;
        Ok(dest)
    }

    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let dest = dest_dir.join("mihomo");
        let gunzip_out = Command::new("/usr/bin/gunzip")
            .args(["-c"])
            .arg(&archive_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "解压 macOS Mihomo 失败")?;
        if !gunzip_out.status.success() || gunzip_out.stdout.is_empty() {
            return Err("解压 macOS Mihomo 压缩包失败".into());
        }
        fs::write(&dest, &gunzip_out.stdout).map_err(|_| "写入 mihomo 二进制失败")?;
        let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
        Ok(dest)
    }
    }
}

/// Download official MetaCubeX MRS geodata files (`private`, `cn`, `geoip-cn`) for fast China direct routing.
pub fn download_mrs_geodata(app_data_dir: &Path, proxy_port: Option<u16>) -> Result<Vec<String>, String> {
    let dir = geodata_dir(app_data_dir);
    fs::create_dir_all(&dir).map_err(|_| "无法创建规则集目录")?;
    #[cfg(not(target_os = "android"))]
    let curl = curl_binary()?;
    let mut downloaded = Vec::new();
    for (filename, urls) in MRS_FILES {
        let tmp_file = dir.join(format!("{filename}.tmp"));
        let final_file = dir.join(filename);
        let mut ok = false;
        for url in *urls {
            #[cfg(target_os = "android")]
            {
                if let Ok((status, _hdrs, body)) = crate::android_bridge::http_get(
                    url,
                    proxy_port,
                    Some("HopWay"),
                    10000,
                    45000,
                    16 * 1024 * 1024,
                ) {
                    if (200..300).contains(&status) && body.len() > 256 && fs::write(&tmp_file, &body).is_ok() {
                        ok = true;
                        break;
                    }
                }
                let _ = fs::remove_file(&tmp_file);
            }
            #[cfg(not(target_os = "android"))]
            {
                let mut args = vec![
                    "--silent".into(), "--fail".into(), "--location".into(), "--max-time".into(), "45".into(),
                    "-o".into(), tmp_file.to_string_lossy().into_owned(),
                    (*url).to_owned(),
                ];
                if let Some(p) = proxy_port {
                    args.push("--proxy".into());
                    args.push(format!("http://127.0.0.1:{p}"));
                }
                let mut dl_cmd = Command::new(&curl);
                dl_cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
                hide_cmd(&mut dl_cmd);
                let status = dl_cmd.status();
                let valid_size = fs::metadata(&tmp_file).map(|m| m.len() > 256).unwrap_or(false);
                if status.map(|s| s.success()).unwrap_or(false) && valid_size {
                    ok = true;
                    break;
                }
                let _ = fs::remove_file(&tmp_file);
            }
        }
        if !ok {
            return Err(format!("下载规则集 {filename} 失败，请检查网络"));
        }
        let _ = fs::remove_file(&final_file);
        fs::rename(&tmp_file, &final_file).map_err(|_| format!("保存规则集 {filename} 失败"))?;
        downloaded.push((*filename).to_owned());
    }
    Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{CustomProxyInput, parse_subscription};

    #[test]
    fn generates_dual_listener_strict_cage_config_with_no_direct_in_static_group() {
        let mut cfg = HopWayConfig::default();
        let nodes = parse_subscription(b"proxies:\n  - {name: 'HK-01', type: vless, server: hk.example, port: 443, uuid: u1}\n  - {name: 'JP-01', type: trojan, server: jp.example, port: 443, password: p1}\n").unwrap();
        cfg.upsert_subscription("relay", None, "良心云".into(), "https://sub.example".into(), nodes).unwrap();
        cfg.upsert_custom_proxy(&CustomProxyInput {
            id: None, hop: "exit".into(), name: "LinkStatic".into(),
            raw_config: "203.0.113.10:10808:user:pass".into(),
            protocol: String::new(), server: String::new(), port: None, username: String::new(), password: String::new(),
        }).unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let yaml = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();

        assert_eq!(doc.get("ipv6"), Some(&Value::Bool(false)));
        let rules = doc.get("rules").unwrap().as_sequence().unwrap();
        assert_eq!(rules[0].as_str(), Some("AND,((IN-PORT,17891),(NETWORK,UDP)),REJECT"));
        assert_eq!(rules[1].as_str(), Some("IN-PORT,17891,HopWay-Exit-Node"));

        let static_group = doc.get("proxy-groups").unwrap().as_sequence().unwrap()
            .iter().find(|g| g.get("name").and_then(Value::as_str) == Some(GROUP_STATIC)).unwrap();
        let members: Vec<&str> = static_group.get("proxies").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert_eq!(members, vec!["REJECT", EXIT_NODE_NAME]);
        assert!(!members.contains(&"DIRECT"));

        let rule_strs: Vec<&str> = rules.iter().filter_map(Value::as_str).collect();
        assert!(rule_strs.contains(&"DOMAIN-SUFFIX,claude.ai,HopWay-Static"));
        assert!(rule_strs.contains(&"DOMAIN-SUFFIX,anthropic.com,HopWay-Static"));
        assert!(rule_strs.contains(&"DOMAIN-SUFFIX,chatgpt.com,HopWay-Static"));
        assert!(rule_strs.contains(&"DOMAIN-SUFFIX,ip.net.coffee,HopWay-Static"));

        // Direct subscription host (`use_proxy == false`) is routed DIRECT without leaking token
        cfg.upsert_subscription_ex(
            "relay", None, "airport-url".into(), "https://sub.example-airport.xyz/api/v1/subscribe?token=secret123".into(),
            vec![serde_yaml::from_str::<Value>("name: r1\ntype: socks5\nserver: 192.0.2.9\nport: 1080\n").unwrap()],
            Some("url".into()), Some(24), Some(false), None, None,
        ).unwrap();
        let yaml2 = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        assert!(!yaml2.contains("secret123"));
        let doc2: Value = serde_yaml::from_str(&yaml2).unwrap();
        let rules2: Vec<&str> = doc2.get("rules").unwrap().as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
        assert!(rules2.contains(&"DOMAIN,sub.example-airport.xyz,DIRECT"));
    }

    #[test]
    fn daily_group_falls_back_to_relay_then_direct_while_cage_stays_pinned() {
        let mut cfg = HopWayConfig::default();
        cfg.upsert_custom_proxy(&CustomProxyInput {
            id: None, hop: "exit".into(), name: "LinkStatic".into(),
            raw_config: "203.0.113.10:10808:user:pass".into(),
            protocol: String::new(), server: String::new(), port: None, username: String::new(), password: String::new(),
        }).unwrap();
        let tmp = tempfile::tempdir().unwrap();

        // Empty relay pool (bootstrap / after deleting the last subscription): daily must still
        // offer DIRECT so TUN-hijacked "direct" subscription fetches are not black-holed.
        let yaml = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();
        let groups = doc.get("proxy-groups").unwrap().as_sequence().unwrap();
        let daily = groups.iter().find(|g| g.get("name").and_then(Value::as_str) == Some(GROUP_DAILY)).unwrap();
        assert_eq!(daily.get("type").and_then(Value::as_str), Some("fallback"));
        let members: Vec<&str> = daily.get("proxies").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert_eq!(members, vec![GROUP_STATIC, "DIRECT"]);
        let static_group = groups.iter().find(|g| g.get("name").and_then(Value::as_str) == Some(GROUP_STATIC)).unwrap();
        assert_eq!(static_group.get("type").and_then(Value::as_str), Some("select"));

        // With relays present the degradation order is exit-chain -> relay-only (NO DIRECT, so
        // overseas daily browsing never silently leaks the user's home ISP IP during airport hiccups).
        cfg.upsert_subscription_ex(
            "relay", None, "test-sub".into(), String::new(),
            vec![serde_yaml::from_str::<Value>("name: relay-a\ntype: socks5\nserver: 192.0.2.1\nport: 1080\n").unwrap()],
            Some("text".into()), None, None, None, None,
        ).unwrap();
        let yaml = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();
        let daily = doc.get("proxy-groups").unwrap().as_sequence().unwrap()
            .iter().find(|g| g.get("name").and_then(Value::as_str) == Some(GROUP_DAILY)).unwrap();
        let members: Vec<&str> = daily.get("proxies").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert_eq!(members, vec![GROUP_STATIC, GROUP_RELAY]);
        assert!(!members.contains(&"DIRECT"));
    }

    #[test]
    fn routes_sunlogin_and_mrs_china_direct_with_cn_dns_while_keeping_net_cage_first() {
        let cfg = HopWayConfig::default();
        let tmp = tempfile::tempdir().unwrap();
        let gdir = geodata_dir(tmp.path());
        fs::create_dir_all(&gdir).unwrap();
        for (file, _) in MRS_FILES {
            fs::write(gdir.join(file), b"dummy-mrs-bytes").unwrap();
        }
        let yaml = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();

        let rules: Vec<&str> = doc.get("rules").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert_eq!(rules[0], "AND,((IN-PORT,17891),(NETWORK,UDP)),REJECT");
        assert_eq!(rules[1], "IN-PORT,17891,REJECT");
        assert!(rules.contains(&"PROCESS-NAME,SunloginClient.exe,DIRECT"));
        assert!(rules.contains(&"PROCESS-NAME,ipc_webrtc_receiver.exe,DIRECT"));
        assert!(rules.contains(&"DOMAIN-SUFFIX,oray.com,DIRECT"));
        assert!(rules.contains(&"RULE-SET,geosite-cn,DIRECT"));
        assert!(rules.contains(&"RULE-SET,geoip-cn,DIRECT"));
        let geoip_pos = rules.iter().position(|r| *r == "RULE-SET,geoip-cn,DIRECT").unwrap();
        let match_pos = rules.iter().position(|r| *r == "MATCH,HopWay-Daily").unwrap();
        assert!(geoip_pos < match_pos);
        if let Some(quic_pos) = rules.iter().position(|r| *r == "AND,((NETWORK,UDP),(DST-PORT,443)),REJECT") {
            assert!(quic_pos > geoip_pos && quic_pos < match_pos);
        }

        let policy = doc.get("dns").unwrap().get("nameserver-policy").unwrap().as_mapping().unwrap();
        assert!(policy.keys().any(|k| k.as_str().unwrap_or("").contains("+.oray.com")));
        assert!(policy.contains_key(Value::String("rule-set:geosite-cn,geosite-private".into())));
    }

    #[test]
    fn pins_ai_cage_processes_to_static_exit_after_loopback_even_in_direct_daily_mode() {
        let mut cfg = HopWayConfig::default();
        cfg.daily_mode = "direct".into();
        // Add a custom AI client (Cursor.exe -> pinned) and a generic shell (powershell.exe -> NOT pinned globally)
        cfg.caged_apps.push(crate::store::CagedAppConfig {
            id: "ai-cursor".into(),
            name: "Cursor".into(),
            kind: "ai_custom".into(),
            exe_path: "C:\\Users\\Demo\\AppData\\Local\\Programs\\cursor\\Cursor.exe".into(),
            inject_chromium_flags: true,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        });
        cfg.caged_apps.push(crate::store::CagedAppConfig {
            id: "ai-shell".into(),
            name: "PowerShell".into(),
            kind: "ai_custom".into(),
            exe_path: "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe".into(),
            inject_chromium_flags: false,
            lang: "en-US".into(),
            timezone: "Asia/Tokyo".into(),
        });
        let tmp = tempfile::tempdir().unwrap();
        let yaml = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();

        let rules: Vec<&str> = doc.get("rules").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        let loop_pos = rules.iter().position(|r| *r == "IP-CIDR,127.0.0.0/8,DIRECT,no-resolve").unwrap();
        let ag_udp_pos = rules.iter().position(|r| *r == "AND,((PROCESS-NAME,Antigravity.exe),(NETWORK,UDP)),REJECT").unwrap();
        let ag_pos = rules.iter().position(|r| *r == "PROCESS-NAME,Antigravity.exe,HopWay-Static").unwrap();
        let devin_pos = rules.iter().position(|r| *r == "PROCESS-NAME,Devin.exe,HopWay-Static").unwrap();
        let orca_pos = rules.iter().position(|r| *r == "PROCESS-NAME,Orca.exe,HopWay-Static").unwrap();
        let claude_cli_pos = rules.iter().position(|r| *r == "PROCESS-NAME,claude,HopWay-Static").unwrap();
        let claude_pos = rules.iter().position(|r| *r == "PROCESS-NAME,claude.exe,HopWay-Static").unwrap();
        let codex_pos = rules.iter().position(|r| *r == "PROCESS-NAME,Codex.exe,HopWay-Static").unwrap();
        let cursor_pos = rules.iter().position(|r| *r == "PROCESS-NAME,Cursor.exe,HopWay-Static").unwrap();
        let direct_pos = rules.iter().position(|r| *r == "MATCH,DIRECT").unwrap();

        assert!(!rules.iter().any(|r| r.contains("powershell.exe")));
        assert!(loop_pos < ag_udp_pos && ag_udp_pos < ag_pos);
        assert!(
            ag_pos < direct_pos
                && devin_pos < direct_pos
                && orca_pos < direct_pos
                && claude_cli_pos < direct_pos
                && claude_pos < direct_pos
                && codex_pos < direct_pos
                && cursor_pos < direct_pos
        );

        // When MRS geodata is present, raw China IPs (e.g. SSH 106.52.x.x:22) must bypass AI process pinning
        let gdir = geodata_dir(tmp.path());
        fs::create_dir_all(&gdir).unwrap();
        for (file, _) in MRS_FILES {
            fs::write(gdir.join(file), b"dummy-mrs-bytes").unwrap();
        }
        let yaml_mrs = generate_config_yaml(&cfg, tmp.path(), "test-secret").unwrap();
        let doc_mrs: Value = serde_yaml::from_str(&yaml_mrs).unwrap();
        let rules_mrs: Vec<&str> = doc_mrs.get("rules").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        let ipc_pos = rules_mrs.iter().position(|r| *r == "PROCESS-NAME,ipc_webrtc_receiver.exe,DIRECT").unwrap();
        let stun_kw_pos = rules_mrs.iter().position(|r| *r == "AND,((NETWORK,UDP),(DOMAIN-KEYWORD,stun)),REJECT").unwrap();
        let stun_19302_pos = rules_mrs.iter().position(|r| *r == "AND,((NETWORK,UDP),(DST-PORT,19302-19309)),REJECT").unwrap();
        let cn_ip_pos = rules_mrs.iter().position(|r| *r == "RULE-SET,geoip-cn,DIRECT,no-resolve").unwrap();
        let cn_ssh_pos = rules_mrs.iter().position(|r| *r == "AND,((DST-PORT,22),(RULE-SET,geoip-cn)),DIRECT").unwrap();
        let ag_pos_mrs = rules_mrs.iter().position(|r| *r == "PROCESS-NAME,Antigravity.exe,HopWay-Static").unwrap();
        assert!(ipc_pos < stun_kw_pos && stun_kw_pos < stun_19302_pos);
        assert!(stun_19302_pos < cn_ip_pos && cn_ip_pos < ag_pos_mrs && cn_ssh_pos < ag_pos_mrs);

        // In default rule mode with MRS geodata, STUN reject guards must also precede geosite-cn / geoip-cn
        let mut cfg_rule = HopWayConfig::default();
        cfg_rule.daily_mode = "rule".into();
        let yaml_rule = generate_config_yaml(&cfg_rule, tmp.path(), "test-secret").unwrap();
        let doc_rule: Value = serde_yaml::from_str(&yaml_rule).unwrap();
        let rules_rule: Vec<&str> = doc_rule.get("rules").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        let r_stun_kw = rules_rule.iter().position(|r| *r == "AND,((NETWORK,UDP),(DOMAIN-KEYWORD,stun)),REJECT").unwrap();
        let r_stun_19302 = rules_rule.iter().position(|r| *r == "AND,((NETWORK,UDP),(DST-PORT,19302-19309)),REJECT").unwrap();
        let r_geosite_cn = rules_rule.iter().position(|r| *r == "RULE-SET,geosite-cn,DIRECT").unwrap();
        let r_geoip_cn = rules_rule.iter().position(|r| *r == "RULE-SET,geoip-cn,DIRECT").unwrap();
        assert!(r_stun_kw < r_geosite_cn && r_stun_19302 < r_geosite_cn && r_stun_19302 < r_geoip_cn);
    }

    #[test]
    fn android_ai_only_mode_uses_tun_fd_and_locks_all_traffic_to_static_gate() {
        let mut cfg = HopWayConfig::default();
        cfg.android_vpn_mode = "ai_only".into();
        cfg.upsert_custom_proxy(&CustomProxyInput {
            id: None, hop: "exit".into(), name: "TokyoStatic".into(),
            raw_config: "203.0.113.10:10808:user:pass".into(),
            protocol: String::new(), server: String::new(), port: None, username: String::new(), password: String::new(),
        }).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let yaml = generate_config_yaml_ext(&cfg, tmp.path(), "test-secret", Some(42)).unwrap();
        let doc: Value = serde_yaml::from_str(&yaml).unwrap();
        let tun = doc.get("tun").unwrap().as_mapping().unwrap();
        assert_eq!(tun.get(Value::String("file-descriptor".into())), Some(&Value::Number(42i64.into())));
        assert_eq!(tun.get(Value::String("stack".into())), Some(&vs("gvisor")));
        assert_eq!(tun.get(Value::String("auto-route".into())), Some(&Value::Bool(false)));
        let rules: Vec<&str> = doc.get("rules").unwrap().as_sequence().unwrap()
            .iter().filter_map(Value::as_str).collect();
        assert!(!rules.iter().any(|r| r.contains("geosite-cn")));
        assert_eq!(rules.last().copied(), Some("MATCH,HopWay-Static"));
    }
}
