# HopWay（跳径）v2 — 独立 Mihomo 内核 + Net Cage

基于 **Tauri 2 + Rust + React 19 + Material Design 3** 的 Windows 独立代理客户端，专为「**中转机场（可随时热切/自动故障转移） → 静态 ISP 出口（如 LinkStatic）**」与 **AI Cage（按次启动的静态出口代理）** 设计，可完整替代 Clash Verge。

---

## 核心能力

### 1. 独立托管开源 Mihomo 内核（零侵入 Clash Verge）
- 所有运行配置、内核与 Geodata 均位于 HopWay 独立数据目录，**不读取、不修改任何 Clash Verge 文件**。
- 支持界面内一键下载官方开源 `mihomo.exe` 及最新 **MRS Geodata 规则集**（`geosite-private` / `geosite-cn` / `geoip-cn`），并自动运行 `mihomo -t` 校验后再启用。

### 2. 两跳均可自由编辑与更换（DPAPI 本机加密）
- **第一跳（中转池 `HopWay-Relay`）**：支持添加/编辑/刷新/删除多个 VPN 订阅（Clash YAML / Base64 / 分享链接列表）及自建中转节点；支持地区筛选、延迟测速、**一键热切中转节点（不重载内核、不改出口 IP）**，以及**中转故障自动转移（Fallback 优先池）**。
- **第二跳（静态出口 `HopWay-Static`）**：支持添加/编辑/删除多个静态出口（SOCKS5/HTTP 表单、快捷粘贴 `IP:Port:Username:Password`、`socks5://` / `vless://` / `ss://` / `trojan://` / `hysteria2://` 链接、单节点 YAML，或导入第二跳出口订阅）。
- 所有订阅链接与账号密码均使用当前 Windows 账户 DPAPI 加密存储，界面与日志绝不回显明文。

### 3. AI Cage 和门卫代理

- 从 AI Cage 打开 Antigravity、Claude Desktop、Codex、Devin 或自定义客户端时，HopWay 为新进程指定门卫代理，并为支持的客户端设置 Chromium 参数。已经打开的桌面客户端需要先保存工作并正常退出，以便新进程继承代理设置。
- 门卫默认监听 `127.0.0.1:17899`，转发到静态出口上游 `17891`。探测失败或出口与固定 IP 不符时，会切断经过门卫的连接。直接从系统打开应用时，使用应用和系统原有的网络设置。
- 旧版用户可以在 AI Cage 页点击「还原旧规则」清理四款内置客户端的历史拦截规则。单独的「进程保护」页允许为自定义程序选择常驻防火墙规则。

### 4. 双通道解耦（不影响中国网站正常访问）
- **日常上网通道（`:7897`）**：支持一键开关 Windows 系统代理，基于 MRS Geodata 自动国内直连（淘宝/微信/银行/局域网零损耗直连）与自定义规则；退出 HopWay 时自动恢复系统代理状态。
- **Net Cage 通道（`:17899 → :17891`）**：通过最高优先级 `IN-PORT` 规则 100% 强制锁定静态出口，彻底隔离日常模式切换。

---

## 构建说明

```powershell
Set-Location app
npm run build
npm run test:sites
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

构建产物位于 `app/src-tauri/target/release/hopway.exe`。
