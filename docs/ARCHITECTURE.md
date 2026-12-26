# HopWay Architecture & Security Model

> [← Back to README](../README.md) · [简体中文 README](../README.zh-CN.md) · [Development Guide](DEVELOPMENT.md)

HopWay separates **daily web traffic** from **Fail-Closed AI & critical traffic**, ensuring that sensitive services always exit through your locked static residential ISP — and fail closed rather than leaking your real IP if anything breaks.

---

## Dual-Channel Data Flow

```mermaid
flowchart LR
    A["Daily Apps / System Proxy"] --> P1[":7897 Daily Mixed Port"]
    P1 -->|MRS CN / LAN| DIRECT["DIRECT"]
    P1 -->|Meta / Social Split| RELAY_ONLY["HopWay-Relay (Anti-429)"]
    P1 -->|Overseas Fallback| DAILY["HopWay-Daily (Static -> Relay)"]

    B["AI Cage / Locked AI Domains / Android AI Apps"] --> GATE[":17899 Rust Fail-Closed Gatekeeper"]
    GATE -->|IP Verified| UP[":17891 IN-PORT Lock"]
    GATE -.->|IP Drift / Consecutive Timeout| CUT["REJECT + Close Active Connections"]
    UP --> STATIC["HopWay-Static"]
    STATIC -->|dialer-proxy| HOP1["Hop 1 · Relay Pool"]
    HOP1 --> HOP2["Hop 2 · Static Residential ISP"]
    HOP2 --> TARGET["Claude / ChatGPT / Codex / Antigravity"]
```

---

## Exit-Aware Failover & Auto-Healing

Commercial static residential ISPs frequently apply source-IP filtering against datacenter relay subnets. A low ping to Hop 1 does not guarantee Hop 2 is reachable. HopWay makes all failover decisions based on **end-to-end Hop 2 exit verification**:

```mermaid
flowchart TD
    WD["Watchdog Probe (15s healthy / 3s tripped)"] --> CHECK{"Observed Exit IP == Locked Static IP?"}
    CHECK -->|Match 2/2| OPEN["Exit Locked · Passing"]
    CHECK -->|IP Drift| TRIP["Trip Immediately · Cut Connections"]
    CHECK -->|Timeout| RETRY{"2s Fast Re-check Still Timed Out?"}
    RETRY -->|No| OPEN
    RETRY -->|Yes · 2/2 Consecutive| TRIP
    TRIP --> STAGE1["Stage 1: Hot-swap Relay (Favorites -> Previously Working -> Rest)"]
    STAGE1 -->|Pool Exhausted + Auto-Refresh Enabled| STAGE2["Stage 2: Direct Subscription Refresh (10m cooldown) -> Test & Switch"]
    STAGE1 --> WD
    STAGE2 --> WD
```

---

## Core Local Ports

| Port | Purpose |
|---:|---|
| `7897` | Daily mixed HTTP/SOCKS5 proxy (Windows / macOS system proxy target) |
| `17891` | Net Cage upstream port (`IN-PORT` rule forces 100% traffic through `HopWay-Static`) |
| `17899` | Rust Fail-Closed Gatekeeper proxy (blocks new connections and drops active tunnels when tripped) |
| `19097` | Embedded Mihomo REST controller (hot-swap, concurrent delay test, live traffic & connection telemetry) |

---

## Platform Capability Matrix

| Capability | Windows 10 / 11 | macOS (`arm64`) | Android (`arm64-v8a`) |
|---|:---:|:---:|:---:|
| Two-hop routing (Relay -> Static ISP) | ✅ | ✅ | ✅ |
| Fail-Closed Gatekeeper + Instant Drift Cutoff | ✅ | ✅ | ✅ (Core `REJECT` + drop) |
| Virtual NIC Takeover (TUN / `VpnService`) | ✅ (Elevated TUN) | ✅ (TUN) | ✅ (Native `VpnService`) |
| Per-App AI Isolation | ✅ (AI Cage Launcher) | ✅ (AI Cage Launcher) | ✅ (AI-Only VPN Mode) |
| WebRTC STUN & IPv6 Leak Prevention | ✅ | ✅ | ✅ |
| Real-time Traffic Telemetry & Two-Hop Map | ✅ | ✅ | ✅ |
| `HWP1` Cross-Device Encrypted Seed | ✅ (DPAPI) | ✅ (Keychain) | ✅ (Local Key) |
| Auto OTA Updates (SHA-256 Verified) | ✅ | ✅ | ✅ (`FileProvider` APK) |

---

## Security & Isolation Principles

- **Fail-Closed by Default**: Probe failure, IP drift, or core crash immediately trips the gatekeeper, sets `HopWay-Static` to `REJECT`, and calls `DELETE /connections` on Mihomo. Zero silent fallback to `DIRECT`.
- **Zero-Tolerance on Drift, Anti-Jitter on Timeouts**: Any IP mismatch trips instantly; transient timeouts require 2 consecutive failures (with a 2s fast re-check) to avoid false positives, and recovery requires 2 consecutive verified probes.
- **WebRTC & IPv6 Anti-Leak**: Top-priority rules reject STUN UDP (`3478`, `3479`, `5349`, `19302-19309`) and `::/0` IPv6 traffic so native apps and browsers cannot leak domestic UDP/IPv6 addresses.
- **Non-Intrusive Isolation**: Never reads or modifies Clash Verge or other proxy clients. All configs, cores, rulesets, and logs live strictly inside HopWay's own data directory.
- **Encrypted Credential Storage**: Subscription URLs and static exit credentials are encrypted at rest (`hopway-v2.dat`) using Windows DPAPI, macOS Keychain, or Android local keys, and redacted across UI and logs.
- **Social / Meta Split Routing**: In `Rule` mode, Meta domains (`instagram.com`, `threads.net`, `facebook.com`, etc.) route via `HopWay-Relay` to avoid commercial ISP subnet `HTTP 429` rate limits while keeping all AI domains strictly locked on `HopWay-Static`.

---

## Project Structure

```text
HopWay/
├── app/
│   ├── src/                        # React 19 + Vite 6 frontend (ObsidianDashboard, App, Modals, SideSheets)
│   └── src-tauri/
│       ├── src/                    # Rust backend (lib, mihomo_core, gatekeeper, updater, android_bridge, store, launcher, sysproxy, tray_icon, logger, node_uri)
│       ├── capabilities/           # Desktop & Mobile Tauri permission boundaries
│       ├── tauri.conf.json         # Shared Tauri 2 config
│       └── tauri.android.conf.json # Android single-window & version overrides
├── docs/                           # Architecture, development guides & visual assets
├── .github/workflows/              # macOS CI & manual release workflows
└── toolkit/                        # Legacy PowerShell helper scripts
```
