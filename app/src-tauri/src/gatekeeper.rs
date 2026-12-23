//! Fail-Closed Net Cage Gatekeeper Proxy & IP Pinning Watchdog.
//!
//! Listens on `127.0.0.1:<cage_port>` (default 17899), auto-detecting HTTP/CONNECT and
//! SOCKS5 TCP CONNECT. Only forwards traffic to Mihomo's strict-static upstream port
//! when `GateStatus` is `Open` (observed egress IP == pinned static IP).
//!
//! On any IP drift, probe timeout, or core crash:
//! - Transitions immediately to `Tripped` (or `CoreStopped`)
//! - Broadcasts a kill-epoch increment so every active TCP tunnel drops immediately
//! - Rejects all new connections until `recovery_threshold` (default 2) consecutive
//!   probes verify that egress has returned to the pinned static IP (auto-recovery).
use serde::Serialize;
use std::{
    collections::VecDeque,
    net::IpAddr,
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{watch, Notify},
};

const MAX_AUDIT_LOGS: usize = 80;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    pub id: u64,
    pub timestamp: u64,
    /// `"ok"` | `"info"` | `"warn"` | `"err"`
    pub level: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatekeeperSnapshot {
    /// `"verifying"` | `"open"` | `"tripped"` | `"recovering"` | `"core_stopped"` | `"unconfigured"`
    pub state: String,
    pub cage_port: u16,
    pub upstream_port: u16,
    pub pinned_ip: Option<String>,
    pub observed_ip: Option<String>,
    pub observed_country: Option<String>,
    pub active_connections: usize,
    pub recovery_hits: u8,
    pub recovery_threshold: u8,
    pub last_checked_at: Option<u64>,
    pub trip_reason: Option<String>,
    pub audit_logs: Vec<AuditEvent>,
}

#[derive(Clone, Debug)]
pub struct WatchdogParams {
    pub cage_port: u16,
    pub upstream_port: u16,
    pub pinned_ip: Option<IpAddr>,
    pub probe_interval_secs: u64,
    pub recovery_threshold: u8,
    pub core_running: bool,
    pub has_exit: bool,
}

struct GateInner {
    state: String,
    observed_ip: Option<String>,
    observed_country: Option<String>,
    recovery_hits: u8,
    /// Consecutive probe timeouts while not yet tripped; 2 = trip (IP drift trips instantly).
    timeout_streak: u8,
    last_checked_at: Option<u64>,
    trip_reason: Option<String>,
    params: WatchdogParams,
    logs: VecDeque<AuditEvent>,
    drill_tripped: bool,
}

pub struct Gatekeeper {
    inner: Mutex<GateInner>,
    active_conns: AtomicUsize,
    event_seq: AtomicU64,
    kill_tx: watch::Sender<u64>,
    probe_notify: Notify,
    persistent_logger: Mutex<Option<Arc<crate::logger::PersistentLogger>>>,
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Gatekeeper {
    pub fn new(cage_port: u16, upstream_port: u16) -> Arc<Self> {
        let (kill_tx, _) = watch::channel(0u64);
        Arc::new(Self {
            inner: Mutex::new(GateInner {
                state: "core_stopped".into(),
                observed_ip: None,
                observed_country: None,
                recovery_hits: 0,
                timeout_streak: 0,
                last_checked_at: None,
                trip_reason: Some("等待启动内置 Mihomo 内核".into()),
                params: WatchdogParams {
                    cage_port,
                    upstream_port,
                    pinned_ip: None,
                    probe_interval_secs: 15,
                    recovery_threshold: 2,
                    core_running: false,
                    has_exit: false,
                },
                logs: VecDeque::new(),
                drill_tripped: false,
            }),
            active_conns: AtomicUsize::new(0),
            event_seq: AtomicU64::new(1),
            kill_tx,
            probe_notify: Notify::new(),
            persistent_logger: Mutex::new(None),
        })
    }

    pub fn attach_logger(&self, logger: Arc<crate::logger::PersistentLogger>) {
        *self.persistent_logger.lock().unwrap() = Some(logger);
    }

    pub fn push_log(&self, level: &str, message: impl Into<String>) {
        let msg = message.into();
        if let Some(logger) = self.persistent_logger.lock().unwrap().as_ref() {
            logger.append(level, None, &msg);
        }
        let mut g = self.inner.lock().unwrap();
        let id = self.event_seq.fetch_add(1, Ordering::Relaxed);
        g.logs.push_front(AuditEvent {
            id,
            timestamp: now_unix(),
            level: level.to_owned(),
            message: msg,
        });
        while g.logs.len() > MAX_AUDIT_LOGS {
            g.logs.pop_back();
        }
    }

    pub fn snapshot(&self) -> GatekeeperSnapshot {
        let g = self.inner.lock().unwrap();
        GatekeeperSnapshot {
            state: g.state.clone(),
            cage_port: g.params.cage_port,
            upstream_port: g.params.upstream_port,
            pinned_ip: g.params.pinned_ip.map(|ip| ip.to_string()),
            observed_ip: g.observed_ip.clone(),
            observed_country: g.observed_country.clone(),
            active_connections: self.active_conns.load(Ordering::Relaxed),
            recovery_hits: g.recovery_hits,
            recovery_threshold: g.params.recovery_threshold,
            last_checked_at: g.last_checked_at,
            trip_reason: g.trip_reason.clone(),
            audit_logs: g.logs.iter().cloned().collect(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.inner.lock().unwrap().state == "open"
    }

    fn kill_all_tunnels(&self) {
        self.kill_tx.send_modify(|epoch| *epoch = epoch.wrapping_add(1));
    }

    pub fn update_params(&self, params: WatchdogParams) {
        let mut g = self.inner.lock().unwrap();
        let core_stopped = !params.core_running;
        let pinned_changed = g.params.pinned_ip != params.pinned_ip;
        g.params = params;
        if core_stopped {
            let was_open = g.state == "open";
            g.state = "core_stopped".into();
            g.recovery_hits = 0;
            g.timeout_streak = 0;
            g.trip_reason = Some("内置 Mihomo 未运行，门卫已暂停转发".into());
            drop(g);
            if was_open {
                self.kill_all_tunnels();
                self.push_log("err", "内置 Mihomo 已停止，门卫立即切断所有活跃连接");
            }
            return;
        }
        if !g.params.has_exit {
            g.state = "unconfigured".into();
            g.recovery_hits = 0;
            g.timeout_streak = 0;
            g.trip_reason = Some("请先添加并启用静态出口节点（如 LinkStatic）".into());
            drop(g);
            self.kill_all_tunnels();
            return;
        }
        if pinned_changed || g.state == "core_stopped" || g.state == "unconfigured" {
            if pinned_changed {
                self.kill_all_tunnels();
            }
            g.state = "verifying".into();
            g.recovery_hits = 0;
            g.timeout_streak = 0;
            g.trip_reason = Some("正在校验出口 IP 一致性...".into());
        }
        drop(g);
        self.probe_notify.notify_one();
    }

    pub fn trigger_probe(&self) {
        self.probe_notify.notify_one();
    }

    /// Safe real kill-switch drill: trips Gatekeeper, severs active tunnels,
    /// then lets normal Watchdog consecutive probes auto-recover.
    pub fn trigger_drill_trip(&self) {
        let active = self.active_conns.load(Ordering::Relaxed);
        {
            let mut g = self.inner.lock().unwrap();
            g.drill_tripped = true;
            g.state = "tripped".into();
            g.recovery_hits = 0;
            g.timeout_streak = 0;
            g.trip_reason = Some("已触发熔断演练：正在阻断全部连接，等待连续验对自动恢复".into());
        }
        self.kill_all_tunnels();
        self.push_log("err", format!("🚨 熔断演练触发：已切断 {active} 条活跃连接，进入拦截态（将自动复检恢复）"));
    }

    /// Apply one egress probe result `(ip, optional ISO-2 country code)` to the Fail-Closed state machine.
    pub fn apply_probe_outcome(&self, probed: Option<(IpAddr, Option<String>)>) {
        let mut g = self.inner.lock().unwrap();
        g.last_checked_at = Some(now_unix());

        if !g.params.core_running {
            g.state = "core_stopped".into();
            g.recovery_hits = 0;
            drop(g);
            self.kill_all_tunnels();
            return;
        }
        if !g.params.has_exit {
            g.state = "unconfigured".into();
            drop(g);
            self.kill_all_tunnels();
            return;
        }

        // If a drill trip just occurred, hold tripped for one cycle, then clear drill flag so real auto-recovery proceeds
        if g.drill_tripped {
            g.drill_tripped = false;
            g.state = "tripped".into();
            g.recovery_hits = 0;
            return;
        }

        let prev_state = g.state.clone();
        let expected = g.params.pinned_ip;
        let threshold = g.params.recovery_threshold.max(1);

        let (probed_ip, probed_country) = match probed {
            Some((ip, cc)) => (Some(ip), cc),
            None => (None, None),
        };
        if let Some(cc) = probed_country {
            g.observed_country = Some(cc);
        }

        match (probed_ip, expected) {
            (Some(actual), Some(exp)) if actual == exp => {
                g.observed_ip = Some(actual.to_string());
                g.timeout_streak = 0;
                if prev_state == "tripped" || prev_state == "recovering" {
                    g.recovery_hits = g.recovery_hits.saturating_add(1);
                    if g.recovery_hits >= threshold {
                        g.state = "open".into();
                        g.trip_reason = None;
                        drop(g);
                        self.push_log("ok", format!("自动恢复通过 ({threshold}/{threshold})：出口连续匹配锁定 IP {actual}，已解除熔断"));
                    } else {
                        let hits = g.recovery_hits;
                        g.state = "recovering".into();
                        g.trip_reason = Some(format!("出口已回到 {actual}，自动恢复防抖复检 ({hits}/{threshold})"));
                        drop(g);
                        self.push_log("warn", format!("自动恢复校验 ({hits}/{threshold})：出口回到 {actual}，等待二次复检..."));
                    }
                } else {
                    g.state = "open".into();
                    g.recovery_hits = threshold;
                    g.trip_reason = None;
                    if prev_state != "open" {
                        drop(g);
                        self.push_log("ok", format!("出口校验通过：{actual} == 锁定静态 IP，Net Cage 放行中"));
                    }
                }
            }
            (Some(actual), None) => {
                // Exit uses a domain without manual IP pin: verify proxy is reachable and report IP
                g.observed_ip = Some(actual.to_string());
                g.timeout_streak = 0;
                g.state = "open".into();
                g.recovery_hits = threshold;
                g.trip_reason = None;
                if prev_state != "open" {
                    drop(g);
                    self.push_log("warn", format!("出口可达 ({actual})；建议在「中转与静态出口」固定预期 IP 以开启漂移熔断"));
                }
            }
            (Some(actual), Some(exp)) => {
                // IP DRIFT! INSTANT FAIL-CLOSED TRIP!
                g.observed_ip = Some(actual.to_string());
                g.state = "tripped".into();
                g.recovery_hits = 0;
                g.timeout_streak = 0;
                g.trip_reason = Some(format!("出口 IP 波动：{actual} ≠ 锁定 IP {exp}，已强制熔断拦截"));
                let active = self.active_conns.load(Ordering::Relaxed);
                drop(g);
                self.kill_all_tunnels();
                self.push_log("err", format!("🚨 熔断触发！出口漂移 {actual} ≠ {exp}，已立即切断 {active} 条活跃连接"));
            }
            (None, _) => {
                g.observed_ip = None;
                if prev_state == "tripped" || prev_state == "recovering" {
                    // Already fail-closed: a failed probe only resets the recovery streak.
                    g.state = "tripped".into();
                    g.recovery_hits = 0;
                    g.timeout_streak = 0;
                    g.trip_reason = Some("出口探测超时或链路中断，已强制熔断拦截（绝不放行直连）".into());
                    drop(g);
                    self.kill_all_tunnels();
                    return;
                }
                // A timeout is not a leak (egress is unreachable, nothing wrong escapes):
                // tolerate one flaky probe, trip on two consecutive timeouts.
                g.timeout_streak = g.timeout_streak.saturating_add(1);
                if g.timeout_streak < 2 {
                    let hits = g.timeout_streak;
                    drop(g);
                    self.push_log("warn", format!("出口探测超时 ({hits}/2)：连续再次超时才熔断（IP 漂移仍立即熔断）"));
                    return;
                }
                g.state = "tripped".into();
                g.recovery_hits = 0;
                g.timeout_streak = 0;
                g.trip_reason = Some("出口探测超时或链路中断，已强制熔断拦截（绝不放行直连）".into());
                let active = self.active_conns.load(Ordering::Relaxed);
                drop(g);
                self.kill_all_tunnels();
                self.push_log("err", format!("🚨 出口探测连续超时，门卫已熔断并切断 {active} 条连接"));
            }
        }
    }
}

fn parse_egress_response(text: &str, is_trace: bool) -> Option<(IpAddr, Option<String>)> {
    if is_trace {
        let ip = text
            .lines()
            .find_map(|l| l.strip_prefix("ip="))
            .and_then(|s| s.trim().parse::<IpAddr>().ok());
        let cc = text
            .lines()
            .find_map(|l| l.strip_prefix("loc="))
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() == 2 && s.chars().all(|c| c.is_ascii_alphabetic()));
        ip.map(|ip| (ip, cc))
    } else {
        text.trim().parse::<IpAddr>().ok().map(|ip| (ip, None))
    }
}

/// Probe actual egress IP and ISO-2 country code through Mihomo's strict-static upstream port.
/// Tries Cloudflare trace first (gives both `ip=` and `loc=` in one request), then falls back to ipify/ifconfig.
pub fn probe_egress_ip(proxy_port: u16) -> Option<(IpAddr, Option<String>)> {
    let endpoints = [
        ("https://1.1.1.1/cdn-cgi/trace", true),
        ("https://api.ipify.org", false),
        ("https://ifconfig.me/ip", false),
    ];
    let started = std::time::Instant::now();

    #[cfg(target_os = "android")]
    {
        for (url, is_trace) in endpoints {
            if started.elapsed() >= Duration::from_secs(7) {
                break;
            }
            let Ok((status, _hdrs, body)) = crate::android_bridge::http_get(
                url,
                Some(proxy_port),
                Some("curl/8.7.1"),
                3000,
                4000,
                4096,
            ) else {
                continue;
            };
            if !(200..300).contains(&status) {
                continue;
            }
            let text = String::from_utf8_lossy(&body);
            if let Some(res) = parse_egress_response(&text, is_trace) {
                return Some(res);
            }
        }
        return None;
    }

    #[cfg(not(target_os = "android"))]
    {
        #[cfg(windows)]
        let curl = {
            let system = std::env::var_os("SystemRoot")?;
            Path::new(&system).join("System32").join("curl.exe")
        };
        #[cfg(not(windows))]
        let curl = Path::new("/usr/bin/curl").to_path_buf();

        let proxy = format!("http://127.0.0.1:{proxy_port}");
        for (url, is_trace) in endpoints {
            // Cap total probe wall-time (~8s) so a dead upstream tunnel fails fast instead of blocking 21s.
            if started.elapsed() >= Duration::from_secs(7) {
                break;
            }
            let mut cmd = Command::new(&curl);
            cmd.args([
                "-4", "--silent", "--fail", "--connect-timeout", "3", "--max-time", "4",
                "--proxy", &proxy,
                url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let out = cmd.output().ok()?;
            if !out.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(res) = parse_egress_response(&text, is_trace) {
                return Some(res);
            }
        }
        None
    }
}

/// Spawn the Gatekeeper TCP listener on `127.0.0.1:<cage_port>`.
pub fn spawn_listener(gate: Arc<Gatekeeper>, cage_port: u16) {
    tokio::spawn(async move {
        let addr = format!("127.0.0.1:{cage_port}");
        let listener = match TcpListener::bind(&addr).await {
            Ok(l) => {
                gate.push_log("ok", format!("Net Cage 门卫代理已启动：{addr}（Fail-Closed 模式）"));
                l
            }
            Err(e) => {
                gate.push_log("err", format!("Net Cage 门卫端口 {addr} 绑定失败：{e}"));
                return;
            }
        };

        loop {
            let Ok((client, _)) = listener.accept().await else { continue };
            let gate = Arc::clone(&gate);
            tokio::spawn(async move {
                handle_client(gate, client).await;
            });
        }
    });
}

async fn handle_client(gate: Arc<Gatekeeper>, mut client: TcpStream) {
    let mut head = [0u8; 4096];
    let n = match tokio::time::timeout(Duration::from_secs(10), client.read(&mut head)).await {
        Ok(Ok(n)) if n > 0 => n,
        _ => return,
    };
    let is_socks5 = head[0] == 0x05;

    // Subscribe before checking the gate so a trip during the upstream handshake
    // also cancels this connection, even if the gate has since recovered.
    let mut kill_rx = gate.kill_tx.subscribe();
    if !gate.is_open() {
        if is_socks5 {
            // Reply SOCKS5 no-acceptable-method (0x05, 0xFF) to abort immediately
            let _ = client.write_all(&[0x05, 0xFF]).await;
        } else {
            let resp = "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\nHopWay Net Cage BLOCKED: egress IP not verified or tripped.\r\n";
            let _ = client.write_all(resp.as_bytes()).await;
        }
        let _ = client.shutdown().await;
        return;
    }

    let upstream_port = gate.inner.lock().unwrap().params.upstream_port;
    let mut upstream = match tokio::time::timeout(
        Duration::from_secs(5),
        TcpStream::connect(("127.0.0.1", upstream_port)),
    )
    .await
    {
        Ok(Ok(s)) => s,
        _ => {
            if is_socks5 {
                let _ = client.write_all(&[0x05, 0xFF]).await;
            } else {
                let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n").await;
            }
            return;
        }
    };

    gate.active_conns.fetch_add(1, Ordering::Relaxed);
    tokio::select! {
        biased;
        _ = kill_rx.changed() => {}
        _ = async {
            upstream.write_all(&head[..n]).await?;
            tokio::io::copy_bidirectional(&mut client, &mut upstream).await
        } => {}
    }

    gate.active_conns.fetch_sub(1, Ordering::Relaxed);
}

/// Spawn the background IP Pinning Watchdog loop that probes egress and emits live snapshots.
pub fn spawn_watchdog<F>(gate: Arc<Gatekeeper>, on_update: F)
where
    F: Fn(GatekeeperSnapshot) + Send + Sync + 'static,
{
    tokio::spawn(async move {
        loop {
            let (interval_secs, core_running, has_exit, upstream_port) = {
                let g = gate.inner.lock().unwrap();
                (
                    g.params.probe_interval_secs.clamp(5, 120),
                    g.params.core_running,
                    g.params.has_exit,
                    g.params.upstream_port,
                )
            };

            if core_running && has_exit {
                let probed = tokio::task::spawn_blocking(move || probe_egress_ip(upstream_port))
                    .await
                    .ok()
                    .flatten();
                gate.apply_probe_outcome(probed);
                on_update(gate.snapshot());
            }

            // Re-read post-probe state & pending timeout streak so:
            // - 1st timeout re-verifies within 2s (fast real-outage detection while ignoring single glitches)
            // - verifying / recovering / tripped probes every 3s for snappy auto-recovery & failover
            let (post_state, post_streak, still_active) = {
                let g = gate.inner.lock().unwrap();
                (
                    g.state.clone(),
                    g.timeout_streak,
                    g.params.core_running && g.params.has_exit,
                )
            };
            let wait_secs = if still_active && post_streak > 0 {
                2
            } else if still_active && matches!(post_state.as_str(), "verifying" | "recovering" | "tripped") {
                3
            } else {
                interval_secs
            };

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(wait_secs)) => {}
                _ = gate.probe_notify.notified() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn gate_rejects_closed_requests_and_cuts_an_established_proxy_stream() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let upstream_port = upstream.local_addr().unwrap().port();
        let port = listener.local_addr().unwrap().port();
        let gate = Gatekeeper::new(port, upstream_port);
        let server = Arc::clone(&gate);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                tokio::spawn(handle_client(Arc::clone(&server), client));
            }
        });

        tokio::time::timeout(Duration::from_secs(5), async {
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            client.write_all(b"GET / HTTP/1.0\r\n\r\n").await.unwrap();
            let mut denied = String::new();
            client.read_to_string(&mut denied).await.unwrap();
            assert!(denied.starts_with("HTTP/1.1 503"));

            let pinned: IpAddr = "203.0.113.10".parse().unwrap();
            gate.update_params(WatchdogParams {
                cage_port: port, upstream_port, pinned_ip: Some(pinned), probe_interval_secs: 15,
                recovery_threshold: 2, core_running: true, has_exit: true,
            });
            gate.apply_probe_outcome(Some((pinned, None)));
            let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            client.write_all(b"hello").await.unwrap();
            let (mut peer, _) = upstream.accept().await.unwrap();
            let mut bytes = [0; 5];
            peer.read_exact(&mut bytes).await.unwrap();
            assert_eq!(&bytes, b"hello");
            peer.write_all(b"reply").await.unwrap();
            client.read_exact(&mut bytes).await.unwrap();
            assert_eq!(&bytes, b"reply");

            gate.apply_probe_outcome(None);
            assert!(gate.is_open(), "a single flaky timeout must not trip the gate");
            gate.apply_probe_outcome(None);
            assert_eq!(client.read(&mut bytes).await.unwrap(), 0);
            assert_eq!(peer.read(&mut bytes).await.unwrap(), 0);
        }).await.expect("gate must close both sides of the tunnel");
    }

    #[test]
    fn fail_closed_trips_on_ip_drift_and_requires_two_consecutive_matches_to_auto_recover() {
        let gate = Gatekeeper::new(17899, 17891);
        let pinned: IpAddr = "203.0.113.10".parse().unwrap();
        gate.update_params(WatchdogParams {
            cage_port: 17899,
            upstream_port: 17891,
            pinned_ip: Some(pinned),
            probe_interval_secs: 15,
            recovery_threshold: 2,
            core_running: true,
            has_exit: true,
        });
        assert!(!gate.is_open());

        // First matching probe opens gate
        gate.apply_probe_outcome(Some((pinned, Some("jp".into()))));
        assert!(gate.is_open());
        assert_eq!(gate.snapshot().observed_country.as_deref(), Some("jp"));

        // IP drift immediately trips and closes gate
        gate.apply_probe_outcome(Some(("198.51.100.44".parse().unwrap(), None)));
        assert!(!gate.is_open());
        assert_eq!(gate.snapshot().state, "tripped");

        // First matching probe enters recovering (1/2) — STILL CLOSED
        gate.apply_probe_outcome(Some((pinned, Some("jp".into()))));
        assert!(!gate.is_open());
        assert_eq!(gate.snapshot().state, "recovering");
        assert_eq!(gate.snapshot().recovery_hits, 1);

        // Second consecutive matching probe auto-recovers (2/2) — OPEN
        gate.apply_probe_outcome(Some((pinned, Some("jp".into()))));
        assert!(gate.is_open());
        assert_eq!(gate.snapshot().state, "open");
    }

    #[test]
    fn timeout_trips_only_after_two_consecutive_failures_and_success_resets_streak() {
        let gate = Gatekeeper::new(17899, 17891);
        let pinned: IpAddr = "203.0.113.10".parse().unwrap();
        gate.update_params(WatchdogParams {
            cage_port: 17899,
            upstream_port: 17891,
            pinned_ip: Some(pinned),
            probe_interval_secs: 15,
            recovery_threshold: 2,
            core_running: true,
            has_exit: true,
        });
        gate.apply_probe_outcome(Some((pinned, None)));
        assert!(gate.is_open());

        // One timeout tolerated; a success in between resets the streak.
        gate.apply_probe_outcome(None);
        assert!(gate.is_open());
        gate.apply_probe_outcome(Some((pinned, None)));
        gate.apply_probe_outcome(None);
        assert!(gate.is_open());
        // Second consecutive timeout trips.
        gate.apply_probe_outcome(None);
        assert_eq!(gate.snapshot().state, "tripped");

        // Recover, then verify IP drift still trips instantly with an empty streak.
        gate.apply_probe_outcome(Some((pinned, None)));
        gate.apply_probe_outcome(Some((pinned, None)));
        assert!(gate.is_open());
        gate.apply_probe_outcome(Some(("198.51.100.44".parse().unwrap(), None)));
        assert_eq!(gate.snapshot().state, "tripped");
    }
}
