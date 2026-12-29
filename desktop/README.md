# SmartToken Desktop (Tauri v2 shell, optional)

Wraps the same `web/` frontend in a native window. The engine stays the same Rust binary; run it as a sidecar or separately:

```bash
cargo run -p smarttoken -- serve --port 4317
cd desktop && npm install
npm run dev        # Tauri dev (expects web dev server or built dist)
npm run build      # native bundle
```

Requires Rust, Node, and platform WebView (WebView2 on Windows). The desktop shell is optional; the web GUI served by `smarttoken serve` is fully functional without it.

Notes:
- `web/dist` is loaded as `frontendDist` (`../../web/dist`).
- CSP is defined in `tauri.conf.json`; keep it aligned with `crates/app/src/server.rs`.
- Sidecar packaging (`externalBin`) is intentionally not configured yet; run `smarttoken serve` or add the binary as a sidecar when packaging.
