//! Read-only one-click migration from local Clash Verge Rev or legacy HopWay v1 (`workspace-v1.dat`).
//!
//! Strictly read-only on source files. Credentials and subscription URLs stay strictly
//! in Rust memory and are written directly into HopWay v2's DPAPI-encrypted `hopway-v2.dat`.
use crate::store::{HopWayConfig, SubscriptionEntry, CustomProxyEntry, now_unix, node_name, node_protocol};
use serde::Serialize;
use serde_yaml::Value;
use std::{collections::HashSet, env, fs, path::{Path, PathBuf}};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub relay_subs_imported: usize,
    pub relay_nodes_imported: usize,
    pub exit_nodes_imported: usize,
    pub source_description: String,
}

fn verge_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let appdata = env::var_os("APPDATA")?;
        let dir = PathBuf::from(appdata).join("io.github.clash-verge-rev.clash-verge-rev");
        return dir.is_dir().then_some(dir);
    }
    #[cfg(target_os = "macos")]
    {
        let home = env::var_os("HOME").map(PathBuf::from)?;
        for rel in [
            "Library/Application Support/io.github.clash-verge-rev.clash-verge-rev",
            ".config/clash-verge",
        ] {
            let dir = home.join(rel);
            if dir.is_dir() {
                return Some(dir);
            }
        }
        None
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

fn clean_display_name(raw: &str) -> String {
    if raw.starts_with("__hopway_") {
        raw.split_once("::").map(|(_, s)| s).unwrap_or(raw).to_owned()
    } else {
        raw.to_owned()
    }
}

fn strip_internal_fields(proxy: &Value, new_name: &str) -> Value {
    let mut cloned = proxy.clone();
    if let Some(m) = cloned.as_mapping_mut() {
        m.insert(Value::String("name".into()), Value::String(new_name.to_owned()));
        m.remove(Value::String("dialer-proxy".into()));
    }
    cloned
}

fn is_exit_candidate(proxy: &Value) -> bool {
    let proto = node_protocol(proxy).to_ascii_lowercase();
    let name = node_name(proxy).unwrap_or("").to_ascii_lowercase();
    let has_dialer = proxy.get("dialer-proxy").is_some();
    proto == "socks5"
        || has_dialer
        || name.contains("linkstatic")
        || name.contains("ls-isp")
        || name.contains("静态")
        || name.contains("_exit::")
}

fn sanitize_proxies(raw_list: &[Value]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for p in raw_list {
        let Some(name) = node_name(p) else { continue };
        if name.starts_with("__hopway_") || is_exit_candidate(p) || crate::store::is_info_placeholder(name) {
            continue;
        }
        let proto = node_protocol(p);
        if proto.is_empty() || !seen.insert(name.to_owned()) {
            continue;
        }
        out.push(p.clone());
    }
    out
}

/// Read-only import from local Clash Verge Rev (`profiles.yaml` + profile YAML + `clash-verge.yaml`).
pub fn import_from_verge(cfg: &mut HopWayConfig) -> Result<ImportSummary, String> {
    let root = verge_root().ok_or("未在本机找到 Clash Verge 数据目录")?;
    let profiles_path = root.join("profiles.yaml");
    let profiles_raw = fs::read_to_string(&profiles_path).map_err(|_| "无法读取 Clash Verge 的 profiles.yaml")?;
    let profiles_doc: Value = serde_yaml::from_str(&profiles_raw).map_err(|_| "Clash Verge profiles.yaml 格式无法解析")?;

    let current_uid = profiles_doc
        .get("current")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let items = profiles_doc
        .get("items")
        .and_then(Value::as_sequence)
        .cloned()
        .unwrap_or_default();

    let mut relay_subs_imported = 0usize;
    let mut relay_nodes_imported = 0usize;
    let mut exit_nodes_imported = 0usize;
    let mut seen_exit_servers: HashSet<(String, u64)> = cfg
        .exit_customs
        .iter()
        .filter_map(|e| {
            let s = e.proxy.get("server")?.as_str()?.to_owned();
            let p = e.proxy.get("port")?.as_u64()?;
            Some((s, p))
        })
        .collect();

    // 1. Import active remote subscription (and any other remote subscription profiles)
    let mut remote_items: Vec<&Value> = items
        .iter()
        .filter(|it| it.get("type").and_then(Value::as_str) == Some("remote"))
        .collect();
    // Put current profile first
    if let Some(cur) = &current_uid {
        if let Some(pos) = remote_items
            .iter()
            .position(|it| it.get("uid").and_then(Value::as_str) == Some(cur.as_str()))
        {
            let first = remote_items.remove(pos);
            remote_items.insert(0, first);
        }
    }

    for item in remote_items.into_iter().take(5) {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Clash Verge 订阅")
            .trim()
            .to_owned();
        let url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let file = item.get("file").and_then(Value::as_str);

        let mut proxies = Vec::new();
        if let Some(f) = file {
            let profile_file = root.join("profiles").join(f);
            if let Ok(bytes) = fs::read(&profile_file) {
                if let Ok(doc) = serde_yaml::from_slice::<Value>(&bytes) {
                    if let Some(seq) = doc.get("proxies").and_then(Value::as_sequence) {
                        proxies = sanitize_proxies(seq);
                    }
                }
            }
        }
        if proxies.is_empty() && url.is_empty() {
            continue;
        }
        let sub_info = item.get("extra").and_then(|ex| {
            let upload = ex.get("upload").and_then(Value::as_u64).unwrap_or(0);
            let download = ex.get("download").and_then(Value::as_u64).unwrap_or(0);
            let total = ex.get("total").and_then(Value::as_u64).unwrap_or(0);
            let expire = ex.get("expire").and_then(Value::as_u64).filter(|v| *v > 0);
            if total > 0 || upload > 0 || download > 0 || expire.is_some() {
                Some(crate::store::SubscriptionUserInfo { upload, download, total, expire })
            } else {
                None
            }
        });
        // Avoid duplicating if same subscription name & url already imported
        if let Some(existing) = cfg.relay_subscriptions.iter_mut().find(|s| s.name == name) {
            if !url.is_empty() { existing.url = url; }
            if sub_info.is_some() { existing.sub_info = sub_info; }
            if !proxies.is_empty() {
                relay_nodes_imported += proxies.len();
                existing.proxies = proxies;
                existing.updated_at = now_unix();
            }
        } else {
            relay_nodes_imported += proxies.len();
            cfg.relay_subscriptions.push(SubscriptionEntry {
                id: format!("rsub-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
                name,
                url,
                proxies,
                updated_at: now_unix(),
                enabled: true,
                source_kind: "url".into(),
                auto_update_hours: 24,
                use_proxy: false,
                user_agent: None,
                sub_info,
            });
            relay_subs_imported += 1;
        }
        // Only import the current subscription by default so user's relay list stays clean
        if current_uid.as_deref() == item.get("uid").and_then(Value::as_str) {
            break;
        }
    }

    // 2. Scan Clash Verge runtime YAML + proxies enhancement layers for static SOCKS5 / LinkStatic exits
    let mut candidate_files: Vec<PathBuf> = vec![root.join("clash-verge.yaml")];
    for item in &items {
        if item.get("type").and_then(Value::as_str) == Some("proxies") {
            if let Some(f) = item.get("file").and_then(Value::as_str) {
                candidate_files.push(root.join("profiles").join(f));
            }
        }
    }

    for path in candidate_files {
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok(doc) = serde_yaml::from_slice::<Value>(&bytes) else { continue };
        let mut nodes_in_doc: Vec<&Value> = Vec::new();
        for key in ["proxies", "prepend", "append"] {
            if let Some(seq) = doc.get(key).and_then(Value::as_sequence) {
                nodes_in_doc.extend(seq.iter());
            }
        }
        for node in nodes_in_doc {
            if !is_exit_candidate(node) {
                continue;
            }
            let Some(server) = node.get("server").and_then(Value::as_str) else { continue };
            let Some(port) = node.get("port").and_then(Value::as_u64) else { continue };
            if server.is_empty() || port == 0 {
                continue;
            }
            if !seen_exit_servers.insert((server.to_owned(), port)) {
                continue;
            }
            let raw_name = node_name(node).unwrap_or("LinkStatic 静态出口");
            let clean_name = clean_display_name(raw_name);
            let final_name = if clean_name.is_empty() { "LinkStatic 静态出口".into() } else { clean_name };
            let clean_proxy = strip_internal_fields(node, &final_name);
            let id = format!("enode-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
            cfg.exit_customs.push(CustomProxyEntry {
                id: id.clone(),
                name: final_name,
                proxy: clean_proxy,
                updated_at: now_unix(),
            });
            if cfg.active_exit_ref.is_none() {
                cfg.active_exit_ref = Some(format!("custom:{id}"));
            }
            exit_nodes_imported += 1;
        }
    }

    // Also try fallback to relay proxies inside clash-verge.yaml if remote profile file was empty
    if cfg.relay_subscriptions.is_empty() {
        let runtime_yaml = root.join("clash-verge.yaml");
        if let Ok(bytes) = fs::read(&runtime_yaml) {
            if let Ok(doc) = serde_yaml::from_slice::<Value>(&bytes) {
                if let Some(seq) = doc.get("proxies").and_then(Value::as_sequence) {
                    let proxies = sanitize_proxies(seq);
                    if !proxies.is_empty() {
                        relay_nodes_imported += proxies.len();
                        cfg.relay_subscriptions.push(SubscriptionEntry {
                            id: format!("rsub-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
                            name: "Clash Verge 运行节点".into(),
                            url: String::new(),
                            proxies,
                            updated_at: now_unix(),
                            enabled: true,
                            source_kind: "file".into(),
                            auto_update_hours: 0,
                            use_proxy: false,
                            user_agent: None,
                            sub_info: None,
                        });
                        relay_subs_imported += 1;
                    }
                }
            }
        }
    }

    cfg.reconcile_selections();

    if relay_subs_imported == 0 && relay_nodes_imported == 0 && exit_nodes_imported == 0 {
        return Err("在 Clash Verge 目录中未发现可导入的订阅或静态出口节点".into());
    }

    Ok(ImportSummary {
        relay_subs_imported,
        relay_nodes_imported,
        exit_nodes_imported,
        source_description: "Clash Verge 本地配置（只读迁移）".into(),
    })
}

/// Also support reading legacy HopWay v1 `workspace-v1.dat` if present.
pub fn has_verge_config() -> bool {
    verge_root().map(|r| r.join("profiles.yaml").is_file()).unwrap_or(false)
}

#[allow(dead_code)]
pub fn has_legacy_hopway(app_data_dir: &Path) -> bool {
    app_data_dir.join("workspace-v1.dat").is_file()
}
