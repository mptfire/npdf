# npdf (NostrPDF) — Typography System (G3)

## 1. Font Stacks

**Zero external web-font requests.** Both the GTK 4 desktop app and the static launch site (`https://npdf.stevehodl.de`) use native system fonts. Static brand graphics (SVGs, social cards, README headers) are rendered with **Noto Sans** and **DejaVu Sans Mono** for crisp, reproducible glyphs.

| Role | Brand Asset Font | Web / App System Stack |
|---|---|---|
| **Display & Wordmark** | `Noto Sans` (Bold `700`) | `system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", Ubuntu, Cantarell, sans-serif` |
| **UI & Body Copy** | `Noto Sans` (Regular `400`, Medium `500`, SemiBold `600`) | `system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", Ubuntu, Cantarell, sans-serif` |
| **Technical & Monospace** | `DejaVu Sans Mono` (Regular `400`, Bold `700`) | `ui-monospace, "JetBrains Mono", "DejaVu Sans Mono", "Liberation Mono", monospace` |

## 2. Type Scale

| Level | Size (Web / Brand) | Weight | Line Height | Tracking | Usage |
|---|---|---|---|---|---|
| Display Hero | `44–56 px` | `700` | `1.08` | `-0.03em` | Social cards, launch hero headline |
| Section H1 | `30–36 px` | `700` | `1.18` | `-0.02em` | Website section headings |
| Section H2 | `20–24 px` | `700` | `1.25` | `-0.015em` | Feature cards, spec headings |
| Lead / Tagline | `18–22 px` | `400` / `500` | `1.45` | `-0.005em` | Tagline, hero intro paragraph |
| Body | `15–16 px` | `400` | `1.60` | `0` | Documentation, landing copy |
| App UI (GTK 4) | `12.5–13 px` | `400` / `600` | `1.35` | `0` | Window title, TOC rows, dialog controls |
| Mono Spec / Code | `12–14 px` | `400` / `700` | `1.45` | `0` | CLI flags, keybindings, URL boxes, HUD pills |
| Micro Label | `11 px` | `700` | `1.20` | `+0.06em` | Uppercase metadata captions, section labels |

## 3. Numeric & Punctuation Rules

- Enable `font-variant-numeric: tabular-nums` on all page indicators, RAM measurements, and keybinding tables.
- Use plain ASCII quotes (`"` / `'`) in code, CLI snippets, and Nostr posts; use clean typographic middle dots (`·`) and em-dashes (`—`) in UI titles and brand taglines.
