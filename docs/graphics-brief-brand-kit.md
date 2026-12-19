# Graphics brief — npdf brand kit (G3)

**Status: DELIVERED and integrated (2026-12-19).** Bundle `npdf-brand-kit-assets.zip` (30 files, sha256 `11c4dd73f31be11367a043672eae2d8446dcf8f96cc5d809fafdaeb6dccd0fb3`), validated (0 errors, all PNG dims exact, 16 SVGs parse with zero embedded rasters, `palette.json` valid), imported into `assets/brand/` (palette.json, brand-guide.md, typography.md, badges/, logos/, social/, og.png, README headers, contact-sheet.png); README header wired.

Create the **npdf brand kit** for launch (public MIT release).

Deliver, in brand/:
1. `brand-guide.md`: positioning line (one sentence), voice (calm technical, plain words), do/don't, logo variations, minimum sizes, colour usage.
2. `palette.json`: primary, secondary, accent, neutral scale (hex + rgb), light/dark pairs.
3. `typography.md`: display, UI, mono stack with sizes/weights.
4. Logo assets from G1 referenced (or duplicated): full-colour, mono, inverted, wordmark, lockup.
5. Badges: "MIT", "made with Rust", "PDFium", "Nostr", "GTK4" (SVG, consistent style).
6. Social set: GitHub repo social preview 1280×640 (`og.png`), X/Nostr header 1500×500, README banner 1280×320, avatar 1024×1024 (circle-safe), 1:1 note image 1200×1200, 16:9 1920×1080, 9:16 story 1080×1920 — each with the lockup and one-line tagline ("A fast, private PDF reader — in your pocket, on your relays, on your terms").
7. `README-header.png` (light + dark variants).
8. A `brand/` contact sheet PNG showing all assets.

Consistency: same mark, palette and type across every asset; no AI-garbled text — every rendered glyph must be crisp and correct (build type from real fonts, verify spelling "npdf" and "NostrPDF").
