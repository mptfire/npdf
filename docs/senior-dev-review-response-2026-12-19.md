# npdf — response to senior-dev review (2026-12-19)

## S-04 renderer sandbox — IMPLEMENTED (worker-process split, 2026-12-19)

Accepted the direction: **no bwrap as the core boundary** (breaks nested in Flatpak, doesn't
map to Android). Planned thin IPC boundary behind the existing `PdfBackend` trait:

- **Linux:** re-exec the same binary as a helper (`npdf --render-worker`) — no fork-after-threads;
  read-only PDF fd passed over a Unix `socketpair`; rendered RGBA tiles via `memfd_create`
  (no pipe pixel copies); then `PR_SET_NO_NEW_PRIVS`, `PR_SET_DUMPABLE=0`, Landlock (no fs
  access beyond the doc fd) and a seccomp-bpf allowlist. Same mechanism under Flatpak, RPM
  and bare Linux.
- **Android (M6):** same trait onto an `android:isolatedProcess="true"` Service with Binder +
  `ParcelFileDescriptor` + `SharedMemory`/`HardwareBuffer`.
- **Not blocking the source push.** SECURITY.md now states explicitly: "PDFium currently
  parses untrusted PDFs in-process (worker thread, no OS sandbox); untrusted-PDF isolation is
  tracked for the next milestone" with the helper-process plan. Tracked as M6-pre / hardening.

## Sanity checks on fixes & open items — done

| ID | Follow-up applied |
|---|---|
| **S-01** | Added **512 MiB stdin cap** (`take(MAX+1)` → error) so piping `/dev/zero` can't exhaust tmpfs/disk; kept `$XDG_RUNTIME_DIR` (0700) primary; if unset, creates a private **0700** dir under temp_dir (`npdf-<uid>`) and `create_new` + 0600 file inside. Unlinking early is not possible with the per-op reload design (doc is re-opened per operation from the path) — noted as residual. |
| **S-02** | Scheme check now case-insensitive (`http://`/`https://`), host split at `/ ? #`; added **backslash reject**; kept control/whitespace + `@`-in-authority rejects. Opener is `gio::AppInfo::launch_default_for_uri` (no shell, no `sh -c`); no `--arg` needed. |
| **S-03** | Sibling sweep done: `goto_hit` h.page bound guard added; **found & fixed a real reload-staleness bug** — mtime reload kept old rendered surfaces, page texts, links and search hits (stale content + stale hit pages). Reload now clears cache/inflight/page_texts/links/hits/selection and bumps gen. Checked `step_page`/`step_hit`/`record_jump`/`layout` for `usize` underflow (`saturating_sub`, empty-page early return). |
| **S-05** | Accepted as documented; `--password-fd N` deferred (noted for post-0.1). |
| **S-06** | `chrono` is an unconditional dependency of `pdfium-render` (cannot drop via features). Added `.cargo/audit.toml` ignoring `RUSTSEC-2026-0543` with a dated re-check comment → `cargo audit` now clean. |
| **S-07 / S-08** | Confirmed as **release blockers, not source-push blockers**: Flatpak sha256 pin + RPM vendoring left TODO/documented in the manifest/spec; binaries will not be published before those are resolved. |
| **S-09** | **Fixed now**: state writes go to a sibling temp file with mode **0600**, `sync_all`, then `rename` (atomic; no torn file, no other-local-user read). |
| **S-10** | **Fixed now**: all informational logs (file paths, search queries, outline/render lines) now go through a `dlog!` macro enabled only by `--debug` or `NPDF_DEBUG=1`; default stderr prints no paths/queries. Error lines strip the path/message unless debug. (journald capture acknowledged.) |

## Rotation residual — response

Both failure modes noted (PDFium `/Rotate` double-application via FPDF_PageToDevice/FPDF_DeviceToPage rotate arg,
and non-zero CropBox origin translation order vs Y-inversion). Not yet transformed;
**safe guard added**: link hit-testing, drag/locate selection, and search/selection overlay
drawing are DISABLED while `rot != 0` (wrong-position overlays no longer drawn/clickable).
Proper rotation-aware coordinate transform remains the open M4 residual.

## Push gate status

- Source push to GitHub `mptfire/npdf` + ngit GRASP: ready after this round (S-09 + S-10 done,
  S-06 audit clean, tests 20/20, gitleaks/private-ref clean) — awaiting owner explicit go.
- Binaries/Flatpak/RPM: HOLD until S-07 sha256 pin + S-08 vendoring.
- Verification of this round: `cargo build --release` OK; `cargo test -p npdf -p npdf-core` →
  10 + 10 passed; `cargo audit` → clean (1 ignored with dated comment); export scan/gitleaks clean;
  `public-release` branch refreshed.

---

## S-04 implementation addendum (2026-12-19, second pass)

Shipped the review's §1 design as a first Linux implementation:

- **new crate `crates/npdf-worker`** — framed IPC protocol, client `WorkerBackend` (implements the
  existing `PdfBackend` trait), worker server `run_worker_server()`, `sandbox` module.
- **`npdf --render-worker`** = the same binary re-exec'd as the helper. Parent opens the PDF
  read-only and passes the fd as **fd 3** via `pre_exec` `dup2`; no path reaches the worker.
- **IPC**: length-prefixed frames over the child's stdin/stdout pipes (Init/Render/Links/Chars/Quit).
  Worker loads PDFium via `PdfiumBackend::open_with_file` (per-op `load_pdf_from_reader` on a
  clone of the fd — no path opens).
- **sandbox applied after init, before serving**: `PR_SET_NO_NEW_PRIVS`, `PR_SET_DUMPABLE=0`,
  **Landlock** (all handled fs classes, zero path rules → every path open/mkdir/unlink denied),
  **seccomp-bpf allowlist** (read/write/close/mmap/brk/futex/clock/getrandom/exit…; no
  open/openat/execve/socket/connect).
- **verified**: `/proc/<worker>/status` → `NoNewPrivs: 1`, `Seccomp: 2`, `Seccomp_filters: 1`,
  `CoreDumping: 0`; UI process has Seccomp 0; 500-page search via worker OK (830 ms), render via
  worker OK, toc2 links/outline OK; 20 tests pass; `NPDF_NO_WORKER=1` keeps the old in-process
  backend for debugging only.
- **still open**: memfd_create tile transfer (pixels currently sent in the reply frame — copy,
  not zero-copy), Android isolatedProcess mapping (M6), fuzzing corpus under the sandbox.
