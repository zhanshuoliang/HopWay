//! Cross-platform system proxy management for HopWay's Daily Internet Channel:
//! - Windows: HKCU `Internet Settings` registry + WinINet refresh
//! - macOS: native `networksetup` across active network services (Wi-Fi / Ethernet)
//! Only controls the daily port (e.g. 7897) and never affects Net Cage firewall locks.
use serde::Serialize;
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxyStatus {
    pub enabled: bool,
    pub server: String,
    pub matches_hopway: bool,
}

#[cfg(windows)]
mod platform {
    use super::*;
    use winreg::{enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE}, RegKey};

    const INTERNET_SETTINGS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
    const DEFAULT_BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;*.oray.com;*.oray.net;*.oray.cn;*.sunlogin.com;*.todesk.com;*.huawei.com;*.hicloud.com;*.huaweicloud.com;*.myhuaweicloud.com;*.myhuaweicloud.cn;*.dbankcdn.com;*.dbankcloud.cn;*.dbankcloud.com;*.hc-cdn.com;*.hc-cdn.cn;*.vmall.com;<local>";

    #[derive(Clone, Debug)]
    struct SavedState {
        enabled: u32,
        server: String,
        override_list: String,
    }

    pub struct SystemProxyGuard {
        previous: Mutex<Option<SavedState>>,
        managed_active: Mutex<bool>,
    }

    impl Default for SystemProxyGuard {
        fn default() -> Self {
            Self {
                previous: Mutex::new(None),
                managed_active: Mutex::new(false),
            }
        }
    }

    fn notify_wininet() {
        unsafe {
            use windows_sys::Win32::Networking::WinInet::{
                InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
            };
            let _ = InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, std::ptr::null(), 0);
            let _ = InternetSetOptionW(std::ptr::null_mut(), INTERNET_OPTION_REFRESH, std::ptr::null(), 0);
        }
    }

    pub fn read_status(expected_port: u16) -> SystemProxyStatus {
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = root.open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ) else {
            return SystemProxyStatus { enabled: false, server: String::new(), matches_hopway: false };
        };
        let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: String = key.get_value("ProxyServer").unwrap_or_default();
        let expected = format!("127.0.0.1:{expected_port}");
        let matches_hopway = enabled != 0 && (server.eq_ignore_ascii_case(&expected) || server.contains(&expected));
        SystemProxyStatus {
            enabled: enabled != 0,
            server,
            matches_hopway,
        }
    }

    impl SystemProxyGuard {
        pub fn set_enabled(&self, enabled: bool, port: u16) -> Result<SystemProxyStatus, String> {
            let root = RegKey::predef(HKEY_CURRENT_USER);
            let key = root
                .open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE)
                .map_err(|_| "无法访问 Windows 系统代理注册表项")?;

            if enabled {
                let endpoint = format!("127.0.0.1:{port}");
                let mut prev = self.previous.lock().unwrap();
                if prev.is_none() {
                    let prev_server: String = key.get_value("ProxyServer").unwrap_or_default();
                    let prev_enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
                    let is_self = prev_server.eq_ignore_ascii_case(&endpoint)
                        || prev_server.contains(&endpoint)
                        || prev_server.contains(&format!("localhost:{port}"));
                    // Never snapshot HopWay's own stale proxy as "previous", otherwise stopping
                    // Mihomo would "restore" ProxyEnable=1 pointing at a dead local port!
                    *prev = Some(SavedState {
                        enabled: if is_self { 0 } else { prev_enabled },
                        server: if is_self { String::new() } else { prev_server },
                        override_list: key.get_value("ProxyOverride").unwrap_or_default(),
                    });
                }
                key.set_value("ProxyEnable", &1u32).map_err(|_| "启用系统代理失败")?;
                key.set_value("ProxyServer", &endpoint).map_err(|_| "写入系统代理地址失败")?;
                key.set_value("ProxyOverride", &DEFAULT_BYPASS).map_err(|_| "写入代理绕过列表失败")?;
                *self.managed_active.lock().unwrap() = true;
                notify_wininet();
            } else {
                key.set_value("ProxyEnable", &0u32).map_err(|_| "关闭系统代理失败")?;
                *self.managed_active.lock().unwrap() = false;
                notify_wininet();
            }
            Ok(read_status(port))
        }

        pub fn disable_if_pointing_to(&self, port: u16) {
            let root = RegKey::predef(HKEY_CURRENT_USER);
            let Ok(key) = root.open_subkey_with_flags(INTERNET_SETTINGS, KEY_READ | KEY_WRITE) else { return };
            let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
            let server: String = key.get_value("ProxyServer").unwrap_or_default();
            let endpoint = format!("127.0.0.1:{port}");
            if enabled != 0
                && (server.eq_ignore_ascii_case(&endpoint)
                    || server.contains(&endpoint)
                    || server.contains(&format!("localhost:{port}")))
            {
                let _ = key.set_value("ProxyEnable", &0u32);
                *self.managed_active.lock().unwrap() = false;
                notify_wininet();
            }
        }

        pub fn restore_on_exit(&self) {
            if !*self.managed_active.lock().unwrap() {
                return;
            }
            let root = RegKey::predef(HKEY_CURRENT_USER);
            let Ok(key) = root.open_subkey_with_flags(INTERNET_SETTINGS, KEY_WRITE) else { return };
            if let Some(prev) = self.previous.lock().unwrap().take() {
                let _ = key.set_value("ProxyEnable", &prev.enabled);
                if !prev.server.is_empty() {
                    let _ = key.set_value("ProxyServer", &prev.server);
                }
                if !prev.override_list.is_empty() {
                    let _ = key.set_value("ProxyOverride", &prev.override_list);
                }
            } else {
                let _ = key.set_value("ProxyEnable", &0u32);
            }
            *self.managed_active.lock().unwrap() = false;
            notify_wininet();
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::process::{Command, Stdio};

    const BYPASS_DOMAINS: &[&str] = &[
        "127.0.0.1", "localhost", "::1", "*.local",
        "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16",
        "*.oray.com", "*.oray.net", "*.oray.cn", "*.sunlogin.com", "*.todesk.com",
        "*.huawei.com", "*.hicloud.com", "*.huaweicloud.com", "*.myhuaweicloud.com", "*.myhuaweicloud.cn",
        "*.dbankcdn.com", "*.dbankcloud.cn", "*.dbankcloud.com", "*.hc-cdn.com", "*.hc-cdn.cn", "*.vmall.com",
    ];

    pub struct SystemProxyGuard {
        managed_services: Mutex<Vec<String>>,
        managed_active: Mutex<bool>,
    }

    impl Default for SystemProxyGuard {
        fn default() -> Self {
            Self {
                managed_services: Mutex::new(Vec::new()),
                managed_active: Mutex::new(false),
            }
        }
    }

    fn list_active_services() -> Vec<String> {
        let Ok(out) = Command::new("/usr/sbin/networksetup")
            .arg("-listallnetworkservices")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
        else {
            return vec!["Wi-Fi".into()];
        };
        let mut services: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('*'))
            .filter(|s| {
                let lo = s.to_ascii_lowercase();
                lo.contains("wi-fi") || lo.contains("ethernet") || lo.contains("lan") || lo.contains("thunderbolt") || lo.contains("usb")
            })
            .map(str::to_owned)
            .collect();
        if services.is_empty() {
            services.push("Wi-Fi".into());
        }
        services
    }

    pub fn read_status(expected_port: u16) -> SystemProxyStatus {
        let services = list_active_services();
        let expected = format!("127.0.0.1:{expected_port}");
        for svc in services {
            if let Ok(out) = Command::new("/usr/sbin/networksetup")
                .args(["-getwebproxy", &svc])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                let enabled = text.lines().any(|l| l.trim().eq_ignore_ascii_case("Enabled: Yes"));
                let server = text.lines().find_map(|l| l.strip_prefix("Server:")).map(str::trim).unwrap_or("");
                let port = text.lines().find_map(|l| l.strip_prefix("Port:")).map(str::trim).unwrap_or("");
                if enabled && !server.is_empty() {
                    let full = format!("{server}:{port}");
                    let matches = full.eq_ignore_ascii_case(&expected);
                    return SystemProxyStatus { enabled: true, server: full, matches_hopway: matches };
                }
            }
        }
        SystemProxyStatus { enabled: false, server: String::new(), matches_hopway: false }
    }

    impl SystemProxyGuard {
        pub fn set_enabled(&self, enabled: bool, port: u16) -> Result<SystemProxyStatus, String> {
            let services = list_active_services();
            let port_s = port.to_string();
            for svc in &services {
                if enabled {
                    let _ = Command::new("/usr/sbin/networksetup")
                        .args(["-setwebproxy", svc, "127.0.0.1", &port_s])
                        .status();
                    let _ = Command::new("/usr/sbin/networksetup")
                        .args(["-setsecurewebproxy", svc, "127.0.0.1", &port_s])
                        .status();
                    let _ = Command::new("/usr/sbin/networksetup")
                        .args(["-setsocksfirewallproxy", svc, "127.0.0.1", &port_s])
                        .status();
                    let mut bypass_args = vec!["-setproxybypassdomains".to_string(), svc.clone()];
                    bypass_args.extend(BYPASS_DOMAINS.iter().map(|s| (*s).to_owned()));
                    let _ = Command::new("/usr/sbin/networksetup").args(&bypass_args).status();
                } else {
                    let _ = Command::new("/usr/sbin/networksetup").args(["-setwebproxystate", svc, "off"]).status();
                    let _ = Command::new("/usr/sbin/networksetup").args(["-setsecurewebproxystate", svc, "off"]).status();
                    let _ = Command::new("/usr/sbin/networksetup").args(["-setsocksfirewallproxystate", svc, "off"]).status();
                }
            }
            if enabled {
                *self.managed_services.lock().unwrap() = services;
                *self.managed_active.lock().unwrap() = true;
            } else {
                *self.managed_active.lock().unwrap() = false;
            }
            Ok(read_status(port))
        }

        pub fn disable_if_pointing_to(&self, port: u16) {
            if read_status(port).matches_hopway {
                let _ = self.set_enabled(false, port);
            }
        }

        pub fn restore_on_exit(&self) {
            if !*self.managed_active.lock().unwrap() {
                return;
            }
            let services = self.managed_services.lock().unwrap().clone();
            for svc in &services {
                let _ = Command::new("/usr/sbin/networksetup").args(["-setwebproxystate", svc, "off"]).status();
                let _ = Command::new("/usr/sbin/networksetup").args(["-setsecurewebproxystate", svc, "off"]).status();
                let _ = Command::new("/usr/sbin/networksetup").args(["-setsocksfirewallproxystate", svc, "off"]).status();
            }
            *self.managed_active.lock().unwrap() = false;
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::*;
    #[derive(Default)]
    pub struct SystemProxyGuard;
    pub fn read_status(_expected_port: u16) -> SystemProxyStatus {
        SystemProxyStatus { enabled: false, server: String::new(), matches_hopway: false }
    }
    impl SystemProxyGuard {
        pub fn set_enabled(&self, _enabled: bool, port: u16) -> Result<SystemProxyStatus, String> {
            Ok(read_status(port))
        }
        pub fn disable_if_pointing_to(&self, _port: u16) {}
        pub fn restore_on_exit(&self) {}
    }
}

pub use platform::{read_status, SystemProxyGuard};

/// Flush OS DNS resolver cache after stopping Mihomo / TUN so stale Fake-IP (`198.18.x.x`) entries
/// never block direct internet browsing.
pub fn flush_system_dns() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let ipconfig = std::path::PathBuf::from(root).join("System32\\ipconfig.exe");
        let _ = Command::new(ipconfig)
            .arg("/flushdns")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .status();
    }
    #[cfg(target_os = "macos")]
    {
        use std::process::{Command, Stdio};
        let _ = Command::new("/usr/bin/dscacheutil")
            .arg("-flushcache")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

// ---------------- Cross-Platform Launch at Login (开机自启) ----------------

pub fn read_launch_at_login() -> bool {
    #[cfg(windows)]
    {
        use winreg::{enums::{HKEY_CURRENT_USER, KEY_READ}, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = root.open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", KEY_READ) else {
            return false;
        };
        let val: String = key.get_value("HopWay").unwrap_or_default();
        !val.trim().is_empty()
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let plist = std::path::PathBuf::from(home).join("Library/LaunchAgents/com.kuaige.hopway.plist");
            return plist.is_file();
        }
        false
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

pub fn set_launch_at_login(enabled: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        use winreg::{enums::{HKEY_CURRENT_USER, KEY_WRITE}, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = root
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .map_err(|_| "无法访问 Windows 开机自启注册表项")?;
        if enabled {
            let exe = std::env::current_exe().map_err(|_| "无法获取 HopWay 程序路径")?;
            let value = format!("\"{}\"", exe.to_string_lossy());
            key.set_value("HopWay", &value).map_err(|_| "写入 Windows 开机自启失败")?;
        } else {
            let _ = key.delete_value("HopWay");
        }
        let _ = KEY_WRITE;
        Ok(read_launch_at_login())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").ok_or("找不到用户主目录")?;
        let agents_dir = std::path::PathBuf::from(home).join("Library/LaunchAgents");
        let plist_path = agents_dir.join("com.kuaige.hopway.plist");
        if enabled {
            std::fs::create_dir_all(&agents_dir).map_err(|_| "无法创建 LaunchAgents 目录")?;
            let exe = std::env::current_exe().map_err(|_| "无法获取 HopWay 程序路径")?;
            let exe_xml = exe
                .to_string_lossy()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.kuaige.hopway</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe_xml}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#
            );
            std::fs::write(&plist_path, plist.as_bytes()).map_err(|_| "写入 macOS 开机自启配置失败")?;
        } else if plist_path.exists() {
            let _ = std::fs::remove_file(&plist_path);
        }
        Ok(read_launch_at_login())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = enabled;
        Ok(false)
    }
}

/// Auto-heal stale Launch at Login entries when upgrading to a newer HopWay binary (e.g. v4.2 -> v4.13).
pub fn refresh_launch_at_login_path_if_enabled() {
    if !read_launch_at_login() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let exe_str = exe.to_string_lossy().to_ascii_lowercase();
    if exe_str.contains("\\target\\debug\\")
        || exe_str.contains("\\target\\release\\")
        || exe_str.contains("/target/debug/")
        || exe_str.contains("/target/release/")
    {
        return;
    }
    let _ = set_launch_at_login(true);
}
