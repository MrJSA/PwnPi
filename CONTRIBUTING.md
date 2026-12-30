# Contributing to PwnPi

Contributions, bug fixes, new international keymaps, and UI improvements are welcome.

## Development Workflow

### 1. Rust Backend (`rust/`)
```bash
cd rust
cargo test --workspace
cargo clippy --workspace --all-targets
```

### 2. Svelte 5 Web Console (`web/`)
```bash
cd web
npm install
npm run dev      # local Vite dev server
npm run build    # compiles static production bundle -> web/dist/
```
Please commit the updated `web/dist/` bundle if your change modifies `web/src/`, since Buildroot packages `web/dist/` directly without requiring Node.js during firmware builds.

### 3. Buildroot Firmware (`buildroot/`)
```bash
make firmware WIFI_COUNTRY=DE SSID=PwnPi
```
To package a compressed release image with checksums:
```bash
make release VERSION=v0.1.0
```

## Guidelines
- Keep runtime overhead minimal for Raspberry Pi Zero / Zero W (single-core ARMv6, 512 MB RAM).
- Do not submit offensive or malicious payload scripts.
- Ensure `cargo test --workspace` and `npm --prefix web run build` pass before opening a pull request.
