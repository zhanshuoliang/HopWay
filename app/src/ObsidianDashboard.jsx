import React, { useMemo } from "react";
import {
  IconAlertTriangleFilled,
  IconBolt,
  IconChevronRight,
  IconRefresh,
} from "@tabler/icons-react";

const CONTINENTS = [
  [[6, 8], [26, 7], [30, 12], [25, 19], [20, 22], [17, 26], [13, 23], [9, 17], [5, 13]],
  [[31, 4], [38, 4], [37, 9], [32, 9]],
  [[21, 27], [28, 28], [32, 33], [27, 41], [23, 43], [21, 37], [19, 31]],
  [[43, 8], [55, 7], [58, 12], [54, 16], [48, 17], [43, 15], [42, 11]],
  [[43, 18], [54, 18], [59, 24], [55, 36], [49, 39], [45, 32], [41, 24]],
  [[56, 7], [84, 7], [90, 12], [86, 19], [81, 24], [75, 26], [68, 24], [61, 21], [57, 16]],
  [[85, 15], [89, 15], [88, 20], [84, 20]],
  [[75, 27], [85, 27], [86, 30], [76, 30]],
  [[79, 32], [90, 32], [91, 39], [82, 40], [78, 36]],
];

const ORIGIN = { x: 74.2, y: 19.6 };

const REGION_COORDS = {
  JP: { x: 86.8, y: 17.2, label: "TOKYO" },
  HK: { x: 79.4, y: 23.0, label: "HONG KONG" },
  TW: { x: 82.0, y: 22.0, label: "TAIWAN" },
  SG: { x: 76.2, y: 27.9, label: "SINGAPORE" },
  KR: { x: 83.6, y: 17.6, label: "SEOUL" },
  US: { x: 18.0, y: 17.5, label: "UNITED STATES" },
  CA: { x: 20.0, y: 12.2, label: "CANADA" },
  GB: { x: 45.2, y: 12.0, label: "LONDON" },
  DE: { x: 49.4, y: 12.4, label: "FRANKFURT" },
  NL: { x: 47.6, y: 12.0, label: "AMSTERDAM" },
  FR: { x: 46.8, y: 13.8, label: "PARIS" },
  AU: { x: 85.5, y: 36.2, label: "SYDNEY" },
  CN: { x: 76.5, y: 19.2, label: "CHINA" },
};

function pointInPoly(px, py, poly) {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const xi = poly[i][0], yi = poly[i][1];
    const xj = poly[j][0], yj = poly[j][1];
    const intersect = yi > py !== yj > py && px < ((xj - xi) * (py - yi)) / (yj - yi + 1e-6) + xi;
    if (intersect) inside = !inside;
  }
  return inside;
}

const WORLD_DOTS = (() => {
  const dots = [];
  for (let y = 4; y <= 43; y += 1.45) {
    for (let x = 4; x <= 95; x += 1.38) {
      if (CONTINENTS.some((poly) => pointInPoly(x, y, poly))) {
        dots.push([Number(x.toFixed(2)), Number(y.toFixed(2))]);
      }
    }
  }
  return dots;
})();

function fmtSpeed(bps) {
  const n = Number(bps) || 0;
  if (n < 1024) return `${Math.round(n)} B/s`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(n < 10240 ? 1 : 0)} KB/s`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(2)} MB/s`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB/s`;
}

function fmtBytesCompact(bytes) {
  const n = Number(bytes) || 0;
  if (n <= 0) return "0 MB";
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
  return `${(n / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function fmtDateShort(ts) {
  if (!ts) return "长期有效";
  const d = new Date(ts * 1000);
  const pad = (v) => String(v).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function ObsidianDashboard({
  overview,
  isAndroid,
  busy,
  pinnedDisplay,
  exitFlagCode,
  activeRelayNode,
  activeDelay,
  delays,
  uptimeSecs,
  fmtUptime,
  traffic,
  waveform,
  claudeLaunched,
  Flag,
  onSelectRelay,
  onDailyMode,
  onToggleTun,
  onToggleCore,
  onProbeNow,
  onDrillTrip,
  onRefreshSubs,
  onNavigate,
  onLaunchApp,
  onLaunchAndroidApp,
  onImportSeedClick,
  onImportVerge,
  onRelaunchAdmin,
  onToggleAndroidVpnMode,
}) {
  const exitCode = (exitFlagCode || "JP").toUpperCase();
  const relayCode = (activeRelayNode?.region || "HK").toUpperCase();
  const h1 = REGION_COORDS[relayCode] || REGION_COORDS.HK;
  const h2 = REGION_COORDS[exitCode] || REGION_COORDS.JP;

  const isTripped = overview.gate.state === "tripped";
  const isOpen = overview.gate.state === "open";
  const isVerifying = overview.gate.state === "verifying" || overview.gate.state === "recovering";

  const activeConns = Math.max(Number(traffic.activeConnections) || 0, Number(overview.gate.activeConnections) || 0);
  const dlText = isTripped || !overview.core.running ? "0 B/s" : fmtSpeed(traffic.downloadBps);
  const ulText = isTripped || !overview.core.running ? "0 B/s" : fmtSpeed(traffic.uploadBps);

  // Two parabolic jump curves: Origin (CN) -> Hop 1 (Relay) -> Hop 2 (Static Exit)
  const { arc1, arc2, m2x, m2y } = useMemo(() => {
    const dist1 = Math.hypot(h1.x - ORIGIN.x, h1.y - ORIGIN.y);
    const mid1x = (ORIGIN.x + h1.x) / 2;
    const mid1y = Math.min(ORIGIN.y, h1.y) - Math.min(14, Math.max(5.5, dist1 * 0.28));

    const dist2 = Math.hypot(h2.x - h1.x, h2.y - h1.y);
    const mid2x = (h1.x + h2.x) / 2;
    const mid2y = Math.min(h1.y, h2.y) - Math.min(15, Math.max(7.2, dist2 * 0.28));

    return {
      arc1: `M ${ORIGIN.x} ${ORIGIN.y} Q ${mid1x.toFixed(2)} ${mid1y.toFixed(2)} ${h1.x} ${h1.y}`,
      arc2: `M ${h1.x} ${h1.y} Q ${mid2x.toFixed(2)} ${mid2y.toFixed(2)} ${h2.x} ${h2.y}`,
      m2x: mid2x,
      m2y: mid2y,
    };
  }, [h1.x, h1.y, h2.x, h2.y]);

  const mapDots = useMemo(() => {
    return WORLD_DOTS.map(([x, y]) => {
      const d1 = Math.hypot(x - h1.x, y - h1.y);
      const d2 = Math.hypot(x - h2.x, y - h2.y);
      const role = d2 < 4.6 ? "h2" : d1 < 3.4 ? "h1" : "base";
      return { x, y, role };
    });
  }, [h1.x, h1.y, h2.x, h2.y]);

  // Compact 22-bar mirrored waveform from the latest traffic samples
  const waveBars = useMemo(() => {
    const slice = waveform.slice(-22);
    let peak = 64 * 1024;
    for (const pt of slice) {
      if (pt.dl > peak) peak = pt.dl;
      if (pt.ul > peak) peak = pt.ul;
    }
    return slice.map((pt) => ({
      dlH: isTripped || !overview.core.running ? 1.8 : Math.max(2, Math.min(14, Math.pow((pt.dl || 0) / peak, 0.55) * 14)),
      ulH: isTripped || !overview.core.running ? 1.4 : Math.max(1.5, Math.min(9, Math.pow((pt.ul || 0) / peak, 0.55) * 9)),
      active: !isTripped && overview.core.running && (pt.dl > 0 || pt.ul > 0),
    }));
  }, [waveform, isTripped, overview.core.running]);

  const primarySub = useMemo(() => {
    const subs = overview.store.relaySubscriptions || [];
    return subs.find((s) => s.enabled && s.totalBytes > 0) || subs.find((s) => s.enabled) || subs[0] || null;
  }, [overview.store.relaySubscriptions]);

  const quotaInfo = useMemo(() => {
    if (!primarySub || !primarySub.totalBytes) return null;
    const total = Number(primarySub.totalBytes) || 0;
    const used = (Number(primarySub.uploadBytes) || 0) + (Number(primarySub.downloadBytes) || 0);
    const remain = Math.max(0, total - used);
    const pct = total > 0 ? Math.max(3, Math.min(100, (remain / total) * 100)) : 0;
    return {
      name: primarySub.name || "中转订阅",
      remainGb: (remain / 1024 ** 3).toFixed(2),
      totalGb: (total / 1024 ** 3).toFixed(0),
      pct,
      expire: fmtDateShort(primarySub.expireAt),
    };
  }, [primarySub]);

  return (
    <div className={`hw-open-dash ${!overview.core.running ? "stopped" : isTripped ? "tripped" : ""}`}>
      {/* Minimal Borderless Top Strip */}
      <div className="hw-open-topbar">
        <button className="hw-route-inline" onClick={() => onNavigate("logs")} title="点击查看实时运行日志">
          <span className={`hw-dot ${isTripped ? "err" : isOpen ? "ok" : "amber"}`} />
          <span>本机</span>
          <span className="hw-sep-arrow">→</span>
          <span className="hw-hop1-txt">
            <Flag code={activeRelayNode?.region} /> {relayCode}
            {activeDelay > 0 ? ` (${activeDelay}ms)` : ""}
          </span>
          <span className="hw-sep-arrow">→</span>
          <span className={`mono ${isTripped ? "hw-err-txt" : "hw-hop2-txt"}`}>
            {isTripped ? "BLOCKED" : pinnedDisplay}
          </span>
        </button>

        <div className="hw-top-actions">
          {!isAndroid ? (
            <button
              className={`hw-ghost-pill ${overview.store.tunEnabled && overview.isElevated ? "active" : ""}`}
              onClick={onToggleTun}
              disabled={busy}
              title="开启/关闭 TUN 虚拟网卡接管"
            >
              <span className={`hw-dot ${overview.store.tunEnabled && overview.isElevated ? "ok" : ""}`} />
              <span>TUN</span>
            </button>
          ) : (
            <button
              className={`hw-ghost-pill ${overview.core.running ? "active" : ""}`}
              onClick={onToggleAndroidVpnMode}
              disabled={busy}
            >
              <span className={`hw-dot ${overview.core.running ? "ok" : ""}`} />
              <span>{overview.store.androidVpnMode === "ai_only" ? "AI 专属" : "全局分流"}</span>
            </button>
          )}

          <button className="hw-ghost-pill" onClick={onRefreshSubs} disabled={busy} title="刷新订阅并复检出口">
            <IconRefresh size={13} stroke={2} className={busy ? "spin" : ""} />
            <span>同步</span>
          </button>

          <button
            className={`hw-ghost-pill ${isTripped ? "err" : ""}`}
            onClick={isTripped ? onProbeNow : onDrillTrip}
            disabled={busy || !overview.core.running}
            title={isTripped ? "重新校验出口并恢复放行" : "演练 Fail-Closed 熔断保护"}
          >
            <IconBolt size={13} stroke={2} />
            <span>{isTripped ? "恢复放行" : "演练熔断"}</span>
          </button>
        </div>
      </div>

      {/* Inline System Notices (Only when action required) */}
      {!isAndroid && overview.store.tunEnabled && !overview.isElevated && (
        <div className="hw-inline-banner warn">
          <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
            <IconAlertTriangleFilled size={15} />
            <span>TUN 已启用但尚未以管理员运行，Codex / Antigravity 需提权接管。</span>
          </span>
          <button className="hw-ghost-pill active" disabled={busy} onClick={onRelaunchAdmin}>
            立即提权
          </button>
        </div>
      )}

      {(!overview.store.activeExitRef || overview.store.relayNodes.length === 0) && (
        <div className="hw-inline-banner warn">
          <span style={{ display: "inline-flex", alignItems: "center", gap: 7 }}>
            <IconAlertTriangleFilled size={15} />
            <span>尚未配置完整双跳链路，可一键导入便携种子或 Clash Verge 配置。</span>
          </span>
          <div style={{ display: "flex", gap: 6 }}>
            <button className="hw-ghost-pill" disabled={busy} onClick={onImportSeedClick}>导入种子</button>
            {overview.vergeImportAvailable && (
              <button className="hw-ghost-pill active" disabled={busy} onClick={onImportVerge}>从 Clash Verge 导入</button>
            )}
          </div>
        </div>
      )}

      {/* FULL-BLEED OPEN DOT-MATRIX WORLD MAP WITH ANIMATED TWO-HOP JUMP */}
      <section className="hw-open-map-stage">
        <div className="hw-map-layer" aria-hidden="true">
          <svg viewBox="0 0 100 46" preserveAspectRatio="xMidYMid meet" className="hw-map-svg">
            <defs>
              <filter id="hwGlowSoft" x="-40%" y="-40%" width="180%" height="180%">
                <feGaussianBlur stdDeviation="0.9" result="b" />
                <feMerge>
                  <feMergeNode in="b" />
                  <feMergeNode in="SourceGraphic" />
                </feMerge>
              </filter>
            </defs>

            {mapDots.map((d, idx) => (
              <circle
                key={idx}
                cx={d.x}
                cy={d.y}
                r={d.role === "h2" ? 0.56 : d.role === "h1" ? 0.48 : 0.35}
                className={
                  d.role === "h2"
                    ? isTripped ? "hw-dot-h2 err" : "hw-dot-h2"
                    : d.role === "h1"
                      ? "hw-dot-h1"
                      : "hw-dot-base"
                }
              />
            ))}

            {/* Hop 1 & Hop 2 Parabolic Jump Arcs */}
            <path d={arc1} className="hw-arc-1" />
            <path d={arc2} className={`hw-arc-2 ${isTripped ? "tripped" : ""}`} />

            {/* Live Jumping Energy Packets */}
            {overview.core.running && (
              <>
                <circle r="1.08" className="hw-packet-1" filter="url(#hwGlowSoft)">
                  <animateMotion dur="2.1s" repeatCount="indefinite" path={arc1} />
                </circle>
                {!isTripped ? (
                  <circle r="1.22" className="hw-packet-2" filter="url(#hwGlowSoft)">
                    <animateMotion dur="1.7s" begin="0.55s" repeatCount="indefinite" path={arc2} />
                  </circle>
                ) : (
                  <g transform={`translate(${m2x.toFixed(2)}, ${(m2y + 2.5).toFixed(2)})`}>
                    <circle r="2.1" className="hw-cut-bg" strokeWidth="0.45" />
                    <path d="M -0.8 -0.8 L 0.8 0.8 M 0.8 -0.8 L -0.8 0.8" className="hw-cut-x" strokeWidth="0.45" strokeLinecap="round" />
                  </g>
                )}
              </>
            )}

            {/* Origin -> Hop 1 -> Hop 2 Beacons */}
            <circle cx={ORIGIN.x} cy={ORIGIN.y} r="0.82" className="hw-origin-dot" />
            {overview.core.running && <circle cx={h1.x} cy={h1.y} r="2.2" fill="none" strokeWidth="0.32" className="hw-ring-h1" />}
            <circle cx={h1.x} cy={h1.y} r="1.02" className="hw-beacon-h1" stroke="#ffffff" strokeWidth="0.28" />

            {overview.core.running && (
              <>
                <circle cx={h2.x} cy={h2.y} r="3.0" fill="none" strokeWidth="0.36" className={`hw-ring-h2 ${isTripped ? "err" : ""}`} />
                <circle cx={h2.x} cy={h2.y} r="3.0" fill="none" strokeWidth="0.3" className={`hw-ring-h2 delay ${isTripped ? "err" : ""}`} />
              </>
            )}
            <circle cx={h2.x} cy={h2.y} r="1.32" className={`hw-beacon-h2 ${isTripped ? "err" : ""}`} stroke="#ffffff" strokeWidth="0.36" />
          </svg>
        </div>

        {/* Pure Typographic HUD Floating Directly on Open Canvas */}
        <div className="hw-hud-top">
          <div className="hw-ip-naked">
            <div className="hw-ip-meta">
              <span className={`hw-dot ${!overview.core.running ? "" : isTripped ? "err" : isOpen ? "ok" : "amber"}`} />
              <Flag code={exitFlagCode} />
              <span>
                {!overview.core.running
                  ? `${overview.store.activeExitName || "静态出口"} · 已停止护航`
                  : isTripped
                    ? "Fail-Closed 已熔断"
                    : isVerifying
                      ? "正在校验静态出口..."
                      : `${overview.store.activeExitName || "未配置静态出口"} · 出口已锁定`}
              </span>
            </div>
            <div className={`hw-ip-val mono ${isTripped ? "err" : ""}`}>
              {isTripped ? "BLOCKED" : pinnedDisplay}
            </div>
            <div className="hw-ip-sub mono">
              <span className="hw-hop1-txt">延迟 {activeDelay > 0 ? `${activeDelay} ms` : "—"}</span>
              <span>活跃 {activeConns} 条</span>
              <span>本次 {fmtBytesCompact(traffic.totalBytes)}</span>
            </div>
          </div>

          <div className="hw-speed-naked">
            <div className="hw-speed-nums">
              <div className="hw-speed-item">
                <span className="hw-speed-k">↓ DOWN</span>
                <span className="hw-speed-v dl mono">{dlText}</span>
              </div>
              <div className="hw-speed-item">
                <span className="hw-speed-k">↑ UP</span>
                <span className="hw-speed-v ul mono">{ulText}</span>
              </div>
            </div>
            <svg viewBox="0 0 110 26" className="hw-mini-wave" preserveAspectRatio="none">
              {waveBars.map((b, i) => (
                <g key={i}>
                  <rect x={i * 5} y={16 - b.dlH} width="2.4" height={b.dlH} rx="1.2" className={b.active ? "hw-wbar-dl on" : "hw-wbar-dl"} />
                  <rect x={i * 5} y={18} width="2.4" height={b.ulH} rx="1.2" className={b.active ? "hw-wbar-ul on" : "hw-wbar-ul"} />
                </g>
              ))}
            </svg>
          </div>
        </div>

        {/* Bottom-Center Power Capsule on Open Canvas */}
        <div className="hw-hud-bottom">
          <div className="hw-legend-naked">
            <span><span className="hw-dot amber" /> Hop 1 机场跃迁</span>
            <span><span className={`hw-dot ${isTripped ? "err" : "ok"}`} /> Hop 2 静态锁死</span>
          </div>

          {overview.core.running ? (
            <div className={`hw-power-capsule ${isTripped ? "tripped" : ""}`}>
              <span className={`hw-dot ${isTripped ? "err" : isOpen ? "ok" : "amber"}`} />
              <span>{isTripped ? "出口已熔断" : isVerifying ? "校验出口中" : "双跳护航中"}</span>
              <span className="mono hw-cap-timer">{fmtUptime(uptimeSecs)}</span>
              <span className="hw-cap-sep" />
              <button
                className="hw-cap-action"
                disabled={busy}
                onClick={isTripped ? onProbeNow : onToggleCore}
              >
                {isTripped ? "立即复检" : "断开"}
              </button>
            </div>
          ) : (
            <button className="hw-power-capsule stopped" disabled={busy} onClick={onToggleCore}>
              <span>{isAndroid ? "启动 VPN 双跳护航" : "启动双跳护航"}</span>
            </button>
          )}

          <div className="hw-legend-naked mono">0 泄露 · WebRTC 防护</div>
        </div>
      </section>

      {/* SINGLE-LAYER HAIRLINE-DIVIDED 3-COLUMN BOTTOM CONSOLE (ZERO NESTED CARDS) */}
      <section className="hw-bottom-console">
        {/* Col 1: AI Cage Flat Launchpad */}
        <div className="hw-console-col">
          <div className="hw-col-head">
            <span>AI CAGE 快捷发射</span>
            <button className="hw-col-link" onClick={() => onNavigate("ai-cage")}>
              全部 <IconChevronRight size={12} />
            </button>
          </div>

          <div className="hw-ai-flat-grid">
            {isAndroid ? (
              (overview.androidAiApps || []).slice(0, 2).map((app) => (
                <button
                  key={app.packageName}
                  className={`hw-ai-flat-btn ${!isOpen || !app.installed ? "locked" : ""}`}
                  disabled={busy || !app.installed || !isOpen}
                  onClick={() => onLaunchAndroidApp(app.packageName)}
                >
                  <span className="hw-ai-badge" style={{ background: "rgba(46,229,157,0.16)", color: "var(--hw-hop2)" }}>
                    {app.label.slice(0, 2).toUpperCase()}
                  </span>
                  <div className="hw-ai-flat-meta">
                    <div className="hw-ai-flat-name">{app.label}</div>
                    <div className="hw-ai-flat-sub">{!app.installed ? "未安装" : isOpen ? "安全打开" : "已阻断"}</div>
                  </div>
                </button>
              ))
            ) : (
              <>
                <button
                  className={`hw-ai-flat-btn ${!isOpen ? "locked" : ""}`}
                  disabled={busy || !isOpen}
                  onClick={() => onLaunchApp("claude-desktop")}
                >
                  <span className="hw-ai-badge" style={{ background: "rgba(217,119,87,0.18)", color: "#e58969" }}>CL</span>
                  <div className="hw-ai-flat-meta">
                    <div className="hw-ai-flat-name">Claude</div>
                    <div className="hw-ai-flat-sub">{!isOpen ? "已阻断" : claudeLaunched ? "运行中" : "Tokyo TZ"}</div>
                  </div>
                </button>

                <button
                  className={`hw-ai-flat-btn ${!isOpen ? "locked" : ""}`}
                  disabled={busy || !isOpen}
                  onClick={() => onLaunchApp("antigravity")}
                >
                  <span className="hw-ai-badge" style={{ background: "rgba(56,217,245,0.16)", color: "var(--hw-accent)" }}>AG</span>
                  <div className="hw-ai-flat-meta">
                    <div className="hw-ai-flat-name">Antigravity</div>
                    <div className="hw-ai-flat-sub">{!isOpen ? "已阻断" : "TUN 接管"}</div>
                  </div>
                </button>

                <button
                  className={`hw-ai-flat-btn ${!isOpen ? "locked" : ""}`}
                  disabled={busy || !isOpen}
                  onClick={() => onLaunchApp("codex-desktop")}
                >
                  <span className="hw-ai-badge" style={{ background: "rgba(46,229,157,0.16)", color: "var(--hw-hop2)" }}>CX</span>
                  <div className="hw-ai-flat-meta">
                    <div className="hw-ai-flat-name">Codex</div>
                    <div className="hw-ai-flat-sub">{!isOpen ? "已阻断" : "出口锁定"}</div>
                  </div>
                </button>

                <button
                  className="hw-ai-flat-btn"
                  disabled={busy}
                  onClick={() => onLaunchApp("clean-browser", "https://ip.net.coffee/claude/")}
                >
                  <span className="hw-ai-badge" style={{ background: "rgba(167,139,250,0.18)", color: "#b69cff" }}>IP</span>
                  <div className="hw-ai-flat-meta">
                    <div className="hw-ai-flat-name">纯净复测</div>
                    <div className="hw-ai-flat-sub">ip.net.coffee</div>
                  </div>
                </button>
              </>
            )}
          </div>
        </div>

        {/* Col 2: Two-Hop Flat Rows */}
        <div className="hw-console-col">
          <div className="hw-col-head">
            <span>双跳链路（切换同步更新地图跃迁）</span>
            <button className="hw-col-link" onClick={() => onNavigate("proxies", "relay")}>
              节点池 <IconChevronRight size={12} />
            </button>
          </div>

          <div className="hw-hop-flat-list">
            <div className="hw-hop-flat-row">
              <span className="hw-hop-tag h1">H1</span>
              <select
                className="hw-hop-select"
                value={overview.store.activeRelay || ""}
                onChange={(e) => onSelectRelay(e.target.value)}
                disabled={overview.store.relayNodes.length === 0}
              >
                {overview.store.relayNodes.length === 0 && <option value="">请先添加中转订阅</option>}
                {overview.store.relayNodes.map((r) => (
                  <option key={r.name} value={r.name}>
                    {r.name}{delays[r.name] > 0 ? ` (${delays[r.name]} ms)` : ""}
                  </option>
                ))}
              </select>
              <span className="mono hw-hop1-txt" style={{ fontSize: 11.5, flexShrink: 0 }}>
                {activeDelay > 0 ? `${activeDelay}ms` : ""}
              </span>
            </div>

            <button className="hw-hop-flat-row clickable" onClick={() => onNavigate("proxies", "exit")}>
              <span className="hw-hop-tag h2">H2</span>
              <span className="hw-hop-exit-name">
                <Flag code={exitFlagCode} /> {overview.store.activeExitName || "去配置静态出口"}
              </span>
              <span className="mono hw-hop2-txt" style={{ fontSize: 11.5, flexShrink: 0 }}>
                {isTripped ? "BLOCKED" : pinnedDisplay}
              </span>
            </button>
          </div>
        </div>

        {/* Col 3: Mode Tabs + Slim Quota Line */}
        <div className="hw-console-col">
          <div className="hw-col-head">
            <span>分流模式与订阅余量</span>
            <button className="hw-col-link" onClick={() => onNavigate("profiles")}>
              管理 <IconChevronRight size={12} />
            </button>
          </div>

          {isAndroid ? (
            <div className="hw-mode-flat">
              {[
                ["ai_only", "AI 专属护航"],
                ["global", "全局分流"],
              ].map(([m, label]) => {
                const active = (overview.store.androidVpnMode || "ai_only") === m;
                return (
                  <button
                    key={m}
                    className={`hw-mode-tab ${active ? "active" : ""}`}
                    disabled={busy}
                    onClick={() => { if (!active) onToggleAndroidVpnMode(); }}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="hw-mode-flat">
              {[
                ["rule", "智能分流"],
                ["global", "全局静态"],
                ["direct", "直连"],
              ].map(([m, label]) => (
                <button
                  key={m}
                  className={`hw-mode-tab ${overview.store.dailyMode === m ? "active" : ""}`}
                  onClick={() => onDailyMode(m)}
                >
                  {label}
                </button>
              ))}
            </div>
          )}

          <div className="hw-quota-flat">
            {quotaInfo ? (
              <>
                <div className="hw-quota-line">
                  <span className="hw-quota-name">{quotaInfo.name}</span>
                  <span className="mono hw-quota-nums">{quotaInfo.remainGb} / {quotaInfo.totalGb} GB</span>
                </div>
                <div className="hw-bar-track">
                  <div className="hw-bar-fill" style={{ width: `${quotaInfo.pct}%` }} />
                </div>
                <div className="hw-quota-foot">
                  <span>到期 {quotaInfo.expire}</span>
                  <span>{overview.store.relayNodes.length} 个中转节点</span>
                </div>
              </>
            ) : (
              <div className="hw-quota-foot" style={{ paddingTop: 4 }}>
                <span>已加载 {overview.store.relayNodes.length} 个中转节点</span>
                <button className="hw-col-link" onClick={onRefreshSubs}>立即同步</button>
              </div>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
