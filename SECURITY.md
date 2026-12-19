# Security policy

## Reporting a vulnerability

Please report security issues privately via GitHub's private vulnerability reporting
(Security → Report a vulnerability) rather than in a public issue. If the repository is
mirrored on Nostr/GRASP, a NIP-44 encrypted DM to the maintainer npub is also fine.

Please include a minimal PDF and the steps needed to reproduce where possible.

## Threat model (desktop v1)

- **In scope:** malicious PDF files (the parser is PDFium — C++), link annotation URIs,
  local file changes (reload), config/state inputs, clipboard contents.
- **Out of scope:** an attacker who already has the same user's file permissions; OS
  sandbox escapes; denial of service by resource exhaustion on huge documents (bounded by
  cache/size clamps).

## Built-in mitigations

- No network code in the application; the only outbound action is opening an external
  `http(s)` link **after an explicit confirmation dialog** (other schemes and URLs with
  userinfo/control characters are refused).
- No JavaScript engine is bundled: the PDFium build used has no V8 and PDFs are rendered
  without executing embedded scripts.
- Rendered pages are capped to 8000 px per axis; cache size is bounded (`cache_mb`).
- Search/selection/reading state persist only locally under `~/.local/state/npdf/` (keyed
  by a hash, not the filename); no telemetry or crash reporting.
- Password-protected PDFs: password is entered via the prompt dialog (or `--password`),
  held in memory only, never written to disk.
- stdin input is written to a per-user private temp file (0600, `create_new`) in
  `$XDG_RUNTIME_DIR`, never a predictable name in `/tmp`.
- State/config writes go under the user's own `$XDG_STATE_HOME` / `$XDG_CONFIG_HOME`.

## Known gaps (accepted for 0.1.0, tracked for hardening)

- **PDFium parses untrusted PDFs in a separate sandboxed worker process** (S-04, Linux desktop):
  the UI opens the document read-only and spawns `npdf --render-worker` with the document fd on
  fd 3. The worker loads the PDFium shared library first, then — **before touching fd 3 or parsing
  any PDF byte** — applies `PR_SET_NO_NEW_PRIVS`, `PR_SET_DUMPABLE=0`, resource limits
  (`RLIMIT_AS`, `RLIMIT_NOFILE`), Landlock (all filesystem access classes, zero path rules — the
  document is read from the already-open fd) and a seccomp-bpf allowlist
  (`open`/`openat`/`openat2` return `EACCES`; `statx` returns `ENOSYS` and `newfstatat` `EACCES` so no
  pathname probe can reach the kernel — fd metadata uses `fstat`; seccomp cannot inspect pathname
  pointers, so path-taking syscalls are denied outright; `mmap`/`mprotect` reject `PROT_EXEC`;
  no `execve`/`fork`/`clone`/`socket`/`connect`/`ptrace`).
  The worker fails closed if `no_new_privs` or seccomp did not attach (`NPDF_ALLOW_UNSANDBOXED=1`
  is a developer-only override), and reports `(landlock, seccomp)` back to the UI. The worker
  talks to the UI over length-prefixed frames on stdin/stdout; every reply is bounds-checked on
  the UI side (frame size, page/outline/link/char counts, bitmap dimensions, finite floats);
  rendered RGBA is sent in the reply frame (memfd tile transfer is a further optimisation).
  `NPDF_NO_WORKER=1` exists only as a developer escape hatch to run the old in-process backend —
  never use it for untrusted documents.
- Android (M6) is planned as `pdf.js` inside a sandboxed WebView (`isolatedProcess` renderer
  service), not the desktop PDFium worker.
- `--password` on the command line is visible in the process list; prefer the prompt.
- Link/selection hit-testing and text/search overlays are rotation-aware (T9, `rotate_rect` /
  `unrotate_point` in `npdf-core`); a PDF carrying an internal `/Rotate` page attribute relies on
  PDFium reporting rotated page geometry consistently.
- The seccomp filter pins the process architecture (x86_64 / aarch64); other architectures fail
  closed until their audit constant is added.
- Informational logs (file paths, search queries) are emitted only with `--debug` or
  `NPDF_DEBUG=1` — under a `.desktop` launch stderr is captured by journald.
