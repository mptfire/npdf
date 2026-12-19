# Graphics brief — npdf GUI visual spec (G2)

**Status: DELIVERED and integrated (2026-12-19).** Bundle `npdf-gui-assets.zip` (7 files, sha256 `499ce2bc81d5764efe89322cc7bee48336c35cc5fb40c43db3273725f0b300e7`), validated (0 errors, 4 mockups exact 1280×800, contact sheet 1600×1160, light/dark token tables, GTK4 `@define-color` stylesheet), imported into `docs/design/` (`gui-spec.md`, `npdf.css`, `mockups/`, contact sheet).

Produce the **in-app visual design specification** for the GTK4 npdf viewer (light + dark), respecting that v1 is keyboard-first with minimal chrome.

Deliver:
1. Design tokens: palette (bg, surface, page canvas, page border/shadow, text, accent, link, TOC sidebar bg/row hover/active, focus ring) with hex for light and dark themes.
2. Typography scale (font stack, sizes, weights) for: window title format `npdf — file (page 12/500 · 100% · cont)`, TOC rows (depth indents), dialogs, status.
3. Geometry: page gap (12 px), page corner radius, shadow/elevation, TOC sidebar width (270 px), row padding, scrollbar styling notes.
4. Component states: page placeholder (while rendering), link hover/focus affordance (e.g. cursor + subtle outline), blocked-link dialog, external-link confirm dialog.
5. Minimal chrome spec: whether a header bar exists in v1 (preferred: none or slim), how the page/zoom indicator appears.
6. Deliver a `docs/design/gui-spec.md` with token table + annotated mockups (SVG or PNG 1280×800) of: continuous view with sidebar open, single-page mode, external-link confirm dialog, empty/loading state.
7. Optional: `docs/design/npdf.css` sample GtkCssProvider rules matching the tokens.

Constraints: no decorative clutter; high contrast; all interactive states keyboard-reachable (focus visible).
