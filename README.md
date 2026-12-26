<div align="center">

<a href="https://github.com/zhanshuoliang/HopWay">
  <img src="app/public/hopway-icon.png" alt="HopWay" width="84" />
</a>

<h1>HopWay</h1>

<p>
  <strong>Lock your AI & critical traffic to a static residential ISP — Fail-Closed by design.</strong>
</p>

<p>
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p>
  <a href="https://github.com/zhanshuoliang/HopWay/releases/latest"><img src="https://img.shields.io/github/v/release/zhanshuoliang/HopWay?style=flat-square&color=10B981&label=Release" alt="Latest Release" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/stargazers"><img src="https://img.shields.io/github/stars/zhanshuoliang/HopWay?style=flat-square&logo=github&color=10B981" alt="GitHub Stars" /></a>
  <a href="https://github.com/zhanshuoliang/HopWay/actions/workflows/build-macos.yml"><img src="https://img.shields.io/github/actions/workflow/status/zhanshuoliang/HopWay/build-macos.yml?style=flat-square&logo=apple&label=macOS" alt="macOS CI" /></a>
  <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Android-1E293B?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%C2%B7%20Rust%20%C2%B7%20React-0F172A?style=flat-square&logo=rust&logoColor=white" alt="Tauri 2 Rust React" />
</p>

<p>
  <a href="#download"><strong>Download</strong></a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="docs/DEVELOPMENT.md">Build & FAQ</a> ·
  <a href="https://github.com/zhanshuoliang/HopWay/releases/latest">Changelog</a>
</p>

<br />

<img src="docs/assets/hopway-hero.png" alt="HopWay Desktop and Android Two-Hop Dashboard" width="920" />

</div>

---

## Why HopWay?

Most proxy clients route AI tools through shared datacenter nodes — triggering sudden risk flags, CAPTCHAs, or account bans when nodes rotate or drop. **HopWay** chains a fast **Hop 1 relay pool** into your dedicated **Hop 2 static residential ISP**, guarded by an embedded Rust watchdog that cuts traffic the instant your exit IP drifts.

- **Two-Hop Static Exit** — Chain any Clash/Base64 subscription relay pool into a SOCKS5/HTTP static residential ISP with exit-aware auto-failover.
- **Fail-Closed AI Guard** — Instant circuit-breaker on IP drift or core failure; blocks WebRTC STUN & IPv6 leaks so your real IP is never exposed.
- **Desktop & Android Native** — One unified dark-obsidian two-hop radar UI across Windows, macOS, and Android (`VpnService` per-app AI guard).
- **Zero-Touch Operations** — Built-in Mihomo core, encrypted cross-device config seed (`HWP1`), and SHA-256 verified one-click OTA updates.

---

## Download

Grab the latest release from [GitHub Releases](https://github.com/zhanshuoliang/HopWay/releases/latest):

| Platform | Architecture | Package | Download |
|---|---|---|---|
| **Windows** | `x86_64` (Win 10 / 11) | Portable `.exe` | [HopWay-Win64.exe](https://github.com/zhanshuoliang/HopWay/releases/latest/download/HopWay-Win64.exe) |
| **Android** | `arm64-v8a` (Android 8–17) | Standalone `.apk` | [HopWay-Android-arm64.apk](https://github.com/zhanshuoliang/HopWay/releases/latest/download/HopWay-Android-arm64.apk) |
| **macOS** | `arm64` (Apple Silicon) | CI Build / `.dmg` | [Releases & CI](https://github.com/zhanshuoliang/HopWay/releases/latest) |

---

## Documentation

- [**Architecture & Security Model**](docs/ARCHITECTURE.md) — Dual-channel data flow, Fail-Closed state machine, port allocation, and anti-leak rules.
- [**Development, Building & FAQ**](docs/DEVELOPMENT.md) — Desktop & Android NDK build steps, OTA manifest format, and troubleshooting.

---

## Quick Build

```powershell
git clone https://github.com/zhanshuoliang/HopWay.git
cd HopWay/app && npm install
npm run tauri -- build --no-bundle
```

For Android APK compilation and signing steps, see [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

---

## Credits

Powered by [Mihomo (Clash.Meta)](https://github.com/MetaCubeX/mihomo) and [Tauri 2](https://v2.tauri.app/).

<div align="center">
  <sub>HopWay · Relay Fast, Exit Locked · Fail-Closed by Design</sub>
</div>
