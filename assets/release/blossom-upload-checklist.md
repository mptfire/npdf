# npdf (NostrPDF) v0.1.0 -- Blossom Upload Checklist

Upload each PNG to your primary Blossom server(s) (BUD-01 / BUD-02), verify the returned SHA-256 matches the local digest below, and paste the final URL into the table and NIP-92 `imeta` tags.

## Asset Table

| File | MIME | Dimensions | Bytes | SHA-256 (verified local) | Blossom URL (fill after upload) | Uploaded |
|---|---|---|---|---|---|---|
| `graphics/npdf-release-og-1200x630.png` | `image/png` | `1200x630` | `105148` | `8dfc4bd6312727a91e521cee9ae0f44fa17030ac38dcf3a376b94885538a2faf` | `[TODO: https://<blossom-host>/8dfc4bd6312727a91e521cee9ae0f44fa17030ac38dcf3a376b94885538a2faf.png]` | `[ ]` |
| `graphics/npdf-release-1x1-1200x1200.png` | `image/png` | `1200x1200` | `190180` | `7c2a354829c761208c8228f82d16c2d87cbefb3d82de329e076c70c75cdf18b2` | `[TODO: https://<blossom-host>/7c2a354829c761208c8228f82d16c2d87cbefb3d82de329e076c70c75cdf18b2.png]` | `[ ]` |
| `graphics/npdf-release-16x9-1920x1080.png` | `image/png` | `1920x1080` | `226955` | `5a28b2997cbb776f65a12a96c82f87cf984b75d43de8f94177497b80dfdc1906` | `[TODO: https://<blossom-host>/5a28b2997cbb776f65a12a96c82f87cf984b75d43de8f94177497b80dfdc1906.png]` | `[ ]` |
| `graphics/npdf-release-9x16-1080x1920.png` | `image/png` | `1080x1920` | `225653` | `99944a5c6861fe65b32ca2b2980b06805ea870ec07f1e80577e66841b100837c` | `[TODO: https://<blossom-host>/99944a5c6861fe65b32ca2b2980b06805ea870ec07f1e80577e66841b100837c.png]` | `[ ]` |

## Pre-Upload Verification Command

```bash
sha256sum release/graphics/npdf-release-*.png
```

## NIP-92 `imeta` Tag Templates (Fill `<blossom-host>`)

### `graphics/npdf-release-og-1200x630.png`

```json
["imeta",
  "url https://<blossom-host>/8dfc4bd6312727a91e521cee9ae0f44fa17030ac38dcf3a376b94885538a2faf.png",
  "m image/png",
  "x 8dfc4bd6312727a91e521cee9ae0f44fa17030ac38dcf3a376b94885538a2faf",
  "size 105148",
  "dim 1200x630",
  "alt Release card for npdf (NostrPDF) v0.1.0 on a dark slate grid. The left side shows the folded-page n icon, npdf NostrPDF lockup, tagline, and measured benchmark (<100 ms open, ~47 MB idle on a 500-page PDF); the right side shows the GTK 4 viewer in dark-invert mode with a TOC sidebar."
]
```

### `graphics/npdf-release-1x1-1200x1200.png`

```json
["imeta",
  "url https://<blossom-host>/7c2a354829c761208c8228f82d16c2d87cbefb3d82de329e076c70c75cdf18b2.png",
  "m image/png",
  "x 7c2a354829c761208c8228f82d16c2d87cbefb3d82de329e076c70c75cdf18b2",
  "size 190180",
  "dim 1200x1200",
  "alt Square launch graphic for npdf (NostrPDF) v0.1.0 on a dark background. The top section displays the npdf icon lockup, MIT badge, tagline, and <100 ms / ~47 MB idle stats above a large screenshot of the minimal GTK 4 PDF viewer in dark-invert mode with the table-of-contents sidebar open."
]
```

### `graphics/npdf-release-16x9-1920x1080.png`

```json
["imeta",
  "url https://<blossom-host>/5a28b2997cbb776f65a12a96c82f87cf984b75d43de8f94177497b80dfdc1906.png",
  "m image/png",
  "x 5a28b2997cbb776f65a12a96c82f87cf984b75d43de8f94177497b80dfdc1906",
  "size 226955",
  "dim 1920x1080",
  "alt Widescreen release banner for npdf (NostrPDF) v0.1.0. On the left: the folded-page n logo lockup, tagline, and Rust/GTK 4/non-V8 PDFium facts (<100 ms open, ~47 MB idle). On the right: overlapping dark-invert and light-mode desktop screenshots of the npdf viewer."
]
```

### `graphics/npdf-release-9x16-1080x1920.png`

```json
["imeta",
  "url https://<blossom-host>/99944a5c6861fe65b32ca2b2980b06805ea870ec07f1e80577e66841b100837c.png",
  "m image/png",
  "x 99944a5c6861fe65b32ca2b2980b06805ea870ec07f1e80577e66841b100837c",
  "size 225653",
  "dim 1080x1920",
  "alt Vertical launch graphic for npdf (NostrPDF) v0.1.0 on a dark obsidian grid. Displays the npdf NostrPDF lockup, tagline, and <100 ms / ~47 MB idle benchmark at the top, dark-invert and light-mode app screenshots in the center, and npdf.stevehodl.de at the bottom."
]
```
