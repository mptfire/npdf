# npdf (NostrPDF) — Brand Guide (G3)

Version: 0.1.0 · License: MIT · Website: `https://npdf.stevehodl.de`

## 1. Positioning Line

> **A fast, private PDF reader — in your pocket, on your relays, on your terms.**

Short technical descriptor: *A fast, private, keyboard-first PDF viewer written in Rust (GTK 4 + PDFium).*

## 2. Voice & Tone

- **Calm, technical, plain words.** Write like a well-maintained UNIX tool manual or an honest engineering changelog.
- **Concrete over promotional.** Lead with measurable facts (startup latency, idle memory, non-V8 PDFium, zero network crates, MIT license) instead of adjectives.
- **No hype superlatives, no crypto clichés.** Avoid buzzwords ("revolutionary", "blazingly fast", "Web3"), emoji clutter, and literal Bitcoin/lightning/ostrich imagery.
- **Exact spelling everywhere:** always **`npdf`** (all lowercase) and **`NostrPDF`** (capital N, capital PDF). Never `NPDF`, `Npdf`, `nPDF`, or `NostrPdf`.

## 3. Logo System & Variations

All official vector marks live in `brand/logos/` (exact parity with the G1 icon kit).

| Asset | File | Primary Use |
|---|---|---|
| Primary Mark (Tile) | `logos/npdf-logo.svg` | App icons (`de.npdf.viewer`), launchers, favicons, mixed/unknown surfaces |
| Standalone Mark (Light) | `logos/npdf-logo-light.svg` | Minimal editorial headers on white / light neutral surfaces |
| Standalone Mark (Dark) | `logos/npdf-logo-dark.svg` | Minimal editorial headers on Obsidian / dark surfaces |
| Monochrome (Dark / Light) | `logos/npdf-logo-mono-dark.svg`, `logos/npdf-logo-mono-light.svg` | Single-ink print, documentation stamps, monochrome bars |
| Wordmark | `logos/npdf-wordmark.svg`, `logos/npdf-wordmark-dark.svg` | Compact horizontal text-only lockups |
| Standard Lockup | `logos/npdf-lockup.svg`, `logos/npdf-lockup-dark.svg` | Navigation bars, README headers, social cards |
| Full Subtitle Lockup | `logos/npdf-lockup-nostrpdf.svg`, `logos/npdf-lockup-nostrpdf-dark.svg` | Hero headers, launch announcements, OG previews |

### Clear Space & Minimum Sizes
- **Clear space:** At least **25% of mark height (`0.25 × H`)** on every side.
- **Minimum size:** Primary mark `16 × 16 px` digital (`6 mm` print); horizontal lockup `24 px` height; `NostrPDF` subtitle lockup `32 px` height.

## 4. Colour Usage

See `brand/palette.json` for full hex and RGB definitions.

- **80% Neutral Architecture:** Obsidian Ink (`#111318` / `#0D1015`) in dark layouts and Paper White (`#F5F6F8` / `#FFFFFF`) in light layouts carry the interface and brand surfaces.
- **15% Structural Hairlines & Muted Type:** Slate Rim (`#2B3140`), Neutral 300 (`#D8DCE3`), Slate Muted (`#555E6F`), and Mist Muted (`#9AA3B5`) establish hierarchy without heavy drop shadows.
- **5% Accent Restraint:** Use Signal Violet (`#7C5CFF` on dark) and Deep Violet (`#5B3CE6` on light, WCAG AAA `7.3:1` on `#FFFFFF`) strictly for the folded page corner, keyboard focus rings, active TOC indicators, and primary links. Never flood large backgrounds with solid violet.

## 5. Do / Don't

**Do:**
- Pair dark text (`#111318`) and Deep Violet (`#5B3CE6`) with light surfaces (`#FFFFFF` / `#F5F6F8`).
- Pair Paper White (`#F5F6F8`) and Signal Violet (`#7C5CFF`) with dark surfaces (`#111318` / `#0D1015`).
- Use real vector/system fonts for all headlines, badges, and social graphics.
- Keep social graphics high-contrast and readable when downscaled in mobile Nostr or GitHub feeds.

**Don't:**
- Do not add gradients, glows, 3D bevels, or glassmorphism over the mark.
- Do not stretch, rotate, crop, or separate the folded corner from the `n` body.
- Do not mix light-mode lockups onto dark cards (always use the `-dark.svg` counterpart).
- Do not use AI-drawn lettering anywhere in brand collateral.

## 6. Badges & README Usage

Five uniform vector badges (`brand/badges/badge-*.svg`, height `26 px`) cover `MIT`, `made with Rust`, `PDFium`, `Nostr`, and `GTK4`. For dark/light automatic switching in `README.md`:

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/README-header-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="brand/README-header-light.png">
  <img alt="npdf (NostrPDF) — A fast, private PDF reader" src="brand/README-header.png">
</picture>
```
