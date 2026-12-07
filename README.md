<h1 align="center">
  <a href="https://github.com/zhanshuoliang/HopWay"><img src="app/public/hopway-icon.png" alt="HopWay" width="64" valign="middle" /></a> HopWay（跳径）
</h1>

<p align="center">
  <a href="https://github.com/zhanshuoliang/HopWay/stargazers"><img src="https://img.shields.io/github/stars/zhanshuoliang/HopWay?style=flat&label=%E2%98%85&color=08C" alt="GitHub stars" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/actions/workflows/build-macos.yml"><img src="https://github.com/zhanshuoliang/HopWay/actions/workflows/build-macos.yml/badge.svg" alt="macOS arm64 build" /></a>
  <img src="https://img.shields.io/badge/Windows%2010%20%7C%2011-4493F8?style=flat-square" alt="Supported platform: Windows 10 / 11" />
  <img src="https://img.shields.io/badge/macOS%20arm64%20(CI)-6e7681?style=flat-square" alt="macOS arm64 via CI build" />
  <img src="https://img.shields.io/badge/Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React%2019-2b2d42?style=flat-square" alt="Tauri 2, Rust, React 19" />
</p>

<h2 align="center">把流量锁死在你的静态 ISP 出口上。</h2>

<p align="center">
  开源独立代理客户端。<b>中转机场 → 静态 ISP 出口</b>两跳链路：内置 Mihomo 内核、Fail-Closed 门卫、
  出口链路中断时自动换线。不读、不改任何 Clash Verge 文件，可完整替代它。
</p>

<p align="center">
  <img src="app/design-reference-compact.png" alt="HopWay 主窗口链路概览与桌面出口 IP 组件（设计基准图）" width="960" />
  <br /><sub>界面设计基准：主窗口链路概览 + 桌面出口 IP 组件</sub>
</p>

---

## 功能一览

<table>
<tr>
<td width="50%" valign="middle">

### 两跳链路，两跳自由编辑

中转池支持多订阅导入（Clash YAML / Base64 / 分享链接）、定时自动刷新与流量 userinfo；静态出口支持 SOCKS5/HTTP 表单、`IP:Port:User:Pass` 粘贴、五种分享链接与单节点 YAML。凭证与订阅链接以 Windows DPAPI 加密落盘，界面与日志绝不回显明文。

</td>
<td width="50%">
  <img src="app/design-reference-compact.png" alt="链路概览：本机 → 中继 → 静态出口 → 出口 IP（设计基准图）" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Fail-Closed Net Cage 门卫

独立门卫代理强制锁定出口 IP：漂移**立即熔断**并切断活跃连接；探测超时经 2 秒快速复核、**连续 2 次**才熔断（单次抖动只告警）；恢复需连续 2 次探回锁定 IP。内核崩溃、配置缺失一律切断而非放行直连，另附安全熔断演练按钮。

</td>
<td width="50%">

```text
看门狗 ──每 15s（熔断期 3s）──▶ 门卫 → 上游 → 静态出口
   │
   ├─ IP 漂移 ─────────────▶ 立即熔断 + 切断连接
   ├─ 超时 → 2s 复核 → 再超时 ▶ 熔断 + 切断连接
   └─ 连续 2 次探回锁定 IP ──▶ 自动解熔
```

</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 出口链路感知换线 & 断连自动刷新测速

中转自身测速全绿、出口段却被静态 ISP 来源过滤静默丢包？开启「中转故障自动转移」后，链路中断熔断会自动轮换中转：收藏优先 → 历史真实承载流量节点 → 其余；若连续换线仍无法连通（如机场批量更换节点 IP/端口），开启「**断连自动刷新订阅并测速优选**」后将自动直连拉取最新订阅、并发测速全部节点并切入最低延迟可用线路（10 分钟冷却防刷）。**手动固定且关闭自动刷新时绝不改写你所选的节点。**

</td>
<td width="50%">

```text
熔断(链路中断)
 ├─ 阶段 1（秒级热切）: ★收藏 → ✔历史成功 → 其余
 └─ 阶段 2（连续失败 / 池耗尽 & 自动刷新开启）:
      └─▶ 直连刷新订阅(10m冷却) → 全量并发测速
            └─▶ 切入最低延迟可达节点 → 复检 2/2 解熔
```

</td>
</tr>
<tr>
<td width="50%" valign="middle">

### 桌面组件与 AI Cage

置顶桌面组件在小胶囊与展开卡片间切换，实时显示链路与出口 IP。从 AI Cage 启动 Antigravity / Claude Desktop / Codex / Devin / Orca 或自定义客户端时，为进程及子进程注入门卫代理与防泄露参数；开 TUN 时原生 CLI 也在内核层锁定静态出口（禁 UDP，国内裸 IP 与国内 SSH 优先直连）。

</td>
<td width="50%">
  <img src="app/design-reference.png" alt="展开桌面卡片：运行状态、VPN 节点、出口 IP 与地球视图（设计基准图）" width="100%" />
</td>
</tr>
</table>

**同样开箱即用：**

- **双通道解耦**：日常 `:7897` 基于 MRS Geodata + 华为开发者/AGC/向日葵直连白名单（淘宝/微信/银行/局域网/鸿蒙开发零损耗），与 Net Cage `:17899 → :17891` 的 `IN-PORT` 强制出口互不干扰。
- **核心 AI 域名防封号锁死**：配置静态出口后，`claude.ai`、`anthropic.com`、`chatgpt.com`、`openai.com`、`gemini.google.com`、`ip.net.coffee` 等域名在规则层强制锁定 `HopWay-Static`（禁 UDP/QUIC），防止日常普通浏览器或外部 CLI 因瞬时降级误落香港第一跳机房 IP。
- **日常安全降级**：有中转池时 `Static → Relay` 降级（15s 主动预热复检，**不退化到 DIRECT 暴露真实国内 IP**）；直连订阅域名自动白名单防 TUN 死锁，仅中转池为空时 `Static → DIRECT` 兜底。
- **多状态高清矢量托盘图标**：超采样 SDF 实时渲染 6 种状态配色（绿放行 / 绿+蓝标 TUN / 橙黄校验 / 红熔断 / 蓝仅日常 / 灰+红点停止）与实时链路悬停提示。
- **离线便携即拷即用**：支持随程序目录附带 `core/mihomo.exe` 与 `geodata/*.mrs` 首次启动自动导入，新电脑无需联网访问 GitHub 即可离线完成初始化。
- **一键热切中转**：经 Mihomo REST API 换线，不重载内核、不改出口 IP；流式实时测速、地区筛选、收藏优先池。
- **TUN 与系统代理**：可选 TUN 虚拟网卡；系统代理一键开关，退出时自动恢复原状态。
- **进程保护**：自定义程序可选独立门卫通道与常驻防火墙规则；旧版拦截规则一键还原。
- **macOS arm64 CI**：`.github/workflows/build-macos.yml` 自动构建 Apple Silicon 包。
- **历史工具兼容**：`toolkit/` 保留 Clash Verge 时代只读体检/同步脚本，桌面端已不依赖。

---

## 快速开始

要求：Windows 10/11（WebView2）、Node.js 20+、Rust stable。

```powershell
git clone https://github.com/zhanshuoliang/HopWay.git
Set-Location HopWay/app
npm install
npm run build
npm run test:sites
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri -- build --no-bundle
```

产物：`app/src-tauri/target/release/hopway.exe`。首次启动后在「订阅」页导入中转订阅、在「静态出口」页添加出口节点，门卫校验通过即放行。

> **构建陷阱**：绕过 tauri CLI 直接 `cargo build --release` 时**必须**加 `--features tauri/custom-protocol`，否则前端不嵌入、窗口访问开发地址 `localhost:1420` 而拒绝连接。

## 工作原理

```text
应用 / 系统代理 ─▶ :7897 日常通道 ─┬─ 国内直连（MRS Geodata）
                                  └─ HopWay-Daily(fallback): Static → Relay（池空时 → DIRECT 兜底）
AI Cage / 锁定流量 ─▶ :17899 门卫 ─▶ :17891 上游 ─▶ HopWay-Static ─▶ 中转(dialer-proxy) ─▶ 静态出口 ─▶ 目标
看门狗 ─▶ 经门卫探测出口 IP ─▶ 漂移/连续超时 = 熔断切断；连续匹配 = 解熔
```

| 端口 | 角色 |
|---|---|
| `7897` | 日常混合端口（系统代理指向此处） |
| `17891` | Net Cage 上游，`IN-PORT` 规则 100% 锁定静态出口 |
| `17899` | Fail-Closed 门卫代理（Rust 实现，熔断即切断） |
| `19097` | Mihomo 控制器（热切/测速/状态读取） |

## 安全模型

- **Fail-Closed**：探测失败、IP 漂移、内核崩溃一律切断，绝不放行直连；超时防抖只针对"不可达"，不放宽漂移判定。
- **降级不泄底**：日常降级止步于中转池，绝不把真实国内 IP 暴露给目标站点。
- **零侵入**：不读取、不修改 Clash Verge 的任何文件；运行配置、内核、Geodata 全在 HopWay 独立数据目录。
- **凭证保护**：订阅链接与账号密码 DPAPI 加密（`hopway-v2.dat`）；日志与 UI 脱敏。
- **来源过滤认知**：静态 ISP 普遍静默丢弃大陆及部分机房来源 IP——中转腿健康不代表出口腿健康，换线决策以**出口探测**为准。

## 常见问题

<details>
<summary><b>启动后窗口报 localhost 拒绝连接？</b></summary>

裸 `cargo build --release` 未加 `--features tauri/custom-protocol`，前端资源没有嵌入。用 `npm run tauri -- build --no-bundle` 或补上该 feature 重新编译。
</details>

<details>
<summary><b>开着 TUN 导入订阅一直"拉取解析中"？</b></summary>

v4.3 之前日常组是 select，中转池为空时拉取流量被黑洞。v4.3 起日常组 fallback 自动降级（池空时 DIRECT 兜底），TUN 开启亦可导入；请升级到 v4.3+。
</details>

<details>
<summary><b>中转测速全绿但出口探测超时、频繁熔断？</b></summary>

静态 ISP 的来源 IP 过滤在丢出口段的包。开启自动转移后 v4.3+ 会轮换中转寻找被接受的出口段，并优先重试历史成功线路；v4.4 起单次超时不再立即熔断。手动固定中转时 HopWay 只熔断告警、不擅自改你的选择。
</details>

## 项目结构

```text
app/src-tauri/src/   mihomo_core · gatekeeper · firewall · launcher · sysproxy · store · migrate · logger · node_uri · tray_icon
app/src/             React 19 界面（侧边栏多页 + 桌面组件）
app/design-reference*.png   经确认的视觉基准图
toolkit/             Clash Verge 时代 PowerShell 工具（历史资产）
.github/workflows/   macOS arm64 构建
```

## 开发

- 测试：`cargo test --manifest-path app/src-tauri/Cargo.toml`（Fail-Closed 状态机、降级与换线行为用例）、`npm run test:sites`。
- 工程与设计约定见 [app/AGENTS.md](app/AGENTS.md)；历史交接与验收记录在根目录文档（IP 均为 203.0.113.x 文档占位段）。
- 欢迎 Issue / PR：复现请附 `logs/hopway.log` 脱敏片段与版本号。

<p align="center">
  <sub> HopWay · 中转可达，出口锁定 · </sub>
</p>