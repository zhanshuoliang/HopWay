import { useState } from "react";
import {
  IconCheck, IconClipboardText, IconCloudDownload, IconDeviceDesktop, IconFileUpload,
  IconLink, IconLock, IconMoon, IconMoonFilled, IconPlayerPlayFilled, IconPlayerStopFilled,
  IconPlus, IconShieldCheck, IconShieldCheckFilled, IconSun, IconSunFilled, IconTrash,
  IconWorld, IconX,
} from "@tabler/icons-react";

const SEED_OPTIONS = [
  { id: "blue", label: "海蓝", color: "#1a73e8" },
  { id: "rose", label: "柔粉玫瑰", color: "#c93b6b" },
  { id: "terracotta", label: "暖陶土", color: "#c2542b" },
  { id: "emerald", label: "翡翠绿", color: "#0b7a54" },
  { id: "violet", label: "靛紫", color: "#5b46d6" },
];

function SheetShell({ title, onClose, children }) {
  return (
    <div className="fc-sheet-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <aside className="fc-sheet">
        <div className="fc-sheet-head">
          <h2>{title}</h2>
          <button className="fc-icon-btn" onClick={onClose} title="关闭"><IconX size={19} stroke={1.8} /></button>
        </div>
        <div className="fc-sheet-body">{children}</div>
      </aside>
    </div>
  );
}

export function ThemeSheet({ themeMode, seed, onThemeMode, onSeed, exitLabel, pinnedIp, Flag, exitRegion, onClose }) {
  return (
    <SheetShell title="外观与主题" onClose={onClose}>
      <div style={{ display: "grid", gap: 10 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>主题模式</div>
        <div className="fc-mode-grid">
          {[
            ["auto", "自动", IconDeviceDesktop, IconDeviceDesktop],
            ["light", "浅色", IconSun, IconSunFilled],
            ["dark", "深色", IconMoon, IconMoonFilled],
          ].map(([id, label, Icon, ActiveIcon]) => {
            const active = themeMode === id;
            const RenderIcon = active ? ActiveIcon : Icon;
            return (
              <button key={id} className={`fc-mode-card ${active ? "active" : ""}`} onClick={() => onThemeMode(id)}>
                <RenderIcon size={20} stroke={active ? 2.1 : 1.75} />
                <span>{active ? `✓ ${label}` : label}</span>
              </button>
            );
          })}
        </div>
      </div>

      <div style={{ display: "grid", gap: 12 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>动态主题色（Material You）</div>
        <div className="fc-swatches">
          {SEED_OPTIONS.map((item) => {
            const active = seed === item.id;
            return (
              <button
                key={item.id}
                className={`fc-swatch ${active ? "active" : ""}`}
                style={{ backgroundColor: item.color }}
                title={item.label}
                onClick={() => onSeed(item.id)}
              >
                {active && <IconCheck size={18} stroke={2.4} />}
              </button>
            );
          })}
        </div>
      </div>

      <div style={{ display: "grid", gap: 10 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>当前出口锁定预览</div>
        <div className="fc-card tonal" style={{ padding: "14px 16px", flexDirection: "row", alignItems: "center", justifyContent: "space-between" }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
            <Flag code={exitRegion} />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontSize: 14, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {exitLabel || "待配置静态出口"}
              </div>
              <div className="mono" style={{ fontSize: 13, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>
                {pinnedIp || "未锁定"}
              </div>
            </div>
          </div>
          <IconLock size={20} stroke={1.85} style={{ color: "var(--m3-ok)", flexShrink: 0 }} />
        </div>
      </div>
    </SheetShell>
  );
}

export function CheckupSheet({ overview, busy, onLaunchCleanBrowser, onDrillTrip, onClose }) {
  return (
    <SheetShell title="防泄露与 Claude 体检" onClose={onClose}>
      <p className="m3-muted">
        专门针对 <code className="mono">ip.net.coffee/claude</code> 常见风控项做了底层防泄露加固。建议用纯净浏览器一键复测验证全绿。
      </p>

      <div style={{ display: "flex", gap: 10, flexWrap: "wrap" }}>
        <button className="fc-btn filled" disabled={busy} onClick={onLaunchCleanBrowser}>
          纯净浏览器打开检测页
        </button>
        <button className="fc-btn outlined" disabled={busy || !overview.core.running} onClick={onDrillTrip}>
          演练熔断与自动恢复
        </button>
      </div>

      <div className="fc-list-group">
        {[
          ["DNS 泄露防护", "门卫上游使用远程 DNS 解析"],
          ["WebRTC UDP 防护", "Chromium Preferences 禁非代理 UDP + TUN STUN 拦截"],
          ["语言与时区对齐", "子进程独立注入 en-US / Asia/Tokyo，不改 Windows 全局"],
          ["代理连接熔断", `每 ${overview.store.probeIntervalSecs} 秒检查出口，异常时切断门卫代理连接`],
        ].map(([title, sub]) => (
          <div key={title} className="fc-list-tile" style={{ padding: "14px 16px" }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 700 }}>{title}</div>
              <div style={{ fontSize: 12, color: "var(--m3-on-surface-variant)", marginTop: 3 }}>{sub}</div>
            </div>
            <IconShieldCheckFilled size={20} style={{ color: "var(--m3-ok)", flexShrink: 0 }} />
          </div>
        ))}
      </div>
    </SheetShell>
  );
}

export function RulesSheet({ overview, busy, onDownloadGeodata, onSaveRules, onClose }) {
  const [rulesDraft, setRulesDraft] = useState((overview.store.customDailyRules || []).join("\n"));
  const [domainInput, setDomainInput] = useState("taobao.com");

  const d = domainInput.trim().toLowerCase();
  const verdict = !d ? "" : /(claude|anthropic|ip\.net\.coffee)/.test(d)
    ? `Net Cage 强制走锁定出口 ${overview.store.effectivePinnedIp || "静态出口"} + 远程 DoH。`
    : /(taobao|tmall|baidu|qq|weixin|wechat|bilibili|jd|alipay|zhihu|163|douyin|feishu|dingtalk|\.cn$)/.test(d)
      ? "命中 geosite-cn → 日常通道走 DIRECT 国内直连，不绕代理。"
      : "未命中国内规则 → 日常走代理与远程 DoH；Net Cage 内强制走静态出口。";

  return (
    <SheetShell title="国内直连与规则 (MRS)" onClose={onClose}>
      <div className="fc-card tonal" style={{ padding: 16 }}>
        <div className="fc-card-title-row">
          <div>
            <div style={{ fontSize: 14, fontWeight: 700 }}>Geodata MRS 规则集</div>
            <div style={{ fontSize: 12, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>
              {overview.core.geodataReady ? "已就绪：private + geosite-cn + geoip-cn" : "尚未下载完整 MRS（当前使用基础国内直连）"}
            </div>
          </div>
          <button className="fc-btn filled sm" disabled={busy} onClick={onDownloadGeodata}>
            <IconCloudDownload size={15} stroke={1.9} />
            <span>{overview.core.geodataReady ? "更新" : "下载"}</span>
          </button>
        </div>
      </div>

      <div style={{ display: "grid", gap: 8 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>域名分流测试</div>
        <input className="m3-input mono" value={domainInput} onChange={(e) => setDomainInput(e.target.value)} placeholder="输入域名如 taobao.com / claude.ai" />
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {["taobao.com", "weixin.qq.com", "claude.ai", "github.com"].map((item) => (
            <button key={item} className="fc-chip" style={{ height: 28, fontSize: 12 }} onClick={() => setDomainInput(item)}>{item}</button>
          ))}
        </div>
        {verdict && <div className="fc-card tonal" style={{ padding: "11px 14px", fontSize: 13 }}>{verdict}</div>}
      </div>

      <div style={{ display: "grid", gap: 8 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>自定义日常规则</div>
        <textarea
          className="m3-textarea"
          rows={5}
          value={rulesDraft}
          onChange={(e) => setRulesDraft(e.target.value)}
          placeholder={"每行一条 Mihomo 规则，例如：\nPROCESS-NAME,ipc_webrtc_receiver.exe,DIRECT\nDOMAIN-SUFFIX,mycompany.com,DIRECT"}
        />
        <div style={{ display: "flex", justifyContent: "flex-end" }}>
          <button
            className="fc-btn filled sm"
            disabled={busy}
            onClick={() => onSaveRules(rulesDraft.split("\n").map((s) => s.trim()).filter(Boolean))}
          >
            保存规则
          </button>
        </div>
      </div>
    </SheetShell>
  );
}

export function FirewallSheet({ rules, busy, onRefresh, onClearAll, onClose }) {
  const activeCount = rules.filter((r) => r.enabled).length;
  return (
    <SheetShell title={`Windows 防火墙审计 (${activeCount})`} onClose={onClose}>
      <p className="m3-muted">
        以下规则由 HopWay 写入 Windows Defender 防火墙（前缀 <code className="mono">HopWay-NetCage-</code>）。这些进程保护规则会在软件退出后继续生效。
      </p>
      <div style={{ display: "flex", gap: 8 }}>
        <button className="fc-btn tonal sm" disabled={busy} onClick={onRefresh}>核验刷新</button>
        <button className="fc-btn danger sm" disabled={busy || rules.length === 0} onClick={onClearAll}>
          <IconTrash size={14} stroke={1.9} /> 一键全清规则
        </button>
      </div>

      {rules.length === 0 ? (
        <div className="fc-card tonal" style={{ padding: 16, fontSize: 13, color: "var(--m3-on-surface-variant)" }}>
          当前没有 HopWay 进程保护规则。
        </div>
      ) : (
        <div className="fc-list-group">
          {rules.map((rule) => (
            <div key={rule.name} className="fc-list-tile" style={{ padding: "12px 14px", flexDirection: "column", alignItems: "stretch", gap: 4 }}>
              <div style={{ display: "flex", justifyContent: "space-between", gap: 8, fontSize: 12 }}>
                <strong className="mono">{rule.name}</strong>
                <span style={{ color: "var(--m3-ok)", fontWeight: 700 }}>{rule.action}</span>
              </div>
              <div className="mono" style={{ fontSize: 11, color: "var(--m3-on-surface-variant)", wordBreak: "break-all" }}>
                {rule.program}
              </div>
            </div>
          ))}
        </div>
      )}
    </SheetShell>
  );
}

export function CoreLogsSheet({ overview, busy, fmtTime, onStart, onStop, onDownloadCore, onPatchSettings, onClose }) {
  return (
    <SheetShell title="内核、策略与运行日志" onClose={onClose}>
      <div className="fc-card tonal" style={{ padding: 16, gap: 10 }}>
        <div className="fc-card-title-row">
          <div>
            <div style={{ fontSize: 14, fontWeight: 700 }}>开源 Mihomo 独立内核</div>
            <div style={{ fontSize: 12, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>{overview.core.binarySource}</div>
          </div>
          <span className={`fc-badge sm ${overview.core.running ? "ok" : "err"}`}>
            {overview.core.running ? "运行中" : "已停止"}
          </span>
        </div>
        <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
          {overview.core.running ? (
            <button className="fc-btn danger sm" disabled={busy} onClick={onStop}><IconPlayerStopFilled size={13} /> 停止内核</button>
          ) : (
            <button className="fc-btn filled sm" disabled={busy} onClick={onStart}><IconPlayerPlayFilled size={13} /> 启动内核</button>
          )}
          <button className="fc-btn outlined sm" disabled={busy} onClick={onDownloadCore}>
            <IconCloudDownload size={14} stroke={1.9} /> 下载官方内核
          </button>
        </div>
      </div>

      <div style={{ display: "grid", gap: 12 }}>
        <div className="fc-row-item">
          <div>
            <div className="fc-row-label">出口 IP 心跳间隔</div>
            <div className="fc-row-sub">定期核验是否偏离锁定 IP</div>
          </div>
          <select
            className="m3-select"
            style={{ width: 124, padding: "6px 10px" }}
            value={overview.store.probeIntervalSecs}
            onChange={(e) => onPatchSettings({ probeIntervalSecs: Number(e.target.value) })}
          >
            <option value={10}>10 秒</option>
            <option value={15}>15 秒</option>
            <option value={30}>30 秒</option>
          </select>
        </div>

        <div className="fc-row-item">
          <div>
            <div className="fc-row-label">熔断自动恢复阈值</div>
            <div className="fc-row-sub">连续验对一致后自动解封</div>
          </div>
          <select
            className="m3-select"
            style={{ width: 124, padding: "6px 10px" }}
            value={overview.store.recoveryThreshold}
            onChange={(e) => onPatchSettings({ recoveryThreshold: Number(e.target.value) })}
          >
            <option value={2}>连续 2 次</option>
            <option value={3}>连续 3 次</option>
          </select>
        </div>
      </div>

      <div style={{ display: "grid", gap: 8 }}>
        <div style={{ fontSize: 14, fontWeight: 700 }}>近期审计日志</div>
        <div className="fc-list-group">
          {overview.gate.auditLogs.length === 0 && (
            <div style={{ padding: 14, fontSize: 13, color: "var(--m3-on-surface-variant)" }}>暂无日志</div>
          )}
          {overview.gate.auditLogs.slice(0, 20).map((ev) => (
            <div key={ev.id} className="fc-list-tile" style={{ padding: "10px 14px", alignItems: "flex-start" }}>
              <span
                className={`fc-dot ${ev.level === "ok" ? "ok" : ev.level === "err" ? "err" : ev.level === "warn" ? "warn" : "neutral"}`}
                style={{ marginTop: 6 }}
              />
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 13, lineHeight: 1.45 }}>{ev.message}</div>
                <div className="mono" style={{ fontSize: 11, color: "var(--m3-on-surface-variant)", marginTop: 2 }}>{fmtTime(ev.timestamp)}</div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </SheetShell>
  );
}

export function AddProfileMenuDialog({ vergeAvailable, onPick, onClose }) {
  return (
    <div className="m3-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="m3-dialog" style={{ maxWidth: 440, padding: "20px 0 12px" }}>
        <div style={{ padding: "0 22px 10px", display: "flex", alignItems: "center", justifyContent: "space-between" }}>
          <h2 style={{ margin: 0, fontSize: 18 }}>添加配置</h2>
          <button className="fc-icon-btn" onClick={onClose}><IconX size={18} stroke={1.8} /></button>
        </div>
        <div>
          <button className="fc-list-tile clickable" onClick={() => onPick("url-sub")}>
            <div className="fc-tile-left">
              <div className="fc-tile-icon"><IconLink size={20} stroke={1.8} /></div>
              <div>
                <div className="fc-tile-title">从 URL 导入订阅</div>
                <div className="fc-tile-sub">导入机场订阅链接（支持定时更新、直连/代理拉取与流量显示）</div>
              </div>
            </div>
          </button>
          <button className="fc-list-tile clickable" onClick={() => onPick("file-sub")}>
            <div className="fc-tile-left">
              <div className="fc-tile-icon"><IconFileUpload size={20} stroke={1.8} /></div>
              <div>
                <div className="fc-tile-title">从本地文件导入</div>
                <div className="fc-tile-sub">选择本地 .yaml / .yml / .txt Clash 配置文件</div>
              </div>
            </div>
          </button>
          <button className="fc-list-tile clickable" onClick={() => onPick("text-sub")}>
            <div className="fc-tile-left">
              <div className="fc-tile-icon"><IconClipboardText size={20} stroke={1.8} /></div>
              <div>
                <div className="fc-tile-title">从剪贴板 / 文本导入</div>
                <div className="fc-tile-sub">自动识别订阅 URL、Base64 或多行节点链接</div>
              </div>
            </div>
          </button>
          <button className="fc-list-tile clickable" onClick={() => onPick("exit-node")}>
            <div className="fc-tile-left">
              <div className="fc-tile-icon"><IconShieldCheck size={20} stroke={1.8} /></div>
              <div>
                <div className="fc-tile-title">添加第二跳 · 静态出口（LinkStatic）</div>
                <div className="fc-tile-sub">SOCKS5/HTTP 表单或粘贴 IP:Port:User:Pass</div>
              </div>
            </div>
          </button>
          <button className="fc-list-tile clickable" onClick={() => onPick("relay-node")}>
            <div className="fc-tile-left">
              <div className="fc-tile-icon"><IconPlus size={20} stroke={1.9} /></div>
              <div>
                <div className="fc-tile-title">添加第一跳 · 自建中转节点</div>
                <div className="fc-tile-sub">粘贴 vless / ss / trojan / hysteria2 单节点</div>
              </div>
            </div>
          </button>
          {vergeAvailable && (
            <button className="fc-list-tile clickable" onClick={() => onPick("verge")}>
              <div className="fc-tile-left">
                <div className="fc-tile-icon"><IconWorld size={20} stroke={1.8} /></div>
                <div>
                  <div className="fc-tile-title" style={{ color: "var(--m3-primary)" }}>从本机 Clash Verge 一键只读导入</div>
                  <div className="fc-tile-sub">自动迁移订阅、流量信息与静态出口，不改原文件</div>
                </div>
              </div>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
