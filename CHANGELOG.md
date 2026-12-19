# Changelog

## 0.1.0 — unreleased (pre-release)

First public milestone bundle (v1 desktop).

### Added
- GTK4 desktop viewer with PDFium (MIT-compatible) rendering behind an engine-agnostic `PdfBackend` trait
- Continuous and single-page modes; zoom (fit-width / fit-page / actual / Ctrl±); page jump (`g N`, `G`); Home/End
- Lazy page rendering on a worker thread, byte-budgeted LRU bitmap cache, HiDPI (renders at device scale), scaled-placeholder-then-replace
- Outline/TOC sidebar (`t`) with bookmark destination → page resolution
- Link annotations: internal jumps, external links with confirm dialog (http(s) only)
- Back/forward history (`[` / `]`, Alt+←/→), per-document position/zoom/mode restore
- Text: search (`Ctrl+F` / `/`, yellow/orange highlights, `n`/`N`), drag selection + `Ctrl+C` copy
- Dark invert (`i`), rotate (`r`/`R`), encrypted PDFs (`--password` + prompt), drag & drop, reload on file change, config file, `--page N`, stdin (`-`)
- G1 art: folded-page 'n' logo mark, wordmark/lockups, hicolor icons 16–512 + symbolic, Android adaptive icon, favicon, apple-touch, nostr avatar, logo-usage.md (assets/)
- Packaging: `.desktop`, AppStream metainfo, RPM spec draft, Flatpak manifest draft, public export script

### Security
- stdin temp file hardened (per-user runtime dir, O_EXCL, 0600)
- link URIs restricted to plain http(s) (no userinfo/control characters)
- bounds guards against malformed zero-page documents / out-of-range page jumps
- S-04: separate sandboxed render worker process (npdf --render-worker; Landlock + seccomp-bpf allowlist + PR_SET_NO_NEW_PRIVS + PR_SET_DUMPABLE=0; document passed as read-only fd 3; same PdfBackend trait over framed IPC)
- SECURITY.md published; automated dependency audit clean (chrono unmaintained ignored with dated comment in .cargo/audit.toml)
- Review follow-ups: atomic 0600 state writes; informational logs (paths/queries) gated behind --debug/NPDF_DEBUG; stdin capped at 512 MiB + private 0700 fallback dir; link URL backslash/uppercase-scheme checks; reload now clears stale render/text/link caches; rotation disables un-transformed link/selection/highlight overlays
