import { useState } from "react";
import { IconClipboardText, IconEye, IconEyeOff, IconFileUpload, IconWorld, IconX } from "@tabler/icons-react";

export function SubscriptionModal({ hop: initialHop, initial, initialMode = "url", busy, onClose, onSubmit }) {
  const isEdit = Boolean(initial?.id);
  const [hop, setHop] = useState(initialHop || "relay");
  const [mode, setMode] = useState(isEdit ? (initial?.sourceKind === "file" ? "file" : initial?.sourceKind === "text" ? "text" : "url") : initialMode);
  const [name, setName] = useState(initial?.name || "");
  const [url, setUrl] = useState("");
  const [showUrl, setShowUrl] = useState(false);
  const [rawContent, setRawContent] = useState("");
  const [fileName, setFileName] = useState("");
  const [autoUpdateHours, setAutoUpdateHours] = useState(
    typeof initial?.autoUpdateHours === "number" ? initial.autoUpdateHours : 24,
  );
  const [useProxy, setUseProxy] = useState(Boolean(initial?.useProxy));
  const [userAgent, setUserAgent] = useState(initial?.userAgent || "");
  const [showAdvanced, setShowAdvanced] = useState(Boolean(initial?.userAgent));
  const [error, setError] = useState("");

  async function pasteFromClipboard(target) {
    try {
      const txt = (await navigator.clipboard.readText()).trim();
      if (!txt) {
        setError("剪贴板为空");
        return;
      }
      setError("");
      if (target === "url") {
        setUrl(txt);
        if (!name.trim()) {
          try {
            const u = new URL(txt);
            setName(u.hostname);
          } catch { /* ignore */ }
        }
      } else {
        setRawContent(txt);
        if (/^https?:\/\/\S+$/i.test(txt)) {
          setUrl(txt);
          setMode("url");
          if (!name.trim()) {
            try { setName(new URL(txt).hostname); } catch { /* ignore */ }
          }
        }
      }
    } catch {
      setError("无法读取剪贴板，请直接 Ctrl+V 粘贴");
    }
  }

  function handleFileChange(e) {
    const file = e.target.files?.[0];
    if (!file) return;
    if (file.size > 8 * 1024 * 1024) {
      setError("文件过大（最大 8MB）");
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      setRawContent(String(reader.result || ""));
      setFileName(file.name);
      if (!name.trim()) {
        setName(file.name.replace(/\.(yaml|yml|txt|conf)$/i, ""));
      }
      setError("");
    };
    reader.onerror = () => setError("读取本地文件失败");
    reader.readAsText(file);
  }

  async function handleSubmit(e) {
    e.preventDefault();
    const finalName = name.trim() || (hop === "relay" ? "机场中转订阅" : "出口订阅");
    let finalUrl = url.trim();
    let finalRaw = rawContent.trim();
    let finalSourceKind = mode;

    // Smart auto-detection: if user pasted a single http(s) URL in text tab, treat as URL subscription
    if (mode === "text" && /^https?:\/\/\S+$/i.test(finalRaw)) {
      finalUrl = finalRaw;
      finalRaw = "";
      finalSourceKind = "url";
    }

    if (finalSourceKind === "url") {
      if (!isEdit && !finalUrl) {
        setError("请填写 http:// 或 https:// 订阅链接");
        return;
      }
    } else if (!isEdit && !finalRaw) {
      setError(finalSourceKind === "file" ? "请选择本地 .yaml / .yml / .txt 配置文件" : "请粘贴节点链接、Base64 或 Clash YAML 内容");
      return;
    }

    setError("");
    try {
      await onSubmit({
        id: initial?.id || null,
        hop,
        name: finalName,
        url: finalSourceKind === "url" ? finalUrl : "",
        rawContent: finalSourceKind === "url" ? "" : finalRaw,
        sourceKind: finalSourceKind,
        autoUpdateHours: finalSourceKind === "url" ? Number(autoUpdateHours) : 0,
        useProxy: Boolean(useProxy),
        userAgent: userAgent.trim() || null,
      });
      onClose();
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="m3-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget && !busy) onClose(); }}>
      <form className="m3-dialog" style={{ maxWidth: 500 }} onSubmit={handleSubmit}>
        <div className="m3-card-head">
          <div>
            <div className="m3-eyebrow">{hop === "relay" ? "第一跳 · 中转订阅池" : "第二跳 · 出口订阅池"}</div>
            <h2>{isEdit ? "编辑订阅配置" : "导入配置 / 订阅"}</h2>
          </div>
          <button type="button" className="m3-icon-btn" onClick={onClose} disabled={busy}><IconX size={18} stroke={1.8} /></button>
        </div>

        {!isEdit && (
          <div className="m3-segmented" style={{ gridTemplateColumns: "1fr 1fr 1fr" }}>
            <button type="button" className={mode === "url" ? "active" : ""} onClick={() => setMode("url")}>URL 订阅</button>
            <button type="button" className={mode === "file" ? "active" : ""} onClick={() => setMode("file")}>本地文件</button>
            <button type="button" className={mode === "text" ? "active" : ""} onClick={() => setMode("text")}>剪贴板 / 文本</button>
          </div>
        )}

        <div style={{ display: "grid", gridTemplateColumns: isEdit ? "1fr" : "1fr 144px", gap: 10 }}>
          <label className="m3-field">
            <span>配置名称</span>
            <input
              className="m3-input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder={hop === "relay" ? "例如：良心云主力订阅" : "例如：静态出口订阅"}
            />
          </label>
          {!isEdit && (
            <label className="m3-field">
              <span>所属层级</span>
              <select className="m3-select" value={hop} onChange={(e) => setHop(e.target.value)}>
                <option value="relay">第一跳 · 中转</option>
                <option value="exit">第二跳 · 出口</option>
              </select>
            </label>
          )}
        </div>

        {mode === "url" && (
          <>
            <label className="m3-field">
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
                <span>订阅链接（Clash YAML / Base64 / 节点列表）</span>
                <button
                  type="button"
                  style={{ fontSize: 12, fontWeight: 600, color: "var(--m3-primary)", display: "inline-flex", alignItems: "center", gap: 4 }}
                  onClick={() => pasteFromClipboard("url")}
                >
                  <IconClipboardText size={14} stroke={1.85} /> 粘贴剪贴板
                </button>
              </div>
              <div style={{ position: "relative", display: "flex", alignItems: "center" }}>
                <input
                  className="m3-input m3-mono"
                  style={{ paddingRight: 38 }}
                  type={showUrl ? "text" : "password"}
                  autoComplete="off"
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                  placeholder={isEdit ? "留空保持原加密链接，填入则替换为新链接" : "https://..."}
                />
                <button
                  type="button"
                  className="fc-icon-btn"
                  style={{ position: "absolute", right: 4, width: 30, height: 30 }}
                  onClick={() => setShowUrl((v) => !v)}
                  title={showUrl ? "隐藏链接" : "显示链接"}
                >
                  {showUrl ? <IconEyeOff size={16} stroke={1.85} /> : <IconEye size={16} stroke={1.85} />}
                </button>
              </div>
            </label>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              <label className="m3-field">
                <span>自动更新间隔</span>
                <select className="m3-select" value={autoUpdateHours} onChange={(e) => setAutoUpdateHours(Number(e.target.value))}>
                  <option value={0}>仅手动更新</option>
                  <option value={6}>每 6 小时</option>
                  <option value={12}>每 12 小时</option>
                  <option value={24}>每 24 小时（推荐）</option>
                  <option value={72}>每 3 天</option>
                </select>
              </label>

              <label className="m3-field">
                <span>拉取网络模式</span>
                <select className="m3-select" value={useProxy ? "proxy" : "direct"} onChange={(e) => setUseProxy(e.target.value === "proxy")}>
                  <option value="direct">直连优先（失败自动走代理）</option>
                  <option value="proxy">走代理优先（失败自动直连）</option>
                </select>
              </label>
            </div>

            <div>
              <button
                type="button"
                style={{ fontSize: 12, fontWeight: 600, color: "var(--m3-on-surface-variant)" }}
                onClick={() => setShowAdvanced((v) => !v)}
              >
                {showAdvanced ? "▾ 收起高级选项（User-Agent）" : "▸ 高级选项（自定义 User-Agent）"}
              </button>
              {showAdvanced && (
                <label className="m3-field" style={{ marginTop: 8 }}>
                  <span>自定义 User-Agent（留空默认 FlClash / Clash Verge 兼容头）</span>
                  <input
                    className="m3-input m3-mono"
                    value={userAgent}
                    onChange={(e) => setUserAgent(e.target.value)}
                    placeholder="FlClash/0.8.80 clash-verge/v2.2.3 mihomo/1.19"
                  />
                </label>
              )}
            </div>
          </>
        )}

        {mode === "file" && (
          <label className="fc-file-drop">
            <input type="file" accept=".yaml,.yml,.txt,.conf" onChange={handleFileChange} style={{ display: "none" }} />
            <IconFileUpload size={26} stroke={1.75} style={{ color: "var(--m3-primary)" }} />
            <div style={{ fontWeight: 600, fontSize: 14 }}>
              {fileName ? `已选择：${fileName}` : "点击选择本地 Clash YAML / 节点列表文件"}
            </div>
            <div style={{ fontSize: 12, color: "var(--m3-on-surface-variant)" }}>
              支持 .yaml / .yml / .txt（自动过滤剩余流量/到期提示节点并 DPAPI 加密）
            </div>
          </label>
        )}

        {mode === "text" && (
          <label className="m3-field">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
              <span>粘贴订阅链接、Clash YAML、Base64 或多行节点链接</span>
              <button
                type="button"
                style={{ fontSize: 12, fontWeight: 600, color: "var(--m3-primary)", display: "inline-flex", alignItems: "center", gap: 4 }}
                onClick={() => pasteFromClipboard("text")}
              >
                <IconClipboardText size={14} stroke={1.85} /> 读取剪贴板
              </button>
            </div>
            <textarea
              className="m3-textarea"
              rows={5}
              value={rawContent}
              onChange={(e) => setRawContent(e.target.value)}
              placeholder={"可直接粘贴：\n1. https://... 机场订阅链接\n2. proxies: 开头的 Clash YAML\n3. 多行 vless:// / vmess:// / trojan:// / ss:// / hy2:// 节点"}
            />
          </label>
        )}

        <p className="m3-muted" style={{ display: "flex", alignItems: "center", gap: 6 }}>
          <IconWorld size={14} stroke={1.85} />
          <span>所有订阅链接与节点凭证均使用当前 Windows 账户 DPAPI 加密保存，不落明文日志。</span>
        </p>
        {error && <div className="m3-pill err" style={{ height: "auto", padding: "8px 12px", borderRadius: 12 }}>{error}</div>}

        <div className="m3-dialog-footer">
          <button type="button" className="m3-btn outlined" onClick={onClose} disabled={busy}>取消</button>
          <button type="submit" className="m3-btn filled" disabled={busy}>
            {busy ? "拉取解析中..." : isEdit ? "保存设置" : mode === "url" ? "拉取并导入" : "解析并导入"}
          </button>
        </div>
      </form>
    </div>
  );
}

export function CustomProxyModal({ hop, initial, busy, onClose, onSubmit }) {
  const [mode, setMode] = useState("form"); // "form" | "raw"
  const [name, setName] = useState(initial?.name || (hop === "exit" ? "LinkStatic 东京" : "自建中转节点"));
  const [protocol, setProtocol] = useState(initial?.protocol === "http" ? "http" : "socks5");
  const [server, setServer] = useState("");
  const [port, setPort] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [rawConfig, setRawConfig] = useState("");
  const [error, setError] = useState("");

  const isEdit = Boolean(initial?.sourceId && initial?.sourceKind === "custom");
  const hopTitle = hop === "exit" ? "第二跳 · 静态 ISP / 落地节点（如 LinkStatic）" : "第一跳 · 自建中转节点";

  async function handleSubmit(e) {
    e.preventDefault();
    if (!name.trim()) { setError("请填写节点名称"); return; }
    setError("");
    try {
      await onSubmit({
        id: isEdit ? initial.sourceId : null,
        hop,
        name: name.trim(),
        rawConfig: mode === "raw" ? rawConfig.trim() : "",
        protocol,
        server: mode === "form" ? server.trim() : "",
        port: mode === "form" && port ? Number(port) : null,
        username: mode === "form" ? username.trim() : "",
        password: mode === "form" ? password : "",
      });
      onClose();
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="m3-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget && !busy) onClose(); }}>
      <form className="m3-dialog" onSubmit={handleSubmit}>
        <div className="m3-card-head">
          <div>
            <div className="m3-eyebrow ok">{hopTitle}</div>
            <h2>{isEdit ? "编辑自定义节点" : "添加静态出口 / 自定义节点"}</h2>
          </div>
          <button type="button" className="m3-icon-btn" onClick={onClose} disabled={busy}><IconX size={18} stroke={1.8} /></button>
        </div>

        <div className="m3-segmented" style={{ gridTemplateColumns: "1fr 1fr" }}>
          <button type="button" className={mode === "form" ? "active" : ""} onClick={() => setMode("form")}>SOCKS5 / HTTP 表单</button>
          <button type="button" className={mode === "raw" ? "active" : ""} onClick={() => setMode("raw")}>粘贴 IP:Port:User:Pass / 链接 / YAML</button>
        </div>

        <label className="m3-field">
          <span>节点显示名称（带地区名如「东京 / 日本 / 美国」可自动显示国旗）</span>
          <input className="m3-input" value={name} onChange={(e) => setName(e.target.value)} placeholder="例如：LinkStatic 东京" />
        </label>

        {mode === "form" ? (
          <>
            <div style={{ display: "grid", gridTemplateColumns: "110px 1fr 100px", gap: 8 }}>
              <label className="m3-field">
                <span>协议</span>
                <select className="m3-select" value={protocol} onChange={(e) => setProtocol(e.target.value)}>
                  <option value="socks5">SOCKS5</option>
                  <option value="http">HTTP</option>
                </select>
              </label>
              <label className="m3-field">
                <span>服务器 IP / 域名</span>
                <input className="m3-input m3-mono" value={server} onChange={(e) => setServer(e.target.value)} placeholder={isEdit ? "留空保持原配置" : "例如 203.0.113.10"} />
              </label>
              <label className="m3-field">
                <span>端口</span>
                <input className="m3-input m3-mono" type="number" min="1" max="65535" value={port} onChange={(e) => setPort(e.target.value)} placeholder="10808" />
              </label>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              <label className="m3-field">
                <span>用户名</span>
                <input className="m3-input m3-mono" autoComplete="off" value={username} onChange={(e) => setUsername(e.target.value)} placeholder={isEdit ? "留空保持原用户名" : "LinkStatic 提取用户名"} />
              </label>
              <label className="m3-field">
                <span>密码</span>
                <input className="m3-input m3-mono" type="password" autoComplete="off" value={password} onChange={(e) => setPassword(e.target.value)} placeholder={isEdit ? "留空保持原密码" : "LinkStatic 提取密码"} />
              </label>
            </div>
          </>
        ) : (
          <label className="m3-field">
            <span>粘贴 LinkStatic 的 IP:Port:Username:Password、socks5:// / vless:// / ss:// / trojan:// 链接或单节点 YAML</span>
            <textarea
              className="m3-textarea"
              rows={4}
              value={rawConfig}
              onChange={(e) => setRawConfig(e.target.value)}
              placeholder={"203.0.113.10:10808:username:password\n或 socks5://user:pass@203.0.113.10:10808"}
            />
          </label>
        )}

        <p className="m3-muted">所有服务器凭证仅经 Windows DPAPI 加密存储在本地，界面与日志绝不回显明文密码。</p>
        {error && <div className="m3-pill err" style={{ height: "auto", padding: "8px 12px", borderRadius: 12 }}>{error}</div>}

        <div className="m3-dialog-footer">
          <button type="button" className="m3-btn outlined" onClick={onClose} disabled={busy}>取消</button>
          <button type="submit" className="m3-btn filled" disabled={busy}>{busy ? "保存中..." : "保存节点"}</button>
        </div>
      </form>
    </div>
  );
}

export function CagedAppModal({ initial, defaultKind = "custom", busy, onClose, onSubmit }) {
  const [name, setName] = useState(initial?.name || "");
  const [exePath, setExePath] = useState(initial?.exePath || "");
  const [injectChromiumFlags, setInjectChromiumFlags] = useState(initial?.injectChromiumFlags ?? true);
  const [lang, setLang] = useState(initial?.lang || "en-US");
  const [timezone, setTimezone] = useState(initial?.timezone || "Asia/Tokyo");
  const [error, setError] = useState("");

  async function handleSubmit(e) {
    e.preventDefault();
    if (!name.trim()) { setError("请填写程序名称"); return; }
    if (["custom", "ai_custom"].includes(initial?.kind || defaultKind) && !exePath.trim()) { setError("请填写 .exe 可执行文件路径"); return; }
    setError("");
    try {
      await onSubmit({
        id: initial?.id || "",
        name: name.trim(),
        kind: initial?.kind || defaultKind,
        exePath: exePath.trim(),
        injectChromiumFlags,
        lang: lang.trim() || "en-US",
        timezone: timezone.trim() || "Asia/Tokyo",
      });
      onClose();
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="m3-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget && !busy) onClose(); }}>
      <form className="m3-dialog" onSubmit={handleSubmit}>
        <div className="m3-card-head">
          <div>
            <div className="m3-eyebrow">Net Cage 受保护软件</div>
            <h2>{initial?.id ? "编辑入笼程序" : "添加软件到 Net Cage"}</h2>
          </div>
          <button type="button" className="m3-icon-btn" onClick={onClose} disabled={busy}><IconX size={18} stroke={1.8} /></button>
        </div>

        <label className="m3-field">
          <span>显示名称</span>
          <input className="m3-input" value={name} onChange={(e) => setName(e.target.value)} placeholder="例如：Cursor IDE / Claude Code" />
        </label>

        <label className="m3-field">
          <span>可执行文件路径 (.exe，支持 %LOCALAPPDATA% 等环境变量)</span>
          <input className="m3-input m3-mono" value={exePath} onChange={(e) => setExePath(e.target.value)} placeholder="%LOCALAPPDATA%\Programs\cursor\Cursor.exe" />
        </label>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <label className="m3-field">
            <span>注入语言 (--lang)</span>
            <input className="m3-input m3-mono" value={lang} onChange={(e) => setLang(e.target.value)} placeholder="en-US / ja" />
          </label>
          <label className="m3-field">
            <span>注入时区 (TZ)</span>
            <input className="m3-input m3-mono" value={timezone} onChange={(e) => setTimezone(e.target.value)} placeholder="Asia/Tokyo" />
          </label>
        </div>

        <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, cursor: "pointer" }}>
          <input type="checkbox" checked={injectChromiumFlags} onChange={(e) => setInjectChromiumFlags(e.target.checked)} />
          <span>启动时注入 Chromium/Electron 防泄露参数（禁 WebRTC / QUIC / 本地 DNS）</span>
        </label>

        <p className="m3-muted">保存后从 HopWay 打开程序，即可在此次启动时使用门卫代理。</p>
        {error && <div className="m3-pill err" style={{ height: "auto", padding: "8px 12px", borderRadius: 12 }}>{error}</div>}

        <div className="m3-dialog-footer">
          <button type="button" className="m3-btn outlined" onClick={onClose} disabled={busy}>取消</button>
          <button type="submit" className="m3-btn filled" disabled={busy}>{busy ? "保存中..." : "保存软件"}</button>
        </div>
      </form>
    </div>
  );
}
