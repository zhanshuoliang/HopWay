# Development, Building & FAQ

> [← Back to README](../README.md) · [简体中文 README](../README.zh-CN.md) · [Architecture](ARCHITECTURE.md)

---

## Building from Source

### Desktop (Windows / macOS)

**Prerequisites**: Node.js 20+, Rust stable (Windows requires WebView2 + MSVC Build Tools).

```powershell
git clone https://github.com/zhanshuoliang/HopWay.git
cd HopWay/app
npm install
npm run build
npm run test:sites
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri -- build --no-bundle
```

The Windows binary is generated at `app/src-tauri/target/release/hopway.exe`. For macOS `arm64`, see `.github/workflows/build-macos.yml`.

> [!IMPORTANT]
> If you invoke `cargo build --release` directly without the Tauri CLI, you **must** pass `--features tauri/custom-protocol`. Otherwise frontend assets will not be embedded into the binary and the app will attempt to connect to `localhost:1420`.

---

### Android APK (`arm64-v8a`)

**Prerequisites**: Android SDK (API 35/36), NDK 28+, JDK 17+, Rust `aarch64-linux-android` target, and the official `mihomo-android-arm64-v8` binary placed at:

```text
app/src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a/libmihomo.so
```

Build commands:

```powershell
rustup target add aarch64-linux-android
npx --prefix app tauri android init --ci
npx --prefix app tauri android build --apk --target aarch64 --ci
```

Align and sign the APK using Android Build Tools (`zipalign -p -f 4` and `apksigner sign`) before installation.

> [!TIP]
> On OEM Android ROMs (HyperOS / MagicOS / ColorOS / HarmonyOS), disable battery optimization and enable background activity for **HopWay** so the system does not kill the foreground `VpnService`.

---

## OTA Update Manifest (`latest.json`)

HopWay checks `https://github.com/zhanshuoliang/HopWay/releases/latest/download/latest.json` (preferring local proxy `:7897` with direct fallback) and verifies downloaded installers against SHA-256 before applying updates:

- **Windows**: Downloads `HopWay-Win64.exe`, verifies SHA-256, replaces executable via detached script, and relaunches.
- **macOS**: Downloads `HopWay-macOS-arm64.dmg`, verifies SHA-256, and opens the DMG installer.
- **Android**: Downloads `HopWay-Android-arm64.apk` into app cache, verifies SHA-256, and invokes the system package installer via `FileProvider`.

---

## FAQ

<details>
<summary><b>1. Desktop shows "localhost refused to connect" on startup?</b></summary>

`cargo build --release` was invoked without `--features tauri/custom-protocol`, so frontend assets were not embedded. Rebuild using `npm run tauri -- build --no-bundle` or pass `--features tauri/custom-protocol`.
</details>

<details>
<summary><b>2. Relay latency tests are green, but static exit probes time out?</b></summary>

Many static residential ISPs silently drop packets from specific datacenter relay subnets. Enable **Auto Relay Failover** and **Auto-Refresh Subscription on Disconnect** in Settings; HopWay will automatically rotate through relays (prioritizing favorites and previously working nodes) based on actual Hop 2 reachability.
</details>

<details>
<summary><b>3. How do I sync my setup across Windows, macOS, and Android?</b></summary>

Export an encrypted `HWP1` portable seed (`hopway-seed.dat`) from Settings and import it on your target device. Upon import, HopWay immediately re-encrypts the credentials with the target device's local key (DPAPI / Keychain / Android local key).
</details>

<details>
<summary><b>4. Offline portable initialization?</b></summary>

Bundle `core/mihomo.exe` (or `libmihomo.so` on Android) and `geodata/*.mrs` alongside the app so fresh devices initialize without needing GitHub access on first launch.
</details>
