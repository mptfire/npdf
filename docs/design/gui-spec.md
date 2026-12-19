# npdf (NostrPDF) — GTK4 GUI Visual Specification (G2)

Version: 0.1.0 · App ID: `de.npdf.viewer` · Toolkit: GTK 4 (`GtkCssProvider`) · License: MIT

## 1. Design Philosophy

**npdf** is a calm, keyboard-first document viewer. Visual chrome stays out of the way so 95%+ of the viewport belongs to the PDF page itself. Every interactive state (TOC selection, link focus, modal actions) is explicitly keyboard-reachable with a high-contrast `2 px` focus ring (`>= 4.5:1` text contrast and `>= 3:1` non-text contrast in both themes).

---

## 2. Design Tokens (Light & Dark Themes)

All tokens extend the frozen G1 identity palette (Obsidian `#111318`, Paper `#F5F6F8`, Signal Violet `#7C5CFF`, Deep Violet `#5B3CE6`).

| Token | Role | Light Theme | Dark Theme | Notes |
|---|---|---|---|---|
| `npdf_bg` | Viewport / canvas surround | `#E8EBF0` | `#0D1015` | Distinct from paper canvas so page edges read effortlessly |
| `npdf_surface` | Chrome, dialogs, HUD surfaces | `#F5F6F8` | `#161922` | Neutral matte slate |
| `npdf_surface_elevated` | Modal dialog body | `#FFFFFF` | `#161922` | Crisp separation against modal scrim |
| `npdf_page_canvas` | PDF page background | `#FFFFFF` | `#14171E` | Dark value applies to dark-invert (`i`) / placeholder |
| `npdf_page_border` | 1 px page frame hairline | `#D0D5DE` | `#2B3140` | Prevents edge bleed on high-contrast displays |
| `npdf_page_shadow` | Page elevation shadow | `rgba(17, 19, 24, 0.08)` | `rgba(0, 0, 0, 0.45)` | `0 2px 8px` (light), `0 6px 20px` (dark) |
| `npdf_text_primary` | Primary UI & dialog text | `#111318` | `#F5F6F8` | Contrast `18.3:1` (light) / `16.8:1` (dark) |
| `npdf_text_secondary` | Secondary labels, dialog body | `#4A5263` | `#9AA3B5` | Contrast `7.6:1` (light) / `7.2:1` (dark) |
| `npdf_text_muted` | Page counters, hints, metadata | `#6B7486` | `#7B8497` | Non-critical chrome captions |
| `npdf_border_subtle` | Hairline dividers & chrome borders | `#D8DCE3` | `#252B38` | 1 px solid |
| `npdf_accent` | Primary accent / active bar | `#5B3CE6` | `#7C5CFF` | Deep Violet (7.3:1 on `#FFF`) / Signal Violet (5.4:1 on `#111318`) |
| `npdf_accent_soft` | Active TOC row wash / link tint | `rgba(91, 60, 230, 0.10)` | `rgba(124, 92, 255, 0.16)` | Low-glare selection fill |
| `npdf_link` | Link outline & host emphasis | `#5B3CE6` | `#9E86FF` | High contrast on both page polarities |
| `npdf_toc_bg` | TOC sidebar background | `#F5F6F8` | `#13161E` | Matches surface family |
| `npdf_toc_row_hover` | TOC row pointer hover | `#E9ECF2` | `#1E232F` | Instant hit-target feedback |
| `npdf_toc_row_active` | TOC active chapter background | `#ECE9FE` | `rgba(124, 92, 255, 0.18)` | Paired with `3 px` left inset bar (`npdf_accent`) |
| `npdf_focus_ring` | Keyboard focus ring | `#5B3CE6` | `#7C5CFF` | `2 px solid`, `outline-offset: 2px` (or `-2px` inside lists) |
| `npdf_placeholder_bg` | Unrendered page fill | `#F7F8FA` | `#14171E` | Dashed `1 px` border (`#BFC6D2` / `#2B3140`) |
| `npdf_danger` | Blocked-link warning (S-02) | `#B42318` | `#F97066` | Scheme/userinfo rejection badge & error text |
| `npdf_scrim` | Modal backdrop overlay | `rgba(17, 19, 24, 0.46)` | `rgba(0, 0, 0, 0.62)` | Focuses attention on security dialogs |

---

## 3. Typography Scale

GTK4 uses the desktop system sans and monospace families (`Adwaita Sans` / `Cantarell` / `Noto Sans` / `Inter`, and `JetBrains Mono` / `DejaVu Sans Mono` / `monospace`). Use `font-variant-numeric: tabular-nums` on every page counter and zoom readout so numbers never jitter while scrolling.

| Element | Font Stack | Size | Weight | Line Height | Formatting / Details |
|---|---|---|---|---|---|
| Window title | System UI sans | `13 px` (`10 pt`) | `600` (title) / `400` mono meta | `1.3` | Exact format: `npdf — file (page 12/500 · 100% · cont)` (append `· invert` when dark-invert is active) |
| TOC header | System UI sans | `11 px` | `700` | `1.2` | Uppercase, `0.06em` tracking, right-aligned `t` hint |
| TOC row (level 0–1) | System UI sans | `12.5 px` | `400` (`600` active) | `1.35` | Ellipsize end (`PANGO_ELLIPSIZE_END`); right-aligned mono page number (`11 px`) |
| TOC row (level 2+) | System UI sans | `12 px` | `400` (`600` active) | `1.35` | Muted secondary colour until hovered/active |
| Dialog title | System UI sans | `16 px` | `700` | `1.3` | `-0.01em` tracking |
| Dialog body | System UI sans | `13 px` | `400` | `1.55` | Plain calm copy, max 2–3 lines |
| Dialog URL box | System monospace | `11.5 px` | `400` (`700` host) | `1.45` | Selectable/read-only, hard-wrap (`break-all`), never truncated |
| Status HUD / URL pill | System monospace | `11 px` | `400` | `1.2` | Tabular numerals, high-contrast dark pill |

### TOC Depth Indentation
- **Depth 0:** `padding-left: 12px`
- **Depth 1:** `padding-left: 22px`
- **Depth 2:** `padding-left: 36px`
- **Depth 3+:** `padding-left: 48px` (capped at depth 3 so narrow `270 px` labels stay readable)

---

## 4. Layout & Geometry

| Property | Value | Rationale |
|---|---|---|
| **Continuous page gap** | **`12 px`** | Crisp visual separation without wasting vertical reading space |
| **Viewport canvas padding** | `18 px` top/bottom, `24 px` left/right | Keeps pages framed when zoomed to fit-width or 100% |
| **Page corner radius** | `2 px` | Subtle anti-aliased edge; reads as physical paper, not a UI card |
| **Page elevation (light)** | `0 2px 8px rgba(17,19,24,0.08)` + `1px solid #D0D5DE` | Crisp edge on matte `#E8EBF0` surround |
| **Page elevation (dark)** | `0 6px 20px rgba(0,0,0,0.45)` + `1px solid #2B3140` | Hairline defines page bounds in low-light reading |
| **TOC sidebar width** | **`270 px`** | Fixed default width (collapsible via `t`, optional resize clamp `220–360 px`) |
| **TOC row padding & height** | `6px 10px`, min-height `32 px`, border-radius `5 px` | Comfortable click & keyboard scan rhythm |
| **Dialog geometry** | `max-width: 470 px`, `padding: 22px 24px`, `border-radius: 10px` | Balanced proportions for long URLs |
| **Scrollbar styling** | GTK4 overlay scrollbar: `6 px` idle thumb (`rgba(17,19,24,0.28)` light / `rgba(245,246,248,0.28)` dark), widens to `10 px` on hover, `3 px` radius, transparent trough | Zero permanent gutter width; never shifts page centering |

---

## 5. Minimal Chrome Specification (v1)

- **Header bar:** **None in v1** (preferred). Rely on the compositor/WM window titlebar to display `npdf — file (page 12/500 · 100% · cont)`. On Wayland sessions without server-side decorations, use a minimal `36 px` title-only `GtkHeaderBar` with zero toolbar buttons (`show-title-buttons = true`, single centered/left title label + 18 px app icon).
- **Page / zoom indicator:**
  1. Always visible in the window title string (zero viewport occlusion).
  2. Optional transient bottom-right monospace HUD pill (`12 / 500 · 100% · cont`) that appears on page jump (`g`), zoom (`w`/`p`/`1`/`+`/`-`), or mode change (`s`/`i`) and fades out after `1.2 s`. During interactive `g N` jump or `/` search input, the pill anchors as a compact input bar (`padding: 4px 10px`) until `Enter` or `Esc`.

---

## 6. Component States

### 6.1 Page Placeholder (While Rendering)
- Preserves the exact aspect ratio of the target PDF page from `FPDF_GetPageSizeByIndex` so scrolling never jumps.
- Uses `npdf_placeholder_bg` (`#F7F8FA` light / `#14171E` dark) with a `1 px dashed` hairline border (`#BFC6D2` / `#2B3140`), centered monospace page number (`Page 48`), and a calm static/subtle progress rule (`140 × 4 px`, accent fill). Avoid animated spinners that flicker during fast scrolling.

### 6.2 Link Hover & Keyboard Focus Affordance
- **Cursor:** `pointer` (`gdk_cursor_new_from_name("pointer")`) while hovering a valid link rect.
- **Visual affordance:** `1.5 px solid` accent outline (`#5B3CE6` light / `#9E86FF` dark) with `2 px` offset and `10%` accent tint wash (`rgba(91,60,230,0.10)`).
- **Destination preview:** Show the sanitized target URL in a compact bottom-left dark monospace pill (`max-width: 60%`, ellipsized middle) on hover or keyboard focus so the user sees the host before activating.

### 6.3 External-Link Confirm Dialog
- Triggered for every validated `http://` or `https://` external link (S-02).
- Displays a plain badge (`EXTERNAL LINK`), clear question (`Open external URL in system browser?`), and the **full un-truncated URL** inside a wrapped monospace box with the destination host bolded in accent colour.
- **Keyboard safety:** `Cancel` holds the initial keyboard focus (`2 px` focus ring) and binds to `Esc`. `Open in browser` requires deliberate `Tab` + `Enter` or click.

### 6.4 Blocked-Link Dialog
- Triggered when a PDF link fails S-02 validation (non-`http(s)` scheme such as `file://`, `javascript:`, `smb://`, embedded `user@host` userinfo, or whitespace/control characters).
- Uses the danger badge (`BLOCKED LINK · S-02`), explains why it was rejected in one plain sentence, shows the sanitized/escaped reason in the monospace box, and offers a single `Close` button focused by default (`Esc` or `Enter`).

---

## 7. Annotated Mockups (`1280×800`)

| File | Theme | Coverage |
|---|---|---|
| `mockups/mockup-01-continuous-sidebar.png` | Light | Continuous view, `270 px` TOC sidebar (depth indents, active + focus + hover states), `12 px` page gap, link focus + URL preview pill, HUD pill |
| `mockups/mockup-02-single-page-dark.png` | Dark (`i`) | Single-page mode (`s`), zero-chrome minimal viewport, dark-invert page framing, transient HUD pill |
| `mockups/mockup-03-external-link-dialog.png` | Light + Dark | External-link confirm dialog (light) and blocked-link dialog (dark variant) with safe focus defaults |
| `mockups/mockup-04-loading-empty-state.png` | Light + Dark | Aspect-ratio page rendering placeholder (light) and empty-window keyboard prompt (dark) |
| `npdf-g2-contact-sheet.png` | Combined | `1600×1160` visual overview of all four G2 mockups |

See `docs/design/npdf.css` for ready-to-load `GtkCssProvider` styling matching every token above.
