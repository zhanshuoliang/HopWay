# HopWay v2 Engineering & Design Guidelines

## Architecture Direction (v2: Independent Mihomo + Net Cage)
- HopWay is an independent Windows desktop proxy client built on **Tauri 2 + Rust + React 19 + Material Design 3**, directly managing an isolated open-source **Mihomo (Clash.Meta)** kernel in `app_data_dir()` without reading or modifying Clash Verge configuration files.
- **Dual-Channel Isolation**:
  - **Daily Channel (`:7897`)**: Optional Windows system proxy toggle (`sysproxy.rs`) with MRS/Geodata China direct routing (`private` + `geosite-cn` + `geoip-cn`). Restores prior system proxy state cleanly on app exit.
  - **Net Cage Channel (`:17899` Gatekeeper → `:17891` Mihomo Strict Static)**: Fail-closed Rust proxy (`gatekeeper.rs`) enforcing exact egress IP pinning, instant active-tunnel kill on IP drift/timeout/core exit, and debounced auto-recovery (`recovery_threshold` consecutive matches).
- **Both Hops Editable**: Hop 1 (Relay pool: multiple subscriptions + custom nodes, hot-swappable via Mihomo REST API with optional `fallback` auto-failover) and Hop 2 (Static exit pool: custom SOCKS5/HTTP/share-link/YAML nodes + optional exit subscriptions) are stored exclusively in Windows DPAPI-encrypted `hopway-v2.dat`. Credentials and subscription URLs are never echoed to the UI or written to logs.
- **AI Cage** launches clients with a process-scoped Gatekeeper proxy and preserves loopback IPC. The Gatekeeper enforces its exit policy on the connections it forwards. OS firewall rules are an opt-in feature for custom entries on the separate Process Protection page. The AI Cage upgrade action removes legacy rules owned by its four built-in clients.

## Design System
- Follow **Material Design 3 (Material You)** tonal surface elevation, left Navigation Drawer + Extended FAB, Segmented Buttons, Filter/Assist Chips, M3 Switch, Snackbar feedback, and both Dark and Light themes.
- Maintain a synchronized M3 floating desktop widget (`?view=widget`) toggling between a compact pill (`344 × 56`) and an expanded card (`540 × 210`).
- Keep `.openai/hosting.json`, `worker/index.js`, `scripts/prepare-sites-build.mjs`, and `tests/sites-worker.test.mjs` intact (`npm run build && npm run test:sites`).
