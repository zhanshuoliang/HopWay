# HopWay（跳径）v4.4 — 独立 Mihomo 内核 + Net Cage Fail-Closed 门卫

基于 **Tauri 2 + Rust + React 19** 的 Windows 独立代理客户端（附 macOS arm64 构建工作流），专为「**中转机场（热切 / 出口链路感知自动换线） → 静态 ISP 出口（如 LinkStatic）**」两跳链路设计，可完整替代 Clash Verge。所有运行配置、内核与 Geodata 均在 HopWay 独立数据目录，**不读取、不修改任何 Clash Verge 文件**。

---

## 核心能力

### 1. 独立内核与双通道解耦

- 内置托管开源 Mihomo：日常混合端口 `:7897`、Net Cage 上游 `:17891`、门卫代理 `:17899`、控制器 `:19097`；可选 TUN 虚拟网卡与 Windows 系统代理一键开关，退出时自动恢复原系统代理。
- **日常通道（`:7897`）**：基于 MRS Geodata（`geosite-cn` / `geoip-cn` 等）国内直连，自定义规则不影响出口锁定。
- **Net Cage 通道（`:17899 → :17891`）**：最高优先级 `IN-PORT` 规则 100% 强制静态出口，与日常模式彻底隔离；Fail-Closed，绝不放行直连。

### 2. 两跳自由编辑（DPAPI 本机加密）

- **第一跳中转池**：多订阅导入（Clash YAML / Base64 / 分享链接）、自动定时刷新与流量 userinfo 展示、地区筛选、延迟测速、一键热切（不重载内核、不改出口 IP）。
- **第二跳静态出口**：SOCKS5/HTTP 表单、`IP:Port:Username:Password` 快捷粘贴、`socks5://` / `vless://` / `ss://` / `trojan://` / `hysteria2://` 链接、单节点 YAML 或出口订阅。
- 订阅链接与账号密码以当前 Windows 账户 DPAPI 加密存储（`hopway-v2.dat`），界面与日志绝不回显明文。

### 3. Net Cage 门卫与看门狗（Fail-Closed）

- 看门狗每 15 秒经「门卫 → 上游 → 静态出口」探测出口 IP（熔断 / 复检期间 3 秒）。
- **出口 IP 漂移：立即熔断**并切断活跃连接；**探测超时：连续 2 次才熔断**（v4.4 起，单次网络抖动只告警不切断）。
- 恢复需连续 2 次探回锁定 IP（自动恢复防抖）；另提供安全熔断演练按钮。

### 4. 出口链路感知自动换线（v4.3+）

- 因「链路中断」熔断时自动轮换中转：顺序＝收藏优先池 → **历史成功节点（v4.4 起持久化，最近 8 条）** → 其余节点；失败节点冷却 10 分钟，25 秒防抖。
- 换线后写入保存配置并立即复检；存活中转记为 last-good，冷启动直接使用，避免重扫已知死路。
- 解决「中转自身健康检查全绿、但出口段被静态 ISP 来源过滤静默丢包」导致的链路卡死。

### 5. 日常通道自动降级（v4.3+）

- `HopWay-Daily` 为 fallback 组（Static → Relay → DIRECT，60 秒健康检查）：订阅删空或出口全挂时日常上网与订阅拉取不再黑洞，TUN 开启时亦可正常导入订阅。
- 降级只作用于日常通道；Net Cage 的 `IN-PORT` 锁定不变，Fail-Closed 语义不受影响。

### 6. AI Cage 与进程保护

- 从 AI Cage 启动 Antigravity / Claude Desktop / Codex / Devin 或自定义客户端时，为新进程注入门卫代理（支持的客户端附加 Chromium 参数）；已打开的客户端需先正常退出再经 Cage 启动。
- 「进程保护」页可为自定义程序配置常驻防火墙规则；旧版用户可一键还原历史拦截规则。

---

## 构建说明

```powershell
Set-Location app
npm install
npm run build
npm run test:sites
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

产物位于 `app/src-tauri/target/release/hopway.exe`。

> **注意**：若绕过 tauri CLI 直接 `cargo build --release`，必须加 `--features tauri/custom-protocol`，否则前端资源不嵌入、窗口会访问开发地址（`localhost:1420`）而拒绝连接。

仓库 `dist/`（已 gitignore）按 `HopWay-NetCage-vX.Y.exe` 惯例存放历史发布包；`.github/workflows/build-macos.yml` 提供 macOS arm64 构建。

## 目录与历史资产

- `app/`：Tauri + React 客户端与 Rust 后端（`mihomo_core` / `gatekeeper` / `firewall` / `launcher` / `sysproxy` / `store` / `migrate` / `logger` / `node_uri`）。
- `toolkit/`：Clash Verge 时代的 PowerShell 只读体检 / 配置同步工具，桌面端现已不依赖它。
- `app/design-reference*.png`：经确认的视觉基准图；其余过程截图已清理。
- 根目录交接 / 验收文档为历史记录，其中 IP 均为文档占位段（203.0.113.x），不含真实凭证。

## 安全边界

不读写 Clash Verge 任何文件；凭证 DPAPI 加密、日志脱敏；Net Cage Fail-Closed 在任何探测失败 / 漂移 / 内核崩溃下切断而非放行直连。