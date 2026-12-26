<div align="center">

<a href="https://github.com/zhanshuoliang/HopWay">
  <img src="app/public/hopway-icon.png" alt="HopWay Logo" width="76" />
</a>

<h1>HopWay（跳径）</h1>

<p>
  <strong>把 AI 与关键业务的出口流量，锁死在你的静态住宅 ISP 上。</strong>
</p>

<p>
  <a href="https://github.com/zhanshuoliang/HopWay/stargazers"><img src="https://img.shields.io/github/stars/zhanshuoliang/HopWay?style=flat-square&logo=github&label=Stars&color=2ee59d" alt="GitHub stars" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/actions/workflows/build-macos.yml"><img src="https://img.shields.io/github/actions/workflow/status/zhanshuoliang/HopWay/build-macos.yml?style=flat-square&logo=apple&label=macOS%20CI" alt="macOS arm64 CI" /></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=windows11&logoColor=white" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/macOS-arm64-24292F?style=flat-square&logo=apple&logoColor=white" alt="macOS arm64" />
  <img src="https://img.shields.io/badge/Android-8%E2%80%9317%20arm64-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android 8-17 arm64" />
  <img src="https://img.shields.io/badge/Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React%2019-1e293b?style=flat-square&logo=rust&logoColor=white" alt="Tauri 2, Rust, React 19" />
</p>

<p>
  开源跨平台双跳代理与 <b>Fail-Closed AI 护航客户端</b>：<b>第一跳中转机场 → 第二跳静态 ISP 出口</b>。<br />
  内置 Mihomo 内核、Rust 熔断门卫、出口链路感知自动换线、WebRTC/IPv6 防泄露与 Android 独立分应用 VPN。<br />
  不读、不改任何 Clash Verge 文件，开箱即可跨 Windows / macOS / Android 完整替代。
</p>

<p>
  <a href="#核心特性">核心特性</a> ·
  <a href="#平台能力矩阵">平台矩阵</a> ·
  <a href="#架构与工作流">架构原理</a> ·
  <a href="#快速构建">快速构建</a> ·
  <a href="#安全模型">安全模型</a> ·
  <a href="#常见问题">常见问题</a>
</p>

</div>

---

## 核心特性

<table>
<tr>
<td width="50%" valign="top">

### 双跳自由编排 & 动态点阵雷达
- **第一跳中转池**：多订阅导入（Clash YAML / Base64 / 分享链接）、定时自动更新、流量 `userinfo` 余量展示、收藏优先与一键并发测速热切。
- **第二跳静态出口**：支持 SOCKS5 / HTTP 表单、`IP:Port:User:Pass` 一键粘贴、常见协议链接与单节点 YAML。
- **零嵌套双跳地图（v4.18）**：点阵世界地图实时呈现 `本机 → Hop 1 → Hop 2` 抛物线跃迁动画与 Mihomo 实时上下行镜像波形，支持午夜翡翠 / 极光紫翠 / 钛金冰蓝与浅色主题。

</td>
<td width="50%" valign="top">

### Fail-Closed Net Cage 门卫
- **漂移即熔断**：独立 Rust 看门狗持续经门卫探活静态出口 IP；一旦发生 IP 漂移**立即熔断**，同时将内核 `HopWay-Static` 切为 `REJECT` 并调用 `DELETE /connections` 切断存量连接。
- **抗抖动防误杀**：单次探测超时仅告警，经 2 秒快速复核连续 2 次超时才触发熔断；自动解熔需连续 2 次探回锁定静态 IP。
- **内核零退化**：内核崩溃、配置缺失或未锁定状态一律阻断，绝不偷偷回退直连暴露真实国内 IP。

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Android 独立 APK（`arm64-v8a`）
- **原生双栈 TUN**：基于 `android.net.VpnService`（兼容 Android 8–17 及 Android 14+ `specialUse` 前台常驻通知），直交 `tunFd` 给随包内置的 `libmihomo.so`。
- **AI 专属护航（默认）**：仅接管你勾选的官方 AI App（`Claude`、`ChatGPT`、`Gemini`、`Perplexity` 等），微信 / 支付宝 / 银行 / 摄像头完全不经过 VPN。
- **全局智能分流**：一键切换全局模式，离线内置 `geosite-cn` / `geoip-cn` MRS 规则集，国内直连、AI 域名仍锁死静态出口。

</td>
<td width="50%" valign="top">

### AI Cage 零泄露 & 跨设备便携种子
- **桌面 AI 安全发射**：一键安全启动 Claude Desktop（含 MSIX 降权兼容）、Antigravity、Codex、Devin、Orca 与纯净检测浏览器，注入隔离代理与东京/目标时区语言。
- **WebRTC & IPv6 防漏**：规则最顶层强制 `REJECT` STUN UDP（`3478/3479/5349/19302-19309`）与 `::/0` IPv6 流量，避免浏览器或原生应用泄漏国内 UDP/IPv6。
- **跨设备 `HWP1` 加密种子**：支持导出加密 `hopway-seed.dat`，在 Windows / macOS / Android 上首次启动自动导入并按本机独立密钥重新加密。

</td>
</tr>
</table>

<details>
<summary><b>查看其他开箱即用细节（双通道解耦 / 自动换线刷新 / 矢量状态托盘 / 离线便携）</b></summary>

- **双通道解耦**：日常 `:7897` 基于 MRS Geodata + 华为开发者/AGC/向日葵/局域网直连白名单，与 Net Cage `:17899 → :17891` 的 `IN-PORT` 强制静态出口互不干扰。
- **核心 AI 域名防封号锁死**：配置静态出口后，`claude.ai`、`anthropic.com`、`chatgpt.com`、`openai.com`、`gemini.google.com`、`ip.net.coffee` 等域名在规则层强制锁定 `HopWay-Static`（禁 UDP/QUIC）。
- **出口链路感知换线 & 断连自动刷新**：中转测速绿但出口段被静态 ISP 静默丢包时，自动按 `★收藏 → ✔历史成功 → 其余` 轮换；池耗尽且开启自动刷新时，直连拉取最新订阅并并发测速切入最低延迟节点（10 分钟冷却防刷）。
- **多状态高清矢量托盘**：超采样 SDF 实时渲染 6 种状态配色（绿放行 / 绿+蓝标 TUN / 橙黄校验 / 红熔断 / 蓝仅日常 / 灰+红点停止）与实时链路悬停提示。
- **桌面置顶悬浮组件**：支持边缘磁吸（顶/左/右/浮窗），实时展示当前出口 IP、双跳链路与 AI 快捷入口。
- **离线便携初始化**：支持随包附带 `core/mihomo.exe`（或 Android `libmihomo.so`）与 `geodata/*.mrs`，新设备无须联网访问 GitHub 即可完成初始化。

</details>

---

## 平台能力矩阵

| 能力 | Windows 10 / 11 | macOS (`arm64`) | Android (`arm64-v8a`) |
|---|:---:|:---:|:---:|
| 双跳链路（中转机场 → 静态 ISP） | ✅ | ✅ | ✅ |
| Fail-Closed 门卫 + 出口漂移瞬断 | ✅ | ✅ | ✅（内核 `REJECT` + 断连） |
| 虚拟网卡全局接管（TUN / `VpnService`） | ✅（提权 TUN） | ✅（TUN） | ✅（原生 `VpnService`） |
| 分应用 AI 隔离护航 | ✅（AI Cage 启动器） | ✅（AI Cage 启动器） | ✅（`AI 专属护航`） |
| WebRTC STUN & IPv6 防泄露 | ✅ | ✅ | ✅ |
| 实时流量遥测 & 双跳地图波形 | ✅ | ✅ | ✅ |
| `HWP1` 跨设备加密配置种子 | ✅（DPAPI 重加密） | ✅（Keychain 重加密） | ✅（本机密钥重加密） |
| 托盘图标 / 桌面磁吸悬浮窗 | ✅ | ✅ | 前台常驻状态栏通知 |

---

## 架构与工作流

### 1. 双通道解耦与 Fail-Closed 数据流

```mermaid
flowchart LR
    A["日常应用 / 系统代理"] --> P1[":7897 日常混合端口"]
    P1 -->|MRS 国内 / 局域网| DIRECT["直连 DIRECT"]
    P1 -->|海外流量 fallback| DAILY["HopWay-Daily (Static → Relay)"]

    B["AI Cage / 锁定域名 / Android AI App"] --> GATE[":17899 Rust Fail-Closed 门卫"]
    GATE -->|校验通过| UP[":17891 IN-PORT 锁定"]
    GATE -.->|漂移 / 连续超时| CUT["REJECT + 切断存量连接"]
    UP --> STATIC["HopWay-Static"]
    STATIC -->|dialer-proxy| HOP1["Hop 1 · 机场中转池"]
    HOP1 --> HOP2["Hop 2 · 静态住宅 ISP 出口"]
    HOP2 --> TARGET["Claude / ChatGPT / Codex / Antigravity"]
```

### 2. 出口链路感知换线 & 断连自愈状态机

```mermaid
flowchart TD
    WD["看门狗探活（正常 15s / 熔断期 3s）"] --> CHECK{"实际出口 IP == 锁定静态 IP ?"}
    CHECK -->|一致 2/2| OPEN["出口锁定 · 放行中"]
    CHECK -->|IP 漂移| TRIP["立即熔断 · 切断连接"]
    CHECK -->|探测超时| RETRY{"2s 快速复核仍超时?"}
    RETRY -->|否| OPEN
    RETRY -->|是 · 连续 2 次| TRIP
    TRIP --> STAGE1["阶段 1：热切中转（★收藏 → ✔历史成功 → 其余）"]
    STAGE1 -->|池耗尽且开启自动刷新| STAGE2["阶段 2：直连刷新订阅（10m 冷却）→ 全量测速切入最优"]
    STAGE1 --> WD
    STAGE2 --> WD
```

### 核心本地端口

| 端口 | 用途 |
|---:|---|
| `7897` | 日常混合代理端口（Windows / macOS 系统代理指向此处） |
| `17891` | Net Cage 上游端口，`IN-PORT` 规则 100% 强制走静态出口 |
| `17899` | Rust Fail-Closed 门卫代理（熔断即阻断并切断活跃隧道） |
| `19097` | 内置 Mihomo REST 控制器（热切中转、并发测速、实时速率与连接遥测） |

---

## 快速构建

### 桌面端（Windows / macOS）

环境要求：Node.js 20+、Rust stable（Windows 需 WebView2 + MSVC 构建工具）。

```powershell
git clone https://github.com/zhanshuoliang/HopWay.git
Set-Location HopWay/app
npm install
npm run build
npm run test:sites
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri -- build --no-bundle
```

产物位于 `app/src-tauri/target/release/hopway.exe`（macOS CI 见 `.github/workflows/build-macos.yml`）。

> [!IMPORTANT]
> 绕过 Tauri CLI 直接运行 `cargo build --release` 时，**必须**附加 `--features tauri/custom-protocol`，否则前端静态资源不会嵌入二进制，启动后会尝试连接 `localhost:1420`。

### Android 独立 APK（`arm64-v8a`）

环境要求：Android SDK（API 35/36）、NDK 28+、JDK 17+、Rust `aarch64-linux-android` target，并将官方 `mihomo-android-arm64-v8` 放置为 `app/src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a/libmihomo.so`。

```powershell
rustup target add aarch64-linux-android
npx --prefix app tauri android init --ci
npx --prefix app tauri android build --apk --target aarch64 --ci
```

随后使用 Android Build Tools 的 `zipalign -p -f 4` 与 `apksigner sign` 对齐签名即可直接安装。

> [!TIP]
> 在国产 Android ROM（HyperOS / MagicOS / ColorOS / HarmonyOS）上长期挂机护航时，建议在系统「应用启动管理 / 耗电管理」中为 **HopWay** 关闭省电优化并允许后台活动，避免切出应用后被系统回收。

---

## 安全模型

- **Fail-Closed 强熔断**：探测失败、IP 漂移、内核异常一律切断，绝不放行直连；超时防抖仅用于容忍单次网络抖动，对 IP 漂移零容忍。
- **降级不泄底**：日常通道降级止步于第一跳中转池，绝不把真实国内 IP 暴露给海外站点。
- **零侵入隔离**：不读取、不修改 Clash Verge 或其他代理软件的任何文件；配置、内核、规则集、日志均独立存放于 HopWay 数据目录。
- **凭据加密存储**：订阅地址与出口凭据在 Windows 使用 DPAPI、macOS 使用 Keychain、Android 使用本机随机密钥加密落盘（`hopway-v2.dat`），界面与日志全程脱敏。
- **来源 IP 过滤认知**：静态住宅 ISP 普遍静默丢弃大陆及部分机房来源 IP——中转延迟绿不代表出口可达，HopWay 所有自动换线决策均以**第二跳真实出口探活**为准。

---

## 常见问题

<details>
<summary><b>1. 启动桌面端后提示 localhost 拒绝连接？</b></summary>

直接使用 `cargo build --release` 时遗漏了 `--features tauri/custom-protocol`，导致前端资源未打包进可执行文件。请使用 `npm run tauri -- build --no-bundle` 或补全该 feature 重新编译。
</details>

<details>
<summary><b>2. 中转测速全绿，但出口探测超时或频繁熔断？</b></summary>

静态 ISP 出口通常对部分机场机房网段有来源 IP 过滤，会导致第二跳静默丢包。开启「中转故障自动转移」与「断连自动刷新订阅」后，HopWay 会自动轮换可用中转并优先记忆历史成功节点；若你手动固定中转，HopWay 只会熔断告警而不会擅自改动你的选择。
</details>

<details>
<summary><b>3. 如何在多台电脑或 Android 手机间一键同步配置？</b></summary>

使用便携配置种子功能导出 `HWP1` 认证加密的 `hopway-seed.dat`，拷贝到新设备或在客户端导入即可。导入后会自动使用目标设备的本机密钥重新加密保存，避免跨机 DPAPI 无法解密的问题。
</details>

<details>
<summary><b>4. 界面预览与视觉参考</b></summary>

仓库内保留了桌面端早期视觉基准图供参考：
- [主窗口紧凑参考](app/design-reference-compact.png)
- [展开卡片与地球参考](app/design-reference.png)

v4.18 起已全面演进为**零嵌套黑曜石双跳点阵地图 + 底部单层三联控制台**，桌面端与 Android 竖屏共用一套响应式架构。
</details>

---

## 项目结构

```text
HopWay/
├── app/
│   ├── src/                        # React 19 + Vite 6 前端（ObsidianDashboard / App / Modals / SideSheets）
│   └── src-tauri/
│       ├── src/                    # Rust 后端（lib · mihomo_core · gatekeeper · android_bridge · store · launcher · firewall · sysproxy · tray_icon · logger · node_uri）
│       ├── capabilities/           # Desktop 与 Mobile 权限边界（default.json / mobile.json）
│       ├── tauri.conf.json         # 通用配置
│       └── tauri.android.conf.json # Android 单窗口与版本覆盖配置
├── .github/workflows/              # macOS arm64 自动构建流水线
└── toolkit/                        # 历史 Clash Verge 时代 PowerShell 运维脚本（保留兼容）
```

---

<div align="center">
  <sub>HopWay · 中转可达，出口锁定 · Fail-Closed by Design</sub>
</div>
