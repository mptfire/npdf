# npdf (NostrPDF) v0.1.0 -- Nostr Thread Variant (5 Follow-Up Notes)

All 5 notes are plain ASCII (no smart quotes, 0 emojis, no hype superlatives) and under 500 characters each.

## 1/5 -- What npdf is (310 chars)

```text
1/5 What npdf (NostrPDF) is:

A lightweight PDF viewer for Linux built in Rust with GTK 4 and non-V8 PDFium isolated in a Landlock + seccomp worker process. It opens a 500-page PDF in <100 ms at ~47 MB idle RAM, with minimal chrome and zero network crates linked.

MIT licensed: https://github.com/mptfire/npdf
```

## 2/5 -- Why a Nostr-native PDF reader (314 chars)

```text
2/5 Why build NostrPDF:

Papers, books, specs, and zines already move across Nostr and Blossom, yet reading them usually sends you back to heavy browser tabs or opaque viewers. npdf starts with a clean, offline-first Rust core so future relay and Blossom document workflows sit on a reader you can audit and trust.
```

## 3/5 -- Keyboard cheatsheet (371 chars)

```text
3/5 Keyboard-first controls (open via CLI, stdin -, or drag-drop):

- j / k or arrows: scroll
- Space / Shift+Space: next / prev page
- g N + Enter: jump to page N
- w / p / 1: fit width / fit page / 100%
- Ctrl++ / Ctrl+-: zoom in / out
- s: single-page toggle
- t: 270 px TOC sidebar
- i: dark-invert mode
- /: search (n / N)
- r: rotate 90 deg
- Ctrl+C: copy selection
```

## 4/5 -- How to install v0.1.0 (359 chars)

```text
4/5 How to try v0.1.0 on Linux today:

git clone https://github.com/mptfire/npdf.git
cd npdf && cargo build --release
./target/release/npdf file.pdf

You can also pipe documents over stdin or drag-and-drop a PDF onto the window:
cat file.pdf | npdf -

Signed Fedora COPR and Flatpak packages follow once build pinning wraps up.
Docs: https://npdf.stevehodl.de
```

## 5/5 -- What is next (Android, iOS, Napp) (342 chars)

```text
5/5 What is next on the roadmap:

- Packaging & sandbox follow-ups: signed COPR RPM & Flatpak, memfd tile transfer, cargo-fuzz corpus
- M6 Android: pdf.js in a sandboxed WebView (isolatedProcess) on Zapstore
- M7 iOS: native PDFKit reader
- M8 Napp / Napplet: verdana-first toward NIP-5D (5129)

Feedback and bug reports welcome. #npdf #nostr
```
