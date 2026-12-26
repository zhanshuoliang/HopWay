<div align="center">

<a href="https://github.com/zhanshuoliang/HopWay">
  <img src="app/public/hopway-icon.png" alt="HopWay" width="84" />
</a>

<h1>HopWay（跳径）</h1>

<p>
  <strong>把 AI 与关键业务的出口流量，锁死在你的静态住宅 ISP 上 —— 天生 Fail-Closed。</strong>
</p>

<p>
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p>
  <a href="https://github.com/zhanshuoliang/HopWay/releases/latest"><img src="https://img.shields.io/github/v/release/zhanshuoliang/HopWay?style=flat-square&color=10B981&label=Release" alt="Latest Release" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/stargazers"><img src="https://img.shields.io/github/stars/zhanshuoliang/HopWay?style=flat-square&logo=github&color=10B981" alt="GitHub Stars" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/actions/workflows/build-macos.yml"><img src="https://img.shields.io/github/actions/workflow/status/zhanshuoliang/HopWay/build-macos.yml?style=flat-square&logo=apple&label=macOS" alt="macOS CI" /></a>
  <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Android-1E293B?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-0F172A?style=flat-square&logo=rust&logoColor=white" alt="Tauri 2 Rust React" />
</p>

<p>
  <a href="#立即下载"><strong>立即下载</strong></a> ·
  <a href="docs/ARCHITECTURE.md">架构原理</a> ·
  <a href="docs/DEVELOPMENT.md">构建与 FAQ</a> ·
  <a href="https://github.com/zhanshuoliang/HopWay/releases/latest">更新日志</a>
</p>

<br />

<img src="docs/assets/hopway-hero.png" alt="HopWay 桌面端与 Android 双跳雷达界面预览" width="920" />

</div>

---

## 为什么用 HopWay？

普通代理客户端经常在公共机房节点间切换，极易触发 Claude / ChatGPT / Codex 等服务的风控验证甚至封号。**HopWay** 将高速**第一跳中转池**与你的**第二跳静态住宅 ISP 出口**编排在一起，并由内置 Rust 门卫实时护航——出口 IP 一旦漂移立刻熔断，绝不偷偷直连泄底。

- **双跳静态出口** — 任意 Clash / Base64 机场订阅直连静态 SOCKS5 / HTTP 出口，支持出口链路感知自动换线与断连刷新。
- **Fail-Closed 熔断护航** — 出口漂移或内核异常瞬间断连；底层屏蔽 WebRTC STUN 与 IPv6 泄露，绝不暴露真实国内 IP。
- **全平台原生体验** — Windows / macOS 桌面端与 Android 原生 `VpnService`（分应用 AI 专属护航）共用同一套零嵌套双跳地图界面。
- **开箱即用与自动升级** — 内置 Mihomo 内核、零侵入不改其他代理软件、支持 `HWP1` 跨设备加密配置种子与 SHA-256 校验一键 OTA 更新。

---

## 立即下载

前往 [GitHub Releases](https://github.com/zhanshuoliang/HopWay/releases/latest) 获取最新版：

| 平台 | 架构 / 系统要求 | 安装包 | 下载链接 |
|---|---|---|---|
| **Windows** | `x86_64`（Win 10 / 11） | 单文件绿色版 `.exe` | [HopWay-Win64.exe](https://github.com/zhanshuoliang/HopWay/releases/latest/download/HopWay-Win64.exe) |
| **Android** | `arm64-v8a`（Android 8–17） | 独立安装包 `.apk` | [HopWay-Android-arm64.apk](https://github.com/zhanshuoliang/HopWay/releases/latest/download/HopWay-Android-arm64.apk) |
| **macOS** | `arm64`（Apple Silicon） | CI 构建 / `.dmg` | [Releases & CI](https://github.com/zhanshuoliang/HopWay/releases/latest) |

---

## 技术文档

- [**架构原理与安全模型**](docs/ARCHITECTURE.md) — 双通道数据流、Fail-Closed 熔断状态机、端口分配与防泄露策略。
- [**开发构建与常见问题**](docs/DEVELOPMENT.md) — Windows / macOS / Android NDK 编译签名指南、OTA 清单格式与 FAQ。

---

## 快速构建

```powershell
git clone https://github.com/zhanshuoliang/HopWay.git
cd HopWay/app && npm install
npm run tauri -- build --no-bundle
```

Android APK 编译与签名步骤请查阅 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。

---

## 致谢

底层核心与框架基于 [Mihomo (Clash.Meta)](https://github.com/MetaCubeX/mihomo) 与 [Tauri 2](https://v2.tauri.app/) 构建。

<div align="center">
  <sub>HopWay · 中转可达，出口锁定 · Fail-Closed by Design</sub>
</div>
