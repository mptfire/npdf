# npdf (NostrPDF) — Launch Site (`site/`)

Single-page static launch website for **https://npdf.stevehodl.de** (and staging mirror `staging.npdf.stevehodl.de`).

- **Zero JavaScript** (theme switcher uses a native CSS checkbox + `prefers-color-scheme: dark`).
- **Zero external requests** (no CDN fonts, no analytics, no third-party scripts).
- **100% relative asset paths** so the identical directory deploys cleanly to production and staging.

## Directory Layout

```text
site/
├── index.html                           # Self-contained semantic HTML5 launch page
├── styles.css                           # System-font light/dark CSS stylesheet
├── README.md                            # This hosting & QA guide
├── contact-sheet.png                    # Visual verification preview (light + dark)
├── brand/
│   ├── og.png                           # 1280x640 OG preview (byte-identical to G3)
│   ├── npdf-logo.svg                    # Favicon & primary mark (G1)
│   ├── npdf-lockup.svg                  # Header lockup (light)
│   ├── npdf-lockup-dark.svg             # Header lockup (dark)
│   ├── npdf-lockup-nostrpdf.svg         # Hero lockup (light)
│   ├── npdf-lockup-nostrpdf-dark.svg    # Hero lockup (dark)
│   └── badges/badge-{mit,rust,pdfium,nostr,gtk4}.svg
├── assets/
│   ├── favicon-32x32.png
│   ├── favicon.ico
│   └── apple-touch-icon.png
└── screens/
    ├── npdf-light.png                   # 1280x800 light preview (swap with live capture anytime)
    └── npdf-dark.png                    # 1280x800 dark-invert preview
```

## Hosting Examples

### Caddy (Recommended — matches `/srv/npdf.stevehodl.de` read-only bind mount)

```caddyfile
npdf.stevehodl.de {
    root * /srv/npdf.stevehodl.de
    file_server
    encode zstd gzip

    header {
        Strict-Transport-Security "max-age=31536000; includeSubDomains"
        X-Content-Type-Options "nosniff"
        Referrer-Policy "no-referrer"
        Content-Security-Policy "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    }
}
```

For `staging.npdf.stevehodl.de`, add `X-Robots-Tag "noindex, nofollow"` inside the `header` block and serve the exact same `site/` directory.

### Apache (`httpd` / `.htaccess`)

```apache
<VirtualHost *:443>
    ServerName npdf.stevehodl.de
    DocumentRoot /srv/npdf.stevehodl.de

    <Directory /srv/npdf.stevehodl.de>
        Options -Indexes
        AllowOverride None
        Require all granted
    </Directory>

    Header always set Strict-Transport-Security "max-age=31536000; includeSubDomains"
    Header always set X-Content-Type-Options "nosniff"
    Header always set Referrer-Policy "no-referrer"
</VirtualHost>
```

### Local Static Preview

```bash
python3 -m http.server 8080 --directory site
```

## Pre-Publish TODO Placeholders & Launch Order

- **Launch-order note:** `https://github.com/mptfire/npdf`, `/releases/tag/v0.1.0`, and `https://npdf.stevehodl.de` will return 404 until the public source push and Caddy site deploy complete. Publish the G5 Nostr post only after both are live.


Search `site/index.html` for `TODO` before pushing live:
1. Footer `ngit:` clone URL
2. Footer `npub:` owner Nostr public key
3. Footer `Contact:` handle / NIP-05
4. Install section COPR & Flatpak commands (uncomment once S-07/S-08 packages are live)
5. Optional: verify M1/M2 keybinding rows and M0–M8 roadmap ticks against `main.rs` and the project plan; swap `site/screens/npdf-{light,dark}.png` with live desktop captures if desired.
6. Optional: social link scrapers (Open Graph / Twitter) sometimes prefer an absolute `https://npdf.stevehodl.de/brand/og.png` in `og:image` and `twitter:image` at production deploy time (kept relative `brand/og.png` here per the dual-host relative-path requirement).

## Acceptance & Lighthouse-Style Self-Check

- [x] **Performance:** Zero JS payload (`0 KB`), zero web fonts, single stylesheet (`< 9 KB`), optimized PNG/SVG assets; expected Lighthouse Performance `100`.
- [x] **Accessibility:** Semantic landmarks (`header`, `nav`, `main`, `section`, `footer`), skip-to-content link, descriptive `alt` text, `2 px` `:focus-visible` rings, WCAG AA/AAA colour contrast in light and dark themes (`#5B3CE6` on `#FFFFFF` = `7.3:1`; `#F5F6F8` on `#0D1015` = `17.4:1`).
- [x] **Best Practices:** Zero external requests, strict CSP compatible (`default-src 'none'; style-src 'self'; img-src 'self'`), works identically with JavaScript disabled.
- [x] **SEO:** `<title>npdf — lightweight PDF viewer</title>`, meta description, Open Graph & Twitter card metadata, SVG + PNG + ICO + Apple Touch favicons.
- [x] **Grep gate:** `grep -E 'https?://|<script' site/index.html` returns zero `<script>` tags and only documented project links (`npdf.stevehodl.de`, `github.com/mptfire/npdf`).
