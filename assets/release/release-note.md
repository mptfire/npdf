# npdf (NostrPDF) v0.1.0 -- Nostr Release Note (`kind:1`)

Character count: **490 / 500 chars** (smart-quote-free ASCII, 0 emojis, plain words).

## Post Body (Copy-Paste Ready)

```text
npdf (NostrPDF) v0.1.0 is out under MIT.

Fast, private, keyboard-first PDF viewer for Linux in Rust (GTK 4 + non-V8 PDFium in a Landlock/seccomp sandbox). Opens a 500-page PDF in <100 ms at ~47 MB idle RAM. No JS runtime, zero network crates, no telemetry.

Try it and send feedback:
- GitHub: https://github.com/mptfire/npdf/releases
- Web: https://npdf.stevehodl.de
- ngit: nostr://npub1zsyt45zfh2u28zuhvp66lljp8s6jrwlw7ckvfn34255e7jt37t9qx0xwsm/npdf

#npdf #nostr #opensource #rust #pdf
```

## Notes Before Publishing

- **Publish order:** Push `github.com/mptfire/npdf` (tag `v0.1.0`) + `ngit` and deploy `https://npdf.stevehodl.de` first so none of the links 404 when posted.
- The GRASP HTTPS clone URL can be appended after the first ngit push; the `nostr://` address above is the stable identifier.
- Attach `graphics/npdf-release-1x1-1200x1200.png` or `graphics/npdf-release-16x9-1920x1080.png` via Blossom (see `blossom-upload-checklist.md`) and copy the matching alt text from `alt-text.md`.
- For the multi-note thread variant, see `release-thread.md`.
