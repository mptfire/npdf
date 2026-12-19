//! S-04: render worker process boundary.
//!
//! The GTK UI process never hands untrusted bytes to PDFium directly: it opens
//! the document read-only and spawns `npdf --render-worker` with the document
//! fd as fd 3. The worker (same binary) loads PDFium, verifies the document,
//! then drops a Landlock + seccomp sandbox on itself (see `sandbox`).
//!
//! Wire format: length-prefixed frames over the child's stdin/stdout pipes
//! (u32 LE length, then payload). All fields little-endian.
//!
//! Requests:  1 Init{password?} | 2 Render{page,w,h} | 3 Links{page} | 4 Chars{page} | 0 Quit
//! Responses start with a status byte (0 ok, 1 err + message).

pub mod sandbox;

use npdf_core::{
    BackendError, LinkDest, OutlineItem, PageLink, PageSize, PageText, PdfBackend, RenderedBitmap,
    Result, TextChar,
};
use std::cell::RefCell;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

// W-03: the UI process treats every worker reply as untrusted data. Bounds for
// everything a reply can ask the UI to allocate or parse.
const MAX_FRAME: usize = 256 * 1024 * 1024 + 64;
const MAX_PAGES: u32 = 100_000;
const MAX_OUTLINE: u32 = 50_000;
const MAX_LINKS: u32 = 10_000;
const MAX_CHARS: u32 = 500_000;
const MAX_STR: usize = 65_536;
const MAX_DIM: u32 = 8000;

fn write_frame(w: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    w.write_all(&(payload.len() as u32).to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

fn read_frame(r: &mut impl Read) -> std::io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(Some(buf))
}

struct R<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> R<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, p: 0 }
    }
    fn u8(&mut self) -> Option<u8> {
        if self.p + 1 > self.b.len() { return None; }
        let v = self.b[self.p];
        self.p += 1;
        Some(v)
    }
    fn u32(&mut self) -> Option<u32> {
        if self.p + 4 > self.b.len() { return None; }
        let v = u32::from_le_bytes(self.b[self.p..self.p + 4].try_into().ok()?);
        self.p += 4;
        Some(v)
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn f64(&mut self) -> Option<f64> {
        if self.p + 8 > self.b.len() { return None; }
        let v = f64::from_le_bytes(self.b[self.p..self.p + 8].try_into().ok()?);
        self.p += 8;
        Some(v)
    }
    /// W-03: coordinates/sizes must be finite (reject NaN / inf).
    fn f64f(&mut self) -> Option<f64> {
        let v = self.f64()?;
        if v.is_finite() { Some(v) } else { None }
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        if n > MAX_STR || self.p + n > self.b.len() { return None; }
        let s = String::from_utf8_lossy(&self.b[self.p..self.p + n]).into_owned();
        self.p += n;
        Some(s)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.p + n > self.b.len() { return None; }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Some(s)
    }
}

fn put_u8(b: &mut Vec<u8>, v: u8) { b.push(v); }
fn put_u32(b: &mut Vec<u8>, v: u32) { b.extend_from_slice(&v.to_le_bytes()); }
fn put_i32(b: &mut Vec<u8>, v: i32) { b.extend_from_slice(&v.to_le_bytes()); }
fn put_f64(b: &mut Vec<u8>, v: f64) { b.extend_from_slice(&v.to_le_bytes()); }
fn put_str(b: &mut Vec<u8>, s: &str) {
    put_u32(b, s.len() as u32);
    b.extend_from_slice(s.as_bytes());
}

fn err_reply(msg: &str) -> Vec<u8> {
    let mut out = Vec::new();
    put_u8(&mut out, 1);
    put_str(&mut out, msg);
    out
}

fn check_status(resp: &[u8]) -> std::result::Result<R<'_>, String> {
    let mut r = R::new(resp);
    match r.u8() {
        Some(0) => Ok(r),
        Some(_) => Err(r.string().unwrap_or_else(|| "worker error".into())),
        None => Err("empty worker response".into()),
    }
}

// ---------- client side (parent process) ----------

struct Conn {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Conn {
    fn request(&mut self, payload: &[u8]) -> std::io::Result<Vec<u8>> {
        write_frame(&mut self.stdin, payload)?;
        match read_frame(&mut self.stdout)? {
            Some(f) => Ok(f),
            None => Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "worker closed")),
        }
    }
}

pub struct WorkerBackend {
    child: Child,
    conn: RefCell<Conn>,
    page_sizes: Vec<PageSize>,
    outline: Vec<OutlineItem>,
    /// W-02: what the worker reported actually attached.
    sandbox_landlock: bool,
    sandbox_seccomp: bool,
}

impl WorkerBackend {
    /// (landlock, seccomp) as reported by the worker in its Init reply.
    pub fn sandbox_status(&self) -> (bool, bool) {
        (self.sandbox_landlock, self.sandbox_seccomp)
    }
}

impl Drop for WorkerBackend {
    fn drop(&mut self) {
        // polite Quit, then make sure it is gone
        if let Ok(mut c) = self.conn.try_borrow_mut() {
            let _ = write_frame(&mut c.stdin, &[0u8]);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl WorkerBackend {
    pub fn spawn(path: &Path, password: Option<&str>) -> Result<Self> {
        let file = File::open(path)
            .map_err(|e| BackendError::Open(format!("{path:?}: {e}")))?;
        let fd = file.as_raw_fd();
        let exe = std::env::current_exe()
            .map_err(|e| BackendError::Open(format!("current_exe: {e}")))?;
        let mut cmd = Command::new(exe);
        cmd.arg("--render-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        unsafe {
            use std::os::unix::process::CommandExt;
            cmd.pre_exec(move || {
                // document fd -> fd 3 (dup2 clears CLOEXEC), nothing else inherited
                if fd != 3 {
                    if libc::dup2(fd, 3) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                } else {
                    libc::fcntl(3, libc::F_SETFD, 0);
                }
                // W-05: close every fd above 3 (GTK/Mesa/Wayland leaked fds).
                // close_range is best-effort: older kernels return ENOSYS.
                let _ = libc::syscall(libc::SYS_close_range, 4u32, u32::MAX, 0u32);
                Ok(())
            });
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| BackendError::Open(format!("spawn worker: {e}")))?;
        let stdin = child.stdin.take().ok_or_else(|| BackendError::Open("worker stdin".into()))?;
        let stdout = BufReader::new(
            child.stdout.take().ok_or_else(|| BackendError::Open("worker stdout".into()))?,
        );
        let be = Self {
            child,
            conn: RefCell::new(Conn { stdin, stdout }),
            page_sizes: Vec::new(),
            outline: Vec::new(),
            sandbox_landlock: false,
            sandbox_seccomp: false,
        };
        // Init: hand over the password (if any); worker responds with sizes + outline
        let mut req = Vec::new();
        put_u8(&mut req, 1);
        match password {
            Some(p) => {
                put_u8(&mut req, 1);
                put_str(&mut req, p);
            }
            None => put_u8(&mut req, 0),
        }
        let resp = be
            .conn
            .borrow_mut()
            .request(&req)
            .map_err(|e| BackendError::Open(format!("worker init io: {e}")))?;
        let mut r = check_status(&resp).map_err(BackendError::Open)?;
        // W-02: worker reports whether Landlock / seccomp actually attached.
        let landlock = r.u8().ok_or_else(|| BackendError::Open("bad init reply".into()))? != 0;
        let seccomp = r.u8().ok_or_else(|| BackendError::Open("bad init reply".into()))? != 0;
        if !seccomp || !landlock {
            eprintln!("[npdf-worker] warning: worker sandbox incomplete (landlock={landlock} seccomp={seccomp})");
        }
        let mut sizes = Vec::new();
        let n = r.u32().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
        if n > MAX_PAGES {
            return Err(BackendError::Open(format!("worker sent too many pages: {n}")));
        }
        for _ in 0..n {
            let w = r.f64f().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
            let h = r.f64f().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
            if w <= 0.0 || h <= 0.0 {
                return Err(BackendError::Open("bad page size from worker".into()));
            }
            sizes.push(PageSize { width: w, height: h });
        }
        let mut outline = Vec::new();
        let on = r.u32().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
        if on > MAX_OUTLINE {
            return Err(BackendError::Open(format!("worker sent too many outline items: {on}")));
        }
        for _ in 0..on {
            let title = r.string().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
            let page = r.i32().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
            let depth = r.u32().ok_or_else(|| BackendError::Open("bad init reply".into()))?;
            outline.push(OutlineItem {
                title,
                page: if page < 0 { None } else { Some(page as usize) },
                depth: depth as usize,
            });
        }
        let mut be = be;
        be.page_sizes = sizes;
        be.outline = outline;
        be.sandbox_landlock = landlock;
        be.sandbox_seccomp = seccomp;
        Ok(be)
    }
}

impl PdfBackend for WorkerBackend {
    fn open(path: &Path) -> Result<Self> {
        Self::spawn(path, None)
    }
    fn open_with_password(path: &Path, password: Option<&str>) -> Result<Self> {
        Self::spawn(path, password)
    }
    fn page_count(&self) -> usize {
        self.page_sizes.len()
    }
    fn page_size(&self, index: usize) -> Result<PageSize> {
        self.page_sizes
            .get(index)
            .copied()
            .ok_or_else(|| BackendError::Render(format!("page {index} out of range")))
    }
    fn page_sizes(&mut self) -> Result<Vec<PageSize>> {
        Ok(self.page_sizes.clone())
    }
    fn render_page(&self, index: usize, width_px: u32, height_px: u32) -> Result<RenderedBitmap> {
        let mut req = Vec::new();
        put_u8(&mut req, 2);
        put_u32(&mut req, index as u32);
        put_u32(&mut req, width_px);
        put_u32(&mut req, height_px);
        let resp = self
            .conn
            .borrow_mut()
            .request(&req)
            .map_err(|e| BackendError::Render(format!("worker ipc: {e}")))?;
        let mut r = check_status(&resp).map_err(BackendError::Render)?;
        let w = r.u32().ok_or_else(|| BackendError::Render("bad render reply".into()))?;
        let h = r.u32().ok_or_else(|| BackendError::Render("bad render reply".into()))?;
        // W-03: never trust dimensions from the worker
        if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
            return Err(BackendError::Render(format!("worker returned bad bitmap size {w}x{h}")));
        }
        let n = (w as usize)
            .checked_mul(h as usize)
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| BackendError::Render("bitmap size overflow".into()))?;
        let rgba = r
            .take(n)
            .ok_or_else(|| BackendError::Render("bad render reply".into()))?
            .to_vec();
        Ok(RenderedBitmap { width: w, height: h, rgba })
    }
    fn page_links(&self, index: usize) -> Result<Vec<PageLink>> {
        let mut req = Vec::new();
        put_u8(&mut req, 3);
        put_u32(&mut req, index as u32);
        let resp = self
            .conn
            .borrow_mut()
            .request(&req)
            .map_err(|e| BackendError::Render(format!("worker ipc: {e}")))?;
        let mut r = check_status(&resp).map_err(BackendError::Render)?;
        let n = r.u32().ok_or_else(|| BackendError::Render("bad links reply".into()))?;
        if n > MAX_LINKS {
            return Err(BackendError::Render(format!("worker sent too many links: {n}")));
        }
        let mut out = Vec::new();
        for _ in 0..n {
            let left = r.f64f().ok_or_else(|| BackendError::Render("bad link".into()))?;
            let top = r.f64f().ok_or_else(|| BackendError::Render("bad link".into()))?;
            let right = r.f64f().ok_or_else(|| BackendError::Render("bad link".into()))?;
            let bottom = r.f64f().ok_or_else(|| BackendError::Render("bad link".into()))?;
            let kind = r.u8().ok_or_else(|| BackendError::Render("bad link".into()))?;
            let dest = if kind == 0 {
                LinkDest::Page(r.u32().ok_or_else(|| BackendError::Render("bad link".into()))? as usize)
            } else {
                LinkDest::Uri(r.string().ok_or_else(|| BackendError::Render("bad link".into()))?)
            };
            out.push(PageLink { left, top, right, bottom, dest });
        }
        Ok(out)
    }
    fn page_chars(&self, index: usize) -> Result<PageText> {
        let mut req = Vec::new();
        put_u8(&mut req, 4);
        put_u32(&mut req, index as u32);
        let resp = self
            .conn
            .borrow_mut()
            .request(&req)
            .map_err(|e| BackendError::Text(format!("worker ipc: {e}")))?;
        let mut r = check_status(&resp).map_err(BackendError::Text)?;
        let n = r.u32().ok_or_else(|| BackendError::Text("bad chars reply".into()))?;
        if n > MAX_CHARS {
            return Err(BackendError::Text(format!("worker sent too many chars: {n}")));
        }
        let mut chars = Vec::new();
        for _ in 0..n {
            let ch = char::from_u32(r.u32().ok_or_else(|| BackendError::Text("bad chars".into()))?)
                .unwrap_or('\u{FFFD}');
            let left = r.f64f().ok_or_else(|| BackendError::Text("bad chars".into()))?;
            let top = r.f64f().ok_or_else(|| BackendError::Text("bad chars".into()))?;
            let right = r.f64f().ok_or_else(|| BackendError::Text("bad chars".into()))?;
            let bottom = r.f64f().ok_or_else(|| BackendError::Text("bad chars".into()))?;
            chars.push(TextChar { ch, left, top, right, bottom });
        }
        Ok(PageText { chars })
    }
    fn page_text(&self, index: usize) -> Result<String> {
        Ok(self.page_chars(index)?.text())
    }
    fn outline(&self) -> Result<Vec<OutlineItem>> {
        Ok(self.outline.clone())
    }
}

// ---------- worker side (child process) ----------

pub fn run_worker_server() -> ! {
    use std::os::unix::io::FromRawFd;
    let mut stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    let frame = match read_frame(&mut stdin) {
        Ok(Some(f)) => f,
        _ => std::process::exit(1),
    };
    let mut r = R::new(&frame);
    if r.u8() != Some(1) {
        std::process::exit(2);
    }
    let password = match r.u8() {
        Some(1) => r.string(),
        _ => None,
    };
    let lib = std::env::var_os("NPDF_PDFIUM_LIB").map(PathBuf::from);

    // W-01: dlopen the engine library first (needs filesystem + PROT_EXEC),
    // then lock the worker down BEFORE touching fd 3 or parsing any untrusted
    // PDF byte (header, xref, encryption dict, page tree, outline strings).
    let prepared = match npdf_pdfium::prepare_engine(lib.as_deref(), password.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            let _ = write_frame(&mut stdout, &err_reply(&e.to_string()));
            std::process::exit(1);
        }
    };
    let status = sandbox::apply();
    // W-02: fail closed — never parse untrusted bytes without at least
    // no_new_privs + seccomp, unless a developer explicitly opts out.
    let allow_unsandboxed = std::env::var_os("NPDF_ALLOW_UNSANDBOXED").is_some();
    if !status.required_ok() && !allow_unsandboxed {
        let msg = format!(
            "sandbox unavailable (no_new_privs={} seccomp={} landlock={})",
            status.no_new_privs, status.seccomp, status.landlock
        );
        let _ = write_frame(&mut stdout, &err_reply(&msg));
        std::process::exit(3);
    }

    // document fd 3, inherited from the parent via dup2 (touched only now)
    let file = unsafe { File::from_raw_fd(3) };
    let mut be = match prepared.open_file(file) {
        Ok(b) => b,
        Err(e) => {
            let _ = write_frame(&mut stdout, &err_reply(&e.to_string()));
            std::process::exit(1);
        }
    };
    let sizes = match be.page_sizes() {
        Ok(s) => s,
        Err(e) => {
            let _ = write_frame(&mut stdout, &err_reply(&e.to_string()));
            std::process::exit(1);
        }
    };
    let outline = be.outline().unwrap_or_default();
    let mut out = Vec::new();
    put_u8(&mut out, 0);
    // W-02: report what actually attached
    put_u8(&mut out, status.landlock as u8);
    put_u8(&mut out, status.seccomp as u8);
    put_u32(&mut out, sizes.len() as u32);
    for s in &sizes {
        put_f64(&mut out, s.width);
        put_f64(&mut out, s.height);
    }
    put_u32(&mut out, outline.len() as u32);
    for it in &outline {
        put_str(&mut out, &it.title);
        put_i32(&mut out, it.page.map(|p| p as i32).unwrap_or(-1));
        put_u32(&mut out, it.depth as u32);
    }
    if write_frame(&mut stdout, &out).is_err() {
        std::process::exit(1);
    }

    loop {
        let Ok(Some(frame)) = read_frame(&mut stdin) else { break };
        let mut r = R::new(&frame);
        let Some(tag) = r.u8() else { break };
        let reply: Vec<u8> = match tag {
            0 => break,
            2 => {
                let (Some(page), Some(w), Some(h)) = (r.u32(), r.u32(), r.u32()) else {
                    write_frame(&mut stdout, &err_reply("bad render request")).ok();
                    continue;
                };
                match be.render_page(page as usize, w, h) {
                    Ok(bmp) => {
                        let mut out = Vec::with_capacity(9 + bmp.rgba.len());
                        put_u8(&mut out, 0);
                        put_u32(&mut out, bmp.width);
                        put_u32(&mut out, bmp.height);
                        out.extend_from_slice(&bmp.rgba);
                        out
                    }
                    Err(e) => err_reply(&e.to_string()),
                }
            }
            3 => {
                let Some(page) = r.u32() else {
                    write_frame(&mut stdout, &err_reply("bad links request")).ok();
                    continue;
                };
                match be.page_links(page as usize) {
                    Ok(links) => {
                        let mut out = Vec::new();
                        put_u8(&mut out, 0);
                        put_u32(&mut out, links.len() as u32);
                        for l in &links {
                            put_f64(&mut out, l.left);
                            put_f64(&mut out, l.top);
                            put_f64(&mut out, l.right);
                            put_f64(&mut out, l.bottom);
                            match &l.dest {
                                LinkDest::Page(p) => {
                                    put_u8(&mut out, 0);
                                    put_u32(&mut out, *p as u32);
                                }
                                LinkDest::Uri(u) => {
                                    put_u8(&mut out, 1);
                                    put_str(&mut out, u);
                                }
                            }
                        }
                        out
                    }
                    Err(e) => err_reply(&e.to_string()),
                }
            }
            4 => {
                let Some(page) = r.u32() else {
                    write_frame(&mut stdout, &err_reply("bad chars request")).ok();
                    continue;
                };
                match be.page_chars(page as usize) {
                    Ok(pt) => {
                        let mut out = Vec::new();
                        put_u8(&mut out, 0);
                        put_u32(&mut out, pt.chars.len() as u32);
                        for c in &pt.chars {
                            put_u32(&mut out, c.ch as u32);
                            put_f64(&mut out, c.left);
                            put_f64(&mut out, c.top);
                            put_f64(&mut out, c.right);
                            put_f64(&mut out, c.bottom);
                        }
                        out
                    }
                    Err(e) => err_reply(&e.to_string()),
                }
            }
            _ => err_reply("unknown request"),
        };
        if write_frame(&mut stdout, &reply).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

/// True when the running process is the sandboxed worker (env probe helper).
pub fn is_worker_process() -> bool {
    std::env::args().nth(1).as_deref() == Some("--render-worker")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip_and_size_cap() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"hello").unwrap();
        let mut cur = std::io::Cursor::new(buf);
        assert_eq!(read_frame(&mut cur).unwrap().as_deref(), Some(&b"hello"[..]));
        // EOF -> None
        assert!(read_frame(&mut cur).unwrap().is_none());

        // oversized length header must be rejected without allocating
        let mut bad = Vec::new();
        bad.extend_from_slice(&(MAX_FRAME as u32 + 1).to_le_bytes());
        let mut cur = std::io::Cursor::new(bad);
        assert!(read_frame(&mut cur).is_err());
    }

    #[test]
    fn decoder_rejects_untrusted_values() {
        // string longer than MAX_STR
        let mut b = Vec::new();
        put_u32(&mut b, MAX_STR as u32 + 1);
        b.extend(std::iter::repeat(b'x').take(16));
        assert!(R::new(&b).string().is_none());

        // non-finite floats (NaN / inf) are rejected by f64f
        let mut b2 = Vec::new();
        put_f64(&mut b2, f64::NAN);
        assert!(R::new(&b2).f64f().is_none());
        let mut b3 = Vec::new();
        put_f64(&mut b3, f64::INFINITY);
        assert!(R::new(&b3).f64f().is_none());
        let mut b4 = Vec::new();
        put_f64(&mut b4, 12.5);
        assert_eq!(R::new(&b4).f64f(), Some(12.5));

        // short buffer is a clean None, not a panic
        assert!(R::new(&[1, 2]).u32().is_none());
    }
}
