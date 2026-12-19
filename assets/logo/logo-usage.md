# npdf (NostrPDF) — Logo & Icon Usage Guide (G1)

Version: 0.1.0 · App ID: `de.npdf.viewer` · License: MIT

## 1. Concept

The **npdf** mark fuses a single folded document page with a geometric lowercase **`n`**. The 45° dog-ear corner crease is separated by a crisp 2-unit gap on a 64×64 grid (all primary edges snap to multiples of 4 units), so the mark stays pixel-sharp at 16 px and reads unambiguously in full colour and 1-bit monochrome.

## 2. Core Palette

| Role | Name | Hex | RGB | Usage |
|---|---|---|---|---|
| Primary Ink | Obsidian Ink | `#111318` | `17, 19, 24` | App icon tile, light-mode wordmark & standalone mark |
| Border / Rim | Slate Rim | `#2B3140` | `43, 49, 64` | 1 px tile rim (keeps silhouette crisp on dark panels), avatar ring |
| Light Mark | Paper White | `#F5F6F8` | `245, 246, 248` | Folded-`n` glyph on dark tile & dark-mode wordmark |
| Pure White | White | `#FFFFFF` | `255, 255, 255` | Monochrome inverted mark |
| Accent (Dark) | Signal Violet | `#7C5CFF` | `124, 92, 255` | Folded page corner on dark surfaces |
| Accent (Light) | Deep Violet | `#5B3CE6` | `91, 60, 230` | Folded page corner & links on light surfaces (7.3:1 on `#FFFFFF`, WCAG AAA) |
| Secondary (Light) | Slate Muted | `#555E6F` | `85, 94, 111` | `NostrPDF` subtitle on light backgrounds (6.5:1 on `#FFFFFF`) |
| Secondary (Dark) | Mist Muted | `#9AA3B5` | `154, 163, 181` | `NostrPDF` subtitle on dark backgrounds (7.4:1 on `#111318`) |

## 3. Clear Space & Minimum Sizes

- **Clear space:** Maintain a minimum clear margin of **25% of mark height** (`16` units on the `64×64` canvas, equal to `0.25 × H`) on all four sides around the mark, wordmark, or lockup.
- **Minimum sizes:**
  - App icon / primary mark (`npdf-logo.svg`): **16 × 16 px** (digital), **6 mm** (print).
  - Horizontal lockup (`npdf-lockup.svg`): **24 px height** (digital).
  - Subtitle lockup (`npdf-lockup-nostrpdf.svg`): **32 px height** (digital) so `NostrPDF` remains legible.
- **Typography:** Wordmark (`npdf`) is set in **Noto Sans Bold** (lowercase, `-2.5%` tracking) and subtitle (`NostrPDF`) in **Noto Sans Medium** (`+4%` tracking). All SVG wordmarks and lockups use outlined vector `<path>` glyphs extracted directly from the real font files—no font installation required and zero rendering drift.

## 4. Spelling & Naming Rules

- Always write **`npdf`** in all lowercase (never `NPDF`, `Npdf`, or `nPDF`).
- Always write **`NostrPDF`** with exact capitalisation (never `NostrPdf` or `nostrpdf`).

## 5. Do / Don't

**Do:**
- Use `npdf-logo.svg` (contained Obsidian tile) for app icons, launchers, README badges, and mixed/unknown backgrounds.
- Use `npdf-logo-light.svg` or `npdf-logo-dark.svg` when a minimal unboxed glyph fits the layout cleanly.
- Use `npdf-logo-mono-dark.svg` / `npdf-logo-mono-light.svg` for single-ink print, embossing, or monochrome toolbars.
- Use `icons/de.npdf.viewer-symbolic.svg` for GNOME/GTK4 symbolic tray or header icons.

**Don't:**
- Do not rotate, skew, stretch, or re-proportion the mark or lockup.
- Do not add drop shadows, gloss, bevels, gradients, or neon glow to the mark.
- Do not recolour the folded corner outside the approved palette (and never add bitcoin/lightning/ostrich motifs).
- Do not place the light-mode wordmark on dark surfaces or vice versa; use the dedicated `-dark.svg` files on dark backgrounds.

## 6. Developer Integration Notes

### Linux / GTK4 / Flatpak / RPM (`hicolor` icon theme)
- Install `icons/de.npdf.viewer.svg` → `/usr/share/icons/hicolor/scalable/apps/de.npdf.viewer.svg`
- Install `icons/de.npdf.viewer-symbolic.svg` → `/usr/share/icons/hicolor/symbolic/apps/de.npdf.viewer-symbolic.svg`
- Install `icons/de.npdf.viewer-<N>.png` → `/usr/share/icons/hicolor/<N>x<N>/apps/de.npdf.viewer.png` for `N ∈ {16, 24, 32, 48, 64, 128, 256, 512}`.
- Desktop entry (`de.npdf.viewer.desktop`): `Icon=de.npdf.viewer`.

### Android Adaptive Icon (M6)
- Canvas is `108 × 108 dp` (`432 × 432 px` at `xxxhdpi`); glyph bounds (`32 × 40 dp`, diagonal `51.2 dp`) fit strictly inside the `66 dp` circular safe zone with zero clipping across circle, squircle, rounded-square, and teardrop launcher masks.
- Drop `icons/android/ic_launcher_background.xml`, `ic_launcher_foreground.svg` (or `ic_launcher_foreground.png` in `mipmap-xxxhdpi`), `ic_launcher_monochrome.xml`, and `ic_launcher.xml` into `res/drawable/` and `res/mipmap-anydpi-v26/`.

### Web & Nostr
- Favicon: `favicon-32x32.png` + `favicon.ico` + `npdf-logo.svg` (`<link rel="icon" type="image/svg+xml" href="npdf-logo.svg">`).
- iOS Home Screen: `apple-touch-icon.png` (`180 × 180 px`, opaque `#111318` per Apple HIG).
- Nostr profile picture: `nostr-avatar-1024.png` (`1024 × 1024 px`, full-bleed `#111318` with circle-safe inner ring and centered mark).

## 7. File Manifest

| File | Format / Dimensions | Notes |
|---|---|---|
| `npdf-logo.svg` | SVG (`64×64` viewBox) | Primary mark (Obsidian tile + Paper + Signal Violet) |
| `npdf-logo-light.svg` | SVG (`64×64` viewBox) | Standalone glyph for light surfaces |
| `npdf-logo-dark.svg` | SVG (`64×64` viewBox) | Standalone glyph for dark surfaces |
| `npdf-logo-mono-dark.svg` | SVG (`64×64` viewBox) | 1-colour dark (`#111318`) |
| `npdf-logo-mono-light.svg` | SVG (`64×64` viewBox) | 1-colour light (`#FFFFFF`) |
| `npdf-wordmark.svg` / `-dark.svg` | SVG (vector paths) | Lowercase `npdf` wordmark (light & dark bg) |
| `npdf-lockup.svg` / `-dark.svg` | SVG (vector paths) | Mark + `npdf` lockup (light & dark bg) |
| `npdf-lockup-nostrpdf.svg` / `-dark.svg` | SVG (vector paths) | Mark + `npdf` + `NostrPDF` lockup (light & dark bg) |
| `icons/de.npdf.viewer.svg` | SVG (`64×64` viewBox) | Scalable hicolor desktop icon |
| `icons/de.npdf.viewer-symbolic.svg` | SVG (`16×16` viewBox) | GNOME symbolic icon |
| `icons/de.npdf.viewer-{16,24,32,48,64,128,256,512}.png` | PNG RGBA (transparent) | Exact pixel-snapped desktop icon exports |
| `icons/android/ic_launcher_foreground.png` | PNG `432×432` RGBA | Adaptive foreground (`xxxhdpi`, safe-zone fitted) |
| `icons/android/ic_launcher_foreground.svg` | SVG (`108×108` viewBox) | Adaptive foreground vector source |
| `icons/android/ic_launcher_background.png` | PNG `432×432` RGB | Solid `#111318` adaptive background |
| `icons/android/ic_launcher_background.xml` | Android VectorDrawable | Solid `#111318` background resource |
| `icons/android/ic_launcher_monochrome.xml` | Android VectorDrawable | Android 13+ themed icon monochrome vector |
| `icons/android/ic_launcher_monochrome.svg` | SVG (`108×108` viewBox) | Monochrome vector source |
| `icons/android/ic_launcher.xml` | Android `<adaptive-icon>` | Ready-to-wire launcher manifest |
| `favicon-32x32.png` | PNG `32×32` RGBA | Standard browser favicon |
| `favicon.ico` | ICO (`16×16`, `32×32`) | Legacy browser fallback |
| `apple-touch-icon.png` | PNG `180×180` RGB | Full-bleed `#111318` iOS icon |
| `nostr-avatar-1024.png` | PNG `1024×1024` RGB | Circle-safe 1:1 Nostr avatar |
| `logo-usage.md` | Markdown | This specification |
| `npdf-g1-contact-sheet.png` | PNG `1600×1240` RGB | Visual inspection sheet of all G1 assets |
