import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  IconAdjustmentsHorizontal, IconAlertTriangleFilled, IconArrowRight, IconArrowsShuffle,
  IconBoltFilled, IconCheck, IconChevronRight, IconCompass, IconCopy, IconCpu,
  IconDeviceDesktop, IconExternalLink, IconFileText, IconFolder, IconFolderOpen, IconGauge,
  IconLoader2, IconLock, IconMinus, IconMoon, IconMoonFilled, IconPalette, IconPencil,
  IconPlayerPauseFilled, IconPlayerPlayFilled, IconPlus, IconRefresh, IconSearch, IconSettings,
  IconShieldCheck, IconSquare, IconStar, IconStarFilled, IconSun, IconSunFilled, IconTrash,
  IconWorld, IconX,
} from "@tabler/icons-react";
import "flag-icons/css/flag-icons.min.css";
import flagCountries from "flag-icons/country.json";
import { CagedAppModal, CustomProxyModal, SubscriptionModal } from "./Modals.jsx";
import { ObsidianDashboard } from "./ObsidianDashboard.jsx";
import hopwayIconUrl from "./assets/hopway-icon.png";
import {
  AddProfileMenuDialog, CheckupSheet, CoreLogsSheet, FirewallSheet,
  RulesSheet, ThemeSheet,
} from "./SideSheets.jsx";

const native = isTauri();
const widgetView = new URLSearchParams(window.location.search).get("view") === "widget";
const knownFlags = new Set(flagCountries.map((c) => c.code));

const THEME_MODE_KEY = "hopway:m3-theme-mode";
const SEED_KEY = "hopway:m3-seed";

const DEMO_OVERVIEW = {
  store: {
    relaySubscriptions: [{ id: "rsub-demo", name: "良心云主力订阅", nodeCount: 8, updatedAt: 1763694000, enabled: true, urlHint: "https://sub.example.com/•••" }],
    relayNodes: [
      { name: "香港高速 01", protocol: "vless", region: "hk", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "香港高速 01", starred: false, hostHint: "•••.example.com" },
      { name: "香港高速 03", protocol: "vless", region: "hk", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "香港高速 03", starred: true, hostHint: "•••.example.com" },
      { name: "香港 IPLC 05", protocol: "trojan", region: "hk", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "香港 IPLC 05", starred: true, hostHint: "•••.example.com" },
      { name: "日本东京 01", protocol: "vless", region: "jp", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "日本东京 01", starred: true, hostHint: "•••.example.com" },
      { name: "新加坡 BGP 02", protocol: "vmess", region: "sg", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "新加坡 BGP 02", starred: false, hostHint: "•••.example.com" },
      { name: "台湾原生 01", protocol: "vless", region: "tw", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "台湾原生 01", starred: false, hostHint: "•••.example.com" },
      { name: "美国洛杉矶 01", protocol: "hysteria2", region: "us", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "美国洛杉矶 01", starred: false, hostHint: "•••.example.com" },
      { name: "香港备用 08", protocol: "ss", region: "hk", sourceId: "rsub-demo", sourceName: "良心云主力订阅", sourceKind: "subscription", refKey: "香港备用 08", starred: false, hostHint: "•••.example.com" },
    ],
    activeRelay: "香港高速 03",
    fallbackEnabled: true,
    autoRefreshOnFail: true,
    fallbackPool: ["香港高速 03", "香港 IPLC 05", "日本东京 01"],
    exitSubscriptions: [],
    exitNodes: [{ name: "Static-ISP-01", protocol: "socks5", region: "jp", sourceId: "enode-demo", sourceName: "静态/自定义出口", sourceKind: "custom", refKey: "custom:enode-demo", starred: false, hostHint: "203.0.113.10:••••" }],
    activeExitRef: "custom:enode-demo",
    activeExitName: "Static-ISP-01",
    activeExitProtocol: "socks5",
    activeExitRegion: "jp",
    effectivePinnedIp: "203.0.113.10",
    manualPinnedIp: null,
    cagePort: 17899,
    mihomoCagePort: 17891,
    dailyPort: 7897,
    controllerPort: 19097,
    dailyMode: "rule",
    tunEnabled: true,
    probeIntervalSecs: 15,
    recoveryThreshold: 2,
    customDailyRules: [],
    coreBinaryOverride: null,
    theme: "light",
    autoStartCore: true,
    startMinimized: false,
    showWidgetOnStart: true,
    androidVpnMode: "ai_only",
    androidAiPackages: [
      "com.anthropic.claude",
      "com.openai.chatgpt",
      "com.google.android.apps.bard",
      "ai.perplexity.app.android",
      "ai.x.grok",
      "com.quora.poe",
      "com.microsoft.copilot",
    ],
    androidBypassPackages: [],
    cagedApps: [
      { id: "antigravity", name: "Antigravity", kind: "antigravity", exePath: "%LOCALAPPDATA%\\Programs\\Antigravity\\Antigravity.exe", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
      { id: "claude-desktop", name: "Claude Desktop", kind: "claude_desktop", exePath: "%LOCALAPPDATA%\\AnthropicClaude\\claude.exe", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
      { id: "codex-desktop", name: "Codex (OpenAI)", kind: "codex_desktop", exePath: "", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
      { id: "devin-desktop", name: "Devin", kind: "devin_desktop", exePath: "", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
      { id: "orca-desktop", name: "Orca", kind: "orca_desktop", exePath: "", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
      { id: "clean-browser", name: "纯净检测浏览器", kind: "clean_browser", exePath: "", injectChromiumFlags: true, lang: "en-US", timezone: "Asia/Tokyo" },
    ],
  },
  core: { running: true, binaryPath: "core\\mihomo.exe", binarySource: "HopWay 独立内置内核", geodataReady: true, geodataFiles: ["geosite-private.mrs", "geosite-cn.mrs", "geoip-cn.mrs"], controllerPort: 19097, dailyPort: 7897, mihomoCagePort: 17891, lastError: null, configReady: true },
  gate: {
    state: "open", cagePort: 17899, upstreamPort: 17891, pinnedIp: "203.0.113.10", observedIp: "203.0.113.10", observedCountry: "jp", activeConnections: 3, recoveryHits: 2, recoveryThreshold: 2, lastCheckedAt: Math.floor(Date.now() / 1000), tripReason: null,
    auditLogs: [
      { id: 2, timestamp: Math.floor(Date.now() / 1000), level: "ok", message: "出口校验通过：203.0.113.10 == 锁定静态 IP，Net Cage 放行中" },
      { id: 1, timestamp: Math.floor(Date.now() / 1000) - 30, level: "ok", message: "内置 Mihomo 启动成功（日常 :7897 / Net Cage 上游 :17891）" },
    ],
  },
  systemProxy: { enabled: true, server: "127.0.0.1:7897", matchesHopway: true },
  detected: {
    antigravityFound: true, antigravityExes: [],
    claudeDesktopFound: true, claudeDesktopExes: [],
    codexDesktopFound: true, codexDesktopExes: [],
    devinDesktopFound: true, devinDesktopExes: [],
    orcaDesktopFound: true, orcaDesktopExes: [],
    appIcons: {},
    cleanBrowserPath: "msedge.exe", cleanBrowserName: "Microsoft Edge",
  },
  platform: "windows",
  androidAiApps: [],
  launchedCageAppIds: [],
  vergeImportAvailable: true,
  isElevated: true,
  launchAtLogin: false,
};

function AiAppIcon({ kind, name, iconSrc, accent }) {
  if (iconSrc) {
    return <img className="fc-ai-icon-img" src={iconSrc} alt={name} draggable={false} />;
  }
  switch (kind) {
    case "antigravity":
      return (
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M12 3.2L19.2 19.6C19.5 20.3 18.8 21 18.1 20.6L12 17.2L5.9 20.6C5.2 21 4.5 20.3 4.8 19.6L12 3.2Z" fill={accent} fillOpacity="0.18" stroke={accent} strokeWidth="1.9" strokeLinejoin="round" />
          <circle cx="12" cy="12.2" r="2.2" fill={accent} />
        </svg>
      );
    case "claude_desktop":
      return (
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M12 3.5V20.5M4.6 7.8L19.4 16.2M19.4 7.8L4.6 16.2" stroke={accent} strokeWidth="2.3" strokeLinecap="round" />
          <circle cx="12" cy="12" r="2.6" fill={accent} />
        </svg>
      );
    case "codex_desktop":
      return (
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M12 3.5L19.2 7.7V16.3L12 20.5L4.8 16.3V7.7L12 3.5Z" fill={accent} fillOpacity="0.16" stroke={accent} strokeWidth="1.9" strokeLinejoin="round" />
          <path d="M9.4 10.2L7.4 12L9.4 13.8M14.6 10.2L16.6 12L14.6 13.8M12.8 9.4L11.2 14.6" stroke={accent} strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      );
    case "devin_desktop":
      return (
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect x="4" y="4" width="16" height="16" rx="4.5" fill={accent} fillOpacity="0.16" stroke={accent} strokeWidth="1.9" />
          <path d="M8.5 9.2L11.6 12L8.5 14.8M13 14.8H16" stroke={accent} strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      );
    case "orca_desktop":
      return (
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <circle cx="12" cy="12" r="8.2" fill={accent} fillOpacity="0.16" stroke={accent} strokeWidth="1.9" />
          <path d="M7.8 13.5C9.2 9.4 13.2 8.2 16.4 10.5C14.1 11.1 12.6 12.7 12.2 15.2C10.5 15.1 8.9 14.5 7.8 13.5Z" fill={accent} />
        </svg>
      );
    default:
      return <IconCpu size={22} stroke={1.8} style={{ color: accent }} />;
  }
}

function fmtDateTime(ts) {
  if (!ts) return "—";
  const d = new Date(ts * 1000);
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  const mi = String(d.getMinutes()).padStart(2, "0");
  const ss = String(d.getSeconds()).padStart(2, "0");
  return `${mm}-${dd} ${hh}:${mi}:${ss}`;
}

function Flag({ code }) {
  if (!code || !knownFlags.has(code)) return <IconWorld size={16} stroke={1.8} />;
  return <span className={`hw-flag fi fi-${code}`} />;
}

function fmtTime(ts) {
  if (!ts) return "尚未检测";
  return new Date(ts * 1000).toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });
}

function fmtUptime(secs) {
  const h = String(Math.floor(secs / 3600)).padStart(2, "0");
  const m = String(Math.floor((secs % 3600) / 60)).padStart(2, "0");
  const s = String(secs % 60).padStart(2, "0");
  return `${h}:${m}:${s}`;
}

function fmtBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2)} ${units[i]}`;
}

function fmtDate(ts) {
  if (!ts) return "长期有效";
  try {
    const d = new Date(ts * 1000);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  } catch {
    return "—";
  }
}

function fmtRelativeTime(ts) {
  if (!ts) return "未更新";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - ts);
  if (diff < 60) return "刚刚";
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`;
  return `${Math.floor(diff / 86400)} 天前`;
}

function stateVisual(gateState) {
  switch (gateState) {
    case "open": return { cls: "ok", label: "出口已锁定", short: "已锁定" };
    case "tripped": return { cls: "err", label: "已熔断拦截", short: "已熔断" };
    case "recovering": return { cls: "warn", label: "自动恢复复检中", short: "复检中" };
    case "verifying": return { cls: "warn", label: "正在校验出口", short: "校验中" };
    case "unconfigured": return { cls: "neutral", label: "待配置静态出口", short: "待配置" };
    default: return { cls: "err", label: "内核未启动", short: "已停止" };
  }
}

function dragWindow(event) {
  if (native && event.button === 0 && !event.target.closest("button, select, input, textarea, label")) {
    getCurrentWindow().startDragging();
  }
}

function resolveTheme(mode) {
  if (mode === "dark" || mode === "light") return mode;
  return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

const SEED_OPTIONS = [
  { id: "blue", label: "海蓝", color: "#1a73e8" },
  { id: "rose", label: "柔粉玫瑰", color: "#c93b6b" },
  { id: "terracotta", label: "暖陶土", color: "#c2542b" },
  { id: "emerald", label: "翡翠绿", color: "#0b7a54" },
  { id: "violet", label: "靛紫", color: "#5b46d6" },
];

const RAIL_ITEMS = [
  { id: "dashboard", label: "仪表盘", icon: IconGauge },
  { id: "proxies", label: "代理", icon: IconWorld },
  { id: "ai-cage", label: "AI Cage", icon: IconCpu },
  { id: "profiles", label: "配置", icon: IconFolder },
  { id: "logs", label: "日志", icon: IconFileText },
  { id: "settings", label: "设置", icon: IconSettings },
];

export function App() {
  const [overview, setOverview] = useState(DEMO_OVERVIEW);
  const [firewallRules, setFirewallRules] = useState([]);
  const [firewallRevision, setFirewallRevision] = useState(0);
  const [page, setPage] = useState("dashboard");
  const [proxyTab, setProxyTab] = useState("relay"); // "relay" | "exit" | "fallback"
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState("");
  const [maximized, setMaximized] = useState(false);

  // Midnight Emerald theme mode (default Dark) & dynamic seed (default Emerald)
  const [themeMode, setThemeMode] = useState(() => localStorage.getItem(THEME_MODE_KEY) || "dark");
  const [seed, setSeed] = useState(() => localStorage.getItem(SEED_KEY) || "emerald");
  const [resolvedTheme, setResolvedTheme] = useState(() => resolveTheme(localStorage.getItem(THEME_MODE_KEY) || "dark"));

  // Live Mihomo traffic telemetry & 56-point mirrored waveform history
  const [traffic, setTraffic] = useState({ downloadBps: 0, uploadBps: 0, totalBytes: 0, activeConnections: 0 });
  const [waveform, setWaveform] = useState(() => Array.from({ length: 56 }, () => ({ dl: 0, ul: 0 })));

  // Cross-platform OTA updater state
  const [otaInfo, setOtaInfo] = useState(null);
  const [otaChecking, setOtaChecking] = useState(false);
  const [otaInstalling, setOtaInstalling] = useState(false);
  const [otaUrlInput, setOtaUrlInput] = useState("");

  // Proxies search/filter & latency
  const [searchText, setSearchText] = useState("");
  const [regionFilter, setRegionFilter] = useState("all");
  const [delays, setDelays] = useState({});
  const [testingDelays, setTestingDelays] = useState(false);
  const [testingNode, setTestingNode] = useState(null);
  const [pendingDelayNodes, setPendingDelayNodes] = useState(() => new Set());
  const [refreshingSubId, setRefreshingSubId] = useState(null);
  const [manualPinInput, setManualPinInput] = useState("");
  const [dailyPortInput, setDailyPortInput] = useState("7897");
  const wasDraggedRef = useRef(false);

  // Persistent Logs tab state
  const [logsSnap, setLogsSnap] = useState({ entries: [], filePath: "", fileBytes: 0, maxBytes: 1024 * 1024 });
  const [logLevelFilter, setLogLevelFilter] = useState("all");
  const [logSearch, setLogSearch] = useState("");
  const [androidPkgInput, setAndroidPkgInput] = useState("");
  const seedFileRef = useRef(null);
  const isAndroid = overview.platform === "android";

  // Session uptime timer for FlClash Extended FAB
  const [startedAt, setStartedAt] = useState(() => Math.floor(Date.now() / 1000));
  const [uptimeSecs, setUptimeSecs] = useState(0);

  // Side Sheets & Dialogs
  const [activeSheet, setActiveSheet] = useState(null); // "theme" | "checkup" | "rules" | "firewall" | "core" | null
  const [addProfileMenu, setAddProfileMenu] = useState(false);
  const [subModal, setSubModal] = useState(null);
  const [proxyModal, setProxyModal] = useState(null);
  const [appModal, setAppModal] = useState(null);

  // Floating widget dock & expand state ("float" | "top" | "right" | "left")
  const [widgetDock, setWidgetDock] = useState("float");
  const [widgetExpanded, setWidgetExpanded] = useState(false);

  const showToast = useCallback((msg) => {
    setToast(msg);
    window.clearTimeout(window.__hwToastTimer);
    window.__hwToastTimer = window.setTimeout(() => setToast(""), 3000);
  }, []);

  // Apply Material You theme & seed to documentElement + sync across windows via storage event
  useEffect(() => {
    const apply = () => {
      const next = resolveTheme(themeMode);
      setResolvedTheme(next);
      document.documentElement.dataset.theme = next;
      document.documentElement.dataset.seed = seed;
    };
    apply();
    const mq = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
    if (mq) mq.addEventListener("change", apply);
    const onStorage = (e) => {
      if (e.key === THEME_MODE_KEY && e.newValue) setThemeMode(e.newValue);
      if (e.key === SEED_KEY && e.newValue) setSeed(e.newValue);
    };
    window.addEventListener("storage", onStorage);
    return () => {
      if (mq) mq.removeEventListener("change", apply);
      window.removeEventListener("storage", onStorage);
    };
  }, [themeMode, seed]);

  // Live ticking session timer when Mihomo is running
  useEffect(() => {
    if (!overview.core.running) {
      setUptimeSecs(0);
      return;
    }
    const tick = () => setUptimeSecs(Math.max(0, Math.floor(Date.now() / 1000) - startedAt));
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => window.clearInterval(timer);
  }, [overview.core.running, startedAt]);

  const refresh = useCallback(async () => {
    if (!native) return;
    try {
      const data = await invoke("get_overview");
      setOverview(data);
      setManualPinInput(data.store.manualPinnedIp || "");
      setDailyPortInput(String(data.store.dailyPort || 7897));
      setOtaUrlInput(data.store.updateManifestUrl || "");
    } catch (err) {
      showToast(String(err));
    }
  }, [showToast]);

  useEffect(() => {
    if (!native || widgetView || !["settings", "ai-cage"].includes(page)) return;
    let active = true;
    // Audit legacy and optional process rules outside the normal launch path.
    invoke("list_firewall_rules").then((rules) => {
      if (active) setFirewallRules(rules);
    }).catch((err) => {
      if (active && activeSheet === "firewall") showToast(String(err));
    });
    return () => { active = false; };
  }, [page, activeSheet, firewallRevision, showToast]);

  function changeFirewall(command, args, message) {
    if (!native) return;
    void runAction(async () => {
      try {
        await invoke(command, args);
      } finally {
        setFirewallRevision((v) => v + 1);
      }
    }, message).catch(() => {});
  }

  const refreshLogs = useCallback(async () => {
    if (!native) {
      setLogsSnap({
        entries: (overview.gate.auditLogs || []).map((ev) => ({ ...ev, category: "system" })),
        filePath: "%APPDATA%\\com.kuaige.hopway\\logs\\hopway.log",
        fileBytes: 2048,
        maxBytes: 1024 * 1024,
      });
      return;
    }
    try {
      const snap = await invoke("get_logs");
      setLogsSnap(snap);
    } catch {
      // ignore
    }
  }, [overview.gate.auditLogs]);

  useEffect(() => {
    if (page === "logs") {
      void refreshLogs();
    }
  }, [page, refreshLogs]);

  useEffect(() => {
    if (!native) return;
    refresh();
    let disposed = false;
    const unsubs = [];
    listen("hopway:overview", (e) => {
      if (!disposed) {
        setOverview((prev) => {
          if (!prev.core.running && e.payload.core.running) setStartedAt(Math.floor(Date.now() / 1000));
          return e.payload;
        });
        invoke("get_logs").then((snap) => { if (!disposed) setLogsSnap(snap); }).catch(() => {});
      }
    }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    listen("hopway:gate", (e) => {
      if (!disposed) {
        setOverview((prev) => ({ ...prev, gate: e.payload }));
        invoke("get_logs").then((snap) => { if (!disposed) setLogsSnap(snap); }).catch(() => {});
      }
    }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    listen("hopway:traffic", (e) => {
      if (!disposed && e.payload) {
        const dl = Number(e.payload.downloadBps) || 0;
        const ul = Number(e.payload.uploadBps) || 0;
        setTraffic({
          downloadBps: dl,
          uploadBps: ul,
          totalBytes: Number(e.payload.totalBytes) || 0,
          activeConnections: Number(e.payload.activeConnections) || 0,
        });
        setWaveform((prev) => {
          const next = prev.length >= 56 ? prev.slice(prev.length - 55) : prev.slice();
          next.push({ dl, ul });
          return next;
        });
      }
    }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    listen("hopway:ota-available", (e) => {
      if (!disposed && e.payload) {
        setOtaInfo(e.payload);
        if (e.payload.hasUpdate) {
          showToast(`发现 HopWay 新版本 v${e.payload.latestVersion}，可在「设置」中一键升级`);
        }
      }
    }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    listen("hopway:relay-delay", (e) => {
      if (!disposed && e.payload?.name) {
        const { name, delay } = e.payload;
        setDelays((prev) => ({ ...prev, [name]: delay }));
        setPendingDelayNodes((prev) => {
          if (!prev.has(name)) return prev;
          const next = new Set(prev);
          next.delete(name);
          return next;
        });
      }
    }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    if (widgetView) {
      invoke("get_widget_dock").then((info) => {
        if (!disposed && info) {
          setWidgetDock(info.dock || "float");
          setWidgetExpanded(Boolean(info.expanded));
        }
      }).catch(() => {});
      listen("hopway:widget-dock", (e) => {
        if (!disposed && e.payload) {
          setWidgetDock(e.payload.dock || "float");
          setWidgetExpanded(Boolean(e.payload.expanded));
        }
      }).then((u) => { if (disposed) u(); else unsubs.push(u); });
    }
    window.addEventListener("focus", refresh);
    return () => {
      disposed = true;
      window.removeEventListener("focus", refresh);
      unsubs.forEach((u) => u());
    };
  }, [refresh]);

  async function runAction(fn, okMsg) {
    setBusy(true);
    try {
      const res = await fn();
      if (res && res.store) setOverview(res);
      if (okMsg) showToast(okMsg);
      return res;
    } catch (err) {
      showToast(String(err));
      throw err;
    } finally {
      setBusy(false);
    }
  }

  const changeThemeMode = (mode) => {
    setThemeMode(mode);
    localStorage.setItem(THEME_MODE_KEY, mode);
    const actual = resolveTheme(mode);
    if (native) void invoke("update_settings", { patch: { theme: actual } }).catch(() => {});
  };

  const changeSeed = (nextSeed) => {
    setSeed(nextSeed);
    localStorage.setItem(SEED_KEY, nextSeed);
  };

  const handleSelectRelay = (name) => {
    if (!native) {
      setOverview((p) => ({ ...p, store: { ...p.store, activeRelay: name } }));
      showToast(`已秒切中转：${name}`);
      return;
    }
    void runAction(() => invoke("select_relay", { relayName: name }), `已秒切中转：${name}（出口 IP 不变）`);
  };

  const handleSelectExit = (refKey) => {
    if (!native) {
      const found = overview.store.exitNodes.find((n) => n.refKey === refKey);
      setOverview((p) => ({ ...p, store: { ...p.store, activeExitRef: refKey, activeExitName: found?.name || null } }));
      showToast(`已切换静态出口：${found?.name || refKey}`);
      return;
    }
    void runAction(() => invoke("select_exit", { exitRef: refKey }), "已切换静态出口并开始验对");
  };

  const handleDailyMode = (mode) => {
    if (!native) {
      setOverview((p) => ({ ...p, store: { ...p.store, dailyMode: mode } }));
      return;
    }
    void runAction(() => invoke("update_settings", { patch: { dailyMode: mode } }), "已切换日常出站模式（Net Cage 独立不变）");
  };

  const handleToggleSysProxy = () => {
    const next = !overview.systemProxy.matchesHopway;
    if (!native) {
      setOverview((p) => ({ ...p, systemProxy: { ...p.systemProxy, enabled: next, matchesHopway: next } }));
      return;
    }
    void runAction(() => invoke("set_system_proxy", { enabled: next }), next ? "系统代理已开启" : "系统代理已关闭");
  };

  const handleToggleTun = () => {
    const next = !overview.store.tunEnabled;
    if (!native) {
      setOverview((p) => ({ ...p, store: { ...p.store, tunEnabled: next } }));
      return;
    }
    if (next && !overview.isElevated) {
      void runAction(() => invoke("relaunch_as_admin", { enableTun: true }), "正在请求管理员权限重启并开启 TUN...");
      return;
    }
    void runAction(
      () => invoke("update_settings", { patch: { tunEnabled: next } }),
      next ? "TUN 虚拟网卡已开启（Antigravity / 终端已接管）" : "TUN 虚拟网卡已关闭",
    );
  };

  const handleToggleCore = () => {
    if (!native) {
      setOverview((p) => ({ ...p, core: { ...p.core, running: !p.core.running } }));
      return;
    }
    if (overview.core.running) {
      void runAction(() => invoke("stop_core"), "内核已停止，门卫已暂停转发");
    } else {
      setStartedAt(Math.floor(Date.now() / 1000));
      void runAction(() => invoke("start_core"), "内置 Mihomo 已启动");
    }
  };

  const handleImportSeedFile = async (e) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (!native) {
      showToast("预览模式：已导入配置种子");
      return;
    }
    try {
      const buf = await file.arrayBuffer();
      const bytes = new Uint8Array(buf);
      let bin = "";
      for (let i = 0; i < bytes.length; i += 0x8000) {
        bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      }
      const b64 = btoa(bin);
      await runAction(() => invoke("import_portable_seed", { bytesBase64: b64 }), "已导入便携配置种子（已使用本机密钥加密保存）");
    } catch (err) {
      showToast(String(err));
    }
  };

  const handleLaunchAndroidApp = (packageName) => {
    if (!native) {
      showToast(`预览模式：已安全打开 ${packageName}`);
      return;
    }
    void runAction(async () => {
      const msg = await invoke("launch_android_ai_app", { packageName });
      showToast(msg);
      return await invoke("get_overview");
    }).catch(() => {});
  };

  const handleLaunchApp = (appId, url = null) => {
    if (!native) {
      showToast("预览模式：已安全启动受保护程序");
      return;
    }
    void runAction(async () => {
      const msg = await invoke("launch_caged", { appId, url });
      showToast(msg);
      return await invoke("get_overview");
    }).catch(() => {});
  };

  const handleTestAllDelays = async () => {
    const allNames = overview.store.relayNodes.map((n) => n.name);
    if (!native) {
      setTestingDelays(true);
      setPendingDelayNodes(new Set(allNames));
      allNames.forEach((name, idx) => {
        window.setTimeout(() => {
          setDelays((prev) => ({ ...prev, [name]: 35 + idx * 14 }));
          setPendingDelayNodes((prev) => {
            const next = new Set(prev);
            next.delete(name);
            return next;
          });
          if (idx === allNames.length - 1) {
            setTestingDelays(false);
            showToast("节点测速完成");
          }
        }, 120 + idx * 140);
      });
      return;
    }
    if (!overview.core.running) {
      showToast("请先启动内置 Mihomo 内核再测速");
      return;
    }
    setTestingDelays(true);
    setPendingDelayNodes(new Set(allNames));
    try {
      const res = await invoke("test_relay_delays");
      // Final reconciliation (streaming events already updated each node as it finished)
      const normalized = {};
      Object.entries(res || {}).forEach(([k, v]) => { normalized[k] = v == null ? -1 : v; });
      setDelays((prev) => ({ ...prev, ...normalized }));
      const okCount = Object.values(normalized).filter((v) => v > 0).length;
      showToast(`测速完成：${okCount}/${Object.keys(normalized).length} 个节点可达`);
    } catch (err) {
      showToast(String(err));
    } finally {
      setPendingDelayNodes(new Set());
      setTestingDelays(false);
    }
  };

  const handleTestSingleDelay = async (relayName) => {
    if (!native || !overview.core.running) return;
    setTestingNode(relayName);
    try {
      const ms = await invoke("test_single_relay_delay", { relayName });
      setDelays((prev) => ({ ...prev, [relayName]: ms == null ? -1 : ms }));
    } catch {
      setDelays((prev) => ({ ...prev, [relayName]: -1 }));
    } finally {
      setTestingNode(null);
    }
  };

  // Smooth drag-anywhere on widget with 4px drag threshold; snaps to top/left/right edge on drop!
  const handleWidgetMouseDown = (event) => {
    if (!native || event.button !== 0) return;
    if (event.target.closest("select, input, textarea, .no-drag")) return;
    const startX = event.screenX;
    const startY = event.screenY;
    wasDraggedRef.current = false;

    const onMove = (moveEvt) => {
      const dx = Math.abs(moveEvt.screenX - startX);
      const dy = Math.abs(moveEvt.screenY - startY);
      if (dx > 4 || dy > 4) {
        cleanup();
        wasDraggedRef.current = true;
        getCurrentWindow()
          .startDragging()
          .catch(() => {});
        window.setTimeout(() => { wasDraggedRef.current = false; }, 350);
      }
    };
    const cleanup = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", cleanup);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", cleanup);
  };

  const guardClick = (fn) => (e) => {
    if (wasDraggedRef.current) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    fn();
  };

  const handleToggleWidgetExpanded = () => {
    const next = !widgetExpanded;
    setWidgetExpanded(next);
    if (native) void invoke("set_widget_expanded", { expanded: next });
  };

  const handleSetWidgetDock = (dock) => {
    setWidgetDock(dock);
    setWidgetExpanded(false);
    if (native) void invoke("set_widget_dock", { dock });
  };

  const activeRelayNode = useMemo(
    () => overview.store.relayNodes.find((r) => r.name === overview.store.activeRelay) || overview.store.relayNodes[0],
    [overview.store.relayNodes, overview.store.activeRelay],
  );

  const filteredRelays = useMemo(() => {
    const q = searchText.trim().toLowerCase();
    return overview.store.relayNodes.filter((r) => {
      if (regionFilter !== "all" && r.region !== regionFilter) return false;
      if (q && !r.name.toLowerCase().includes(q) && !r.protocol.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [overview.store.relayNodes, regionFilter, searchText]);

  const starredRelays = useMemo(
    () => overview.store.relayNodes.filter((r) => r.starred),
    [overview.store.relayNodes],
  );

  const gateVis = stateVisual(overview.gate.state);
  const pinnedDisplay = overview.store.effectivePinnedIp || overview.gate.observedIp || "未锁定";
  const exitFlagCode = overview.gate.observedCountry || overview.store.activeExitRegion;
  const fwCount = firewallRules.filter((r) => r.enabled).length;
  const activeDelay = activeRelayNode ? delays[activeRelayNode.name] : null;
  const claudeLaunched = overview.launchedCageAppIds.includes("claude-desktop");

  // ===================== MIDNIGHT EMERALD ZERO-NESTING EDGE-DOCKED WIDGET =====================
  if (widgetView) {
    const isRight = widgetDock === "right";
    const isLeft = widgetDock === "left";
    const isTop = widgetDock === "top";
    const isSideDock = !widgetExpanded && (isRight || isLeft);
    const isTopDock = !widgetExpanded && isTop;
    const isOpen = overview.gate.state === "open";
    const isTripped = overview.gate.state === "tripped";
    const fmtMiniSpeed = (bps) => {
      const n = Number(bps) || 0;
      if (n < 1024) return "";
      if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)}K`;
      return `${(n / (1024 * 1024)).toFixed(1)}M`;
    };
    const liveSpeedShort = isOpen && overview.core.running ? fmtMiniSpeed(traffic.downloadBps) : "";
    const statusText = !isOpen
      ? (isTripped ? "熔断" : "校验")
      : liveSpeedShort
        ? `↓${liveSpeedShort}`
        : activeDelay > 0
          ? `${activeDelay}ms`
          : (overview.store.tunEnabled && overview.isElevated ? "TUN" : "LOCK");

    const aiDots = [
      { id: "antigravity", tag: "AG", label: "Antigravity" },
      { id: "claude-desktop", tag: "CL", label: "Claude" },
      { id: "codex-desktop", tag: "CX", label: "Codex" },
      { id: "devin-desktop", tag: "DV", label: "Devin" },
      { id: "orca-desktop", tag: "OR", label: "Orca" },
    ].map((it) => ({
      ...it,
      lit: overview.launchedCageAppIds.includes(it.id),
    }));
    const litAiCount = aiDots.filter((d) => d.lit).length;
    const aiTooltip = aiDots.map((d) => `${d.label}: ${d.lit ? "本次已启动" : "待启动"}`).join("\n");

    const ipHoverTitle = isTripped
      ? "Net Cage 已熔断拦截（0 放行）"
      : `静态出口 IP：${pinnedDisplay}（${overview.store.activeExitName || "静态出口"}）\n第一跳中转：${activeRelayNode?.name || "未选"}\n拖动靠近屏幕左 / 右 / 顶边缘自动吸附 · 右键展开/收起`;

    const onWidgetContext = (e) => {
      e.preventDefault();
      handleToggleWidgetExpanded();
    };

    const ShieldGlyph = ({ size = 21 }) => {
      const gradId = `hw-sh-${overview.gate.state}`;
      const [c1, c2] = isOpen
        ? ["#2ee59d", "#10b981"]
        : isTripped
          ? ["#ff6b72", "#e11d48"]
          : ["#f5a524", "#d97706"];
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" className={`obs-shield-svg ${gateVis.cls}`}>
          <defs>
            <linearGradient id={gradId} x1="4" y1="2" x2="20" y2="22" gradientUnits="userSpaceOnUse">
              <stop offset="0%" stopColor={c1} />
              <stop offset="100%" stopColor={c2} />
            </linearGradient>
          </defs>
          <path
            d="M12 2.4L4.6 5.3C4.24 5.44 4 5.79 4 6.18V11.2C4 16.05 7.32 20.14 11.72 21.52C11.9 21.58 12.1 21.58 12.28 21.52C16.68 20.14 20 16.05 20 11.2V6.18C20 5.79 19.76 5.44 19.4 5.3L12 2.4Z"
            fill={`url(#${gradId})`}
          />
          {isOpen ? (
            <path d="M8.7 12.2L10.9 14.4L15.4 9.7" stroke="#07130e" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
          ) : (
            <path d="M12 8.2V12.6M12 15.6H12.01" stroke="#18080b" strokeWidth="2.2" strokeLinecap="round" />
          )}
        </svg>
      );
    };

    const earTopFill = resolvedTheme === "light" ? "#f6f8fc" : "#11161d";
    const earBotFill = resolvedTheme === "light" ? "#eef2f8" : "#0b0f14";

    return (
      <div
        className={`obs-stage dock-${widgetDock} ${widgetExpanded ? "expanded" : ""}`}
        data-theme={resolvedTheme}
        data-seed={seed}
        onContextMenu={onWidgetContext}
      >
        {isSideDock ? (
          <div className={`obs-side-dock ${isRight ? "right" : "left"} ${isTripped ? "tripped" : ""}`} onMouseDown={handleWidgetMouseDown} title={ipHoverTitle}>
            {isRight ? (
              <>
                <svg className="obs-ear-top-r" width="14" height="14" viewBox="0 0 14 14"><path d="M14 0 V14 H0 C8 14 14 8 14 0 Z" fill={earTopFill} /></svg>
                <svg className="obs-ear-bot-r" width="14" height="14" viewBox="0 0 14 14"><path d="M14 14 V0 H0 C8 0 14 6 14 14 Z" fill={earBotFill} /></svg>
              </>
            ) : (
              <>
                <svg className="obs-ear-top-l" width="14" height="14" viewBox="0 0 14 14"><path d="M0 0 V14 H14 C6 14 0 8 0 0 Z" fill={earTopFill} /></svg>
                <svg className="obs-ear-bot-l" width="14" height="14" viewBox="0 0 14 14"><path d="M0 14 V0 H14 C6 0 0 6 0 14 Z" fill={earBotFill} /></svg>
              </>
            )}

            <button
              className="obs-shield-btn"
              onClick={guardClick(() => native && invoke("show_main"))}
              title={`点击打开 HopWay 主界面\n${ipHoverTitle}`}
            >
              <ShieldGlyph size={21} />
            </button>

            <div className="obs-v-route" onClick={guardClick(handleToggleWidgetExpanded)} title={ipHoverTitle}>
              <span className="obs-flag-circle hop1" title={`H1 中转：${activeRelayNode?.name || "未选"}`}>
                <Flag code={activeRelayNode?.region} />
              </span>
              <span className={`obs-v-line ${gateVis.cls}`} />
              <span className={`obs-flag-circle exit ${isTripped ? "err" : ""}`} title={isTripped ? "已熔断" : `H2 静态出口：${pinnedDisplay}`}>
                <Flag code={exitFlagCode} />
              </span>
            </div>

            <div className={`obs-stat mono ${gateVis.cls}`} onClick={guardClick(handleToggleWidgetExpanded)} title={ipHoverTitle}>
              {statusText}
            </div>

            <div className="obs-ai-dots" onClick={guardClick(handleToggleWidgetExpanded)} title={aiTooltip}>
              {aiDots.map((d) => (
                <span key={d.id} className={`obs-ai-dot ${d.lit ? "lit" : ""}`} />
              ))}
            </div>
          </div>
        ) : isTopDock ? (
          <div className={`obs-top-dock ${isTripped ? "tripped" : ""}`} onMouseDown={handleWidgetMouseDown} title={ipHoverTitle}>
            <svg className="obs-ear-tl" width="12" height="12" viewBox="0 0 12 12"><path d="M12 0 H0 C6 0 12 6 12 12 Z" fill={earTopFill} /></svg>
            <svg className="obs-ear-tr" width="12" height="12" viewBox="0 0 12 12"><path d="M0 0 H12 C6 0 0 6 0 12 Z" fill={earTopFill} /></svg>

            <button className="obs-shield-btn" onClick={guardClick(() => native && invoke("show_main"))} title={`点击打开主界面\n${ipHoverTitle}`}>
              <ShieldGlyph size={18} />
            </button>

            <div className="obs-h-route" onClick={guardClick(handleToggleWidgetExpanded)}>
              <span className="obs-flag-circle sm hop1" title={`H1 中转：${activeRelayNode?.name || "未选"}`}><Flag code={activeRelayNode?.region} /></span>
              <span className={`obs-h-line ${gateVis.cls}`} />
              <span className={`obs-flag-circle sm exit ${isTripped ? "err" : ""}`} title={isTripped ? "已熔断" : `H2 静态出口：${pinnedDisplay}`}><Flag code={exitFlagCode} /></span>
            </div>

            <span className={`obs-stat mono ${gateVis.cls}`} onClick={guardClick(handleToggleWidgetExpanded)}>{statusText}</span>

            <div className="obs-ai-dots" onClick={guardClick(handleToggleWidgetExpanded)} title={aiTooltip}>
              {aiDots.map((d) => <span key={d.id} className={`obs-ai-dot ${d.lit ? "lit" : ""}`} />)}
            </div>
          </div>
        ) : !widgetExpanded ? (
          <div className={`obs-float-pill ${isTripped ? "tripped" : ""}`} onMouseDown={handleWidgetMouseDown} title={ipHoverTitle}>
            <button className="obs-shield-btn" onClick={guardClick(() => native && invoke("show_main"))} title={`点击打开主界面\n${ipHoverTitle}`}>
              <ShieldGlyph size={19} />
            </button>

            <div className="obs-h-route" onClick={guardClick(handleToggleWidgetExpanded)}>
              <span className="obs-flag-circle sm hop1" title={`H1 中转：${activeRelayNode?.name || "未选"}`}><Flag code={activeRelayNode?.region} /></span>
              <span className={`obs-h-line ${gateVis.cls}`} />
              <span className={`obs-flag-circle sm exit ${isTripped ? "err" : ""}`} title={isTripped ? "已熔断" : `H2 静态出口：${pinnedDisplay}`}><Flag code={exitFlagCode} /></span>
            </div>

            <span className={`obs-stat mono ${gateVis.cls}`} onClick={guardClick(handleToggleWidgetExpanded)}>{statusText}</span>
            <span className="obs-sep" />
            <span className="obs-ai-count" onClick={guardClick(handleToggleWidgetExpanded)} title={aiTooltip}>
              {litAiCount} AI
            </span>
          </div>
        ) : (
          <div className={`obs-expanded-card ${isTripped ? "tripped" : ""}`} onMouseDown={handleWidgetMouseDown}>
            <div className="obs-exp-head">
              <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0 }}>
                <span className={`hw-dot ${isTripped ? "err" : isOpen ? "ok" : "amber"}`} />
                <span className={`obs-exp-status ${gateVis.cls}`}>{gateVis.label}</span>
                {activeDelay > 0 && <span className="mono obs-exp-meta">{activeDelay}ms</span>}
                {liveSpeedShort && <span className="mono obs-exp-speed">↓{liveSpeedShort}</span>}
              </div>
              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <button className="obs-text-btn no-drag" onClick={() => native && invoke("probe_now")} title="立即复检出口 IP">复检</button>
                <button className="obs-text-btn no-drag" onClick={() => native && invoke("show_main")} title="打开主窗口">主界面</button>
                <button className="obs-text-btn no-drag" onClick={handleToggleWidgetExpanded} title="收起小组件">收起</button>
              </div>
            </div>

            <div className="obs-exp-ip-row">
              <div>
                <div className={`mono obs-exp-ip ${isTripped ? "err" : ""}`}>{isTripped ? "BLOCKED" : pinnedDisplay}</div>
                <div className="obs-exp-exit-sub">{overview.store.activeExitName || "未配置静态出口"}</div>
              </div>
              <span className={`obs-flag-circle exit ${isTripped ? "err" : ""}`} title={overview.store.activeExitName || "静态出口"}>
                <Flag code={exitFlagCode} />
              </span>
            </div>

            <div className="obs-exp-route no-drag">
              <span className="hw-hop-tag h1">H1</span>
              <span className="obs-flag-circle sm hop1"><Flag code={activeRelayNode?.region} /></span>
              <select value={overview.store.activeRelay || ""} onChange={(e) => handleSelectRelay(e.target.value)}>
                {overview.store.relayNodes.length === 0 && <option value="">请先添加中转订阅</option>}
                {overview.store.relayNodes.map((r) => <option key={r.name} value={r.name}>{r.name}</option>)}
              </select>
            </div>

            <div className="obs-exp-foot">
              <div style={{ display: "flex", alignItems: "center", gap: 4 }} className="no-drag">
                {aiDots.map((d) => (
                  <button
                    key={d.id}
                    className={`obs-ai-chip ${d.lit ? "lit" : ""}`}
                    disabled={busy || !isOpen}
                    title={isOpen ? `从 AI Cage 打开 ${d.label}` : gateVis.label}
                    onClick={() => handleLaunchApp(d.id)}
                  >
                    <span className="obs-chip-dot" />
                    <span>{d.tag}</span>
                  </button>
                ))}
              </div>
              <div className="obs-dock-mini no-drag" title="停靠边缘">
                {[["float", "浮"], ["top", "顶"], ["left", "左"], ["right", "右"]].map(([d, label]) => (
                  <button key={d} className={widgetDock === d ? "active" : ""} onClick={() => handleSetWidgetDock(d)}>{label}</button>
                ))}
              </div>
            </div>
          </div>
        )}
      </div>
    );
  }

  // ===================== MAIN FLCLASH-STYLE MATERIAL 3 WINDOW =====================
  return (
    <div className={`fc-window ${maximized ? "maximized" : ""} ${isAndroid ? "is-mobile" : ""}`} data-theme={resolvedTheme} data-seed={seed}>
      {/* Frameless Title Bar */}
      <header className="fc-titlebar" onMouseDown={isAndroid ? undefined : dragWindow}>
        <div className="fc-title-brand">
          <img className="fc-title-logo-img" src={hopwayIconUrl} alt="HopWay" draggable={false} />
          <span>HopWay</span>
          {!isAndroid && overview.isElevated && <span className="fc-admin-tag">管理员</span>}
          {isAndroid && <span className="fc-admin-tag">{overview.store.androidVpnMode === "ai_only" ? "AI 专属护航" : "全局分流"}</span>}
        </div>
        <div className="fc-win-controls">
          {otaInfo?.hasUpdate && (
            <button
              className="hw-ghost-pill active"
              style={{ height: 24, padding: "0 9px", fontSize: 11, marginRight: 4 }}
              onClick={() => setPage("settings")}
              title={`发现新版本 v${otaInfo.latestVersion}，点击前往升级`}
            >
              ✨ v{otaInfo.latestVersion}
            </button>
          )}
          <button className="fc-win-btn" onClick={() => setActiveSheet("theme")} title="外观与主题"><IconPalette size={16} stroke={1.8} /></button>
          {!isAndroid && (
            <>
              <button className="fc-win-btn" onClick={() => native && invoke("show_widget")} title="显示悬浮窗"><IconLock size={15} stroke={1.85} /></button>
              <button className="fc-win-btn" onClick={() => native && invoke("minimize_main")} title="最小化"><IconMinus size={15} stroke={1.85} /></button>
              <button className="fc-win-btn" onClick={() => native && invoke("toggle_maximize_main").then(setMaximized)} title="最大化"><IconSquare size={13} stroke={1.85} /></button>
              <button className="fc-win-btn close" onClick={() => native && invoke("hide_main")} title="隐藏到托盘"><IconX size={15} stroke={1.85} /></button>
            </>
          )}
        </div>
      </header>

      <div className="fc-body">
        {/* Borderless Compact Left NavigationRail */}
        <nav className="fc-rail">
          {RAIL_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = page === item.id;
            return (
              <button key={item.id} className={`fc-rail-item ${active ? "active" : ""}`} onClick={() => setPage(item.id)}>
                <span className="fc-rail-pill">
                  <Icon size={20} stroke={active ? 2.15 : 1.75} />
                </span>
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        {/* Main Content Stage */}
        <main className={`fc-stage ${page === "dashboard" ? "page-dashboard" : ""}`}>
          {/* ==================== PAGE 1: DASHBOARD (OBSIDIAN RADAR HUD) ==================== */}
          {page === "dashboard" && (
            <>
              <input
                ref={seedFileRef}
                type="file"
                accept=".dat"
                style={{ display: "none" }}
                onChange={handleImportSeedFile}
              />
              <ObsidianDashboard
                overview={overview}
                isAndroid={isAndroid}
                busy={busy}
                pinnedDisplay={pinnedDisplay}
                exitFlagCode={exitFlagCode}
                activeRelayNode={activeRelayNode}
                activeDelay={activeDelay}
                delays={delays}
                uptimeSecs={uptimeSecs}
                fmtUptime={fmtUptime}
                traffic={traffic}
                waveform={waveform}
                claudeLaunched={claudeLaunched}
                Flag={Flag}
                onSelectRelay={handleSelectRelay}
                onDailyMode={handleDailyMode}
                onToggleTun={handleToggleTun}
                onToggleCore={handleToggleCore}
                onProbeNow={() => native && runAction(() => invoke("probe_now"), "已触发立即验对")}
                onDrillTrip={() => native && runAction(() => invoke("drill_trip"), "已触发 Fail-Closed 熔断演练")}
                onRefreshSubs={() =>
                  native &&
                  runAction(async () => {
                    await invoke("refresh_all_subscriptions");
                    if (overview.core.running) {
                      await invoke("probe_now");
                    }
                  }, "已同步订阅并复检出口")
                }
                onNavigate={(nextPage, nextProxyTab) => {
                  setPage(nextPage);
                  if (nextProxyTab) setProxyTab(nextProxyTab);
                }}
                onLaunchApp={handleLaunchApp}
                onLaunchAndroidApp={handleLaunchAndroidApp}
                onImportSeedClick={() => seedFileRef.current?.click()}
                onImportVerge={() => native && runAction(() => invoke("import_from_clash_verge"), "已从 Clash Verge 导入配置")}
                onRelaunchAdmin={() => native && invoke("relaunch_as_admin", { enableTun: true }).catch((e) => showToast(String(e)))}
                onToggleAndroidVpnMode={() => {
                  const next = (overview.store.androidVpnMode || "ai_only") === "ai_only" ? "global" : "ai_only";
                  void runAction(
                    () => invoke("update_settings", { patch: { androidVpnMode: next } }),
                    next === "ai_only" ? "已切换为「AI 专属护航」" : "已切换为「全局智能分流」"
                  );
                }}
              />
            </>
          )}

          {/* ==================== PAGE 2: PROXIES (MOCKUP 2 1:1) ==================== */}
          {page === "proxies" && (
            <>
              <div className="fc-page-head">
                <h1 className="fc-page-title">代理</h1>
                <div style={{ display: "flex", gap: 8 }}>
                  {proxyTab === "relay" && (
                    <button className="fc-btn tonal sm" disabled={testingDelays || !overview.core.running} onClick={handleTestAllDelays}>
                      {testingDelays ? <IconLoader2 size={15} stroke={2.1} className="spin" /> : <IconBoltFilled size={15} />}
                      <span>{testingDelays ? "测速中..." : "节点测速"}</span>
                    </button>
                  )}
                  <button className="fc-btn outlined sm" onClick={() => setActiveSheet("theme")}>
                    <IconPalette size={15} stroke={1.85} />
                    <span>外观与主题</span>
                  </button>
                </div>
              </div>

              <div className="fc-tabs">
                <button className={`fc-tab ${proxyTab === "relay" ? "active" : ""}`} onClick={() => setProxyTab("relay")}>
                  第一跳 · 中转节点 ({overview.store.relayNodes.length})
                </button>
                <button className={`fc-tab ${proxyTab === "exit" ? "active" : ""}`} onClick={() => setProxyTab("exit")}>
                  第二跳 · 静态出口 ({overview.store.exitNodes.length})
                </button>
                <button className={`fc-tab ${proxyTab === "fallback" ? "active" : ""}`} onClick={() => setProxyTab("fallback")}>
                  故障转移池 ({starredRelays.length})
                </button>
              </div>

              {proxyTab === "relay" && (
                <>
                  <div className="fc-filter-bar">
                    <div className="fc-search">
                      <IconSearch size={15} stroke={1.9} />
                      <input value={searchText} onChange={(e) => setSearchText(e.target.value)} placeholder="搜索节点..." />
                    </div>
                    {[
                      ["all", "全部"],
                      ["hk", "香港"],
                      ["jp", "日本"],
                      ["sg", "新加坡"],
                      ["tw", "台湾"],
                      ["us", "美国"],
                    ].map(([code, label]) => (
                      <button key={code} className={`fc-chip ${regionFilter === code ? "active" : ""}`} onClick={() => setRegionFilter(code)}>
                        {regionFilter === code && <IconCheck size={13} stroke={2.4} />}
                        <span>{label}</span>
                      </button>
                    ))}
                  </div>

                  {filteredRelays.length === 0 ? (
                    <div className="fc-card tonal" style={{ padding: 24, alignItems: "flex-start" }}>
                      <div style={{ fontSize: 15, fontWeight: 700 }}>没有匹配的中转节点</div>
                      <p className="m3-muted">可以前往「配置」页添加良心云等机场订阅，或清空上方筛选条件。</p>
                      <button className="fc-btn filled sm" onClick={() => setPage("profiles")}>前往配置订阅</button>
                    </div>
                  ) : (
                    <div className="fc-node-grid">
                      {filteredRelays.map((node) => {
                        const selected = node.name === overview.store.activeRelay;
                        const ms = delays[node.name];
                        const isPending = testingNode === node.name || pendingDelayNodes.has(node.name);
                        return (
                          <div
                            key={node.name}
                            className={`fc-node-card ${selected ? "selected" : ""}`}
                            onClick={() => handleSelectRelay(node.name)}
                          >
                            {selected && <span className="fc-node-check"><IconCheck size={13} stroke={2.5} /></span>}
                            <div>
                              <div className="fc-node-title" style={{ display: "flex", alignItems: "center", gap: 7 }}>
                                <Flag code={node.region} />
                                <span>{node.name}</span>
                              </div>
                              <div className="fc-node-sub">
                                {node.protocol.toUpperCase()}{selected ? " · 当前中转" : ""}
                              </div>
                            </div>
                            <div className="fc-node-foot">
                              <button
                                className={`mono ${isPending ? "fc-delay-muted" : ms > 0 ? (ms < 120 ? "fc-delay-ok" : "fc-delay-warn") : "fc-delay-muted"}`}
                                style={{ display: "inline-flex", alignItems: "center", gap: 4, padding: "2px 4px", borderRadius: 6 }}
                                title="点击单独测试此节点延迟"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  void handleTestSingleDelay(node.name);
                                }}
                              >
                                {isPending ? <IconLoader2 size={13} stroke={2.2} className="spin" /> : <IconBoltFilled size={13} />}
                                <span>
                                  {isPending ? "测速中..." : ms > 0 ? `${ms} ms` : ms === -1 ? "超时" : "测速"}
                                </span>
                              </button>
                              <button
                                className="fc-icon-btn"
                                style={{ width: 28, height: 28, color: node.starred ? "var(--m3-warn)" : "var(--m3-outline)" }}
                                title={node.starred ? "移出故障转移优先池" : "加入故障转移优先池"}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  if (native) void runAction(() => invoke("toggle_fallback_star", { relayName: node.name }));
                                }}
                              >
                                {node.starred ? <IconStarFilled size={16} /> : <IconStar size={16} stroke={1.85} />}
                              </button>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}

                  {/* Iconic FlClash Bottom-Right Lightning Latency Test FAB */}
                  <button
                    className="fc-fab-square primary"
                    disabled={testingDelays || !overview.core.running}
                    onClick={handleTestAllDelays}
                    title="并发测试全部中转节点延迟（逐个实时回显）"
                  >
                    {testingDelays ? <IconLoader2 size={24} stroke={2.2} className="spin" /> : <IconBoltFilled size={24} />}
                  </button>
                </>
              )}

              {proxyTab === "exit" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 16, paddingBottom: 78 }}>
                  <div className="fc-node-grid" style={{ paddingBottom: 0 }}>
                    {overview.store.exitNodes.map((node) => {
                      const selected = node.refKey === overview.store.activeExitRef;
                      return (
                        <div
                          key={node.refKey}
                          className={`fc-node-card ${selected ? "selected-exit" : ""}`}
                          onClick={() => handleSelectExit(node.refKey)}
                        >
                          {selected && <span className="fc-node-check"><IconCheck size={13} stroke={2.5} /></span>}
                          <div>
                            <div className="fc-node-title" style={{ display: "flex", alignItems: "center", gap: 7 }}>
                              <Flag code={selected ? (exitFlagCode || node.region) : node.region} />
                              <span>{node.name}</span>
                            </div>
                            <div className="fc-node-sub mono">
                              {node.protocol.toUpperCase()} · {node.hostHint}
                            </div>
                          </div>
                          <div className="fc-node-foot">
                            <span style={{ color: selected ? "var(--m3-ok)" : "var(--m3-on-surface-variant)", fontSize: 12 }}>
                              {selected ? "当前锁定出口" : "点击设为出口"}
                            </span>
                            {node.sourceKind === "custom" && (
                              <button
                                className="fc-icon-btn"
                                style={{ width: 28, height: 28 }}
                                title="编辑静态出口"
                                onClick={(e) => { e.stopPropagation(); setProxyModal({ hop: "exit", initial: node }); }}
                              >
                                <IconPencil size={15} stroke={1.85} />
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {/* Pinned IP Card */}
                  <div className="fc-card" style={{ maxWidth: 580 }}>
                    <div className="fc-card-heading">
                      <IconLock size={18} stroke={1.85} />
                      <span>出口 IP 锁死目标（IP Pinning）</span>
                    </div>
                    <p className="m3-muted">出口服务器本身为 IP 时会自动锁定；若使用域名出口，请在此手填期望的静态公网 IP，波动即熔断。</p>
                    <div style={{ display: "flex", gap: 10 }}>
                      <input
                        className="m3-input mono"
                        value={manualPinInput}
                        onChange={(e) => setManualPinInput(e.target.value)}
                        placeholder={overview.store.effectivePinnedIp || "自动从静态出口提取 IP"}
                      />
                      <button
                        className="fc-btn filled"
                        disabled={busy}
                        onClick={() => native && runAction(() => invoke("update_settings", { patch: { pinnedExitIp: manualPinInput.trim(), clearPinnedExitIp: manualPinInput.trim() === "" } }), "已更新锁定出口 IP")}
                      >
                        保存锁定
                      </button>
                    </div>
                  </div>

                  <button className="fc-fab-square" onClick={() => setProxyModal({ hop: "exit", initial: null })} title="添加静态出口">
                    <IconPlus size={24} stroke={2.3} />
                  </button>
                </div>
              )}

              {proxyTab === "fallback" && (
                <div style={{ display: "flex", flexDirection: "column", gap: 16 }}>
                  <div className="fc-card" style={{ gap: 16 }}>
                    <div className="fc-row-item">
                      <div>
                        <div className="fc-row-label">启用中转故障自动转移（Fallback）</div>
                        <div className="fc-row-sub">当前中转节点超时或掉线时，自动切换至下方星标备选或历史可用节点，第二跳静态出口 IP 保持不变。</div>
                      </div>
                      <button
                        className={`fc-switch ${overview.store.fallbackEnabled ? "on" : ""}`}
                        onClick={() => native && runAction(() => invoke("update_settings", { patch: { fallbackEnabled: !overview.store.fallbackEnabled } }), !overview.store.fallbackEnabled ? "已开启中转故障自动转移" : "已切为手动固定中转")}
                      >
                        <span className="fc-switch-thumb">{overview.store.fallbackEnabled ? "✓" : ""}</span>
                      </button>
                    </div>

                    <div style={{ borderTop: "1px solid var(--m3-outline-variant)", paddingTop: 14 }} className="fc-row-item">
                      <div>
                        <div className="fc-row-label">断连自动刷新订阅并测速优选</div>
                        <div className="fc-row-sub">连续换线仍无法连通时，自动拉取最新远程订阅、并发测速全部节点，并切入延迟最低的可达线路（10 分钟冷却）。</div>
                      </div>
                      <button
                        className={`fc-switch ${overview.store.autoRefreshOnFail ? "on" : ""}`}
                        onClick={() => {
                          const next = !overview.store.autoRefreshOnFail;
                          if (!native) {
                            setOverview((p) => ({ ...p, store: { ...p.store, autoRefreshOnFail: next } }));
                            return;
                          }
                          void runAction(() => invoke("update_settings", { patch: { autoRefreshOnFail: next } }), next ? "已开启断连自动刷新订阅并测速优选" : "已关闭断连自动刷新订阅并测速优选");
                        }}
                      >
                        <span className="fc-switch-thumb">{overview.store.autoRefreshOnFail ? "✓" : ""}</span>
                      </button>
                    </div>
                  </div>

                  {starredRelays.length === 0 ? (
                    <div className="fc-card tonal" style={{ padding: 20 }}>
                      <div style={{ fontSize: 14, fontWeight: 700 }}>当前未单独收藏星标节点</div>
                      <p className="m3-muted">故障转移默认按订阅顺序在所有可用中转节点间切换。你也可以在「第一跳 · 中转节点」里点亮常用高速节点的星标，组成专属优先池。</p>
                    </div>
                  ) : (
                    <div className="fc-node-grid">
                      {starredRelays.map((node) => (
                        <div key={node.name} className="fc-node-card" onClick={() => handleSelectRelay(node.name)}>
                          <div>
                            <div className="fc-node-title" style={{ display: "flex", alignItems: "center", gap: 7 }}>
                              <Flag code={node.region} />
                              <span>{node.name}</span>
                            </div>
                            <div className="fc-node-sub">{node.protocol.toUpperCase()}</div>
                          </div>
                          <div className="fc-node-foot">
                            <span className="fc-delay-ok">★ 优先备选</span>
                            <button
                              className="fc-icon-btn"
                              style={{ width: 28, height: 28, color: "var(--m3-warn)" }}
                              onClick={(e) => {
                                e.stopPropagation();
                                if (native) void runAction(() => invoke("toggle_fallback_star", { relayName: node.name }));
                              }}
                            >
                              <IconStarFilled size={16} />
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </>
          )}

          {/* ==================== PAGE 2.5: AI CAGE (ANTIGRAVITY / CLAUDE / CODEX) ==================== */}
          {page === "ai-cage" && isAndroid && (() => {
            const mode = overview.store.androidVpnMode || "ai_only";
            const blocked = !overview.core.running || overview.gate.state !== "open";
            const aiAppsList = overview.androidAiApps || [];
            const enabledPkgs = overview.store.androidAiPackages || [];
            const togglePkg = (pkg) => {
              const next = enabledPkgs.includes(pkg)
                ? enabledPkgs.filter((p) => p !== pkg)
                : [...enabledPkgs, pkg];
              if (!native) return;
              void runAction(() => invoke("update_settings", { patch: { androidAiPackages: next } }), "已更新分应用 AI 护航列表");
            };
            const addCustomPkg = () => {
              const trimmed = androidPkgInput.trim();
              if (!trimmed || !trimmed.includes(".")) {
                showToast("请输入有效的 Android 应用包名，例如 com.anthropic.claude");
                return;
              }
              if (enabledPkgs.includes(trimmed)) {
                setAndroidPkgInput("");
                return;
              }
              const next = [...enabledPkgs, trimmed];
              setAndroidPkgInput("");
              if (native) {
                void runAction(() => invoke("update_settings", { patch: { androidAiPackages: next } }), `已加入 ${trimmed}`);
              }
            };

            return (
              <>
                <div className="fc-page-head">
                  <h1 className="fc-page-title">AI Cage</h1>
                  <button
                    className="fc-btn outlined sm"
                    disabled={busy || !overview.core.running}
                    onClick={() => native && runAction(() => invoke("drill_trip"), "已触发熔断演练：TUN 闸门已切回 REJECT 并断开现存连接")}
                  >
                    演练熔断
                  </button>
                </div>

                <div className="fc-card tonal" style={{ padding: "14px 16px", marginBottom: 14, gap: 10 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 8 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                      <Flag code={exitFlagCode} />
                      <span style={{ fontSize: 14, fontWeight: 700 }}>
                        静态出口：<span className="mono">{overview.gate.state === "tripped" ? "BLOCKED" : pinnedDisplay}</span>
                      </span>
                      <span className={`fc-badge sm ${gateVis.cls}`}>{gateVis.label}</span>
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <button
                      className={`fc-btn sm ${mode === "ai_only" ? "filled" : "outlined"}`}
                      disabled={busy}
                      onClick={() => native && runAction(() => invoke("update_settings", { patch: { androidVpnMode: "ai_only" } }), "已切为 AI 专属护航（微信/银行原生直连）")}
                    >
                      🎯 AI 专属护航
                    </button>
                    <button
                      className={`fc-btn sm ${mode === "global" ? "filled" : "outlined"}`}
                      disabled={busy}
                      onClick={() => native && runAction(() => invoke("update_settings", { patch: { androidVpnMode: "global" } }), "已切为全局智能分流（国内直连）")}
                    >
                      🌐 全局智能分流
                    </button>
                  </div>
                  <p className="m3-muted" style={{ margin: 0, fontSize: 12 }}>
                    {mode === "ai_only"
                      ? "仅以下已勾选的 AI 应用进入 VPN 并锁死静态出口，微信/支付宝/银行/摄像头完全绕过 VPN，省电且零风控弹窗。"
                      : "全机海外流量走 HopWay，国内流量走直连，AI 应用与域名依然强制锁死静态出口并受门卫 REJECT 硬熔断保护。"}
                  </p>
                </div>

                <div className="fc-ai-grid" style={{ marginBottom: 16 }}>
                  {aiAppsList.map((app) => (
                    <div key={app.packageName} className={`fc-ai-card ${app.enabled && app.installed && !blocked ? "managed" : ""}`}>
                      <div className="fc-ai-head" style={{ justifyContent: "space-between" }}>
                        <div style={{ minWidth: 0 }}>
                          <div className="fc-ai-name">{app.label}</div>
                          <div className="fc-ai-sub mono" style={{ fontSize: 11 }}>{app.packageName}</div>
                        </div>
                        <button
                          className={`fc-switch ${app.enabled ? "on" : ""}`}
                          disabled={busy}
                          onClick={() => togglePkg(app.packageName)}
                        >
                          <span className="fc-switch-thumb">{app.enabled ? "✓" : ""}</span>
                        </button>
                      </div>
                      <div className="fc-ai-badges">
                        <span className={`fc-badge sm ${app.installed ? "ok" : "neutral"}`}>
                          {app.installed ? "已安装" : "未安装"}
                        </span>
                        {app.enabled && (
                          <span className="fc-badge sm ok">已纳入铁笼</span>
                        )}
                      </div>
                      <div className="fc-ai-foot">
                        <button
                          className={`fc-btn sm ${blocked ? "tonal" : "filled"}`}
                          disabled={busy || blocked || !app.installed}
                          onClick={() => handleLaunchAndroidApp(app.packageName)}
                        >
                          <IconExternalLink size={15} stroke={2} />
                          <span>{blocked ? gateVis.label : app.installed ? "安全打开 App" : "未安装"}</span>
                        </button>
                      </div>
                    </div>
                  ))}
                </div>

                <div className="fc-card" style={{ padding: 14, gap: 8, marginBottom: 20 }}>
                  <div style={{ fontSize: 13, fontWeight: 700 }}>添加自定义应用包名</div>
                  <div style={{ display: "flex", gap: 8 }}>
                    <input
                      className="m3-input mono"
                      style={{ flex: 1, minWidth: 0 }}
                      value={androidPkgInput}
                      onChange={(e) => setAndroidPkgInput(e.target.value)}
                      placeholder="如 com.android.chrome"
                    />
                    <button className="fc-btn filled sm" disabled={busy} onClick={addCustomPkg}>添加</button>
                  </div>
                </div>
              </>
            );
          })()}

          {page === "ai-cage" && !isAndroid && (() => {
            const AI_META = {
              antigravity: {
                tag: "AG",
                accent: "#1a73e8",
                subtitle: "Google DeepMind Agent IDE",
                desc: "从此处启动时，桌面客户端和语言服务继承门卫代理。本机服务可通过回环地址通信。",
                found: overview.detected.antigravityFound,
                exeCount: (overview.detected.antigravityExes || []).length,
                checkUrl: null,
              },
              claude_desktop: {
                tag: "CL",
                accent: "#c2542b",
                subtitle: "Anthropic Claude Desktop",
                desc: "自动查找 Claude Desktop，启动时使用门卫代理和所选语言、时区。",
                found: overview.detected.claudeDesktopFound,
                exeCount: (overview.detected.claudeDesktopExes || []).length,
                checkUrl: "https://ip.net.coffee/claude/",
              },
              codex_desktop: {
                tag: "CX",
                accent: "#0b7a54",
                subtitle: "OpenAI Codex Desktop",
                desc: "为 Codex 桌面客户端和继承代理设置的子进程指定静态出口通道。",
                found: overview.detected.codexDesktopFound,
                exeCount: (overview.detected.codexDesktopExes || []).length,
                checkUrl: "https://ip.net.coffee/gpt/codex.html",
              },
              devin_desktop: {
                tag: "DV",
                accent: "#5b46d6",
                subtitle: "Cognition AI Devin",
                desc: "自动查找 Devin 的安装位置，启动时指定门卫代理并保留本机通信。",
                found: overview.detected.devinDesktopFound,
                exeCount: (overview.detected.devinDesktopExes || []).length,
                checkUrl: null,
              },
              orca_desktop: {
                tag: "OR",
                accent: "#0284c7",
                subtitle: "Orca Multi-Agent & CLI Workspace",
                desc: "自动查找 Orca 安装位置；从此处启动时，Orca 及内部拉起的全部 CLI（Claude Code / Codex / Node 等）均继承门卫代理。",
                found: overview.detected.orcaDesktopFound,
                exeCount: (overview.detected.orcaDesktopExes || []).length,
                checkUrl: null,
              },
            };

            const aiOrder = ["antigravity", "claude_desktop", "codex_desktop", "devin_desktop", "orca_desktop"];
            const aiApps = aiOrder
              .map((kind) => overview.store.cagedApps.find((a) => a.kind === kind))
              .filter(Boolean)
              .concat(overview.store.cagedApps.filter((a) => a.kind === "ai_custom"));
            const blocked = !overview.core.running || overview.gate.state !== "open";
            const hasLegacyRules = firewallRules.some((rule) =>
              /^HopWay-NetCage-(antigravity|claude-desktop|codex-desktop|devin-desktop|orca-desktop)-((Ext|LoopTcp|LoopUdp)-[0-9]+|pf)$/.test(rule.name));

            return (
              <>
                <div className="fc-page-head">
                  <h1 className="fc-page-title">AI Cage</h1>
                  <div style={{ display: "flex", gap: 8 }}>
                    <button
                      className="fc-btn outlined sm"
                      disabled={busy || !overview.core.running}
                      onClick={() => native && runAction(() => invoke("drill_trip"), "已触发熔断演练：连接已切断，等待连续验对自动恢复")}
                    >
                      演练熔断
                    </button>
                    <button className="fc-btn filled sm" onClick={() => setAppModal({ initial: null, kind: "ai_custom" })}>
                      <IconPlus size={15} stroke={2.3} />
                      <span>添加应用</span>
                    </button>
                  </div>
                </div>

                {hasLegacyRules && (
                  <div className="fc-card tonal" style={{ marginBottom: 16, padding: 16 }}>
                    <span>检测到旧版 AI Cage 的常驻拦截规则，直接打开应用时可能无法联网。</span>
                    <button className="fc-btn outlined sm" disabled={busy}
                      onClick={() => changeFirewall("remove_legacy_ai_locks", {}, "旧版 AI Cage 规则已还原")}>
                      还原旧规则
                    </button>
                  </div>
                )}

                {/* Clean Environment Status Summary */}
                <div className="fc-card tonal" style={{ padding: "16px 20px", marginBottom: 18, gap: 12 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <Flag code={exitFlagCode} />
                      <span style={{ fontSize: 15, fontWeight: 700 }}>
                        AI 专属干净出口：<span className="mono">{overview.gate.state === "tripped" ? "BLOCKED" : pinnedDisplay}</span>
                      </span>
                      <span className={`fc-badge sm ${gateVis.cls}`}>{gateVis.label}</span>
                    </div>
                    <div className="mono" style={{ fontSize: 12, color: "var(--m3-on-surface-variant)" }}>
                      门卫 127.0.0.1:{overview.store.cagePort} · {overview.gate.activeConnections} 条活跃连接
                    </div>
                  </div>
                  <p className="m3-muted">从此页启动的应用使用上方的门卫代理。出口校验失败时，门卫会切断经过它的连接。</p>
                </div>

                {/* 4 Flagship AI Cage Cards: Antigravity, Claude, Codex, Devin */}
                <div className="fc-ai-grid" style={{ marginBottom: 20 }}>
                  {aiApps.map((app) => {
                    const meta = AI_META[app.kind] || { tag: "AI", accent: "var(--m3-primary)", subtitle: "AI 客户端", desc: "", found: true, exeCount: 1 };
                    const managedRunning = (overview.launchedCageAppIds || []).includes(app.id);
                    const appIconUrl = overview.detected.appIcons?.[app.id];
                    return (
                      <div key={app.id} className={`fc-ai-card ${managedRunning && !blocked ? "managed" : ""}`}>
                        <div className="fc-ai-head">
                          <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 0 }}>
                            <div className={`fc-ai-avatar app-icon ${managedRunning && !blocked ? "lit" : ""}`}>
                              <AiAppIcon kind={app.kind} name={app.name} iconSrc={appIconUrl} accent={meta.accent} />
                            </div>
                            <div style={{ minWidth: 0 }}>
                              <div className="fc-ai-name">{app.name}</div>
                              <div className="fc-ai-sub">{meta.subtitle}</div>
                            </div>
                          </div>
                        </div>

                        {meta.desc && <p className="fc-ai-desc">{meta.desc}</p>}

                        <div className="fc-ai-badges">
                          <span className={`fc-badge sm ${meta.found ? "ok" : "warn"}`}>
                            {app.kind === "ai_custom" ? "已指定路径" : meta.found ? `已找到 ${meta.exeCount} 个程序文件` : "点编辑指定路径"}
                          </span>
                          {managedRunning && (
                            <span className="fc-badge sm ok" title="退出 HopWay 时将自动同步关闭该应用">
                              已托管 · 退出同步关闭
                            </span>
                          )}
                        </div>

                        <div className="fc-ai-env">
                          <span className="fc-mini-tag mono">TZ: {app.timezone}</span>
                          <span className="fc-mini-tag mono">lang: {app.lang}</span>
                        </div>

                        <div className="fc-ai-foot">
                          <button
                            className="fc-icon-btn"
                            title="编辑路径 / 时区 / 语言"
                            onClick={() => setAppModal({ initial: app })}
                          >
                            <IconPencil size={16} stroke={1.85} />
                          </button>

                          <button
                            className={`fc-btn sm ${blocked ? "tonal" : "filled"}`}
                            disabled={busy || blocked}
                            title={blocked ? gateVis.label : "使用门卫代理启动"}
                            onClick={() => handleLaunchApp(app.id)}
                          >
                            <IconExternalLink size={15} stroke={2} />
                            <span>{blocked ? gateVis.label : "通过 AI Cage 打开"}</span>
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* Clean Environment Verification Strip */}
                <div className="fc-section-label">干净环境一键复测（通过 Net Cage 隔离纯净浏览器）</div>
                <div className="fc-profile-grid" style={{ marginBottom: 24 }}>
                  <div className="fc-card" style={{ padding: 16, flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 14, fontWeight: 700 }}>Claude 出口与防泄露体检</div>
                      <div className="mono" style={{ fontSize: 12, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>ip.net.coffee/claude/</div>
                    </div>
                    <button
                      className="fc-btn tonal sm"
                      disabled={busy}
                      onClick={() => handleLaunchApp("clean-browser", "https://ip.net.coffee/claude/")}
                    >
                      <IconCompass size={15} stroke={1.85} />
                      <span>立即复测</span>
                    </button>
                  </div>
                  <div className="fc-card" style={{ padding: 16, flexDirection: "row", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 14, fontWeight: 700 }}>ChatGPT · Codex TCP/UDP/DNS 体检</div>
                      <div className="mono" style={{ fontSize: 12, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>ip.net.coffee/gpt/codex.html</div>
                    </div>
                    <button
                      className="fc-btn tonal sm"
                      disabled={busy}
                      onClick={() => handleLaunchApp("clean-browser", "https://ip.net.coffee/gpt/codex.html")}
                    >
                      <IconCompass size={15} stroke={1.85} />
                      <span>立即复测</span>
                    </button>
                  </div>
                </div>

                {/* Custom Caged Apps (merged from former Process Protection page) */}
                {(() => {
                  const customApps = overview.store.cagedApps.filter((a) => a.kind === "custom");
                  return (
                    <>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", marginBottom: 8 }}>
                        <div className="fc-section-label" style={{ margin: 0 }}>
                          其他自定义程序（可选独立门卫通道与进程防火墙）
                        </div>
                        <button className="fc-btn outlined sm" onClick={() => setAppModal({ initial: null, kind: "custom" })}>
                          <IconPlus size={14} stroke={2.2} />
                          <span>添加自定义程序</span>
                        </button>
                      </div>
                      {customApps.length === 0 ? (
                        <div className="fc-card tonal" style={{ padding: "14px 18px", fontSize: 13, color: "var(--m3-on-surface-variant)", marginBottom: 24 }}>
                          如需把其他本地工具或客户端也纳入门卫代理（:17899）或单独设置进程防火墙，可点击右上角「添加自定义程序」。
                        </div>
                      ) : (
                        <div className="fc-list-group" style={{ marginBottom: 24 }}>
                          {customApps.map((app) => {
                            const lockedInOs = firewallRules.some((r) => r.name.startsWith(`HopWay-NetCage-${app.id}-`) && r.enabled);
                            return (
                              <div key={app.id} className="fc-list-tile">
                                <div className="fc-tile-left">
                                  <div className="fc-tile-icon"><IconShieldCheck size={20} stroke={1.8} /></div>
                                  <div style={{ minWidth: 0 }}>
                                    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                                      <span className="fc-tile-title">{app.name}</span>
                                      <span className={`fc-badge sm ${lockedInOs ? "ok" : "neutral"}`}>
                                        {lockedInOs ? "防火墙已启用" : "门卫代理"}
                                      </span>
                                    </div>
                                    <div className="fc-tile-sub">独立通道 · 时区 {app.timezone} · 语言 {app.lang}</div>
                                  </div>
                                </div>
                                <div style={{ display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
                                  <div style={{ display: "flex", alignItems: "center", gap: 8 }} title="此自定义程序的出站规则会在 HopWay 退出后继续生效">
                                    <span style={{ fontSize: 12, color: "var(--m3-on-surface-variant)" }}>防火墙锁</span>
                                    <button
                                      className={`fc-switch ${lockedInOs ? "on" : ""}`}
                                      disabled={busy}
                                      onClick={() => changeFirewall(
                                        lockedInOs ? "remove_firewall_lock" : "apply_firewall_lock", { appId: app.id },
                                        lockedInOs ? "已解锁该应用防火墙规则" : "已锁定该应用防火墙（常驻生效）",
                                      )}
                                    >
                                      <span className="fc-switch-thumb">{lockedInOs ? "✓" : ""}</span>
                                    </button>
                                  </div>
                                  <button
                                    className={`fc-btn sm ${blocked ? "danger" : "filled"}`}
                                    disabled={busy || blocked}
                                    onClick={() => handleLaunchApp(app.id)}
                                  >
                                    {blocked ? gateVis.label : "安全启动"}
                                  </button>
                                  <button className="fc-icon-btn" title="编辑路径与环境参数" onClick={() => setAppModal({ initial: app })}>
                                    <IconPencil size={16} stroke={1.85} />
                                  </button>
                                  <button className="fc-icon-btn" title="移除应用" onClick={() => native && runAction(() => invoke("remove_caged_app", { appId: app.id }), "已移出列表")}>
                                    <IconTrash size={16} stroke={1.85} />
                                  </button>
                                </div>
                              </div>
                            );
                          })}
                        </div>
                      )}
                    </>
                  );
                })()}
              </>
            );
          })()}

          {/* ==================== PAGE 4: PROFILES (FLCLASH-STYLE SUBSCRIPTIONS & EXITS) ==================== */}
          {page === "profiles" && (() => {
            const hasUrlSub = [...overview.store.relaySubscriptions, ...overview.store.exitSubscriptions].some((s) => s.enabled && s.sourceKind === "url");
            const renderSubCard = (sub, hop) => {
              const info = sub.subInfo;
              const used = info ? (info.upload || 0) + (info.download || 0) : 0;
              const total = info?.total || 0;
              const pct = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;
              const barCls = pct >= 95 ? "err" : pct >= 85 ? "warn" : "ok";
              const isRefreshing = refreshingSubId === sub.id || refreshingSubId === "all";
              const sourceLabel = sub.sourceKind === "file" ? "本地文件" : sub.sourceKind === "text" ? "文本导入" : "URL 订阅";
              return (
                <div key={sub.id} className={`fc-profile-card ${sub.enabled ? "active" : "disabled"}`}>
                  <div className="fc-profile-head">
                    <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                      <div className="fc-tile-icon" style={{ color: hop === "exit" ? "var(--m3-ok)" : "var(--m3-primary)" }}>
                        {hop === "exit" ? <IconFolder size={20} stroke={1.8} /> : <IconWorld size={20} stroke={1.8} />}
                      </div>
                      <div style={{ minWidth: 0 }}>
                        <div className="fc-profile-name">{sub.name}</div>
                        <div className="fc-profile-meta">
                          <span>{sourceLabel}</span>
                          <span>·</span>
                          <span>{sub.nodeCount} 个节点</span>
                          <span>·</span>
                          <span>更新于 {fmtRelativeTime(sub.updatedAt)}</span>
                        </div>
                      </div>
                    </div>
                    <button
                      className={`fc-switch ${sub.enabled ? "on" : ""}`}
                      disabled={busy}
                      title={sub.enabled ? "禁用此订阅" : "启用此订阅"}
                      onClick={() => native && runAction(
                        () => invoke("toggle_subscription_enabled", { hop, id: sub.id, enabled: !sub.enabled }),
                        sub.enabled ? `已停用「${sub.name}」` : `已启用「${sub.name}」`,
                      )}
                    >
                      <span className="fc-switch-thumb">{sub.enabled ? "✓" : ""}</span>
                    </button>
                  </div>

                  {total > 0 && (
                    <div className="fc-traffic-box">
                      <div className="fc-traffic-bar">
                        <div className={`fc-traffic-fill ${barCls}`} style={{ width: `${pct}%` }} />
                      </div>
                      <div className="fc-traffic-text mono">
                        <span>已用 {fmtBytes(used)} / {fmtBytes(total)}</span>
                        <span>到期 {fmtDate(info?.expire)}</span>
                      </div>
                    </div>
                  )}

                  <div className="fc-profile-foot">
                    <div className="fc-profile-tags">
                      <span className="fc-mini-tag mono">{sub.urlHint}</span>
                      {sub.sourceKind === "url" && (
                        <span className="fc-mini-tag">
                          {sub.autoUpdateHours > 0 ? `自动 ${sub.autoUpdateHours}h` : "手动更新"}
                        </span>
                      )}
                      {sub.sourceKind === "url" && sub.useProxy && (
                        <span className="fc-mini-tag">代理拉取</span>
                      )}
                    </div>
                    <div style={{ display: "flex", alignItems: "center", gap: 4 }}>
                      {sub.sourceKind === "url" && (
                        <button
                          className="fc-icon-btn"
                          style={{ color: "var(--m3-primary)" }}
                          disabled={busy || isRefreshing}
                          title="立即刷新订阅（自动直连/代理回退）"
                          onClick={async () => {
                            if (!native) return;
                            setRefreshingSubId(sub.id);
                            try {
                              await runAction(() => invoke("refresh_subscription", { hop, id: sub.id }), `已刷新订阅「${sub.name}」`);
                            } finally {
                              setRefreshingSubId(null);
                            }
                          }}
                        >
                          <IconRefresh size={17} stroke={1.85} className={isRefreshing ? "spin" : ""} />
                        </button>
                      )}
                      <button
                        className="fc-icon-btn"
                        title="编辑订阅设置"
                        onClick={() => setSubModal({ hop, initial: sub, initialMode: sub.sourceKind || "url" })}
                      >
                        <IconPencil size={16} stroke={1.85} />
                      </button>
                      <button
                        className="fc-icon-btn"
                        title="删除订阅"
                        onClick={() => native && runAction(() => invoke("delete_subscription", { hop, id: sub.id }), `已删除订阅「${sub.name}」`)}
                      >
                        <IconTrash size={16} stroke={1.85} />
                      </button>
                    </div>
                  </div>
                </div>
              );
            };

            return (
              <>
                <div className="fc-page-head">
                  <h1 className="fc-page-title">配置</h1>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    {hasUrlSub && (
                      <button
                        className="fc-btn tonal sm"
                        disabled={busy || refreshingSubId !== null}
                        onClick={async () => {
                          if (!native) return;
                          setRefreshingSubId("all");
                          try {
                            await runAction(() => invoke("refresh_all_subscriptions"), "全部远程订阅已更新");
                          } finally {
                            setRefreshingSubId(null);
                          }
                        }}
                      >
                        <IconRefresh size={15} stroke={1.85} className={refreshingSubId === "all" ? "spin" : ""} />
                        <span>{refreshingSubId === "all" ? "更新中..." : "全部更新"}</span>
                      </button>
                    )}
                    <input
                      ref={seedFileRef}
                      type="file"
                      accept=".dat"
                      style={{ display: "none" }}
                      onChange={handleImportSeedFile}
                    />
                    <button className="fc-btn outlined sm" disabled={busy} onClick={() => seedFileRef.current?.click()}>
                      导入种子 (.dat)
                    </button>
                    {overview.vergeImportAvailable && (
                      <button className="fc-btn outlined sm" disabled={busy} onClick={() => native && runAction(() => invoke("import_from_clash_verge"), "已从 Clash Verge 导入配置")}>
                        Clash Verge 导入
                      </button>
                    )}
                    <button className="fc-btn filled sm" onClick={() => setAddProfileMenu(true)}>
                      <IconPlus size={15} stroke={2.3} />
                      <span>添加配置</span>
                    </button>
                  </div>
                </div>

                <div className="fc-section-label">第一跳 · 中转订阅（URL / 本地文件 / 剪贴板，支持定时刷新）</div>
                {overview.store.relaySubscriptions.length === 0 ? (
                  <div className="fc-card tonal" style={{ padding: 20, marginBottom: 18 }}>
                    <div style={{ fontSize: 14, fontWeight: 700 }}>尚未添加中转订阅</div>
                    <p className="m3-muted">支持像 FlClash 一样从 URL 订阅、本地 YAML 文件或剪贴板导入机场节点。</p>
                    <div style={{ display: "flex", gap: 8 }}>
                      <button className="fc-btn filled sm" onClick={() => setSubModal({ hop: "relay", initial: null, initialMode: "url" })}>从 URL 导入</button>
                      <button className="fc-btn outlined sm" onClick={() => setSubModal({ hop: "relay", initial: null, initialMode: "file" })}>本地文件导入</button>
                    </div>
                  </div>
                ) : (
                  <div className="fc-profile-grid" style={{ marginBottom: 20 }}>
                    {overview.store.relaySubscriptions.map((sub) => renderSubCard(sub, "relay"))}
                  </div>
                )}

                <div className="fc-section-label">第二跳 · 静态出口与出口订阅（如 LinkStatic，可随时更换）</div>
                {overview.store.exitSubscriptions.length > 0 && (
                  <div className="fc-profile-grid" style={{ marginBottom: 14 }}>
                    {overview.store.exitSubscriptions.map((sub) => renderSubCard(sub, "exit"))}
                  </div>
                )}

                <div className="fc-list-group" style={{ marginBottom: 78 }}>
                  {overview.store.exitNodes.filter((n) => n.sourceKind === "custom").map((node) => (
                    <div key={node.refKey} className="fc-list-tile">
                      <div className="fc-tile-left">
                        <div className="fc-tile-icon" style={{ color: "var(--m3-ok)" }}><IconLock size={20} stroke={1.8} /></div>
                        <div>
                          <div className="fc-tile-title">{node.name}</div>
                          <div className="fc-tile-sub mono">{node.protocol.toUpperCase()} · {node.hostHint} · DPAPI 已加密</div>
                        </div>
                      </div>
                      <div style={{ display: "flex", gap: 8 }}>
                        <button className="fc-btn outlined sm" onClick={() => setProxyModal({ hop: "exit", initial: node })}>编辑</button>
                        <button className="fc-icon-btn" title="删除" onClick={() => native && runAction(() => invoke("delete_custom_proxy", { hop: "exit", id: node.sourceId }), "已删除静态出口")}><IconTrash size={16} stroke={1.85} /></button>
                      </div>
                    </div>
                  ))}

                  {overview.store.exitNodes.length === 0 && (
                    <div className="fc-list-tile" style={{ color: "var(--m3-on-surface-variant)" }}>
                      尚未添加静态出口节点，请点击右下角「+」添加 LinkStatic SOCKS5 或出口订阅。
                    </div>
                  )}
                </div>

                <button className="fc-fab-square primary" onClick={() => setAddProfileMenu(true)} title="添加订阅或静态出口">
                  <IconPlus size={24} stroke={2.3} />
                </button>
              </>
            );
          })()}

          {/* ==================== PAGE 4.5: PERSISTENT LOGS (SIZE-BOUNDED RING LOG) ==================== */}
          {page === "logs" && (() => {
            const CAT_LABEL = {
              core: "内核",
              cage: "AI Cage",
              proxy: "代理",
              sub: "订阅",
              system: "系统",
            };
            const LVL_LABEL = { ok: "成功", info: "信息", warn: "警告", err: "错误" };
            const q = logSearch.trim().toLowerCase();
            const visibleLogs = (logsSnap.entries || []).filter((ev) => {
              if (logLevelFilter !== "all" && ev.level !== logLevelFilter) return false;
              if (q && !ev.message.toLowerCase().includes(q) && !(ev.category || "").toLowerCase().includes(q)) return false;
              return true;
            });
            const pct = logsSnap.maxBytes > 0 ? Math.min(100, Math.round((logsSnap.fileBytes / logsSnap.maxBytes) * 100)) : 0;

            const handleCopyLogs = async () => {
              const text = visibleLogs
                .slice(0, 200)
                .map((ev) => `[${fmtDateTime(ev.timestamp)}] [${(ev.level || "info").toUpperCase()}] [${ev.category || "system"}] ${ev.message}`)
                .join("\n");
              try {
                await navigator.clipboard.writeText(text || "暂无日志");
                showToast(`已复制 ${Math.min(visibleLogs.length, 200)} 条日志到剪贴板`);
              } catch {
                showToast("复制日志失败");
              }
            };

            const handleClearLogs = async () => {
              if (!native) {
                setLogsSnap((prev) => ({ ...prev, entries: [], fileBytes: 0 }));
                showToast("已清空日志");
                return;
              }
              try {
                const snap = await invoke("clear_logs");
                setLogsSnap(snap);
                showToast("已清空历史日志");
              } catch (err) {
                showToast(String(err));
              }
            };

            return (
              <>
                <div className="fc-page-head">
                  <h1 className="fc-page-title">运行日志</h1>
                  <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                    <button className="fc-btn tonal sm" onClick={() => void refreshLogs()}>
                      <IconRefresh size={15} stroke={1.9} />
                      <span>刷新</span>
                    </button>
                    <button className="fc-btn outlined sm" onClick={() => void handleCopyLogs()} disabled={visibleLogs.length === 0}>
                      <IconCopy size={15} stroke={1.9} />
                      <span>复制日志</span>
                    </button>
                    {native && (
                      <button className="fc-btn outlined sm" onClick={() => invoke("open_logs_folder").catch((e) => showToast(String(e)))}>
                        <IconFolderOpen size={15} stroke={1.9} />
                        <span>打开目录</span>
                      </button>
                    )}
                    <button className="fc-btn danger sm" onClick={() => void handleClearLogs()}>
                      <IconTrash size={15} stroke={1.9} />
                      <span>清空</span>
                    </button>
                  </div>
                </div>

                <div className="fc-card tonal" style={{ padding: "14px 18px", marginBottom: 14, gap: 10 }}>
                  <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 10 }}>
                    <div style={{ fontSize: 13, fontWeight: 700 }}>
                      本地持久化环形日志 · 共 {logsSnap.entries.length} 条记录（自动限制上限 {fmtBytes(logsSnap.maxBytes)}，超限自动裁剪旧日志）
                    </div>
                    <div className="mono" style={{ fontSize: 12, color: "var(--m3-on-surface-variant)" }}>
                      已用 {fmtBytes(logsSnap.fileBytes)} / {fmtBytes(logsSnap.maxBytes)} ({pct}%)
                    </div>
                  </div>
                  <div className="fc-traffic-bar">
                    <div className={`fc-traffic-fill ${pct >= 90 ? "warn" : "ok"}`} style={{ width: `${Math.max(pct, logsSnap.fileBytes > 0 ? 2 : 0)}%` }} />
                  </div>
                  {logsSnap.filePath && (
                    <div className="mono" style={{ fontSize: 11, color: "var(--m3-on-surface-variant)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {logsSnap.filePath}
                    </div>
                  )}
                </div>

                <div className="fc-filter-bar" style={{ marginBottom: 14 }}>
                  <div className="fc-search">
                    <IconSearch size={15} stroke={1.9} />
                    <input value={logSearch} onChange={(e) => setLogSearch(e.target.value)} placeholder="搜索日志关键词（如 测速 / 出口 / 防火墙 / Devin）..." />
                  </div>
                  {[
                    ["all", "全部"],
                    ["ok", "成功"],
                    ["info", "信息"],
                    ["warn", "警告"],
                    ["err", "错误"],
                  ].map(([lvl, label]) => (
                    <button key={lvl} className={`fc-chip ${logLevelFilter === lvl ? "active" : ""}`} onClick={() => setLogLevelFilter(lvl)}>
                      {logLevelFilter === lvl && <IconCheck size={13} stroke={2.4} />}
                      <span>{label}</span>
                    </button>
                  ))}
                </div>

                <div className="fc-log-list">
                  {visibleLogs.length === 0 ? (
                    <div style={{ padding: 28, textAlign: "center", fontSize: 13, color: "var(--m3-on-surface-variant)" }}>
                      暂无符合筛选条件的运行日志
                    </div>
                  ) : (
                    visibleLogs.map((ev) => (
                      <div key={ev.id} className="fc-log-row">
                        <span className={`fc-dot ${ev.level === "ok" ? "ok" : ev.level === "err" ? "err" : ev.level === "warn" ? "warn" : "neutral"}`} />
                        <span className="fc-log-time mono">{fmtDateTime(ev.timestamp)}</span>
                        <span className={`fc-log-lvl ${ev.level}`}>{LVL_LABEL[ev.level] || "信息"}</span>
                        <span className="fc-log-cat">{CAT_LABEL[ev.category] || ev.category || "系统"}</span>
                        <span className="fc-log-msg">{ev.message}</span>
                      </div>
                    ))
                  )}
                </div>
              </>
            );
          })()}

          {/* ==================== PAGE 5: SETTINGS (UNIFIED SETTINGS + TOOLS) ==================== */}
          {page === "settings" && (
            <>
              <div className="fc-page-head">
                <h1 className="fc-page-title">设置</h1>
              </div>

              {/* Section 1: Appearance & Theme (inline) */}
              <div className="fc-section-label">外观与主题</div>
              <div className="fc-card" style={{ marginBottom: 18, gap: 16 }}>
                <div style={{ display: "grid", gap: 10 }}>
                  <div className="fc-row-label">主题模式</div>
                  <div className="fc-mode-grid">
                    {[
                      ["auto", "跟随系统", IconDeviceDesktop, IconDeviceDesktop],
                      ["light", "浅色", IconSun, IconSunFilled],
                      ["dark", "深色", IconMoon, IconMoonFilled],
                    ].map(([id, label, Icon, ActiveIcon]) => {
                      const active = themeMode === id;
                      const RenderIcon = active ? ActiveIcon : Icon;
                      return (
                        <button key={id} className={`fc-mode-card ${active ? "active" : ""}`} onClick={() => changeThemeMode(id)}>
                          <RenderIcon size={20} stroke={active ? 2.1 : 1.75} />
                          <span>{active ? `✓ ${label}` : label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 12 }}>
                  <div>
                    <div className="fc-row-label">动态主题色（Material You）</div>
                    <div className="fc-row-sub">即时切换全局强调色与导航高亮色</div>
                  </div>
                  <div className="fc-swatches">
                    {SEED_OPTIONS.map((item) => {
                      const active = seed === item.id;
                      return (
                        <button
                          key={item.id}
                          className={`fc-swatch ${active ? "active" : ""}`}
                          style={{ backgroundColor: item.color }}
                          title={item.label}
                          onClick={() => changeSeed(item.id)}
                        >
                          {active && <IconCheck size={18} stroke={2.4} />}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>

              {/* Section 2: Startup & Auto-Run */}
              <div className="fc-section-label">启动与自运行</div>
              <div className="fc-list-group" style={{ marginBottom: 18 }}>
                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">开机自启</div>
                    <div className="fc-tile-sub">登录系统时自动启动 HopWay（Windows 注册表 / macOS LaunchAgent）</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.launchAtLogin ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = !overview.launchAtLogin;
                      if (!native) {
                        setOverview((p) => ({ ...p, launchAtLogin: next }));
                        return;
                      }
                      void runAction(() => invoke("set_launch_at_login", { enabled: next }), next ? "已开启开机自启" : "已关闭开机自启");
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.launchAtLogin ? "✓" : ""}</span>
                  </button>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">启动时自动运行内核</div>
                    <div className="fc-tile-sub">打开 HopWay 后自动拉起内置 Mihomo、恢复代理与静态出口校验</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.store.autoStartCore ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = !overview.store.autoStartCore;
                      if (!native) {
                        setOverview((p) => ({ ...p, store: { ...p.store, autoStartCore: next } }));
                        return;
                      }
                      void runAction(() => invoke("update_settings", { patch: { autoStartCore: next } }), next ? "已开启启动自运行内核" : "已关闭启动自运行内核");
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.store.autoStartCore ? "✓" : ""}</span>
                  </button>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">启动时静默最小化到托盘</div>
                    <div className="fc-tile-sub">配合开机自启使用，启动后不弹出主窗口直接后台运行</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.store.startMinimized ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = !overview.store.startMinimized;
                      if (!native) {
                        setOverview((p) => ({ ...p, store: { ...p.store, startMinimized: next } }));
                        return;
                      }
                      void runAction(() => invoke("update_settings", { patch: { startMinimized: next } }), next ? "已开启启动静默到托盘" : "已关闭启动静默到托盘");
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.store.startMinimized ? "✓" : ""}</span>
                  </button>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">启动时显示桌面悬浮窗</div>
                    <div className="fc-tile-sub">控制贴边悬浮状态窗是否随 HopWay 启动自动显示</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.store.showWidgetOnStart ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = !overview.store.showWidgetOnStart;
                      if (!native) {
                        setOverview((p) => ({ ...p, store: { ...p.store, showWidgetOnStart: next } }));
                        return;
                      }
                      void runAction(() => invoke("update_settings", { patch: { showWidgetOnStart: next } }), next ? "已开启启动显示悬浮窗" : "已关闭启动显示悬浮窗");
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.store.showWidgetOnStart ? "✓" : ""}</span>
                  </button>
                </div>
              </div>

              {/* Section 3: Network, Ports & Watchdog */}
              <div className="fc-section-label">网络、端口与看门狗</div>
              <div className="fc-list-group" style={{ marginBottom: 18 }}>
                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">日常混合代理端口</div>
                    <div className="fc-tile-sub">本机 HTTP / SOCKS5 监听端口（Net Cage 门卫固定在 :{overview.store.cagePort}）</div>
                  </div>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <input
                      className="m3-input mono"
                      type="number"
                      min="1024"
                      max="65535"
                      style={{ width: 96, padding: "6px 10px" }}
                      value={dailyPortInput}
                      onChange={(e) => setDailyPortInput(e.target.value)}
                    />
                    <button
                      className="fc-btn tonal sm"
                      disabled={busy}
                      onClick={() => {
                        const port = Number(dailyPortInput);
                        if (!Number.isInteger(port) || port < 1024 || port > 65535) {
                          showToast("请输入 1024–65535 之间的有效端口");
                          return;
                        }
                        if (native) void runAction(() => invoke("update_settings", { patch: { dailyPort: port } }), `日常代理端口已更新为 ${port}`);
                      }}
                    >
                      保存
                    </button>
                  </div>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">出口 IP 心跳检测间隔</div>
                    <div className="fc-tile-sub">定时验对静态出口 IP，漂移或超时即刻熔断</div>
                  </div>
                  <select
                    className="m3-select"
                    style={{ width: 120, padding: "6px 10px" }}
                    value={overview.store.probeIntervalSecs}
                    onChange={(e) => native && runAction(() => invoke("update_settings", { patch: { probeIntervalSecs: Number(e.target.value) } }), "心跳间隔已更新")}
                  >
                    <option value={10}>10 秒</option>
                    <option value={15}>15 秒</option>
                    <option value={30}>30 秒</option>
                    <option value={60}>60 秒</option>
                  </select>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">熔断自动恢复阈值</div>
                    <div className="fc-tile-sub">出口恢复正常后需连续验对一致才解除熔断</div>
                  </div>
                  <select
                    className="m3-select"
                    style={{ width: 120, padding: "6px 10px" }}
                    value={overview.store.recoveryThreshold}
                    onChange={(e) => native && runAction(() => invoke("update_settings", { patch: { recoveryThreshold: Number(e.target.value) } }), "恢复阈值已更新")}
                  >
                    <option value={1}>连续 1 次</option>
                    <option value={2}>连续 2 次</option>
                    <option value={3}>连续 3 次</option>
                  </select>
                </div>

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">断连自动刷新订阅并测速优选</div>
                    <div className="fc-tile-sub">无法连接且轮换节点失败时，自动刷新远程订阅、并发测速并切入最低延迟节点</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.store.autoRefreshOnFail ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = !overview.store.autoRefreshOnFail;
                      if (!native) {
                        setOverview((p) => ({ ...p, store: { ...p.store, autoRefreshOnFail: next } }));
                        return;
                      }
                      void runAction(() => invoke("update_settings", { patch: { autoRefreshOnFail: next } }), next ? "已开启断连自动刷新订阅并测速优选" : "已关闭断连自动刷新订阅并测速优选");
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.store.autoRefreshOnFail ? "✓" : ""}</span>
                  </button>
                </div>
              </div>

              {/* Section 3.5: Cross-Platform OTA Update */}
              <div className="fc-section-label">软件更新（OTA）</div>
              <div className="fc-list-group" style={{ marginBottom: 18 }}>
                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">
                      当前版本 <span className="mono">v{overview.appVersion || "4.23.0"}</span>
                      {otaInfo?.hasUpdate && (
                        <span className="fc-badge sm ok" style={{ marginLeft: 8 }}>新版本 v{otaInfo.latestVersion}</span>
                      )}
                    </div>
                    <div className="fc-tile-sub">
                      {otaInfo
                        ? otaInfo.hasUpdate
                          ? `发现新版本 v${otaInfo.latestVersion}${otaInfo.size ? `（${(otaInfo.size / 1024 / 1024).toFixed(1)} MB）` : ""} · 已支持 SHA-256 校验与原地无缝升级`
                          : `已是最新版本（远端 v${otaInfo.latestVersion}）`
                        : "默认从 GitHub Releases 检查更新，内核运行时自动优先走日常代理"}
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                    <button
                      className="fc-btn outlined sm"
                      disabled={otaChecking || otaInstalling}
                      onClick={async () => {
                        if (!native) { showToast("预览模式无法检查真实更新"); return; }
                        setOtaChecking(true);
                        try {
                          const res = await invoke("check_update");
                          setOtaInfo(res);
                          showToast(res.hasUpdate ? `发现新版本 v${res.latestVersion}` : `当前已是最新版 v${res.currentVersion}`);
                        } catch (err) {
                          showToast(String(err));
                        } finally {
                          setOtaChecking(false);
                        }
                      }}
                    >
                      {otaChecking ? "检查中..." : "检查更新"}
                    </button>
                    {otaInfo?.hasUpdate && otaInfo.downloadUrl && (
                      <button
                        className="fc-btn filled sm"
                        disabled={otaInstalling}
                        onClick={async () => {
                          if (!native) return;
                          setOtaInstalling(true);
                          try {
                            const msg = await invoke("download_and_install_update", {
                              url: otaInfo.downloadUrl,
                              sha256: otaInfo.sha256 || "",
                            });
                            showToast(msg);
                          } catch (err) {
                            showToast(String(err));
                          } finally {
                            setOtaInstalling(false);
                          }
                        }}
                      >
                        {otaInstalling ? "下载校验中..." : "下载并升级"}
                      </button>
                    )}
                  </div>
                </div>

                {otaInfo?.hasUpdate && otaInfo.notes && (
                  <div className="fc-list-tile" style={{ alignItems: "flex-start" }}>
                    <div style={{ whiteSpace: "pre-wrap", fontSize: 12.5, color: "var(--m3-on-surface-variant)", lineHeight: 1.55 }}>
                      {otaInfo.notes}
                    </div>
                  </div>
                )}

                <div className="fc-list-tile">
                  <div>
                    <div className="fc-tile-title">启动时自动检查更新</div>
                    <div className="fc-tile-sub">仅提示有新版本，绝不强制自动重启打断 AI 任务</div>
                  </div>
                  <button
                    className={`fc-switch ${overview.store.autoCheckUpdate !== false ? "on" : ""}`}
                    disabled={busy}
                    onClick={() => {
                      const next = overview.store.autoCheckUpdate === false;
                      if (!native) return;
                      void runAction(
                        () => invoke("update_settings", { patch: { autoCheckUpdate: next } }),
                        next ? "已开启启动自动检查更新" : "已关闭启动自动检查更新"
                      );
                    }}
                  >
                    <span className="fc-switch-thumb">{overview.store.autoCheckUpdate !== false ? "✓" : ""}</span>
                  </button>
                </div>

                <div className="fc-list-tile" style={{ flexWrap: "wrap", gap: 10 }}>
                  <div style={{ flex: "1 1 220px" }}>
                    <div className="fc-tile-title">自定义更新源（可选）</div>
                    <div className="fc-tile-sub">填写自建或镜像站 latest.json 地址，留空则默认使用 GitHub Releases</div>
                  </div>
                  <div style={{ display: "flex", gap: 8, flex: "1 1 260px", maxWidth: 420 }}>
                    <input
                      className="m3-input mono"
                      style={{ flex: 1, fontSize: 12, padding: "6px 10px" }}
                      placeholder="https://github.com/zhanshuoliang/HopWay/releases/latest/download/latest.json"
                      value={otaUrlInput}
                      onChange={(e) => setOtaUrlInput(e.target.value)}
                    />
                    <button
                      className="fc-btn tonal sm"
                      disabled={busy}
                      onClick={() => native && runAction(() => invoke("update_settings", { patch: { updateManifestUrl: otaUrlInput.trim() } }), "更新源地址已保存")}
                    >
                      保存
                    </button>
                  </div>
                </div>
              </div>

              {/* Section 4: Rules, Core & Diagnostics (merged from former Tools page) */}
              <div className="fc-section-label">规则、内核与诊断工具</div>
              <div className="fc-list-group" style={{ marginBottom: 24 }}>
                <button className="fc-list-tile clickable" onClick={() => setActiveSheet("rules")}>
                  <div className="fc-tile-left">
                    <div className="fc-tile-icon"><IconWorld size={20} stroke={1.8} /></div>
                    <div>
                      <div className="fc-tile-title">国内直连与规则 (MRS)</div>
                      <div className="fc-tile-sub">
                        {overview.core.geodataReady ? "MRS 规则集已就绪（geosite-cn + geoip-cn + 向日葵直连）" : "点击下载完整 Geodata MRS 规则集"}
                      </div>
                    </div>
                  </div>
                  <IconChevronRight size={17} stroke={1.85} style={{ color: "var(--m3-outline)" }} />
                </button>

                <button className="fc-list-tile clickable" onClick={() => setActiveSheet("core")}>
                  <div className="fc-tile-left">
                    <div className="fc-tile-icon"><IconCpu size={20} stroke={1.8} /></div>
                    <div>
                      <div className="fc-tile-title">内置 Mihomo 内核管理</div>
                      <div className="fc-tile-sub">{overview.core.binarySource} · {overview.core.running ? "运行中" : "已停止"}</div>
                    </div>
                  </div>
                  <IconChevronRight size={17} stroke={1.85} style={{ color: "var(--m3-outline)" }} />
                </button>

                <button className="fc-list-tile clickable" onClick={() => setActiveSheet("checkup")}>
                  <div className="fc-tile-left">
                    <div className="fc-tile-icon" style={{ color: "var(--m3-ok)" }}><IconShieldCheck size={20} stroke={1.8} /></div>
                    <div>
                      <div className="fc-tile-title">防泄露与 Claude 体检</div>
                      <div className="fc-tile-sub">一键用隔离纯净浏览器复测 ip.net.coffee/claude，或演练熔断</div>
                    </div>
                  </div>
                  <IconChevronRight size={17} stroke={1.85} style={{ color: "var(--m3-outline)" }} />
                </button>

                <button className="fc-list-tile clickable" onClick={() => setActiveSheet("firewall")}>
                  <div className="fc-tile-left">
                    <div className="fc-tile-icon"><IconLock size={20} stroke={1.8} /></div>
                    <div>
                      <div className="fc-tile-title">防火墙规则审计（仅自定义程序）</div>
                      <div className="fc-tile-sub">当前共 {fwCount} 条 HopWay-NetCage-* 规则，支持核验与一键清空</div>
                    </div>
                  </div>
                  <IconChevronRight size={17} stroke={1.85} style={{ color: "var(--m3-outline)" }} />
                </button>
              </div>
            </>
          )}
        </main>

        {/* ==================== FLCLASH RIGHT SLIDE-OVER M3 SIDE SHEETS ==================== */}
        {activeSheet === "theme" && (
          <ThemeSheet
            themeMode={themeMode}
            seed={seed}
            onThemeMode={changeThemeMode}
            onSeed={changeSeed}
            exitLabel={overview.store.activeExitName}
            pinnedIp={pinnedDisplay}
            exitRegion={exitFlagCode}
            Flag={Flag}
            onClose={() => setActiveSheet(null)}
          />
        )}
        {activeSheet === "checkup" && (
          <CheckupSheet
            overview={overview}
            busy={busy}
            onLaunchCleanBrowser={() => handleLaunchApp("clean-browser", "https://ip.net.coffee/claude/")}
            onDrillTrip={() => native && runAction(() => invoke("drill_trip"), "已触发熔断演练：连接已切断，等待自动恢复")}
            onClose={() => setActiveSheet(null)}
          />
        )}
        {activeSheet === "rules" && (
          <RulesSheet
            overview={overview}
            busy={busy}
            onDownloadGeodata={() => native && runAction(() => invoke("download_geodata"), "MRS 规则集已更新并生效")}
            onSaveRules={(rules) => native && runAction(() => invoke("update_settings", { patch: { customDailyRules: rules } }), "自定义规则已保存")}
            onClose={() => setActiveSheet(null)}
          />
        )}
        {activeSheet === "firewall" && (
          <FirewallSheet
            rules={firewallRules}
            busy={busy}
            onRefresh={() => setFirewallRevision((v) => v + 1)}
            onClearAll={() => changeFirewall("clear_all_firewall_locks", {}, "已清理 HopWay 进程保护规则")}
            onClose={() => setActiveSheet(null)}
          />
        )}
        {activeSheet === "core" && (
          <CoreLogsSheet
            overview={overview}
            busy={busy}
            fmtTime={fmtTime}
            onStart={() => { setStartedAt(Math.floor(Date.now() / 1000)); native && runAction(() => invoke("start_core"), "内置 Mihomo 已启动"); }}
            onStop={() => native && runAction(() => invoke("stop_core"), "内置 Mihomo 已停止")}
            onDownloadCore={() => native && runAction(() => invoke("download_core"), "已下载官方开源 Mihomo 内核")}
            onPatchSettings={(patch) => native && runAction(() => invoke("update_settings", { patch }), "策略参数已更新")}
            onClose={() => setActiveSheet(null)}
          />
        )}
      </div>

      {/* Modals */}
      {addProfileMenu && (
        <AddProfileMenuDialog
          vergeAvailable={overview.vergeImportAvailable}
          onClose={() => setAddProfileMenu(false)}
          onPick={(kind) => {
            setAddProfileMenu(false);
            if (kind === "url-sub") setSubModal({ hop: "relay", initial: null, initialMode: "url" });
            else if (kind === "file-sub") setSubModal({ hop: "relay", initial: null, initialMode: "file" });
            else if (kind === "text-sub") setSubModal({ hop: "relay", initial: null, initialMode: "text" });
            else if (kind === "exit-node") setProxyModal({ hop: "exit", initial: null });
            else if (kind === "relay-node") setProxyModal({ hop: "relay", initial: null });
            else if (kind === "verge" && native) void runAction(() => invoke("import_from_clash_verge"), "已从 Clash Verge 导入配置");
          }}
        />
      )}
      {subModal && (
        <SubscriptionModal
          hop={subModal.hop}
          initial={subModal.initial}
          initialMode={subModal.initialMode || "url"}
          busy={busy}
          onClose={() => setSubModal(null)}
          onSubmit={(input) => native ? runAction(() => invoke("save_subscription", { input }), "订阅配置已加密保存并生效") : Promise.resolve()}
        />
      )}
      {proxyModal && (
        <CustomProxyModal
          hop={proxyModal.hop}
          initial={proxyModal.initial}
          busy={busy}
          onClose={() => setProxyModal(null)}
          onSubmit={(input) => native ? runAction(() => invoke("save_custom_proxy", { input }), "节点已加密保存并生效") : Promise.resolve()}
        />
      )}
      {appModal && (
        <CagedAppModal
          defaultKind={appModal.kind}
          initial={appModal.initial}
          busy={busy}
          onClose={() => setAppModal(null)}
          onSubmit={(entry) => native ? runAction(() => invoke("save_caged_app", { entry }), "受保护应用已保存") : Promise.resolve()}
        />
      )}

      {toast && <div className="fc-snackbar">{toast}</div>}
    </div>
  );
}
