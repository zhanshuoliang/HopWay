pub mod android_bridge;
mod firewall;
mod gatekeeper;
mod launcher;
mod logger;
mod migrate;
mod mihomo_core;
mod node_uri;
mod store;
mod sysproxy;
#[cfg(not(target_os = "android"))]
mod tray_icon;
mod updater;

use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
#[cfg(not(target_os = "android"))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State,
};
#[cfg(target_os = "android")]
use tauri::{Emitter, Manager, State};

struct RuntimeState {
    config: Mutex<store::HopWayConfig>,
    mihomo: Arc<mihomo_core::MihomoManager>,
    gatekeeper: Arc<gatekeeper::Gatekeeper>,
    logger: Arc<logger::PersistentLogger>,
    sysproxy: sysproxy::SystemProxyGuard,
    launched_cage_apps: Mutex<Vec<launcher::TrackedCagedProcess>>,
    exit_cleaned: AtomicBool,
    relay_failover: Mutex<RelayFailoverState>,
}

/// Tracks exit-leg auto failover: static ISP exits (LinkStatic etc.) silently drop some airport
/// egress ranges, so a relay that passes general health checks can still black-hole the exit
/// chain. Recently-failed relays get a cooldown so rotation explores new lines instead of
/// oscillating between two dead ends.
struct RelayFailoverState {
    last_rotate: Option<std::time::Instant>,
    rotating: bool,
    failed: Vec<(String, std::time::Instant)>,
    outage_attempts: u32,
    last_sub_refresh: Option<std::time::Instant>,
}

impl Default for RelayFailoverState {
    fn default() -> Self {
        Self {
            last_rotate: None,
            rotating: false,
            failed: Vec::new(),
            outage_attempts: 0,
            last_sub_refresh: None,
        }
    }
}

#[cfg(not(target_os = "android"))]
struct TrayInner {
    tray: TrayIcon<tauri::Wry>,
    status_item: MenuItem<tauri::Wry>,
    route_item: MenuItem<tauri::Wry>,
    core_item: MenuItem<tauri::Wry>,
    sysproxy_item: MenuItem<tauri::Wry>,
    mode_rule_item: MenuItem<tauri::Wry>,
    mode_global_item: MenuItem<tauri::Wry>,
    mode_direct_item: MenuItem<tauri::Wry>,
    widget_item: MenuItem<tauri::Wry>,
    last_visual: Option<tray_icon::TrayVisualState>,
    last_tooltip: String,
}

#[cfg(not(target_os = "android"))]
struct TrayHandles(Mutex<Option<TrayInner>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct WidgetDockInfo {
    dock: String, // "float" | "top" | "right" | "left"
    expanded: bool,
}

struct WidgetDockInner {
    dock: String,
    expanded: bool,
    move_seq: u64,
    ignore_move_until: std::time::Instant,
}

struct WidgetDockState(Mutex<WidgetDockInner>);

impl Default for WidgetDockState {
    fn default() -> Self {
        Self(Mutex::new(WidgetDockInner {
            dock: "float".into(),
            expanded: false,
            move_seq: 0,
            ignore_move_until: std::time::Instant::now(),
        }))
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppOverview {
    app_version: String,
    platform: String,
    android_ai_apps: Vec<android_bridge::AndroidAiAppStatus>,
    store: store::StoreView,
    core: mihomo_core::CoreStatus,
    gate: gatekeeper::GatekeeperSnapshot,
    system_proxy: sysproxy::SystemProxyStatus,
    detected: launcher::DetectedPaths,
    launched_cage_app_ids: Vec<String>,
    verge_import_available: bool,
    is_elevated: bool,
    launch_at_login: bool,
}

pub(crate) fn region_from_node_name(name: &str) -> Option<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut flags = HashSet::new();
    for pair in chars.windows(2) {
        let a = pair[0] as u32;
        let b = pair[1] as u32;
        if (0x1f1e6..=0x1f1ff).contains(&a) && (0x1f1e6..=0x1f1ff).contains(&b) {
            flags.insert(format!(
                "{}{}",
                (b'a' + (a - 0x1f1e6) as u8) as char,
                (b'a' + (b - 0x1f1e6) as u8) as char
            ));
        }
    }
    if flags.len() == 1 {
        return flags.into_iter().next();
    }
    if !flags.is_empty() {
        return None;
    }
    let lower = name.to_lowercase();
    let tokens: HashSet<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    let hints: &[(&str, &[&str], &[&str])] = &[
        ("hk", &["香港", "hong kong"], &["hk", "hkg"]),
        ("jp", &["日本", "东京", "東京", "大阪", "osaka", "tokyo"], &["jp", "jpn"]),
        ("sg", &["新加坡", "singapore"], &["sg", "sgp"]),
        ("tw", &["台湾", "台灣", "taiwan"], &["tw", "twn"]),
        ("us", &["美国", "美國", "洛杉矶", "圣何塞", "united states"], &["us", "usa"]),
        ("gb", &["英国", "英國", "伦敦", "united kingdom"], &["uk", "gb"]),
        ("kr", &["韩国", "韓國", "首尔", "south korea"], &["kr", "kor"]),
        ("de", &["德国", "德國", "germany"], &["de", "deu"]),
        ("fr", &["法国", "法國", "france"], &["fr", "fra"]),
        ("ca", &["加拿大", "canada"], &["ca", "can"]),
        ("au", &["澳大利亚", "澳洲", "australia"], &["au", "aus"]),
        ("nl", &["荷兰", "荷蘭", "netherlands"], &["nl", "nld"]),
    ];
    let matches: Vec<&str> = hints
        .iter()
        .filter_map(|(code, words, codes)| {
            (words.iter().any(|w| lower.contains(w)) || codes.iter().any(|t| tokens.contains(t)))
                .then_some(*code)
        })
        .collect();
    if matches.len() == 1 { Some(matches[0].to_owned()) } else { None }
}

fn app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|_| "无法定位 HopWay 数据目录".into())
}

fn config_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app_data_dir(app)?.join("hopway-v2.dat"))
}

fn sync_watchdog(state: &RuntimeState, cfg: &store::HopWayConfig) {
    let pinned_ip = cfg
        .effective_pinned_ip()
        .and_then(|s| s.parse::<IpAddr>().ok());
    state.gatekeeper.update_params(gatekeeper::WatchdogParams {
        cage_port: cfg.cage_port,
        upstream_port: cfg.mihomo_cage_port,
        pinned_ip,
        probe_interval_secs: cfg.probe_interval_secs,
        recovery_threshold: cfg.recovery_threshold,
        core_running: state.mihomo.is_running(),
        has_exit: cfg.resolve_active_exit().is_some(),
    });
}

/// React to watchdog snapshots: on a *link-dead* trip (probe timeout, not IP drift / drill)
/// rotate the active relay (only when `fallback_enabled` is true!) so the exit chain gets a
/// source IP range the static exit accepts. On a clean `open` the cooldown list is cleared and
/// the actual leaf relay serving traffic inside Mihomo is persisted as proven-good (`relay_good`).
fn on_gate_snapshot(app: &tauri::AppHandle, snap: &gatekeeper::GatekeeperSnapshot) {
    let Some(st) = app.try_state::<RuntimeState>() else { return };
    // Keep the kernel-level Fail-Closed `HopWay-Static` gate strictly synchronized with Watchdog state
    // so Android TUN apps (Claude / ChatGPT) and domain-pinned traffic cut instantly on drift/timeout.
    {
        let has_exit = st.config.lock().unwrap().resolve_active_exit().is_some();
        let want_open = snap.state == "open" && has_exit;
        let sever = snap.state == "tripped";
        let mihomo_gate = Arc::clone(&st.mihomo);
        tauri::async_runtime::spawn(async move {
            mihomo_gate.set_static_gate(want_open, sever).await;
        });
    }
    if snap.state == "open" {
        {
            let mut fo = st.relay_failover.lock().unwrap();
            fo.failed.clear();
            fo.outage_attempts = 0;
        }
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move {
            let Some(st) = app2.try_state::<RuntimeState>() else { return };
            let live_leaf = st.mihomo.current_effective_relay().await;
            let Ok(path) = config_file(&app2) else { return };
            let mut cfg = st.config.lock().unwrap();
            let valid_names: HashSet<String> = cfg
                .collect_relay_proxies()
                .into_iter()
                .map(|(n, _, _)| n)
                .collect();
            let chosen = live_leaf
                .filter(|n| valid_names.contains(n))
                .or_else(|| cfg.active_relay.clone().filter(|n| valid_names.contains(n)));
            if let Some(cur) = chosen {
                if cfg.relay_good.first() != Some(&cur) {
                    cfg.relay_good.retain(|n| n != &cur);
                    cfg.relay_good.insert(0, cur);
                    cfg.relay_good.truncate(8);
                    let _ = store::save(&path, &cfg);
                }
            }
        });
        return;
    }
    if snap.state != "tripped" {
        return;
    }
    let reason = snap.trip_reason.as_deref().unwrap_or("");
    if !reason.contains("链路中断") {
        return; // IP drift or drill: relay selection is not the problem
    }
    let (fb_on, refresh_on) = {
        let cfg = st.config.lock().unwrap();
        (cfg.fallback_enabled, cfg.auto_refresh_on_fail)
    };
    if !fb_on && !refresh_on {
        return; // Both auto-failover and auto-refresh-on-fail are explicitly turned off
    }
    let now = std::time::Instant::now();
    {
        let mut fo = st.relay_failover.lock().unwrap();
        if fo.rotating {
            return;
        }
        if let Some(t) = fo.last_rotate {
            // Short post-swap settle window (6s) so the triggered probe finishes before rotating again.
            if now.duration_since(t) < std::time::Duration::from_secs(6) {
                return;
            }
        }
        fo.rotating = true;
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(st) = app2.try_state::<RuntimeState>() else { return };
        let result = rotate_relay_once(&app2, &st).await;
        {
            let mut fo = st.relay_failover.lock().unwrap();
            fo.rotating = false;
            fo.last_rotate = Some(std::time::Instant::now());
        }
        if let Err(e) = result {
            st.gatekeeper.push_log("warn", format!("出口链路自动换线失败：{e}"));
        }
    });
}

/// Refresh enabled URL subscriptions, reload Mihomo if updated, speed-test all relay nodes
/// concurrently (emitting live UI delays), and hot-swap into the lowest-latency reachable node.
async fn auto_refresh_and_pick_fastest(app: &tauri::AppHandle, st: &RuntimeState) -> Result<bool, String> {
    let dir = app_data_dir(app)?;
    let path = config_file(app)?;
    let jobs: Vec<(String, String, String, String, bool, Option<String>)> = {
        let cfg = st.config.lock().unwrap();
        let mut list = Vec::new();
        for (hop, subs) in [("relay", &cfg.relay_subscriptions), ("exit", &cfg.exit_subscriptions)] {
            for s in subs {
                if s.enabled && s.source_kind == "url" && !s.url.trim().is_empty() {
                    list.push((hop.to_owned(), s.id.clone(), s.name.clone(), s.url.clone(), s.use_proxy, s.user_agent.clone()));
                }
            }
        }
        list
    };

    st.gatekeeper.push_log(
        "info",
        if jobs.is_empty() {
            "🔄 链路持续中断：正在并发测速全部中转节点并自动优选...".to_string()
        } else {
            format!("🔄 链路持续中断：正在自动刷新 {} 个远程订阅并重新测速优选...", jobs.len())
        },
    );

    let daily_port = st.config.lock().unwrap().daily_port;
    let core_up = st.mihomo.is_running();
    let mut updated_subs = 0usize;
    let mut total_fetched_nodes = 0usize;
    let mut fetched_items = Vec::new();

    for (hop, id, name, url, use_proxy, ua) in jobs {
        // When proxy is currently dead, only offer daily_port if the user explicitly set `use_proxy`,
        // avoiding a wasted 15s fallback stall on dead :7897 for normal direct airport URLs.
        let dp = if core_up && use_proxy { Some(daily_port) } else { None };
        if let Ok(Ok(fetched)) = tauri::async_runtime::spawn_blocking(move || {
            store::fetch_subscription_smart(&url, use_proxy, dp, ua.as_deref())
        })
        .await
        {
            updated_subs += 1;
            total_fetched_nodes += fetched.proxies.len();
            fetched_items.push((hop, id, name, fetched));
        }
    }

    if !fetched_items.is_empty() {
        let cfg_clone = {
            let mut cfg = st.config.lock().unwrap();
            for (hop, id, name, fetched) in fetched_items {
                let _ = cfg.upsert_subscription_ex(&hop, Some(id), name, String::new(), fetched.proxies, None, None, None, None, fetched.sub_info);
            }
            cfg.reconcile_selections();
            store::save(&path, &cfg)?;
            cfg.clone()
        };
        if st.mihomo.is_running() {
            let mihomo = Arc::clone(&st.mihomo);
            let c = cfg_clone.clone();
            let d = dir.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await;
        }
        // Fresh subscription may contain rotated server IPs/ports, so clear old failure cooldowns.
        st.relay_failover.lock().unwrap().failed.clear();
        sync_watchdog(st, &cfg_clone);
        st.gatekeeper.push_log(
            "ok",
            format!("已自动更新 {updated_subs} 个订阅（共 {total_fetched_nodes} 个节点），正在测速筛选最快线路..."),
        );
    }

    let (relay_names, starred_pool) = {
        let cfg = st.config.lock().unwrap();
        let names: Vec<String> = cfg.collect_relay_proxies().into_iter().map(|(n, _, _)| n).collect();
        (names, cfg.fallback_pool.clone())
    };
    if relay_names.is_empty() || !st.mihomo.is_running() {
        emit_overview(app, st);
        return Ok(false);
    }

    let total = relay_names.len();
    let app_emit = app.clone();
    let delays = st
        .mihomo
        .test_relay_delays_streaming(relay_names, move |name, delay| {
            let _ = app_emit.emit(
                "hopway:relay-delay",
                RelayDelayEvent {
                    name: name.to_owned(),
                    delay: delay.map(|v| v as i64).unwrap_or(-1),
                },
            );
        })
        .await;

    let failed_set: HashSet<String> = st
        .relay_failover
        .lock()
        .unwrap()
        .failed
        .iter()
        .map(|(n, _)| n.clone())
        .collect();

    let mut reachable: Vec<(String, u64)> = delays
        .into_iter()
        .filter_map(|(n, d)| d.map(|ms| (n, ms)))
        .collect();
    reachable.sort_by_key(|(_, ms)| *ms);
    let reachable_cnt = reachable.len();

    // Prefer fastest reachable starred node (not recently failed on exit leg), then fastest overall reachable node.
    let best = reachable
        .iter()
        .find(|(n, _)| starred_pool.contains(n) && !failed_set.contains(n))
        .or_else(|| reachable.iter().find(|(n, _)| !failed_set.contains(n)))
        .or_else(|| reachable.first())
        .cloned();

    if let Some((best_name, best_ms)) = best {
        {
            let mut cfg = st.config.lock().unwrap();
            cfg.active_relay = Some(best_name.clone());
            store::save(&path, &cfg)?;
        }
        st.mihomo.hot_swap_relay(&best_name, false).await?;
        st.gatekeeper.push_log(
            "ok",
            format!("⚡ 自动测速优选完成（{reachable_cnt}/{total} 可达）→ 已切至「{best_name}」({best_ms} ms)，正在复检出口..."),
        );
        st.gatekeeper.trigger_probe();
        emit_overview(app, st);
        Ok(true)
    } else {
        st.gatekeeper.push_log(
            "warn",
            format!("自动刷新测速完成：0/{total} 个中转节点可达，请检查本机网络或稍后自动重试"),
        );
        emit_overview(app, st);
        Ok(false)
    }
}

async fn rotate_relay_once(app: &tauri::AppHandle, st: &RuntimeState) -> Result<(), String> {
    const SUB_REFRESH_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(600);

    let path = config_file(app)?;
    let (candidates, current, fallback_enabled, auto_refresh_on_fail) = {
        let cfg = st.config.lock().unwrap();
        let names: Vec<String> = cfg.collect_relay_proxies().into_iter().map(|(n, _, _)| n).collect();
        (names, cfg.active_relay.clone(), cfg.fallback_enabled, cfg.auto_refresh_on_fail)
    };
    if !fallback_enabled && !auto_refresh_on_fail {
        return Ok(());
    }

    let now = std::time::Instant::now();
    let can_refresh_now = {
        let fo = st.relay_failover.lock().unwrap();
        auto_refresh_on_fail
            && fo.last_sub_refresh.map(|t| now.duration_since(t) >= SUB_REFRESH_COOLDOWN).unwrap_or(true)
    };
    let attempts_so_far = st.relay_failover.lock().unwrap().outage_attempts;

    // Trigger auto-subscription-refresh + full speed-test when:
    // - user only enabled `auto_refresh_on_fail` (manual relay mode), OR
    // - relay pool is empty, OR
    // - >= 2 quick relay rotations already failed in this outage episode!
    if can_refresh_now && (!fallback_enabled || candidates.is_empty() || attempts_so_far >= 2) {
        st.relay_failover.lock().unwrap().last_sub_refresh = Some(now);
        if auto_refresh_and_pick_fastest(app, st).await? {
            return Ok(());
        }
    }

    if !fallback_enabled {
        return Ok(());
    }
    if candidates.is_empty() {
        return Err("没有可用中转节点，无法自动换线".into());
    }
    let effective_current = st
        .mihomo
        .current_effective_relay()
        .await
        .filter(|n| candidates.contains(n))
        .or(current);
    let (pick, exhausted_all) = {
        let mut fo = st.relay_failover.lock().unwrap();
        fo.failed.retain(|(_, t)| now.duration_since(*t) < std::time::Duration::from_secs(600));
        let failed: HashSet<String> = fo.failed.iter().map(|(n, _)| n.clone()).collect();
        let starred: Vec<String> = {
            let cfg = st.config.lock().unwrap();
            cfg.fallback_pool.iter().filter(|n| candidates.contains(n)).cloned().collect()
        };
        let good: Vec<String> = {
            let cfg = st.config.lock().unwrap();
            cfg.relay_good.iter().filter(|n| candidates.contains(n)).cloned().collect()
        };
        let mut ordered = starred;
        for n in good.iter().chain(candidates.iter()) {
            if !ordered.contains(n) {
                ordered.push(n.clone());
            }
        }
        let mut pick = ordered
            .iter()
            .find(|n| Some((*n).clone()) != effective_current && !failed.contains(*n))
            .cloned();
        let mut exhausted = false;
        if pick.is_none() {
            exhausted = true;
            // Every line already failed recently: forget the cooldown and keep exploring.
            fo.failed.clear();
            pick = ordered.into_iter().find(|n| Some(n.clone()) != effective_current);
        }
        let Some(pick) = pick else { return Err("所有中转均已尝试失败".into()) };
        if let Some(cur) = &effective_current {
            fo.failed.push((cur.clone(), now));
        }
        fo.outage_attempts = fo.outage_attempts.saturating_add(1);
        (pick, exhausted)
    };

    // If all candidates were exhausted (e.g. single-node / 2-node sub) and refresh hasn't run yet, run it now!
    if exhausted_all && can_refresh_now {
        st.relay_failover.lock().unwrap().last_sub_refresh = Some(std::time::Instant::now());
        if auto_refresh_and_pick_fastest(app, st).await? {
            return Ok(());
        }
    }

    {
        let mut cfg = st.config.lock().unwrap();
        cfg.active_relay = Some(pick.clone());
        store::save(&path, &cfg)?;
    }
    st.mihomo.hot_swap_relay(&pick, false).await?;
    let attempts = st.relay_failover.lock().unwrap().failed.len();
    st.gatekeeper.push_log("info", format!("出口链路中断，自动换线 → {pick}（累计尝试 {attempts} 条，正在复检）"));
    st.gatekeeper.trigger_probe();
    emit_overview(app, st);
    Ok(())
}

#[cfg(target_os = "android")]
fn update_tray(app: &tauri::AppHandle, cfg: &store::HopWayConfig, gate: &gatekeeper::GatekeeperSnapshot) {
    let core_running = app
        .try_state::<RuntimeState>()
        .map(|st| st.mihomo.is_running())
        .unwrap_or(gate.state != "core_stopped");
    let ip = gate
        .pinned_ip
        .as_deref()
        .or(gate.observed_ip.as_deref())
        .unwrap_or("未锁定");
    let title = if !core_running {
        "HopWay · 已停止".to_owned()
    } else {
        match gate.state.as_str() {
            "open" => format!("🟢 出口已锁定 · {ip}"),
            "tripped" => "🔴 已熔断拦截（严禁直连泄露）".to_owned(),
            "recovering" => "🟠 自动恢复复检中...".to_owned(),
            "verifying" => "🟠 正在校验静态出口...".to_owned(),
            _ => "🔵 日常代理运行中（待配静态出口）".to_owned(),
        }
    };
    let mode_label = if cfg.android_vpn_mode == "ai_only" { "AI 专属护航" } else { "全局智能分流" };
    let relay = cfg.active_relay.as_deref().unwrap_or("未选中转");
    let subtitle = if gate.state == "tripped" {
        gate.trip_reason.clone().unwrap_or_else(|| format!("模式：{mode_label} · 已切断 AI 连接"))
    } else {
        format!("模式：{mode_label} · 中转：{relay}")
    };
    android_bridge::update_vpn_notification(&title, &subtitle, &gate.state);
}

#[cfg(not(target_os = "android"))]
fn update_tray(app: &tauri::AppHandle, cfg: &store::HopWayConfig, gate: &gatekeeper::GatekeeperSnapshot) {
    let core_running = app
        .try_state::<RuntimeState>()
        .map(|st| st.mihomo.is_running())
        .unwrap_or(gate.state != "core_stopped");
    let tun_active = cfg.tun_enabled && firewall::is_elevated();
    let visual = tray_icon::TrayVisualState::from_runtime(&gate.state, core_running, tun_active);

    let Some(handles) = app.try_state::<TrayHandles>() else { return };
    if let Ok(mut guard) = handles.0.lock() {
        if let Some(inner) = guard.as_mut() {
            let tun_suffix = if core_running && tun_active { " · TUN" } else { "" };
            let state_label = match gate.state.as_str() {
                "open" => format!("🟢 Net Cage：已锁定放行{tun_suffix}"),
                "tripped" => "🔴 Net Cage：已熔断拦截（断开保护）".into(),
                "recovering" => "🟠 Net Cage：自动恢复复检中".into(),
                "verifying" => "🟠 Net Cage：正在校验出口".into(),
                "unconfigured" if core_running => format!("🔵 日常代理运行中{tun_suffix}（待配静态出口）"),
                "unconfigured" => "⚪ Net Cage：待配置静态出口".into(),
                _ => "⚪ Net Cage：内核已停止".into(),
            };
            let relay = cfg.active_relay.as_deref().unwrap_or("未选中转");
            let ip = gate
                .pinned_ip
                .as_deref()
                .or(gate.observed_ip.as_deref())
                .unwrap_or("未锁定");
            let route_text = format!("链路：{relay} → {ip}");
            let tooltip = match gate.state.as_str() {
                "tripped" => {
                    let reason = gate.trip_reason.as_deref().unwrap_or("出口异常已阻断");
                    format!("HopWay · 已熔断拦截\n{reason}")
                }
                _ if !core_running => "HopWay · 内核已停止（点击打开菜单）".into(),
                _ => format!("HopWay · {}\n{route_text}", state_label.trim_start_matches(|c: char| !c.is_ascii_alphabetic() && !('\u{4e00}'..='\u{9fff}').contains(&c)).trim()),
            };

            let _ = inner.status_item.set_text(&state_label);
            let _ = inner.route_item.set_text(&route_text);
            let _ = inner.core_item.set_text(if core_running { "⏹ 停止双跳护航" } else { "▶ 启动双跳护航" });
            let sys_on = sysproxy::read_status(cfg.daily_port).matches_hopway;
            let _ = inner.sysproxy_item.set_text(if sys_on { "✓ 系统代理：已开启" } else { "○ 系统代理：已关闭" });
            let _ = inner.mode_rule_item.set_text(if cfg.daily_mode == "rule" { "● 智能分流（国内直连）" } else { "   智能分流（国内直连）" });
            let _ = inner.mode_global_item.set_text(if cfg.daily_mode == "global" { "● 全局静态" } else { "   全局静态" });
            let _ = inner.mode_direct_item.set_text(if cfg.daily_mode == "direct" { "● 直连" } else { "   直连" });
            let widget_visible = app
                .get_webview_window("widget")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            let _ = inner.widget_item.set_text(if widget_visible { "📌 隐藏贴边小组件" } else { "📌 显示贴边小组件" });
            if inner.last_visual != Some(visual) {
                let _ = inner.tray.set_icon(Some(tray_icon::icon_for_state(visual)));
                inner.last_visual = Some(visual);
            }
            if inner.last_tooltip != tooltip {
                let _ = inner.tray.set_tooltip(Some(&tooltip));
                inner.last_tooltip = tooltip;
            }
        }
    };
}

fn launched_ids(state: &RuntimeState) -> Vec<String> {
    let mut tracked = state.launched_cage_apps.lock().unwrap();
    tracked.retain_mut(launcher::TrackedCagedProcess::is_running);
    let mut ids: Vec<String> = tracked.iter().map(|p| p.app_id.clone()).collect();
    ids.sort();
    ids.dedup();
    ids
}

fn cleanup_on_exit(state: &RuntimeState) {
    if state.exit_cleaned.swap(true, Ordering::SeqCst) {
        return;
    }
    let mut tracked = {
        let mut g = state.launched_cage_apps.lock().unwrap();
        std::mem::take(&mut *g)
    };
    if !tracked.is_empty() {
        let names: Vec<String> = tracked.iter().map(|t| t.app_name.clone()).collect();
        let closed = launcher::terminate_caged_processes(&mut tracked);
        state.logger.append(
            "info",
            Some("cage"),
            format!("HopWay 退出：已同步关闭 {closed} 个由 AI Cage 启动的应用（{}）", names.join("、")),
        );
    }
    state.mihomo.stop();
    let daily_port = state.config.lock().unwrap().daily_port;
    state.sysproxy.restore_on_exit();
    state.sysproxy.disable_if_pointing_to(daily_port);
    sysproxy::flush_system_dns();
    state.logger.append("info", Some("system"), "HopWay 已退出，已停止内置 Mihomo 并恢复日常系统代理");
}

fn build_overview(app: &tauri::AppHandle, state: &RuntimeState) -> Result<AppOverview, String> {
    let dir = app_data_dir(app)?;
    let cfg = state.config.lock().unwrap().clone();
    let core = state.mihomo.status(&cfg, &dir);
    let gate = state.gatekeeper.snapshot();
    let system_proxy = sysproxy::read_status(cfg.daily_port);
    let detected = launcher::detect_environment();
    update_tray(app, &cfg, &gate);
    let platform = if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
    .to_owned();
    let android_ai_apps = if cfg!(target_os = "android") {
        android_bridge::list_installed_ai_apps(&cfg.android_ai_packages)
    } else {
        Vec::new()
    };
    Ok(AppOverview {
        app_version: updater::current_version().to_owned(),
        platform,
        android_ai_apps,
        store: cfg.to_view(),
        core,
        gate,
        system_proxy,
        detected,
        launched_cage_app_ids: launched_ids(state),
        verge_import_available: migrate::has_verge_config(),
        is_elevated: firewall::is_elevated(),
        launch_at_login: sysproxy::read_launch_at_login(),
    })
}

fn emit_overview(app: &tauri::AppHandle, state: &RuntimeState) {
    if let Ok(ov) = build_overview(app, state) {
        let _ = app.emit("hopway:overview", ov);
    }
}

// ---------------- Tauri Commands ----------------

#[tauri::command]
async fn get_overview(app: tauri::AppHandle) -> Result<AppOverview, String> {
    tauri::async_runtime::spawn_blocking(move || build_overview(&app, &app.state::<RuntimeState>()))
        .await
        .map_err(|_| "读取系统状态失败")?
}

#[tauri::command]
async fn list_firewall_rules() -> Result<Vec<firewall::FirewallRuleInfo>, String> {
    tauri::async_runtime::spawn_blocking(firewall::list_rules)
        .await
        .map_err(|_| "读取防火墙规则失败")?
}

#[tauri::command]
async fn import_from_clash_verge(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let (summary, cfg_clone) = {
        let mut cfg = state.config.lock().unwrap();
        let summary = migrate::import_from_verge(&mut cfg)?;
        store::save(&path, &cfg)?;
        (summary, cfg.clone())
    };
    state.gatekeeper.push_log(
        "ok",
        format!(
            "已从 Clash Verge 只读导入：{} 个订阅（{} 个中转节点）、{} 个静态出口节点（已 DPAPI 加密）",
            summary.relay_subs_imported, summary.relay_nodes_imported, summary.exit_nodes_imported
        ),
    );
    let mihomo = Arc::clone(&state.mihomo);
    let c = cfg_clone.clone();
    let d = dir.clone();
    match tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await {
        Ok(Ok(_)) => {
            state.gatekeeper.push_log("ok", "内置 Mihomo 已加载导入的两跳配置，正在校验锁定出口 IP...");
        }
        Ok(Err(e)) => {
            state.gatekeeper.push_log("warn", format!("配置已导入，但自动启动内核失败：{e}"));
        }
        Err(_) => {}
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn save_subscription(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    input: store::SubscriptionInput,
) -> Result<AppOverview, String> {
    let daily_port = {
        let cfg = state.config.lock().unwrap();
        state.mihomo.is_running().then_some(cfg.daily_port)
    };
    let should_fetch = !input.url.trim().is_empty();
    let has_raw = !input.raw_content.trim().is_empty();
    let (proxies, sub_info) = if should_fetch {
        let url_clone = input.url.clone();
        let prefer_proxy = input.use_proxy.unwrap_or(false);
        let ua_clone = input.user_agent.clone();
        let fetched = tauri::async_runtime::spawn_blocking(move || {
            store::fetch_subscription_smart(&url_clone, prefer_proxy, daily_port, ua_clone.as_deref())
        })
        .await
        .map_err(|_| "下载订阅失败")??;
        (fetched.proxies, fetched.sub_info)
    } else if has_raw {
        let parsed = store::parse_subscription(input.raw_content.as_bytes())?;
        (parsed, None)
    } else {
        (Vec::new(), None)
    };

    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let count = proxies.len();
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.upsert_subscription_ex(
            &input.hop,
            input.id,
            input.name.clone(),
            input.url,
            proxies,
            input.source_kind,
            input.auto_update_hours,
            input.use_proxy,
            input.user_agent,
            sub_info,
        )?;
        store::save(&path, &cfg)?;
        cfg.clone()
    };

    let count_note = if count > 0 { format!("（{count} 个节点）") } else { String::new() };
    state.gatekeeper.push_log("ok", format!("已保存{}订阅「{}」{count_note}", if input.hop == "relay" { "中转" } else { "出口" }, input.name));
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let d = dir.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn refresh_subscription(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    hop: String,
    id: String,
) -> Result<AppOverview, String> {
    let (url, name, use_proxy, user_agent, daily_port) = {
        let cfg = state.config.lock().unwrap();
        let list = if hop == "relay" { &cfg.relay_subscriptions } else { &cfg.exit_subscriptions };
        let sub = list.iter().find(|s| s.id == id).ok_or("订阅不存在")?;
        if sub.url.trim().is_empty() {
            return Err("该配置为本地/文本导入，无远程订阅链接可刷新".into());
        }
        (
            sub.url.clone(),
            sub.name.clone(),
            sub.use_proxy,
            sub.user_agent.clone(),
            state.mihomo.is_running().then_some(cfg.daily_port),
        )
    };

    let fetched = tauri::async_runtime::spawn_blocking(move || {
        store::fetch_subscription_smart(&url, use_proxy, daily_port, user_agent.as_deref())
    })
    .await
    .map_err(|_| "刷新订阅失败")??;

    let count = fetched.proxies.len();
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.upsert_subscription_ex(&hop, Some(id), name.clone(), String::new(), fetched.proxies, None, None, None, None, fetched.sub_info)?;
        cfg.reconcile_selections();
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    state.gatekeeper.push_log("ok", format!("已刷新订阅「{name}」（{count} 个节点）"));
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let d = dir.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn refresh_all_subscriptions(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
) -> Result<AppOverview, String> {
    let (targets, daily_port) = {
        let cfg = state.config.lock().unwrap();
        let mut list: Vec<(String, String, String, String, bool, Option<String>)> = Vec::new();
        for s in &cfg.relay_subscriptions {
            if s.enabled && !s.url.trim().is_empty() {
                list.push(("relay".into(), s.id.clone(), s.name.clone(), s.url.clone(), s.use_proxy, s.user_agent.clone()));
            }
        }
        for s in &cfg.exit_subscriptions {
            if s.enabled && !s.url.trim().is_empty() {
                list.push(("exit".into(), s.id.clone(), s.name.clone(), s.url.clone(), s.use_proxy, s.user_agent.clone()));
            }
        }
        (list, state.mihomo.is_running().then_some(cfg.daily_port))
    };

    if targets.is_empty() {
        return Err("没有可刷新的远程 URL 订阅".into());
    }

    let mut updated_subs = 0usize;
    let mut total_nodes = 0usize;
    let mut failed_names: Vec<String> = Vec::new();
    let mut results: Vec<(String, String, String, store::FetchedSubscription)> = Vec::new();

    for (hop, id, name, url, use_proxy, ua) in targets {
        let res = tauri::async_runtime::spawn_blocking(move || {
            store::fetch_subscription_smart(&url, use_proxy, daily_port, ua.as_deref())
        })
        .await;
        match res {
            Ok(Ok(fetched)) => {
                updated_subs += 1;
                total_nodes += fetched.proxies.len();
                results.push((hop, id, name, fetched));
            }
            _ => failed_names.push(name),
        }
    }

    if updated_subs == 0 {
        return Err(format!("全部订阅刷新失败：{}", failed_names.join("、")));
    }

    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        for (hop, id, name, fetched) in results {
            let _ = cfg.upsert_subscription_ex(&hop, Some(id), name, String::new(), fetched.proxies, None, None, None, None, fetched.sub_info);
        }
        cfg.reconcile_selections();
        store::save(&path, &cfg)?;
        cfg.clone()
    };

    let fail_note = if failed_names.is_empty() {
        String::new()
    } else {
        format!("，{} 失败", failed_names.join("、"))
    };
    state.gatekeeper.push_log("ok", format!("已批量刷新 {updated_subs} 个订阅（共 {total_nodes} 个节点{fail_note}）"));
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let d = dir.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn toggle_subscription_enabled(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    hop: String,
    id: String,
    enabled: bool,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.toggle_subscription_enabled(&hop, &id, enabled)?;
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn delete_subscription(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    hop: String,
    id: String,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.remove_subscription(&hop, &id)?;
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    state.gatekeeper.push_log("info", "已删除订阅并重新整理节点列表");
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn save_custom_proxy(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    input: store::CustomProxyInput,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let hop_label = if input.hop == "relay" { "中转节点" } else { "静态出口节点" };
    let node_label = input.name.clone();
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        let entry_id = cfg.upsert_custom_proxy(&input)?;
        if input.hop == "exit" {
            cfg.active_exit_ref = Some(format!("custom:{entry_id}"));
        }
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    state.gatekeeper.push_log("ok", format!("已保存{hop_label}「{node_label}」（凭证已 DPAPI 加密）"));
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn delete_custom_proxy(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    hop: String,
    id: String,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.remove_custom_proxy(&hop, &id)?;
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn select_relay(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    relay_name: String,
) -> Result<AppOverview, String> {
    let path = config_file(&app)?;
    let fallback_enabled = {
        let mut cfg = state.config.lock().unwrap();
        cfg.active_relay = Some(relay_name.clone());
        store::save(&path, &cfg)?;
        cfg.fallback_enabled
    };
    // Instant hot-swap via Mihomo REST API without restarting core; exit IP stays pinned!
    if state.mihomo.is_running() {
        state.mihomo.hot_swap_relay(&relay_name, false).await?;
        if fallback_enabled {
            // Keep manual choice immediate; user can keep fallback enabled for failure recovery
            let _ = state.mihomo.set_fallback_mode(false).await;
        }
    }
    state.gatekeeper.push_log("info", format!("热切换中转节点 → {relay_name}（出口 IP 保持锁定，正在复检）"));
    state.gatekeeper.trigger_probe();
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn toggle_fallback_star(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    relay_name: String,
) -> Result<AppOverview, String> {
    let path = config_file(&app)?;
    {
        let mut cfg = state.config.lock().unwrap();
        if let Some(pos) = cfg.fallback_pool.iter().position(|n| n == &relay_name) {
            cfg.fallback_pool.remove(pos);
        } else {
            cfg.fallback_pool.push(relay_name);
        }
        store::save(&path, &cfg)?;
    }
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn select_exit(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    exit_ref: String,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        cfg.active_exit_ref = Some(exit_ref);
        cfg.pinned_exit_ip = None; // reset manual override so new exit's IP auto-pins
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir))
            .await
            .map_err(|_| "重载内核失败")??;
    }
    state.gatekeeper.push_log("info", "已切换静态出口落地节点，正在重新校验锁定 IP");
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn update_settings(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    patch: store::SettingsPatch,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let mut need_restart = false;
    let mut fallback_changed = None;

    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        if let Some(mode) = patch.daily_mode {
            if ["rule", "global", "direct"].contains(&mode.as_str()) && cfg.daily_mode != mode {
                cfg.daily_mode = mode;
                need_restart = true;
            }
        }
        if let Some(tun) = patch.tun_enabled {
            if cfg.tun_enabled != tun {
                cfg.tun_enabled = tun;
                need_restart = true;
            }
        }
        if let Some(fb) = patch.fallback_enabled {
            if cfg.fallback_enabled != fb {
                cfg.fallback_enabled = fb;
                fallback_changed = Some(fb);
            }
        }
        if let Some(arf) = patch.auto_refresh_on_fail {
            if cfg.auto_refresh_on_fail != arf {
                cfg.auto_refresh_on_fail = arf;
                state.gatekeeper.push_log(
                    "info",
                    if arf { "已开启断连自动刷新订阅并测速优选" } else { "已关闭断连自动刷新订阅并测速优选" },
                );
            }
        }
        if let Some(secs) = patch.probe_interval_secs {
            cfg.probe_interval_secs = secs.clamp(5, 120);
        }
        if let Some(th) = patch.recovery_threshold {
            cfg.recovery_threshold = th.clamp(1, 5);
        }
        if patch.clear_pinned_exit_ip == Some(true) {
            cfg.pinned_exit_ip = None;
        } else if let Some(ip) = patch.pinned_exit_ip {
            let trimmed = ip.trim();
            if trimmed.is_empty() {
                cfg.pinned_exit_ip = None;
            } else {
                trimmed.parse::<IpAddr>().map_err(|_| "请输入有效的 IPv4/IPv6 地址")?;
                cfg.pinned_exit_ip = Some(trimmed.to_owned());
            }
        }
        if let Some(rules) = patch.custom_daily_rules {
            cfg.custom_daily_rules = rules;
            need_restart = true;
        }
        if let Some(theme) = patch.theme {
            if theme == "dark" || theme == "light" {
                cfg.theme = theme;
            }
        }
        if let Some(port) = patch.daily_port {
            if port >= 1024 && port != cfg.daily_port {
                cfg.daily_port = port;
                need_restart = true;
            }
        }
        if let Some(v) = patch.auto_start_core {
            cfg.auto_start_core = v;
        }
        if let Some(v) = patch.start_minimized {
            cfg.start_minimized = v;
        }
        if let Some(v) = patch.show_widget_on_start {
            cfg.show_widget_on_start = v;
        }
        if let Some(mode) = patch.android_vpn_mode {
            if ["ai_only", "global"].contains(&mode.as_str()) && cfg.android_vpn_mode != mode {
                cfg.android_vpn_mode = mode;
                need_restart = true;
            }
        }
        if let Some(pkgs) = patch.android_ai_packages {
            let cleaned: Vec<String> = pkgs
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty() && !s.contains('\n') && !s.contains(','))
                .collect();
            if cfg.android_ai_packages != cleaned {
                cfg.android_ai_packages = cleaned;
                if cfg.android_vpn_mode == "ai_only" {
                    need_restart = true;
                }
            }
        }
        if let Some(pkgs) = patch.android_bypass_packages {
            let cleaned: Vec<String> = pkgs
                .into_iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty() && !s.contains('\n') && !s.contains(','))
                .collect();
            if cfg.android_bypass_packages != cleaned {
                cfg.android_bypass_packages = cleaned;
                if cfg.android_vpn_mode == "global" {
                    need_restart = true;
                }
            }
        }
        if let Some(v) = patch.auto_check_update {
            cfg.auto_check_update = v;
        }
        if let Some(url) = patch.update_manifest_url {
            cfg.update_manifest_url = url.trim().to_owned();
        }
        store::save(&path, &cfg)?;
        cfg.clone()
    };

    if let Some(fb) = fallback_changed {
        let _ = state.mihomo.set_fallback_mode(fb).await;
        state.gatekeeper.push_log("info", if fb { "已开启中转故障自动转移" } else { "已切为手动固定中转" });
    }
    if need_restart && state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir))
            .await
            .map_err(|_| "重载内核失败")??;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn start_core(app: tauri::AppHandle, state: State<'_, RuntimeState>) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let cfg = state.config.lock().unwrap().clone();
    let mihomo = Arc::clone(&state.mihomo);
    let c = cfg.clone();
    tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir))
        .await
        .map_err(|_| "启动内核失败")??;
    if cfg.system_proxy_enabled {
        let _ = state.sysproxy.set_enabled(true, cfg.daily_port);
    }
    let tun_note = if cfg.tun_enabled && firewall::is_elevated() { " + TUN 虚拟网卡" } else { "" };
    state.gatekeeper.push_log("ok", format!("内置 Mihomo 启动成功{tun_note}（日常 :{} / Net Cage 上游 :{}）", cfg.daily_port, cfg.mihomo_cage_port));
    sync_watchdog(&state, &cfg);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn stop_core(app: tauri::AppHandle, state: State<'_, RuntimeState>) -> Result<AppOverview, String> {
    state.mihomo.stop();
    let cfg = state.config.lock().unwrap().clone();
    // Cleanly restore & clear any stale system proxy pointing at dead daily_port, and flush TUN Fake-IP DNS cache.
    state.sysproxy.restore_on_exit();
    state.sysproxy.disable_if_pointing_to(cfg.daily_port);
    sysproxy::flush_system_dns();
    sync_watchdog(&state, &cfg);
    state.gatekeeper.push_log("warn", "内置 Mihomo 已停止，已关闭系统代理并刷新 DNS 缓存");
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn download_core(app: tauri::AppHandle, state: State<'_, RuntimeState>) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let proxy = state.mihomo.is_running().then(|| state.config.lock().unwrap().daily_port);
    let saved = tauri::async_runtime::spawn_blocking(move || mihomo_core::download_official_mihomo(&dir, proxy))
        .await
        .map_err(|_| "下载 Mihomo 内核失败")??;
    state.gatekeeper.push_log("ok", format!("已下载官方开源 Mihomo 内核：{}", saved.display()));
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn download_geodata(app: tauri::AppHandle, state: State<'_, RuntimeState>) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let proxy = state.mihomo.is_running().then(|| state.config.lock().unwrap().daily_port);
    let files = tauri::async_runtime::spawn_blocking(move || mihomo_core::download_mrs_geodata(&dir, proxy))
        .await
        .map_err(|_| "下载 MRS 规则集失败")??;
    state.gatekeeper.push_log("ok", format!("已更新 Geodata MRS 规则集：{}", files.join(", ")));
    if state.mihomo.is_running() {
        let cfg = state.config.lock().unwrap().clone();
        let mihomo = Arc::clone(&state.mihomo);
        let d = app_data_dir(&app)?;
        tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&cfg, &d))
            .await
            .map_err(|_| "重载内核失败")??;
    }
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RelayDelayEvent {
    name: String,
    delay: i64,
}

#[tauri::command]
async fn test_single_relay_delay(state: State<'_, RuntimeState>, relay_name: String) -> Result<Option<u64>, String> {
    Ok(state.mihomo.test_single_relay_delay(&relay_name).await)
}

#[tauri::command]
async fn test_relay_delays(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
) -> Result<HashMap<String, Option<u64>>, String> {
    let names: Vec<String> = state
        .config
        .lock()
        .unwrap()
        .collect_relay_proxies()
        .into_iter()
        .map(|(n, _, _)| n)
        .collect();
    let total = names.len();
    let app_emit = app.clone();
    let results = state
        .mihomo
        .test_relay_delays_streaming(names, move |name, delay| {
            let _ = app_emit.emit(
                "hopway:relay-delay",
                RelayDelayEvent {
                    name: name.to_owned(),
                    delay: delay.map(|v| v as i64).unwrap_or(-1),
                },
            );
        })
        .await;
    let reachable: Vec<u64> = results.values().filter_map(|v| *v).collect();
    let fastest = reachable.iter().min().copied();
    let summary = match fastest {
        Some(ms) => format!("中转节点测速完成：{}/{total} 节点可达，最低延迟 {ms} ms", reachable.len()),
        None => format!("中转节点测速完成：0/{total} 节点可达"),
    };
    state.logger.append(if fastest.is_some() { "info" } else { "warn" }, Some("proxy"), summary);
    Ok(results)
}

#[tauri::command]
fn get_logs(state: State<'_, RuntimeState>) -> logger::LogsSnapshot {
    state.logger.snapshot()
}

#[tauri::command]
fn clear_logs(state: State<'_, RuntimeState>) -> Result<logger::LogsSnapshot, String> {
    state.logger.clear()?;
    state.logger.append("info", Some("system"), "用户已手动清空历史日志");
    Ok(state.logger.snapshot())
}

#[tauri::command]
fn open_logs_folder(state: State<'_, RuntimeState>) -> Result<(), String> {
    state.logger.open_folder()
}

#[tauri::command]
fn set_launch_at_login(app: tauri::AppHandle, state: State<'_, RuntimeState>, enabled: bool) -> Result<AppOverview, String> {
    let actual = sysproxy::set_launch_at_login(enabled)?;
    state.gatekeeper.push_log("info", if actual { "已开启开机自启" } else { "已关闭开机自启" });
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
fn set_system_proxy(app: tauri::AppHandle, state: State<'_, RuntimeState>, enabled: bool) -> Result<AppOverview, String> {
    let path = config_file(&app)?;
    let port = {
        let mut cfg = state.config.lock().unwrap();
        cfg.system_proxy_enabled = enabled;
        let _ = store::save(&path, &cfg);
        cfg.daily_port
    };
    state.sysproxy.set_enabled(enabled, port)?;
    state.gatekeeper.push_log(
        "info",
        if enabled {
            format!("已开启 Windows 日常系统代理（127.0.0.1:{port}，国内直连）；Net Cage 独立运行")
        } else {
            "已关闭 Windows 日常系统代理；Net Cage 依然独立锁死运行".into()
        },
    );
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
fn probe_now(state: State<'_, RuntimeState>) -> Result<gatekeeper::GatekeeperSnapshot, String> {
    state.gatekeeper.trigger_probe();
    Ok(state.gatekeeper.snapshot())
}

#[tauri::command]
fn drill_trip(app: tauri::AppHandle, state: State<'_, RuntimeState>) -> Result<gatekeeper::GatekeeperSnapshot, String> {
    state.gatekeeper.trigger_drill_trip();
    emit_overview(&app, &state);
    Ok(state.gatekeeper.snapshot())
}

#[tauri::command]
async fn save_caged_app(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    entry: store::CagedAppConfig,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let is_ai = entry.is_ai_app();
    let cfg_clone = {
        let mut cfg = state.config.lock().unwrap();
        if let Some(existing) = cfg.caged_apps.iter_mut().find(|a| a.id == entry.id) {
            *existing = entry.clone();
        } else {
            let mut item = entry.clone();
            if item.id.trim().is_empty() {
                item.id = format!("app-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
            }
            cfg.caged_apps.push(item);
        }
        store::save(&path, &cfg)?;
        cfg.clone()
    };
    if is_ai && state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    state.gatekeeper.push_log("info", format!("已更新 Net Cage 软件配置「{}」", entry.name));
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn remove_caged_app(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    app_id: String,
) -> Result<AppOverview, String> {
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let (was_ai, cfg_clone) = {
        let mut cfg = state.config.lock().unwrap();
        let was_ai = cfg.caged_apps.iter().any(|a| a.id == app_id && a.is_ai_app());
        cfg.caged_apps.retain(|a| a.id != app_id);
        store::save(&path, &cfg)?;
        (was_ai, cfg.clone())
    };
    if was_ai && state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
    }
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn apply_firewall_lock(state: State<'_, RuntimeState>, app_id: String) -> Result<(), String> {
    let (target, port) = {
        let cfg = state.config.lock().unwrap();
        let target = cfg.caged_apps.iter().find(|a| a.id == app_id).ok_or("找不到该程序")?;
        if !target.supports_firewall_lock() {
            return Err("只有进程保护中的自定义程序可以设置防火墙规则".into());
        }
        (target.clone(), cfg.cage_port)
    };
    let exe = launcher::resolve_launch_exe(&target)?;
    let name = target.name.clone();
    tauri::async_runtime::spawn_blocking(move || firewall::apply_app_lock(&target.id, &target.name, &[exe], port))
        .await
        .map_err(|_| "写入防火墙规则失败")??;
    state.gatekeeper.push_log("ok", format!("已为「{name}」设置进程保护防火墙规则"));
    Ok(())
}

#[tauri::command]
async fn remove_firewall_lock(state: State<'_, RuntimeState>, app_id: String) -> Result<(), String> {
    let id = app_id.clone();
    tauri::async_runtime::spawn_blocking(move || firewall::remove_app_locks(&[&id]))
        .await
        .map_err(|_| "移除防火墙规则失败")??;
    state.gatekeeper.push_log("info", format!("已解除软件 {app_id} 的防火墙规则"));
    Ok(())
}

#[tauri::command]
async fn remove_legacy_ai_locks(state: State<'_, RuntimeState>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| firewall::remove_app_locks(store::BUILTIN_AI_IDS))
        .await
        .map_err(|_| "还原旧版 AI Cage 规则失败")??;
    state.gatekeeper.push_log("info", "已还原旧版 AI Cage 防火墙规则");
    Ok(())
}

#[tauri::command]
async fn clear_all_firewall_locks(state: State<'_, RuntimeState>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(firewall::clear_all_locks)
        .await
        .map_err(|_| "清理防火墙规则失败")??;
    state.gatekeeper.push_log("info", "已清理 HopWay 的进程保护防火墙规则");
    Ok(())
}

#[tauri::command]
async fn check_update(state: State<'_, RuntimeState>) -> Result<updater::UpdateCheckResult, String> {
    let (manifest_url, proxy_port) = {
        let cfg = state.config.lock().unwrap();
        let dp = state.mihomo.is_running().then_some(cfg.daily_port);
        (cfg.update_manifest_url.clone(), dp)
    };
    tauri::async_runtime::spawn_blocking(move || updater::check_for_update(&manifest_url, proxy_port))
        .await
        .map_err(|_| "检查更新任务异常终止")?
}

#[tauri::command]
async fn download_and_install_update(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    url: String,
    sha256: String,
) -> Result<String, String> {
    let dir = app_data_dir(&app)?;
    let proxy_port = {
        let cfg = state.config.lock().unwrap();
        state.mihomo.is_running().then_some(cfg.daily_port)
    };
    state.gatekeeper.push_log("info", format!("正在下载 HopWay OTA 更新包：{url}"));
    let downloaded = tauri::async_runtime::spawn_blocking(move || {
        updater::download_and_verify_update(&url, &sha256, &dir, proxy_port)
    })
    .await
    .map_err(|_| "下载更新任务异常终止")??;

    state.gatekeeper.push_log("ok", "更新包 SHA-256 校验通过，正在准备安装升级...");
    let should_exit = updater::apply_downloaded_update(&downloaded)?;
    if should_exit {
        cleanup_on_exit(&state);
        let exit_app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(260)).await;
            exit_app.exit(0);
        });
        Ok("更新包已校验完成，HopWay 正在自动替换并重启...".into())
    } else {
        Ok("已校验并调起系统安装器，请在弹窗中点击「更新」完成升级".into())
    }
}

#[tauri::command]
async fn import_portable_seed(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    bytes_base64: String,
) -> Result<AppOverview, String> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(bytes_base64.trim())
        .map_err(|_| "配置种子编码无效")?;
    let dir = app_data_dir(&app)?;
    let path = config_file(&app)?;
    let cfg_clone = {
        let seeded = store::decode_and_apply_portable_seed(&raw, &dir, &path)?;
        let mut cfg = state.config.lock().unwrap();
        *cfg = seeded;
        cfg.clone()
    };
    state.gatekeeper.push_log(
        "ok",
        format!(
            "已导入便携配置种子：{} 个中转节点、{} 个静态出口候选",
            cfg_clone.collect_relay_proxies().len(),
            cfg_clone.collect_exit_candidates().len()
        ),
    );
    if state.mihomo.is_running() {
        let mihomo = Arc::clone(&state.mihomo);
        let c = cfg_clone.clone();
        let d = dir.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &d)).await;
    }
    sync_watchdog(&state, &cfg_clone);
    emit_overview(&app, &state);
    build_overview(&app, &state)
}

#[tauri::command]
async fn launch_android_ai_app(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    package_name: String,
) -> Result<String, String> {
    if !state.mihomo.is_running() {
        let msg = "环境预检未通过：VPN 内核未运行，请先开启护航".to_string();
        state.gatekeeper.push_log("err", &msg);
        emit_overview(&app, &state);
        return Err(msg);
    }
    if !state.gatekeeper.is_open() {
        let msg = "环境预检未通过：出口 IP 尚未锁定放行，严禁打开 AI 应用".to_string();
        state.gatekeeper.push_log("err", &msg);
        emit_overview(&app, &state);
        return Err(msg);
    }
    let pkg = package_name.trim().to_owned();
    let label = android_bridge::default_label_for_package(&pkg).to_owned();
    let pkg_clone = pkg.clone();
    tauri::async_runtime::spawn_blocking(move || android_bridge::launch_android_app(&pkg_clone))
        .await
        .map_err(|_| "打开手机应用失败")??;
    let msg = format!("已确认静态出口锁定，正在打开「{label}」");
    state.gatekeeper.push_log("ok", &msg);
    emit_overview(&app, &state);
    Ok(msg)
}

#[tauri::command]
async fn launch_caged(
    app: tauri::AppHandle,
    state: State<'_, RuntimeState>,
    app_id: String,
    url: Option<String>,
) -> Result<String, String> {
    // Pre-flight check #1: Core must be running
    if !state.mihomo.is_running() {
        let msg = "环境预检未通过：内置 Mihomo 内核未运行，请先启动核心".to_string();
        state.gatekeeper.push_log("err", &msg);
        emit_overview(&app, &state);
        return Err(msg);
    }
    // Pre-flight check #2: Net Cage Gatekeeper must be verified & open (pinned static IP)
    if !state.gatekeeper.is_open() {
        let msg = "环境预检未通过：Net Cage 当前未处于「出口锁定放行」状态，严禁未校验出口放行！".to_string();
        state.gatekeeper.push_log("err", &msg);
        emit_overview(&app, &state);
        return Err(msg);
    }
    let dir = app_data_dir(&app)?;
    let (mut target_app, cage_port) = {
        let cfg = state.config.lock().unwrap();
        let mut target = cfg.caged_apps.iter().find(|a| a.id == app_id).cloned().ok_or("找不到该受保护软件")?;
        if target.kind == "clean_browser" || target.timezone == "Asia/Tokyo" {
            if let Some(region) = cfg.resolve_active_exit().and_then(|(_, _, v)| v.region) {
                if let Some(tz) = launcher::timezone_for_region(&region) {
                    target.timezone = tz.to_owned();
                }
            }
        }
        (target, cfg.cage_port)
    };
    let _ = &mut target_app;
    let existing_pid = {
        let mut tracked = state.launched_cage_apps.lock().unwrap();
        if state.exit_cleaned.load(Ordering::SeqCst) {
            return Err("HopWay 正在退出".into());
        }
        tracked.retain_mut(launcher::TrackedCagedProcess::is_running);
        if target_app.is_ai_app() {
            tracked.iter().find(|item| item.app_id == app_id).map(launcher::TrackedCagedProcess::pid)
        } else {
            None
        }
    };
    if let Some(pid) = existing_pid {
        let app_clone = target_app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            launcher::focus_or_wake_caged_app(&app_clone, pid, cage_port);
        })
        .await;
        emit_overview(&app, &state);
        return Ok(format!("「{}」已在 AI Cage 保护下运行，已为你唤起窗口", target_app.name));
    }

    let (mut process, msg) = launcher::launch_caged_app(&target_app, cage_port, &dir, url.as_deref())?;
    tokio::time::sleep(std::time::Duration::from_millis(650)).await;
    if !process.is_running() {
        let adopted = {
            let app_clone = target_app.clone();
            tauri::async_runtime::spawn_blocking(move || launcher::adopt_running_ai_process(&app_clone))
                .await
                .ok()
                .flatten()
        };
        if let Some(live) = adopted {
            process = live;
        } else {
            let err_msg = format!("「{}」启动后立即退出，未能打开窗口", target_app.name);
            state.gatekeeper.push_log("err", &err_msg);
            emit_overview(&app, &state);
            return Err(err_msg);
        }
    }

    {
        let mut tracked = state.launched_cage_apps.lock().unwrap();
        if state.exit_cleaned.load(Ordering::SeqCst) {
            return Err("HopWay 正在退出".into());
        }
        tracked.retain_mut(launcher::TrackedCagedProcess::is_running);
        tracked.push(process);
    }
    state.gatekeeper.push_log("ok", &msg);
    emit_overview(&app, &state);
    Ok(msg)
}

// ---------------- Window Controls ----------------

#[tauri::command]
fn show_main(app: tauri::AppHandle) {
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
    }
}
#[tauri::command]
fn hide_main(app: tauri::AppHandle) {
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("main") { let _ = w.hide(); }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
    }
}
#[tauri::command]
fn minimize_main(app: tauri::AppHandle) {
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("main") { let _ = w.minimize(); }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
    }
}
#[tauri::command]
fn toggle_maximize_main(app: tauri::AppHandle) -> bool {
    #[cfg(not(target_os = "android"))]
    {
        let Some(w) = app.get_webview_window("main") else { return false };
        let next = !w.is_maximized().unwrap_or(false);
        if next { let _ = w.maximize(); } else { let _ = w.unmaximize(); }
        next
    }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
        false
    }
}
#[tauri::command]
fn show_widget(app: tauri::AppHandle) {
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("widget") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
    }
}
#[tauri::command]
fn hide_widget(app: tauri::AppHandle) {
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("widget") { let _ = w.hide(); }
    #[cfg(target_os = "android")]
    {
        let _ = &app;
    }
}
fn widget_logical_size(dock: &str, expanded: bool) -> (f64, f64) {
    if expanded {
        (376.0, 252.0)
    } else {
        match dock {
            "right" | "left" => (82.0, 236.0),
            "top" => (272.0, 64.0),
            _ => (256.0, 72.0),
        }
    }
}

fn evaluate_widget_snap(app: &tauri::AppHandle) {
    #[cfg(target_os = "android")]
    {
        let _ = app;
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
    let Some(ws) = app.try_state::<WidgetDockState>() else { return };
    let (cur_dock, expanded) = {
        let g = ws.0.lock().unwrap();
        (g.dock.clone(), g.expanded)
    };
    if expanded { return; }
    let Some(w) = app.get_webview_window("widget") else { return };
    let (Ok(pos), Ok(size), Ok(scale)) = (w.outer_position(), w.outer_size(), w.scale_factor()) else { return };
    let Some(mon) = w.current_monitor().ok().flatten().or_else(|| app.primary_monitor().ok().flatten()) else { return };
    let work = mon.work_area();
    let snap_dist = (72.0 * scale).round() as i32;
    let unsnap_dist = (84.0 * scale).round() as i32;

    // Signed distance from edges (negative when dragged past screen bezel — still snaps!)
    let d_top = pos.y - work.position.y;
    let d_left = pos.x - work.position.x;
    let d_right = (work.position.x + work.size.width as i32) - (pos.x + size.width as i32);

    let next_dock = if d_right <= snap_dist && d_right <= d_top && d_right <= d_left {
        "right"
    } else if d_left <= snap_dist && d_left <= d_top {
        "left"
    } else if d_top <= snap_dist {
        "top"
    } else if cur_dock != "float" && d_top > unsnap_dist && d_right > unsnap_dist && d_left > unsnap_dist {
        "float"
    } else {
        cur_dock.as_str()
    };

    if next_dock != cur_dock || next_dock != "float" {
        apply_widget_geometry(app, next_dock, false, false);
    }
    }
}

fn apply_widget_geometry(app: &tauri::AppHandle, dock: &str, expanded: bool, explicit_snap: bool) {
    #[cfg(target_os = "android")]
    {
        let _ = (app, dock, expanded, explicit_snap);
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
    let Some(w) = app.get_webview_window("widget") else { return };
    let scale = w.scale_factor().unwrap_or(1.0);
    let (lw, lh) = widget_logical_size(dock, expanded);
    let target_pw = (lw * scale).round() as i32;
    let target_ph = (lh * scale).round() as i32;

    if let Some(ws) = app.try_state::<WidgetDockState>() {
        let mut g = ws.0.lock().unwrap();
        g.dock = dock.to_owned();
        g.expanded = expanded;
        g.ignore_move_until = std::time::Instant::now() + std::time::Duration::from_millis(450);
    }

    let monitor = w.current_monitor().ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
    let cur_pos = w.outer_position().ok();
    let cur_size = w.outer_size().ok();

    // Temporarily unlock resizable + low min_size so Windows never clamps narrow vertical dock (68px) to default min width
    let _ = w.set_resizable(true);
    let _ = w.set_min_size(Some(tauri::LogicalSize::new(40.0, 30.0)));
    let _ = w.set_size(tauri::LogicalSize::new(lw, lh));

    let actual_size = w.outer_size().ok();
    let pw = actual_size.map(|s| s.width as i32).unwrap_or(target_pw);
    let ph = actual_size.map(|s| s.height as i32).unwrap_or(target_ph);

    if let Some(mon) = monitor {
        let work = mon.work_area();
        let left = work.position.x;
        let top = work.position.y;
        let right = left + work.size.width as i32;
        let bottom = top + work.size.height as i32;
        let pad = (10.0 * scale).round() as i32;

        let cur_x = cur_pos.map(|p| p.x).unwrap_or(right - pw - pad);
        let cur_y = cur_pos.map(|p| p.y).unwrap_or(top + (work.size.height as i32 - ph) / 2);
        let cur_w = cur_size.map(|s| s.width as i32).unwrap_or(pw);
        let cur_h = cur_size.map(|s| s.height as i32).unwrap_or(ph);

        let clamp_x = |x: i32| x.clamp(left, (right - pw).max(left));
        let clamp_y = |y: i32| y.clamp(top, (bottom - ph).max(top));

        let (nx, ny) = match dock {
            "top" => {
                let target_x = if explicit_snap && !expanded {
                    left + (work.size.width as i32 - pw) / 2
                } else {
                    cur_x + (cur_w - pw) / 2
                };
                (clamp_x(target_x), if expanded { top + pad } else { top })
            }
            "right" => {
                let target_y = if explicit_snap && !expanded {
                    top + (work.size.height as i32 - ph) / 2
                } else {
                    cur_y + (cur_h - ph) / 2
                };
                let target_x = if expanded { (right - pw - pad).max(left) } else { (right - pw).max(left) };
                (target_x, clamp_y(target_y))
            }
            "left" => {
                let target_y = if explicit_snap && !expanded {
                    top + (work.size.height as i32 - ph) / 2
                } else {
                    cur_y + (cur_h - ph) / 2
                };
                (if expanded { left + pad } else { left }, clamp_y(target_y))
            }
            _ => {
                let target_x = if explicit_snap && !expanded {
                    right - pw - pad * 2
                } else {
                    cur_x + (cur_w - pw) / 2
                };
                let target_y = if explicit_snap && !expanded {
                    bottom - ph - pad * 2
                } else {
                    cur_y + (cur_h - ph) / 2
                };
                (clamp_x(target_x), clamp_y(target_y))
            }
        };
        let _ = w.set_position(tauri::PhysicalPosition::new(nx, ny));
    }

    let _ = w.set_resizable(false);
    let _ = app.emit(
        "hopway:widget-dock",
        WidgetDockInfo { dock: dock.to_owned(), expanded },
    );
    }
}

#[tauri::command]
fn get_widget_dock(state: State<'_, WidgetDockState>) -> WidgetDockInfo {
    let g = state.0.lock().unwrap();
    WidgetDockInfo { dock: g.dock.clone(), expanded: g.expanded }
}

#[tauri::command]
fn set_widget_dock(app: tauri::AppHandle, dock: String) {
    let valid = match dock.as_str() {
        "top" | "right" | "left" => dock.as_str(),
        _ => "float",
    };
    apply_widget_geometry(&app, valid, false, true);
}

#[cfg(windows)]
fn is_left_mouse_down() -> bool {
    extern "system" {
        fn GetAsyncKeyState(vKey: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn is_left_mouse_down() -> bool { false }

#[tauri::command]
async fn snap_widget_after_drag(app: tauri::AppHandle) {
    while is_left_mouse_down() {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    evaluate_widget_snap(&app);
}

#[tauri::command]
fn set_widget_expanded(app: tauri::AppHandle, state: State<'_, WidgetDockState>, expanded: bool) {
    let dock = state.0.lock().unwrap().dock.clone();
    apply_widget_geometry(&app, &dock, expanded, false);
}

fn spawn_elevated_self() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "无法获取当前程序路径")?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ps = PathBuf::from(root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let exe_quoted = exe.to_string_lossy().replace('\'', "''");
        let cmd = format!("Start-Process -FilePath '{exe_quoted}' -ArgumentList '--no-auto-elevate' -Verb RunAs");
        let status = std::process::Command::new(ps)
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &cmd])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x08000000)
            .status()
            .map_err(|_| "无法请求管理员权限（UAC）")?;
        if !status.success() {
            return Err("已取消管理员权限请求".into());
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let exe_escaped = exe.to_string_lossy().replace('\'', "'\\''");
        let sh = format!("'{exe_escaped}' --no-auto-elevate >/dev/null 2>&1 &");
        let apple = format!("do shell script \"{}\" with administrator privileges", sh.replace('\\', "\\\\").replace('"', "\\\""));
        let status = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &apple])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|_| "无法请求 macOS 管理员授权")?;
        if !status.success() {
            return Err("已取消 macOS 管理员授权".into());
        }
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = exe;
        Err("当前系统暂不支持自动提权".into())
    }
}

#[tauri::command]
fn relaunch_as_admin(app: tauri::AppHandle, state: State<'_, RuntimeState>, enable_tun: bool) -> Result<(), String> {
    if enable_tun {
        let path = config_file(&app)?;
        let mut cfg = state.config.lock().unwrap();
        cfg.tun_enabled = true;
        store::save(&path, &cfg)?;
    }

    // Stop current core & restore sysproxy cleanly BEFORE launching elevated instance so ports are free
    state.mihomo.stop();
    state.sysproxy.restore_on_exit();

    spawn_elevated_self()?;
    app.exit(0);
    Ok(())
}

#[cfg(windows)]
fn update_window_region(window: &tauri::Window, _dock_override: Option<&str>) {
    if window.label() != "main" {
        return;
    }
    use std::sync::OnceLock;
    use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    static LAST_REGION: OnceLock<Mutex<HashMap<String, (u32, u32, i32, bool)>>> = OnceLock::new();
    let radius = 20.0;
    let (Ok(hwnd), Ok(size), Ok(scale)) = (window.hwnd(), window.outer_size(), window.scale_factor()) else { return };
    let maximized = window.is_maximized().unwrap_or(false);
    let r = (radius * scale).round() as i32;
    let diameter = r * 2;
    let key = (size.width, size.height, diameter, maximized);
    let Ok(mut last) = LAST_REGION.get_or_init(|| Mutex::new(HashMap::new())).lock() else { return };
    if last.get(window.label()) == Some(&key) { return; }
    last.insert(window.label().to_owned(), key);
    drop(last);
    if maximized {
        unsafe { SetWindowRgn(hwnd.0 as _, std::ptr::null_mut(), 1); }
        return;
    }
    let (Ok(width), Ok(height)) = (i32::try_from(size.width), i32::try_from(size.height)) else { return };
    if width <= 0 || height <= 0 { return; }
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width.saturating_add(1), height.saturating_add(1), diameter, diameter);
        if !region.is_null() && SetWindowRgn(hwnd.0 as _, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

fn default_os_app_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("com.kuaige.hopway"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support/com.kuaige.hopway"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share/com.kuaige.hopway"))
    }
}

fn try_run_cli_export() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let mut export_out: Option<PathBuf> = None;
    let mut export_meta: Option<PathBuf> = None;
    let mut source_cfg: Option<PathBuf> = None;
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--export-portable-seed" if i + 1 < args.len() => {
                export_out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--export-meta" if i + 1 < args.len() => {
                export_meta = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--source-config" if i + 1 < args.len() => {
                source_cfg = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            _ => i += 1,
        }
    }
    let out_path = export_out?;
    let src_path = match source_cfg.or_else(|| default_os_app_data_dir().map(|d| d.join("hopway-v2.dat"))) {
        Some(p) if p.is_file() => p,
        _ => return Some(2),
    };
    let cfg = match store::load(&src_path) {
        Ok(c) => c,
        Err(_) => return Some(3),
    };
    if store::export_portable_seed(&cfg, &out_path).is_err() {
        return Some(4);
    }
    if let Some(meta_path) = export_meta {
        // Non-sensitive summary counts only (never writes URLs, IPs, node names, or credentials)
        let meta = serde_json::json!({
            "relaySubCount": cfg.relay_subscriptions.len(),
            "relayNodeCount": cfg.collect_relay_proxies().len(),
            "starredCount": cfg.fallback_pool.len(),
            "exitSubCount": cfg.exit_subscriptions.len(),
            "exitNodeCount": cfg.collect_exit_candidates().len(),
            "hasActiveRelay": cfg.active_relay.is_some(),
            "hasActiveExit": cfg.resolve_active_exit().is_some(),
            "hasPinnedIp": cfg.effective_pinned_ip().is_some(),
            "tunEnabled": cfg.tun_enabled,
            "systemProxyEnabled": cfg.system_proxy_enabled,
            "fallbackEnabled": cfg.fallback_enabled,
            "autoRefreshOnFail": cfg.auto_refresh_on_fail,
            "dailyMode": cfg.daily_mode,
            "customRuleCount": cfg.custom_daily_rules.len(),
        });
        if let Some(parent) = meta_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&meta_path, serde_json::to_vec_pretty(&meta).unwrap_or_default());
    }
    Some(0)
}

pub fn run_desktop_or_cli() {
    if let Some(code) = try_run_cli_export() {
        std::process::exit(code);
    }
    run();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(not(target_os = "android"))]
    let builder = builder.manage(TrayHandles(Mutex::new(None)));

    builder
        .manage(WidgetDockState::default())
        .setup(|app| {
            let data_dir = app_data_dir(app.handle()).expect("data dir");
            let cfg_path = config_file(app.handle()).expect("data dir");
            #[cfg(target_os = "android")]
            android_bridge::seed_bundled_assets(&data_dir);
            let seeded_from_bundle = store::seed_bundled_config_from_dir(&data_dir, &data_dir, &cfg_path)
                || store::seed_bundled_config(&data_dir, &cfg_path);
            #[cfg(not(target_os = "android"))]
            sysproxy::refresh_launch_at_login_path_if_enabled();
            let initial_cfg = store::load(&cfg_path).unwrap_or_default();

            // If user enabled TUN mode previously, auto-request elevation on launch so TUN virtual NIC
            // comes up immediately for Codex / Antigravity without silently falling back to non-TUN.
            #[cfg(not(target_os = "android"))]
            if initial_cfg.tun_enabled
                && !firewall::is_elevated()
                && !std::env::args().any(|a| a == "--no-auto-elevate")
            {
                if spawn_elevated_self().is_ok() {
                    std::process::exit(0);
                }
            }

            let cage_port = initial_cfg.cage_port;
            let upstream_port = initial_cfg.mihomo_cage_port;

            let persistent_logger = logger::PersistentLogger::open(&data_dir);
            if seeded_from_bundle {
                persistent_logger.append("info", Some("system"), "已自动导入随包附带的便携配置种子（已使用本机账户重新加密保存）");
            }
            persistent_logger.append("info", Some("system"), format!("HopWay 已启动（管理员权限：{}）", if firewall::is_elevated() { "是" } else { "否" }));

            let mihomo = Arc::new(mihomo_core::MihomoManager::default());
            let gate = gatekeeper::Gatekeeper::new(cage_port, upstream_port);
            gate.attach_logger(Arc::clone(&persistent_logger));

            let runtime = RuntimeState {
                config: Mutex::new(initial_cfg.clone()),
                mihomo: Arc::clone(&mihomo),
                gatekeeper: Arc::clone(&gate),
                logger: Arc::clone(&persistent_logger),
                sysproxy: sysproxy::SystemProxyGuard::default(),
                launched_cage_apps: Mutex::new(Vec::new()),
                exit_cleaned: AtomicBool::new(false),
                relay_failover: Mutex::new(RelayFailoverState::default()),
            };
            sync_watchdog(&runtime, &initial_cfg);
            app.manage(runtime);

            // Spawn Fail-Closed Net Cage Gatekeeper proxy + Watchdog + Auto-Start Mihomo on Tokio runtime
            let gate_listener = Arc::clone(&gate);
            let gate_watchdog = Arc::clone(&gate);
            let app_handle = app.handle().clone();
            let auto_app = app.handle().clone();
            let auto_cfg = initial_cfg.clone();
            let auto_dir = app_data_dir(app.handle()).expect("data dir");
            tauri::async_runtime::spawn(async move {
                gatekeeper::spawn_listener(gate_listener, cage_port);
                gatekeeper::spawn_watchdog(gate_watchdog, move |snap| {
                    let _ = app_handle.emit("hopway:gate", snap.clone());
                    if let Some(st) = app_handle.try_state::<RuntimeState>() {
                        let cfg = st.config.lock().unwrap().clone();
                        update_tray(&app_handle, &cfg, &snap);
                    }
                    on_gate_snapshot(&app_handle, &snap);
                });

                // Auto-start built-in Mihomo if user enabled auto-start, configured nodes, and core binary exists
                #[cfg(target_os = "android")]
                tokio::time::sleep(std::time::Duration::from_millis(600)).await;
                let has_nodes = auto_cfg.resolve_active_exit().is_some() || !auto_cfg.collect_relay_proxies().is_empty();
                let has_bin = mihomo_core::find_core_binary(&auto_dir, auto_cfg.core_binary_override.as_deref()).is_some();
                if auto_cfg.auto_start_core && has_nodes && has_bin {
                    if let Some(st) = auto_app.try_state::<RuntimeState>() {
                        let mihomo_ref = Arc::clone(&st.mihomo);
                        let c = auto_cfg.clone();
                        let d = auto_dir.clone();
                        match tauri::async_runtime::spawn_blocking(move || mihomo_ref.start_or_restart(&c, &d)).await {
                            Ok(Ok(_)) => {
                                if auto_cfg.system_proxy_enabled {
                                    let _ = st.sysproxy.set_enabled(true, auto_cfg.daily_port);
                                }
                                let tun_note = if auto_cfg.tun_enabled && firewall::is_elevated() { " + TUN 虚拟网卡" } else { "" };
                                let proxy_note = if auto_cfg.system_proxy_enabled { " + 系统代理" } else { "" };
                                st.gatekeeper.push_log("ok", format!("已自动启动内置 Mihomo{tun_note}{proxy_note}，正在校验出口 IP..."));
                                sync_watchdog(&st, &auto_cfg);
                                emit_overview(&auto_app, &st);

                                // Auto-download official MRS China direct rulesets in background if not yet present
                                if !mihomo_core::geodata_status(&auto_dir).0 {
                                    let geo_app = auto_app.clone();
                                    let geo_dir = auto_dir.clone();
                                    let daily_p = auto_cfg.daily_port;
                                    tauri::async_runtime::spawn(async move {
                                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                                        let dir_c = geo_dir.clone();
                                        let dl = tauri::async_runtime::spawn_blocking(move || {
                                            mihomo_core::download_mrs_geodata(&dir_c, Some(daily_p))
                                                .or_else(|_| mihomo_core::download_mrs_geodata(&dir_c, None))
                                        })
                                        .await;
                                        if let Ok(Ok(files)) = dl {
                                            if let Some(st) = geo_app.try_state::<RuntimeState>() {
                                                let c = st.config.lock().unwrap().clone();
                                                let mihomo_r = Arc::clone(&st.mihomo);
                                                let d = geo_dir.clone();
                                                if st.mihomo.is_running() {
                                                    match tauri::async_runtime::spawn_blocking(move || mihomo_r.start_or_restart(&c, &d)).await {
                                                        Ok(Ok(_)) => {
                                                            st.gatekeeper.push_log("ok", format!("已自动补全 {} 个国内直连 MRS 规则集（geosite-cn + geoip-cn），国内网站自动直连生效", files.len()));
                                                        }
                                                        Ok(Err(e)) => {
                                                            st.gatekeeper.push_log("err", format!("MRS 规则集已下载，但重载内核失败：{e}"));
                                                        }
                                                        Err(_) => {}
                                                    }
                                                } else {
                                                    st.gatekeeper.push_log("ok", format!("已自动补全 {} 个国内直连 MRS 规则集（geosite-cn + geoip-cn）", files.len()));
                                                }
                                                emit_overview(&geo_app, &st);
                                            }
                                        }
                                    });
                                }
                            }
                            Ok(Err(e)) => {
                                if cfg!(target_os = "android") && e.contains("VPN 权限") {
                                    st.gatekeeper.push_log("info", "首次启动请点击「启动 VPN 护航」并在系统弹窗中允许 VPN 权限");
                                } else {
                                    st.gatekeeper.push_log("warn", format!("自动启动内核未就绪：{e}"));
                                }
                                emit_overview(&auto_app, &st);
                            }
                            Err(_) => {}
                        }
                    }
                }
            });

            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                let webview: &tauri::Webview<tauri::Wry> = window.as_ref();
                update_window_region(&webview.window(), None);
            }

            // Explicitly set freshly embedded HopWay app icon on main window; tray uses state-colored crisp SDF icons
            #[cfg(windows)]
            {
                let app_icon_hi = tauri::include_image!("icons/128x128.png");
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.set_icon(app_icon_hi);
                }
            }
            #[cfg(not(target_os = "android"))]
            let tray_icon_img = tray_icon::icon_for_state(tray_icon::TrayVisualState::Stopped);

            // Background gentle OTA update check 6 seconds after startup (never auto-restarts)
            if initial_cfg.auto_check_update {
                let ota_app = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    let (manifest_url, proxy_port) = {
                        let Some(st) = ota_app.try_state::<RuntimeState>() else { return };
                        let cfg = st.config.lock().unwrap();
                        if !cfg.auto_check_update {
                            return;
                        }
                        (cfg.update_manifest_url.clone(), st.mihomo.is_running().then_some(cfg.daily_port))
                    };
                    if let Ok(Ok(res)) = tauri::async_runtime::spawn_blocking(move || {
                        updater::check_for_update(&manifest_url, proxy_port)
                    })
                    .await
                    {
                        if res.has_update {
                            if let Some(st) = ota_app.try_state::<RuntimeState>() {
                                st.gatekeeper.push_log(
                                    "info",
                                    format!("发现 HopWay 新版本 v{}（当前 v{}），可在「设置」中一键升级", res.latest_version, res.current_version),
                                );
                            }
                            let _ = ota_app.emit("hopway:ota-available", res);
                        }
                    }
                });
            }

            // Background 1s real-time Mihomo traffic & connection telemetry emitter for the Dashboard waveform HUD
            let traffic_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
                let mut prev_dl: Option<u64> = None;
                let mut prev_ul: Option<u64> = None;
                let mut was_running = false;
                loop {
                    ticker.tick().await;
                    let Some(st) = traffic_app.try_state::<RuntimeState>() else { continue };
                    let mihomo_ref = Arc::clone(&st.mihomo);
                    if !mihomo_ref.is_running() {
                        if was_running {
                            was_running = false;
                            prev_dl = None;
                            prev_ul = None;
                            let _ = traffic_app.emit(
                                "hopway:traffic",
                                serde_json::json!({
                                    "downloadBps": 0u64,
                                    "uploadBps": 0u64,
                                    "totalBytes": 0u64,
                                    "activeConnections": 0u32,
                                }),
                            );
                        }
                        continue;
                    }
                    was_running = true;
                    if let Some((dl, ul, active)) = mihomo_ref.fetch_connections_summary().await {
                        let dl_bps = prev_dl.map(|p| dl.saturating_sub(p)).unwrap_or(0);
                        let ul_bps = prev_ul.map(|p| ul.saturating_sub(p)).unwrap_or(0);
                        prev_dl = Some(dl);
                        prev_ul = Some(ul);
                        let _ = traffic_app.emit(
                            "hopway:traffic",
                            serde_json::json!({
                                "downloadBps": dl_bps,
                                "uploadBps": ul_bps,
                                "totalBytes": dl.saturating_add(ul),
                                "activeConnections": active,
                            }),
                        );
                    }
                }
            });

            // Background FlClash-style scheduled subscription auto-update checker (every 15 min)
            let sub_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut ticker = tokio::time::interval(std::time::Duration::from_secs(900));
                ticker.tick().await; // skip immediate first tick at startup
                loop {
                    ticker.tick().await;
                    let due: Vec<(String, String, String, String, bool, Option<String>, Option<u16>)> = {
                        let Some(st) = sub_app.try_state::<RuntimeState>() else { continue };
                        let cfg = st.config.lock().unwrap();
                        let now = store::now_unix();
                        let dp = st.mihomo.is_running().then_some(cfg.daily_port);
                        let mut out = Vec::new();
                        for (hop, list) in [("relay", &cfg.relay_subscriptions), ("exit", &cfg.exit_subscriptions)] {
                            for s in list {
                                if s.enabled && s.auto_update_hours > 0 && !s.url.trim().is_empty() {
                                    let interval_secs = (s.auto_update_hours as u64) * 3600;
                                    if now.saturating_sub(s.updated_at) >= interval_secs {
                                        out.push((hop.to_owned(), s.id.clone(), s.name.clone(), s.url.clone(), s.use_proxy, s.user_agent.clone(), dp));
                                    }
                                }
                            }
                        }
                        out
                    };
                    if due.is_empty() { continue; }
                    let mut any_updated = false;
                    for (hop, id, name, url, use_proxy, ua, dp) in due {
                        if let Ok(Ok(fetched)) = tauri::async_runtime::spawn_blocking(move || {
                            store::fetch_subscription_smart(&url, use_proxy, dp, ua.as_deref())
                        }).await {
                            if let (Some(st), Ok(path)) = (sub_app.try_state::<RuntimeState>(), config_file(&sub_app)) {
                                let count = fetched.proxies.len();
                                let mut cfg = st.config.lock().unwrap();
                                if cfg.upsert_subscription_ex(&hop, Some(id), name.clone(), String::new(), fetched.proxies, None, None, None, None, fetched.sub_info).is_ok() {
                                    cfg.reconcile_selections();
                                    let _ = store::save(&path, &cfg);
                                    st.gatekeeper.push_log("info", format!("定时自动刷新订阅「{name}」成功（{count} 个节点）"));
                                    any_updated = true;
                                }
                            }
                        }
                    }
                    if any_updated {
                        if let (Some(st), Ok(dir)) = (sub_app.try_state::<RuntimeState>(), app_data_dir(&sub_app)) {
                            let cfg_clone = st.config.lock().unwrap().clone();
                            if st.mihomo.is_running() {
                                let mihomo = Arc::clone(&st.mihomo);
                                let c = cfg_clone.clone();
                                let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
                            }
                            sync_watchdog(&st, &cfg_clone);
                            emit_overview(&sub_app, &st);
                        }
                    }
                }
            });

            #[cfg(not(target_os = "android"))]
            if initial_cfg.start_minimized {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.hide();
                }
            }

            #[cfg(not(target_os = "android"))]
            if let (Some(widget), Ok(Some(monitor))) = (app.get_webview_window("widget"), app.primary_monitor()) {
                if let Ok(size) = widget.outer_size() {
                    let work = monitor.work_area();
                    let margin = (24.0 * monitor.scale_factor()).round() as i32;
                    let x = (work.position.x + work.size.width as i32 - size.width as i32 - margin).max(work.position.x);
                    let y = (work.position.y + work.size.height as i32 - size.height as i32 - margin).max(work.position.y);
                    let _ = widget.set_position(tauri::PhysicalPosition::new(x, y));
                }
                if !initial_cfg.show_widget_on_start {
                    let _ = widget.hide();
                }
            }

            #[cfg(not(target_os = "android"))]
            {
                let status_item = MenuItem::with_id(app, "status", "⚪ Net Cage：内核已停止", false, None::<&str>)?;
                let route_item = MenuItem::with_id(app, "route", "链路：待配置", false, None::<&str>)?;
                let sep1 = PredefinedMenuItem::separator(app)?;
                let core_item = MenuItem::with_id(app, "toggle_core", "▶ 启动双跳护航", true, None::<&str>)?;
                let probe_item = MenuItem::with_id(app, "probe_now", "🛡 立即复检出口 IP", true, None::<&str>)?;
                let mode_rule_item = MenuItem::with_id(app, "mode_rule", "● 智能分流（国内直连）", true, None::<&str>)?;
                let mode_global_item = MenuItem::with_id(app, "mode_global", "   全局静态", true, None::<&str>)?;
                let mode_direct_item = MenuItem::with_id(app, "mode_direct", "   直连", true, None::<&str>)?;
                let mode_submenu = Submenu::with_items(app, "🌐 出站模式", true, &[&mode_rule_item, &mode_global_item, &mode_direct_item])?;
                let sysproxy_item = MenuItem::with_id(app, "toggle_sysproxy", "○ 系统代理：已关闭", true, None::<&str>)?;
                let sep2 = PredefinedMenuItem::separator(app)?;
                let main_item = MenuItem::with_id(app, "main", "🖥 打开 HopWay 主界面", true, None::<&str>)?;
                let widget_item = MenuItem::with_id(app, "toggle_widget", "📌 显示贴边小组件", true, None::<&str>)?;
                let sep3 = PredefinedMenuItem::separator(app)?;
                let quit_item = MenuItem::with_id(app, "quit", "⏻ 退出 HopWay（同步关闭 AI Cage）", true, None::<&str>)?;
                let menu = Menu::with_items(
                    app,
                    &[
                        &status_item,
                        &route_item,
                        &sep1,
                        &core_item,
                        &probe_item,
                        &mode_submenu,
                        &sysproxy_item,
                        &sep2,
                        &main_item,
                        &widget_item,
                        &sep3,
                        &quit_item,
                    ],
                )?;

                let tray = TrayIconBuilder::new()
                    .icon(tray_icon_img)
                    .tooltip("HopWay · Net Cage")
                    .menu(&menu)
                    .show_menu_on_left_click(false)
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            show_main(tray.app_handle().clone());
                        }
                    })
                    .on_menu_event(|app, event| match event.id().as_ref() {
                        "main" => show_main(app.clone()),
                        "toggle_widget" => {
                            if let Some(w) = app.get_webview_window("widget") {
                                let vis = w.is_visible().unwrap_or(false);
                                if vis {
                                    let _ = w.hide();
                                } else {
                                    let _ = w.show();
                                    let _ = w.set_focus();
                                }
                            }
                            if let Some(st) = app.try_state::<RuntimeState>() {
                                let cfg_now = st.config.lock().unwrap().clone();
                                let snap_now = st.gatekeeper.snapshot();
                                update_tray(app, &cfg_now, &snap_now);
                            }
                        }
                        "probe_now" => {
                            if let Some(st) = app.try_state::<RuntimeState>() {
                                st.gatekeeper.trigger_probe();
                            }
                        }
                        "toggle_core" => {
                            let app_c = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let Some(st) = app_c.try_state::<RuntimeState>() else { return };
                                if st.mihomo.is_running() {
                                    let mihomo = Arc::clone(&st.mihomo);
                                    let _ = tauri::async_runtime::spawn_blocking(move || mihomo.stop()).await;
                                    let cfg = st.config.lock().unwrap().clone();
                                    st.sysproxy.restore_on_exit();
                                    st.sysproxy.disable_if_pointing_to(cfg.daily_port);
                                    sysproxy::flush_system_dns();
                                    sync_watchdog(&st, &cfg);
                                    st.gatekeeper.push_log("info", "已通过托盘菜单停止内置 Mihomo 内核，已恢复直连并刷新 DNS");
                                    emit_overview(&app_c, &st);
                                } else if let Ok(dir) = app_data_dir(&app_c) {
                                    let cfg = st.config.lock().unwrap().clone();
                                    let mihomo = Arc::clone(&st.mihomo);
                                    let c = cfg.clone();
                                    if tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir))
                                        .await
                                        .map(|r| r.is_ok())
                                        .unwrap_or(false)
                                    {
                                        if cfg.system_proxy_enabled {
                                            let _ = st.sysproxy.set_enabled(true, cfg.daily_port);
                                        }
                                        sync_watchdog(&st, &cfg);
                                        st.gatekeeper.push_log("ok", "已通过托盘菜单启动内置 Mihomo 内核");
                                        emit_overview(&app_c, &st);
                                    }
                                }
                            });
                        }
                        "toggle_sysproxy" => {
                            if let (Some(st), Ok(path)) = (app.try_state::<RuntimeState>(), config_file(app)) {
                                let (port, next_on) = {
                                    let cfg = st.config.lock().unwrap();
                                    let cur = sysproxy::read_status(cfg.daily_port).matches_hopway;
                                    (cfg.daily_port, !cur)
                                };
                                if st.sysproxy.set_enabled(next_on, port).is_ok() {
                                    {
                                        let mut cfg = st.config.lock().unwrap();
                                        cfg.system_proxy_enabled = next_on;
                                        let _ = store::save(&path, &cfg);
                                    }
                                    st.gatekeeper.push_log("info", if next_on { "已通过托盘开启系统代理" } else { "已通过托盘关闭系统代理" });
                                    emit_overview(app, &st);
                                }
                            }
                        }
                        mode_id @ ("mode_rule" | "mode_global" | "mode_direct") => {
                            let mode = match mode_id {
                                "mode_global" => "global",
                                "mode_direct" => "direct",
                                _ => "rule",
                            };
                            let app_c = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let (Some(st), Ok(path), Ok(dir)) = (app_c.try_state::<RuntimeState>(), config_file(&app_c), app_data_dir(&app_c)) else { return };
                                let cfg = {
                                    let mut c = st.config.lock().unwrap();
                                    if c.daily_mode == mode { return; }
                                    c.daily_mode = mode.to_owned();
                                    let _ = store::save(&path, &c);
                                    c.clone()
                                };
                                if st.mihomo.is_running() {
                                    let mihomo = Arc::clone(&st.mihomo);
                                    let c = cfg.clone();
                                    let _ = tauri::async_runtime::spawn_blocking(move || mihomo.start_or_restart(&c, &dir)).await;
                                }
                                sync_watchdog(&st, &cfg);
                                st.gatekeeper.push_log("info", format!("已通过托盘切换出站模式：{mode}"));
                                emit_overview(&app_c, &st);
                            });
                        }
                        "quit" => {
                            if let Some(st) = app.try_state::<RuntimeState>() {
                                cleanup_on_exit(&st);
                            }
                            app.exit(0);
                        }
                        _ => (),
                    })
                    .build(app)?;

                *app.state::<TrayHandles>().0.lock().unwrap() = Some(TrayInner {
                    tray,
                    status_item,
                    route_item,
                    core_item,
                    sysproxy_item,
                    mode_rule_item,
                    mode_global_item,
                    mode_direct_item,
                    widget_item,
                    last_visual: Some(tray_icon::TrayVisualState::Stopped),
                    last_tooltip: "HopWay · Net Cage".into(),
                });
                if let Some(st) = app.try_state::<RuntimeState>() {
                    let cfg_now = st.config.lock().unwrap().clone();
                    let snap_now = st.gatekeeper.snapshot();
                    update_tray(app.handle(), &cfg_now, &snap_now);
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(target_os = "android")]
            {
                let _ = (window, event);
            }
            #[cfg(not(target_os = "android"))]
            {
            #[cfg(windows)]
            if matches!(event, tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }) {
                update_window_region(window, None);
            }
            if window.label() == "widget" {
                if let tauri::WindowEvent::Moved(_) = event {
                    let app_handle = window.app_handle().clone();
                    if let Some(ws) = app_handle.try_state::<WidgetDockState>() {
                        let seq_opt = {
                            let mut g = ws.0.lock().unwrap();
                            if g.expanded || std::time::Instant::now() < g.ignore_move_until {
                                None
                            } else {
                                g.move_seq = g.move_seq.wrapping_add(1);
                                Some(g.move_seq)
                            }
                        };
                        if let Some(seq) = seq_opt {
                            tauri::async_runtime::spawn(async move {
                                // On Windows wait for mouse release + 70ms; on macOS settle 260ms after last move event
                                let mut waited = 0u32;
                                while is_left_mouse_down() && waited < 600 {
                                    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                                    waited += 1;
                                }
                                let settle_ms = if cfg!(windows) { 70 } else { 260 };
                                tokio::time::sleep(std::time::Duration::from_millis(settle_ms)).await;
                                let Some(ws) = app_handle.try_state::<WidgetDockState>() else { return };
                                let still_latest = {
                                    let g = ws.0.lock().unwrap();
                                    g.move_seq == seq && !g.expanded
                                };
                                if still_latest && !is_left_mouse_down() {
                                    evaluate_widget_snap(&app_handle);
                                }
                            });
                        }
                    }
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_overview,
            import_from_clash_verge,
            save_subscription,
            refresh_subscription,
            refresh_all_subscriptions,
            toggle_subscription_enabled,
            delete_subscription,
            save_custom_proxy,
            delete_custom_proxy,
            select_relay,
            toggle_fallback_star,
            select_exit,
            update_settings,
            start_core,
            stop_core,
            download_core,
            download_geodata,
            test_single_relay_delay,
            test_relay_delays,
            get_logs,
            clear_logs,
            open_logs_folder,
            set_launch_at_login,
            set_system_proxy,
            probe_now,
            drill_trip,
            save_caged_app,
            remove_caged_app,
            apply_firewall_lock,
            list_firewall_rules,
            remove_legacy_ai_locks,
            remove_firewall_lock,
            clear_all_firewall_locks,
            import_portable_seed,
            check_update,
            download_and_install_update,
            launch_android_ai_app,
            launch_caged,
            show_main,
            hide_main,
            minimize_main,
            toggle_maximize_main,
            show_widget,
            hide_widget,
            get_widget_dock,
            set_widget_dock,
            snap_widget_after_drag,
            set_widget_expanded,
            relaunch_as_admin,
        ])
        .build(tauri::generate_context!())
        .expect("HopWay failed to build")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(st) = app_handle.try_state::<RuntimeState>() {
                    cleanup_on_exit(&st);
                }
            }
        });
}
