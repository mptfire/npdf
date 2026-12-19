# Graphics brief — npdf icon + logo mark (G1)

**Status: DELIVERED and integrated (2026-12-19).** Bundle `npdf-icon-kit-assets.zip` (34 files, sha256 `a013dac8fef91bb73a285136d47466a85b67a13ddee19464122ff58bee8751da`), validated (0 errors, all sizes exact, no embedded rasters), imported into `assets/logo/`, `assets/icons/hicolor/`, `assets/icons/android/`, `assets/favicon/`, `assets/avatar/`, `assets/contact-sheets/`; wired into `.desktop` (`Icon=de.npdf.viewer`), RPM spec + Flatpak manifest.

Design the **logo mark and app icon set** for **npdf** (NostrPDF) — a lightweight, keyboard-first, MIT-licensed PDF viewer in Rust (GTK4 desktop, Android, napp).

Constraints:
- Minimal, high-contrast, legible at 16 px. No photorealism, no gradients that break at small sizes.
- One clear metaphor (suggested directions: folded/creased page corner forming an "n"; a page edge stack as a thin line; a document glyph with a subtle nostr/nomad spark — avoid literal Bitcoin/lightning clichés).
- Must work on light and dark backgrounds, monochrome and full colour.

Deliver:
1. `npdf-logo.svg` (primary mark, scalable, clean paths, no embedded raster).
2. `npdf-wordmark.svg` (lowercase "npdf") + `npdf-lockup.svg` (mark + wordmark) + `npdf-lockup-nostrpdf.svg`.
3. PNG icon exports: 16, 24, 32, 48, 64, 128, 256, 512 px (transparent bg) in `icons/`.
4. Android adaptive icon: foreground 432×432 + background solid + monochrome vector (XML or SVG), in `icons/android/`.
5. Favicon 32×32 + 180×180 apple-touch.
6. Circular 1:1 nostr avatar PNG 1024×1024.
7. A short `logo-usage.md` (clear space, min size, do/don't, palette hex codes).

Style guard: keep it calm and technical (think a well-made developer tool), not playful or corporate.
