# npdf (NostrPDF)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/README-header-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/brand/README-header-light.png">
  <img alt="npdf (NostrPDF) — A fast, private PDF reader" src="assets/brand/README-header.png">
</picture>

**A fast, private, keyboard-first PDF viewer for Linux.** Written in Rust, rendered with PDFium, MIT licensed.

This is the desktop v1 (GTK4). Android (pdf.js in a sandboxed WebView), iOS and a nostr-native
layer are on the roadmap.

## Status

Pre-release (0.1.0). Milestones done: engine spike, core view, navigation, text, polish. Packaging and
public release are in progress.

## Build

Requirements: Rust (1.75+), GTK 4 dev headers (`gtk4-devel`), a `libpdfium.so` (e.g. from
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) `pdfium-linux-x64.tgz`).

```sh
cargo build --release
NPDF_PDFIUM_LIB=/path/to/libpdfium.so ./target/release/npdf document.pdf
```

`NPDF_PDFIUM_LIB` can be omitted if `libpdfium.so` is on the system library path.
The XDG config file is `~/.config/npdf/config.toml` (keys: `cache_mb`, `invert`).

## Keys

| Key | Action |
|---|---|
| `j`/`k` / arrows, `d`/`u`, `Page_Down`/`space`, `Page_Up` | scroll (continuous mode) / turn page (single mode) |
| `s` | toggle continuous / single-page mode |
| `w` fit-width · `p` fit-page · `1` 100% · `Ctrl 0` fit-width · `Ctrl +` / `Ctrl -` | zoom |
| `g` then `<number>` then `Enter`, `G`, `Home`, `End` | page jump |
| `t` | outline / TOC sidebar |
| `Ctrl+F` or `/` | search; `Enter` = next hit; `n` / `N` = next / prev; `Esc` = close bar |
| mouse drag, `Ctrl+C` | select text / copy selection |
| `[` `]` or `Alt+←` `Alt+→` | back / forward history |
| `i` | dark invert (night mode) |
| `r` / `R` | rotate 90° cw / ccw |
| click on a link | internal jump, external link (confirm dialog, http/https only) |

## CLI

```
npdf <file.pdf|-> [--lib <libpdfium.so>] [--page N] [--search <query>]
      [--invert] [--rotate 90] [--password <pw>]
```

`-` reads the PDF from stdin. Drag a PDF file onto the window to open it; the file is reloaded
automatically when it changes (useful with LaTeX).

## Architecture

- `crates/npdf-core` — engine-agnostic `PdfBackend` trait, LRU bitmap cache, text/search helpers, state/config
- `crates/npdf-pdfium` — PDFium backend via `pdfium-render`
- `crates/npdf` — GTK4 app (cairo rendering, worker thread, key handling)
- `packaging/` — RPM spec + Flatpak manifest drafts; `data/` — `.desktop` + AppStream metainfo

The UI thread never parses untrusted bytes: the backend lives on a dedicated render worker thread.

## License

MIT — see [LICENSE](LICENSE).
