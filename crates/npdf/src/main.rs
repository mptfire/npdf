//! npdf — GTK4 PDF viewer (M2: navigation — TOC sidebar, links, history,
//! position restore, scroll keys, zoom, LRU surface cache, HiDPI).

use gtk4::cairo;
use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{AlertDialog, Application, ApplicationWindow, DrawingArea, Entry, GestureClick, GestureDrag, ListBox, ListBoxRow, Revealer, ScrolledWindow, Viewport};
use npdf_core::{
    char_at, doc_key, find_matches, hit_rect, load_state_table, save_state, selection_text, DocState, LinkDest,
    OutlineItem, PageLink, PageSize, PageText, PdfBackend, SearchHit,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Instant;

use std::sync::atomic::{AtomicBool, Ordering};

/// S-10: privacy — informational logs contain file paths and search queries.
/// Under a .desktop launch stderr is captured by journald, so these are
/// emitted only with --debug or NPDF_DEBUG=1. Errors still go to stderr.
static DEBUG_LOG: AtomicBool = AtomicBool::new(false);

fn debug_on() -> bool {
    DEBUG_LOG.load(Ordering::Relaxed)
        || matches!(std::env::var("NPDF_DEBUG"), Ok(v) if !v.is_empty() && v != "0")
}

macro_rules! dlog {
    ($($a:tt)*) => { if debug_on() { eprintln!($($a)*); } };
}

// ---------- worker protocol ----------

enum Job {
    Open { path: PathBuf, password: Option<String> },
    Render { page: usize, w: u32, h: u32, gen: u64, invert: bool, rot: u16 },
    Search { query: String, gen: u64 },
}

enum Msg {
    Opened { pages: Vec<PageSize>, name: String, open_ms: u128 },
    Outline { items: Vec<OutlineItem> },
    Rendered {
        page: usize,
        w: u32,
        h: u32,
        gen: u64,
        rgba: Vec<u8>,
        render_ms: u128,
        links: Vec<PageLink>,
        text: PageText,
    },
    SearchDone { hits: Vec<SearchHit>, gen: u64 },
    Failed { context: String, message: String },
}

// ---------- view state ----------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Zoom {
    FitWidth,
    FitPage,
    Percent(f64),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Continuous,
    Single,
}

fn zoom_code(z: Zoom) -> String {
    match z {
        Zoom::FitWidth => "w".into(),
        Zoom::FitPage => "p".into(),
        Zoom::Percent(p) => format!("%{p}"),
    }
}

fn parse_zoom(code: &str) -> Option<Zoom> {
    match code {
        "w" => Some(Zoom::FitWidth),
        "p" => Some(Zoom::FitPage),
        c if c.starts_with('%') => c[1..].parse::<f64>().ok().map(Zoom::Percent),
        _ => None,
    }
}

struct View {
    pages: Vec<PageSize>, // points
    tops: Vec<f64>,       // cumulative y at current zoom (logical px)
    doc_w: f64,
    doc_h: f64,
    zoom: Zoom,
    /// Resolved scale for the current layout (logical px per PDF point).
    /// `zoom` keeps the user's choice (FitWidth / FitPage / Percent); this is
    /// the effective value computed in `layout()` (R-04).
    effective_scale: f64,
    mode: Mode,
    current: usize,
    gen: u64,
    jump_digits: Option<String>,
    history: Vec<usize>,
    hist_pos: usize,
    /// rotation in degrees clockwise: 0 / 90 / 180 / 270
    rot: u16,
    /// dark-mode colour invert (night mode)
    invert: bool,
}

impl View {
    fn scale(&self) -> f64 {
        self.effective_scale.max(0.05)
    }

    /// Page size after rotation (points).
    fn oriented(&self, p: PageSize) -> (f64, f64) {
        if self.rot == 90 || self.rot == 270 {
            (p.height, p.width)
        } else {
            (p.width, p.height)
        }
    }

    fn layout(&mut self, avail_w: f64, avail_h: f64) {
        if self.pages.is_empty() {
            self.tops.clear();
            self.doc_w = avail_w;
            self.doc_h = avail_h;
            return;
        }
        let max_w = self.pages.iter().map(|p| self.oriented(*p).0).fold(0.0_f64, f64::max);
        let max_h = self.pages.iter().map(|p| self.oriented(*p).1).fold(0.0_f64, f64::max);
        let s = match self.zoom {
            Zoom::FitWidth => ((avail_w - 24.0) / max_w.max(1.0)).clamp(0.05, 8.0),
            Zoom::FitPage => ((avail_w - 24.0) / max_w.max(1.0))
                .min((avail_h - 24.0) / max_h.max(1.0))
                .clamp(0.05, 8.0),
            Zoom::Percent(p) => p.clamp(0.05, 8.0),
        };
        // R-04: never rewrite `self.zoom` here — FitWidth/FitPage must survive
        // resizes and TOC toggles (and must persist as "w"/"p" in state).
        self.effective_scale = s;
        let gap = 12.0_f64;
        match self.mode {
            Mode::Continuous => {
                self.tops.clear();
                let mut y = gap;
                for p in &self.pages {
                    self.tops.push(y);
                    y += self.oriented(*p).1 * s + gap;
                }
                self.doc_w = (max_w * s + 24.0).max(avail_w.min(2000.0));
                self.doc_h = y;
            }
            Mode::Single => {
                self.tops = vec![gap];
                let p = self.pages[self.current.min(self.pages.len().saturating_sub(1))];
                self.doc_w = (max_w * s + 24.0).max(avail_w.min(2000.0));
                self.doc_h = self.oriented(p).1 * s + 2.0 * gap;
            }
        }
    }

    /// (x, y, w, h) of page i in logical px (document coordinates).
    fn page_at(&self, i: usize) -> (f64, f64, f64, f64) {
        let s = self.scale();
        let (pw, ph) = self.oriented(self.pages[i]);
        let w = pw * s;
        let h = ph * s;
        let x = ((self.doc_w - w) / 2.0).max(12.0);
        let y = if self.mode == Mode::Single { 12.0 } else { self.tops[i] };
        (x, y, w, h)
    }

    fn record_jump(&mut self, i: usize) {
        if self.current == i {
            return;
        }
        if self.history.is_empty() {
            // seed with where we started so Back returns to the first page
            self.history.push(self.current);
            self.hist_pos = 0;
        }
        if self.history.len() > self.hist_pos + 1 {
            self.history.truncate(self.hist_pos + 1);
        }
        self.history.push(i);
        self.hist_pos = self.history.len() - 1;
        self.current = i;
    }

    fn back(&mut self) -> Option<usize> {
        if self.hist_pos > 0 {
            self.hist_pos -= 1;
            let i = self.history[self.hist_pos];
            self.current = i;
            Some(i)
        } else {
            None
        }
    }

    fn forward(&mut self) -> Option<usize> {
        if self.hist_pos + 1 < self.history.len() {
            self.hist_pos += 1;
            let i = self.history[self.hist_pos];
            self.current = i;
            Some(i)
        } else {
            None
        }
    }

    fn toggle_mode(&mut self) {
        self.mode = if self.mode == Mode::Continuous { Mode::Single } else { Mode::Continuous };
        self.gen += 1;
    }

    fn step_page(&mut self, dir: i32) -> Option<usize> {
        let n = self.pages.len();
        if n == 0 {
            return None;
        }
        let next = (self.current as i64 + dir as i64).clamp(0, n as i64 - 1) as usize;
        if next != self.current {
            self.current = next;
            Some(next)
        } else {
            None
        }
    }
}

// ---------- surface cache (cairo ImageSurface per rendered page) ----------

struct SurfaceCache {
    max_bytes: usize,
    bytes: usize,
    map: HashMap<(usize, u32, u32), (cairo::ImageSurface, usize)>,
    order: VecDeque<(usize, u32, u32)>,
}

impl SurfaceCache {
    fn new(max_bytes: usize) -> Self {
        Self { max_bytes, bytes: 0, map: HashMap::new(), order: VecDeque::new() }
    }

    fn put(&mut self, key: (usize, u32, u32), surf: cairo::ImageSurface) {
        let b = (surf.width() * surf.height() * 4) as usize;
        if let Some(old) = self.map.insert(key.clone(), (surf, b)) {
            self.bytes = self.bytes.saturating_sub(old.1);
        } else {
            self.bytes += b;
            self.order.push_back(key.clone());
        }
        while self.bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else { break };
            if let Some((_, ob)) = self.map.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(ob);
            }
        }
    }

    fn get(&self, key: &(usize, u32, u32)) -> Option<&cairo::ImageSurface> {
        self.map.get(key).map(|(s, _)| s)
    }

    fn get_for_page(&self, page: usize) -> Option<&cairo::ImageSurface> {
        let mut best: Option<((usize, u32, u32), &cairo::ImageSurface)> = None;
        for (k, (s, _)) in &self.map {
            if k.0 == page {
                let replace = match &best {
                    Some((bk, _)) => k.2 > bk.2,
                    None => true,
                };
                if replace {
                    best = Some((*k, s));
                }
            }
        }
        best.map(|(_, s)| s)
    }

    fn stats(&self) -> (usize, usize) {
        (self.map.len(), self.bytes / 1048576)
    }

    fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.bytes = 0;
    }
}

// ---------- app state ----------

struct App {
    view: View,
    cache: SurfaceCache,
    inflight: HashSet<(usize, u32, u32)>,
    job_tx: mpsc::Sender<Job>,
    opened: bool,
    file: PathBuf,
    t_open: Instant,
    links: HashMap<usize, Vec<PageLink>>,
    outline: Vec<OutlineItem>,
    state_key: String,
    state_file: PathBuf,
    page_texts: HashMap<usize, PageText>,
    hits: Vec<SearchHit>,
    hit_idx: Option<usize>,
    search_gen: u64,
    /// Current text selection: (page, start char index, end char index), inclusive.
    selection: Option<(usize, usize, usize)>,
    initial_search: Option<String>,
    password: Option<String>,
    file_mtime: Option<std::time::SystemTime>,
    reloading: bool,
    initial_page: Option<usize>,
    /// Opened from stdin (`-`): temp file must not be remembered in the state file.
    is_stdin: bool,
    /// R-07: state changed, flushed by the 500 ms timer or on shutdown.
    dirty_state: bool,
}

impl App {
    fn device_scale(&self, area: &DrawingArea) -> f64 {
        area.native().and_then(|n| n.surface()).map(|s| s.scale_factor()).unwrap_or(1) as f64
    }

    fn request_visible(&mut self, area: &DrawingArea, sw: &ScrolledWindow, vp: &Viewport) {
        if !self.opened {
            return;
        }
        let sdev = self.device_scale(area);
        let vh = vp.height() as f64;
        if vh <= 1.0 {
            return;
        }
        let off = sw.vadjustment().value();
        for i in 0..self.view.pages.len() {
            let (px, py, pw, ph) = self.view.page_at(i);
            if self.view.mode == Mode::Continuous && (py + ph < off || py > off + vh) {
                continue;
            }
            if self.view.mode == Mode::Single && i != self.view.current {
                continue;
            }
            let wpx = ((pw * sdev) as u32).clamp(16, 8000);
            let hpx = ((ph * sdev) as u32).clamp(16, 8000);
            let key = (i, wpx, hpx);
            if self.cache.get(&key).is_some() || self.inflight.contains(&key) {
                continue;
            }
            let gen = self.view.gen;
            let invert = self.view.invert;
            let rot = self.view.rot;
            if let Err(e) = self.job_tx.send(Job::Render { page: i, w: wpx, h: hpx, gen, invert, rot }) {
                eprintln!("[npdf] worker send failed: {e}");
            }
            self.inflight.insert(key);
        }
    }

    fn save_state(&self) {
        if !self.opened || self.is_stdin {
            return;
        }
        let st = DocState {
            page: self.view.current,
            zoom: zoom_code(self.view.zoom),
            mode: if self.view.mode == Mode::Single { "s".into() } else { "c".into() },
        };
        save_state(&self.state_file, &self.state_key, &st);
    }

    /// R-07: mark the state dirty instead of fsync-ing on the UI thread.
    fn mark_dirty(&mut self) {
        self.dirty_state = true;
    }

    /// Flush a pending deferred state save (timer tick / shutdown).
    fn flush_state(&mut self) {
        if self.dirty_state {
            self.dirty_state = false;
            self.save_state();
        }
    }
}

/// R-01: convert canonical RGBA8 (non-premultiplied, as produced by `PdfBackend`)
/// to the in-memory layout Cairo expects for `cairo::Format::ARgb32` on
/// little-endian hosts: premultiplied BGRA (`[B, G, R, A]`).
fn rgba_to_cairo_argb(buf: &mut [u8]) {
    for px in buf.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a == 255 {
            px.swap(0, 2);
        } else {
            let r = (px[0] as u32 * a / 255) as u8;
            let g = (px[1] as u32 * a / 255) as u8;
            let b = (px[2] as u32 * a / 255) as u8;
            px[0] = b;
            px[1] = g;
            px[2] = r;
        }
    }
}

/// R-04: layout uses the visible viewport, not the (possibly oversized) canvas.
fn layout_dims(area: &DrawingArea, vp: &Viewport) -> (f64, f64) {
    let w = vp.width() as f64;
    let h = vp.height() as f64;
    if w > 1.0 && h > 1.0 {
        (w, h)
    } else {
        (area.width() as f64, area.height() as f64)
    }
}

fn update_title(win: &ApplicationWindow, st: &App) {
    let n = st.view.pages.len();
    if n == 0 {
        return;
    }
    let z = (st.view.scale() * 100.0) as u32;
    let mode = if st.view.mode == Mode::Continuous { "cont" } else { "single" };
    win.set_title(Some(&format!(
        "npdf — {} (page {}/{} · {}% · {})",
        st.file.display(),
        st.view.current + 1,
        n,
        z,
        mode
    )));
}

fn relayout(st: &mut App, area: &DrawingArea, vp: &Viewport) {
    st.view.gen += 1;
    st.inflight.clear();
    let (aw, ah) = layout_dims(area, vp);
    st.view.layout(aw, ah);
    area.set_size_request(st.view.doc_w.max(1.0) as i32, st.view.doc_h.max(1.0) as i32);
}

/// Move to page `i`. `push` records the jump in back/forward history.
fn focus_page(st: &mut App, i: usize, push: bool, area: &DrawingArea, sw: &ScrolledWindow, vp: &Viewport) {
    if i >= st.view.pages.len() {
        return;
    }
    if push {
        st.view.record_jump(i);
    } else {
        st.view.current = i;
    }
    match st.view.mode {
        Mode::Continuous => {
            let (_, y, _, _) = st.view.page_at(i);
            sw.vadjustment().set_value((y - 8.0).max(0.0));
        }
        Mode::Single => {
            st.view.gen += 1;
            st.inflight.clear();
            let (aw, ah) = layout_dims(area, vp);
            st.view.layout(aw, ah);
            area.set_size_request(st.view.doc_w.max(1.0) as i32, st.view.doc_h.max(1.0) as i32);
            sw.vadjustment().set_value(0.0);
        }
    }
    area.queue_draw();
    st.mark_dirty();
}

// ---------- key handling (pure logic, unit-testable) ----------

#[derive(Debug, PartialEq)]
enum KeyCmd {
    /// not consumed -> let GTK handle it
    Propagate,
    /// consumed - no state change
    Consumed,
    /// zoom / mode changed -> relayout + redraw
    Rerender,
    /// jump to page index (records history)
    Jump(usize),
    /// history back
    Back,
    /// history forward
    Forward,
    /// scroll by a fraction of the viewport height (+ down, - up)
    Scroll(f64),
    /// show/hide the TOC sidebar
    ToggleToc,
    /// open the search bar (Ctrl+F or /)
    SearchToggle,
    /// next / previous search hit (n / N)
    NextHit,
    PrevHit,
    /// copy current selection (Ctrl+C)
    Copy,
    /// toggle dark-mode invert (i)
    ToggleInvert,
    /// rotate 90° clockwise (r) / counter-clockwise (R)
    RotateCw,
    RotateCcw,
}

fn key_cmd(view: &mut View, name: &str, ctrl: bool, alt: bool) -> KeyCmd {
    let step = 1.25_f64;
    // history navigation: Alt+Left/Right or [ ]
    if alt && name == "Left" {
        return KeyCmd::Back;
    }
    if alt && name == "Right" {
        return KeyCmd::Forward;
    }
    match (name, ctrl) {
        ("[", false) => KeyCmd::Back,
        ("]", false) => KeyCmd::Forward,
        ("t", false) => KeyCmd::ToggleToc,
        ("f", true) => KeyCmd::SearchToggle,
        ("/", false) => KeyCmd::SearchToggle,
        ("n", false) => KeyCmd::NextHit,
        ("N", false) => KeyCmd::PrevHit,
        ("c", true) => KeyCmd::Copy,
        ("i", false) => KeyCmd::ToggleInvert,
        ("r", false) => KeyCmd::RotateCw,
        ("R", false) => KeyCmd::RotateCcw,
        ("Home", false) => KeyCmd::Jump(0),
        ("End", false) => KeyCmd::Jump(view.pages.len().saturating_sub(1)),
        ("plus" | "equal" | "KP_Add", true) => {
            view.zoom = Zoom::Percent(view.scale() * step);
            KeyCmd::Rerender
        }
        ("minus" | "KP_Subtract", true) => {
            view.zoom = Zoom::Percent(view.scale() / step);
            KeyCmd::Rerender
        }
        ("0", true) => {
            view.zoom = Zoom::FitWidth;
            KeyCmd::Rerender
        }
        ("1", false) => {
            view.zoom = Zoom::Percent(1.0);
            KeyCmd::Rerender
        }
        ("w", false) => {
            view.zoom = Zoom::FitWidth;
            KeyCmd::Rerender
        }
        ("p", false) => {
            view.zoom = Zoom::FitPage;
            KeyCmd::Rerender
        }
        ("s", false) => {
            view.toggle_mode();
            KeyCmd::Rerender
        }
        ("g", false) => {
            view.jump_digits = Some(String::new());
            KeyCmd::Consumed
        }
        ("G", false) => {
            let last = view.pages.len().saturating_sub(1);
            KeyCmd::Jump(last)
        }
        (n, false) if view.jump_digits.is_some() && n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => {
            if let Some(buf) = view.jump_digits.as_mut() {
                buf.push_str(n);
            }
            KeyCmd::Consumed
        }
        ("Return" | "KP_Enter", false) if view.jump_digits.is_some() => {
            let target = view
                .jump_digits
                .take()
                .and_then(|b| b.parse::<usize>().ok())
                .map(|n| n.saturating_sub(1))
                .filter(|&i| i < view.pages.len());
            match target {
                Some(i) => KeyCmd::Jump(i),
                None => KeyCmd::Consumed,
            }
        }
        ("Escape", false) if view.jump_digits.is_some() => {
            view.jump_digits = None;
            KeyCmd::Consumed
        }
        // continuous mode: viewport scrolling
        ("Page_Down" | "space", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(0.9),
        ("Page_Up" | "BackSpace", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(-0.9),
        ("d", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(0.5),
        ("u", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(-0.5),
        ("j" | "Down", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(0.12),
        ("k" | "Up", false) if view.mode == Mode::Continuous => KeyCmd::Scroll(-0.12),
        // single mode: page turning
        ("Page_Down" | "space", false) if view.mode == Mode::Single => match view.step_page(1) {
            Some(i) => KeyCmd::Jump(i),
            None => KeyCmd::Consumed,
        },
        ("Page_Up" | "BackSpace", false) if view.mode == Mode::Single => match view.step_page(-1) {
            Some(i) => KeyCmd::Jump(i),
            None => KeyCmd::Consumed,
        },
        ("j" | "Down" | "Right" | "l", false) if view.mode == Mode::Single => match view.step_page(1) {
            Some(i) => KeyCmd::Jump(i),
            None => KeyCmd::Consumed,
        },
        ("k" | "Up" | "Left" | "h", false) if view.mode == Mode::Single => match view.step_page(-1) {
            Some(i) => KeyCmd::Jump(i),
            None => KeyCmd::Consumed,
        },
        _ => KeyCmd::Propagate,
    }
}


fn step_hit(st: &mut App, dir: i32) -> Option<usize> {
    let n = st.hits.len();
    if n == 0 {
        return None;
    }
    let idx = match st.hit_idx {
        Some(i) => ((i as i64 + dir as i64 + n as i64) % n as i64) as usize,
        None => {
            if dir > 0 {
                0
            } else {
                n - 1
            }
        }
    };
    st.hit_idx = Some(idx);
    Some(idx)
}

fn goto_hit(st: &mut App, idx: Option<usize>, area: &DrawingArea, sw: &ScrolledWindow, vp: &Viewport) {
    let Some(i) = idx else { return };
    let Some(h) = st.hits.get(i).copied() else { return };
    if h.page >= st.view.pages.len() {
        return;
    }
    focus_page(st, h.page, true, area, sw, vp);
    if st.view.mode == Mode::Continuous {
        let s = st.view.scale();
        let (_, py, _, _) = st.view.page_at(h.page);
        // rotation-aware vertical position of the hit (T9 follow-up)
        let p = st.view.pages[h.page];
        let (_, top, _, _) = npdf_core::rotate_rect(h.left, h.top, h.right, h.bottom, p.width, p.height, st.view.rot);
        let y = py + top * s;
        let vh = vp.height() as f64;
        sw.vadjustment().set_value((y - vh * 0.35).max(0.0));
    }
    area.queue_draw();
}

/// Find (page, char index) under a document-space point.
fn locate_char(st: &App, x: f64, y: f64) -> Option<(usize, usize)> {
    let scale = st.view.scale();
    for i in 0..st.view.pages.len() {
        let (px, py, pw, ph) = st.view.page_at(i);
        if x >= px && x <= px + pw && y >= py && y <= py + ph {
            let rx = (x - px) / scale;
            let ry = (y - py) / scale;
            let p = st.view.pages[i];
            // T9: map rotated-page coordinates back to unrotated PDF points.
            let (ux, uy) = npdf_core::unrotate_point(rx, ry, p.width, p.height, st.view.rot);
            let pt = st.page_texts.get(&i)?;
            return char_at(pt, ux, uy).map(|idx| (i, idx));
        }
    }
    None
}

fn main() {
    // S-04: the same binary doubles as the sandboxed render worker. It is
    // spawned by WorkerBackend with the document fd on fd 3.
    if std::env::args().nth(1).as_deref() == Some("--render-worker") {
        npdf_worker::run_worker_server();
    }
    let args: Vec<String> = std::env::args().collect();
    let mut file: Option<PathBuf> = None;
    let mut initial_search: Option<String> = None;
    let mut initial_password: Option<String> = None;
    let mut initial_page: Option<usize> = None;
    let mut initial_invert = false;
    let mut initial_rot: u16 = 0;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--lib" => {
                if let Some(v) = it.next() {
                    std::env::set_var("NPDF_PDFIUM_LIB", v);
                }
            }
            "--search" => {
                if let Some(v) = it.next() {
                    initial_search = Some(v.clone());
                }
            }
            "--password" => {
                if let Some(v) = it.next() {
                    initial_password = Some(v.clone());
                }
            }
            "--page" => {
                if let Some(v) = it.next() {
                    initial_page = v.parse::<usize>().ok().map(|n| n.saturating_sub(1));
                }
            }
            "--invert" => {
                initial_invert = true;
            }
            "--debug" => {
                DEBUG_LOG.store(true, Ordering::Relaxed);
            }
            "--rotate" => {
                if let Some(v) = it.next() {
                    initial_rot = v.parse::<u16>().unwrap_or(0) % 360;
                }
            }
            other => {
                if file.is_none() {
                    file = Some(PathBuf::from(other));
                }
            }
        }
    }
    let file = match file {
        Some(f) => f,
        None => {
            eprintln!("usage: npdf <file.pdf|-> [--lib <libpdfium.so>] [--search <query>] [--page N] [--invert] [--rotate 90] [--password PW]");
            std::process::exit(2);
        }
    };
    // stdin input: "-" reads a PDF from stdin into a temp file
    let stdin_temp: Option<PathBuf> = if file.as_os_str() == "-" {
        use std::io::Read;
        // S-01: bound the input so a pipe can never exhaust tmpfs/disk.
        const MAX_STDIN: u64 = 512 * 1024 * 1024;
        let mut buf = Vec::new();
        if let Err(e) = std::io::stdin().take(MAX_STDIN + 1).read_to_end(&mut buf) {
            eprintln!("npdf: reading stdin failed: {e}");
            std::process::exit(1);
        }
        if buf.len() as u64 > MAX_STDIN {
            eprintln!("npdf: stdin input exceeds the 512 MiB limit");
            std::process::exit(1);
        }
        // Security: never write a predictable file into a world-writable dir.
        // Prefer $XDG_RUNTIME_DIR (0700, per-user tmpfs); if unset, use a
        // private 0700 directory under temp_dir and verify it is a real
        // directory owned by us with mode 0700 (R-05). create_new prevents
        // symlink/hardlink squatting, mode 0600 keeps the document private.
        let base = match std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).filter(|d| d.is_dir()) {
            Some(d) => d,
            None => {
                use std::os::unix::fs::{DirBuilderExt, MetadataExt};
                let uid = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
                let d = std::env::temp_dir().join(format!("npdf-{uid}"));
                let secure = match std::fs::symlink_metadata(&d) {
                    Ok(md) => md.is_dir() && md.uid() == uid && (md.mode() & 0o777) == 0o700,
                    Err(_) => false,
                };
                if !secure {
                    if std::fs::symlink_metadata(&d).is_ok() {
                        eprintln!("npdf: refusing insecure temp dir {}", d.display());
                        std::process::exit(1);
                    }
                    if let Err(e) = std::fs::DirBuilder::new().mode(0o700).create(&d) {
                        eprintln!("npdf: cannot create private temp dir: {e}");
                        std::process::exit(1);
                    }
                }
                d
            }
        };
        let tmp = base.join(format!("npdf-stdin-{}-{}.pdf", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = match std::fs::OpenOptions::new()
                .write(true).create_new(true).mode(0o600).open(&tmp)
            {
                Ok(f) => f,
                Err(e) => { eprintln!("npdf: cannot create private temp file: {e}"); std::process::exit(1); }
            };
            if let Err(e) = f.write_all(&buf) {
                let _ = std::fs::remove_file(&tmp);
                eprintln!("npdf: writing temp file failed: {e}");
                std::process::exit(1);
            }
        }
        Some(tmp)
    } else {
        None
    };
    let is_stdin = stdin_temp.is_some();
    let file = match &stdin_temp {
        Some(t) => t.clone(),
        None => file,
    };
    // config file defaults (simple TOML subset)
    let cfg = npdf_core::parse_config(
        &std::fs::read_to_string(npdf_core::config_path()).unwrap_or_default(),
    );
    let cache_mb = std::env::var("NPDF_CACHE_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .or(cfg.cache_mb)
        .unwrap_or(256);
    let cfg_invert = cfg.invert.unwrap_or(false) || initial_invert;

    let app = Application::builder().application_id("de.npdf.viewer").build();

    app.connect_activate(move |app| {
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (msg_tx, msg_rx) = mpsc::channel::<Msg>();

        // render worker — owns the backend; created, used, dropped here.
        std::thread::spawn(move || {
            let mut backend: Option<Box<dyn PdfBackend>> = None;
            while let Ok(job) = job_rx.recv() {
                match job {
                    Job::Open { path, password } => {
                        let t0 = Instant::now();
                        // S-04: default = separate sandboxed render worker process;
                        // NPDF_NO_WORKER=1 keeps the old in-process backend (debugging).
                        let opened: std::result::Result<Box<dyn npdf_core::PdfBackend>, npdf_core::BackendError> =
                            if std::env::var_os("NPDF_NO_WORKER").is_some() {
                                npdf_pdfium::PdfiumBackend::open_with_password(&path, password.as_deref())
                                    .map(|b| Box::new(b) as Box<dyn npdf_core::PdfBackend>)
                            } else {
                                npdf_worker::WorkerBackend::open_with_password(&path, password.as_deref())
                                    .map(|b| Box::new(b) as Box<dyn npdf_core::PdfBackend>)
                            };
                        match opened {
                            Ok(mut b) => {
                                let pages = match b.page_sizes() {
                                    Ok(p) => p,
                                    Err(e) => {
                                        let _ = msg_tx.send(Msg::Failed { context: "geometry".into(), message: e.to_string() });
                                        continue;
                                    }
                                };
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_default();
                                let _ = msg_tx.send(Msg::Opened { pages, name, open_ms: t0.elapsed().as_millis() });
                                let outline = b.outline().unwrap_or_default();
                                let _ = msg_tx.send(Msg::Outline { items: outline });
                                backend = Some(b);
                            }
                            Err(e) => {
                                let _ = msg_tx.send(Msg::Failed { context: "open".into(), message: e.to_string() });
                            }
                        }
                    }
                    Job::Render { page, w, h, gen, invert, rot } => {
                        let Some(b) = backend.as_ref() else { continue };
                        let t0 = Instant::now();
                        // render unrotated at swapped target dims for 90/270, then rotate the buffer
                        let (rw, rh) = if rot == 90 || rot == 270 { (h, w) } else { (w, h) };
                        match b.render_page(page, rw, rh) {
                            Ok(bmp) => {
                                let links = b.page_links(page).unwrap_or_default();
                                let text = b.page_chars(page).unwrap_or_default();
                                let (mut rgba, mut out_w, mut out_h) = (bmp.rgba, bmp.width, bmp.height);
                                if rot != 0 {
                                    let (r, nw, nh) = npdf_core::rotate_rgba(&rgba, out_w, out_h, rot);
                                    rgba = r;
                                    out_w = nw;
                                    out_h = nh;
                                }
                                if invert {
                                    for px in rgba.chunks_exact_mut(4) {
                                        px[0] = 255 - px[0];
                                        px[1] = 255 - px[1];
                                        px[2] = 255 - px[2];
                                    }
                                }
                                let _ = msg_tx.send(Msg::Rendered {
                                    page,
                                    w: out_w,
                                    h: out_h,
                                    gen,
                                    rgba,
                                    render_ms: t0.elapsed().as_millis(),
                                    links,
                                    text,
                                });
                            }
                            Err(e) => {
                                let _ = msg_tx.send(Msg::Failed { context: format!("render p{page}"), message: e.to_string() });
                            }
                        }
                    }
                    Job::Search { query, gen } => {
                        let Some(b) = backend.as_ref() else { continue };
                        let t0 = Instant::now();
                        let mut hits = Vec::new();
                        if !query.is_empty() {
                            let n = b.page_count();
                            for i in 0..n {
                                let Ok(pt) = b.page_chars(i) else { continue };
                                for (start, len) in find_matches(&pt, &query) {
                                    if let Some((l, t, r, bm)) = hit_rect(&pt, start, len) {
                                        hits.push(SearchHit { page: i, start, len, left: l, top: t, right: r, bottom: bm });
                                    }
                                }
                            }
                        }
                        dlog!("[npdf] search {:?}: {} hits in {} ms", query, hits.len(), t0.elapsed().as_millis());
                        let _ = msg_tx.send(Msg::SearchDone { hits, gen });
                    }
                }
            }
        });

        let state_file = npdf_core::state_path();
        let st: Rc<RefCell<App>> = Rc::new(RefCell::new(App {
            view: View {
                pages: Vec::new(),
                tops: Vec::new(),
                doc_w: 900.0,
                doc_h: 1200.0,
                zoom: Zoom::FitWidth,
                effective_scale: 1.0,
                mode: Mode::Continuous,
                current: 0,
                gen: 0,
                jump_digits: None,
                history: Vec::new(),
                hist_pos: 0,
                rot: initial_rot % 360,
                invert: cfg_invert,
            },
            cache: SurfaceCache::new(cache_mb * 1024 * 1024),
            inflight: HashSet::new(),
            job_tx: job_tx.clone(),
            opened: false,
            file: file.clone(),
            t_open: Instant::now(),
            links: HashMap::new(),
            outline: Vec::new(),
            state_key: doc_key(&file),
            state_file,
            page_texts: HashMap::new(),
            hits: Vec::new(),
            hit_idx: None,
            search_gen: 0,
            selection: None,
            initial_search: initial_search.clone(),
            password: initial_password.clone(),
            file_mtime: None,
            reloading: false,
            initial_page,
            is_stdin,
            dirty_state: false,
        }));

        // R-07: deferred state saves — one 500 ms timer, flushed on shutdown.
        let st_save = st.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            if let Ok(mut s) = st_save.try_borrow_mut() {
                s.flush_state();
            }
            glib::ControlFlow::Continue
        });

        // R-05 / R-07: on exit remove the stdin temp file and flush pending state.
        let st_shut = st.clone();
        let stdin_shutdown = stdin_temp.clone();
        app.connect_shutdown(move |_| {
            if let Ok(mut s) = st_shut.try_borrow_mut() {
                s.flush_state();
            }
            if let Some(p) = &stdin_shutdown {
                let _ = std::fs::remove_file(p);
            }
        });

        let win = ApplicationWindow::builder()
            .application(app)
            .title(format!("npdf — {}", st.borrow().file.display()))
            .default_width(1250)
            .default_height(880)
            .build();

        // layout: [TOC sidebar (revealer)] [document scroller]
        let toc_list = ListBox::new();
        toc_list.set_selection_mode(gtk4::SelectionMode::Single);
        let toc_scroller = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .width_request(270)
            .child(&toc_list)
            .build();
        let toc_revealer = Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideRight)
            .transition_duration(150)
            .reveal_child(false)
            .child(&toc_scroller)
            .build();

        let area = DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        let viewport: Viewport = Viewport::new(None::<&gtk4::Adjustment>, None::<&gtk4::Adjustment>);
        viewport.set_child(Some(&area));
        let sw = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .child(&viewport)
            .build();

        let search_entry = Entry::new();
        search_entry.set_placeholder_text(Some("Search text…  (Enter = next, Shift+Enter = prev, Esc = close)"));
        search_entry.set_width_request(480);
        let search_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
        search_bar.set_margin_start(8);
        search_bar.set_margin_end(8);
        search_bar.set_margin_top(4);
        search_bar.set_margin_bottom(4);
        search_bar.append(&search_entry);
        let search_revealer = Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideDown)
            .transition_duration(120)
            .reveal_child(false)
            .child(&search_bar)
            .build();

        let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        row.append(&toc_revealer);
        row.append(&sw);
        let root = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        root.append(&search_revealer);
        root.append(&row);
        win.set_child(Some(&root));
        win.present();
        area.set_focusable(true);
        area.grab_focus();
        {
            let area_f = area.clone();
            win.connect_map(move |_| {
                area_f.grab_focus();
            });
        }

        // kick off the open on the worker
        {
            let mut st0 = st.borrow_mut();
            let pw = st0.password.clone();
            let _ = st0.job_tx.send(Job::Open { path: file.clone(), password: pw });
            st0.file_mtime = std::fs::metadata(&file).ok().and_then(|m| m.modified().ok());
        }

        // ---- messages from worker (16 ms timeout poll) ----
        let st_msg = st.clone();
        let area_msg = area.clone();
        let win_msg = win.clone();
        let sw_msg = sw.clone();
        let vp_msg = viewport.clone();
        let toc_list_msg = toc_list.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            const MAX_PER_TICK: usize = 32;
            for _ in 0..MAX_PER_TICK {
                let msg = match msg_rx.try_recv() {
                    Ok(m) => m,
                    Err(_) => break,
                };
                match msg {
                    Msg::Opened { pages, name, open_ms } => {
                        let mut st = st_msg.borrow_mut();
                        let el = st.t_open.elapsed().as_millis();
                        st.view.pages = pages;
                        st.opened = true;
                        if st.reloading {
                            // reload after file change: keep the current page but
                            // drop everything cached from the old file version
                            st.reloading = false;
                            st.view.current = st.view.current.min(st.view.pages.len().saturating_sub(1));
                            st.view.gen += 1;
                            st.inflight.clear();
                            st.cache.clear();
                            st.page_texts.clear();
                            st.links.clear();
                            st.hits.clear();
                            st.hit_idx = None;
                            st.selection = None;
                            dlog!("[npdf] reloaded after change: page {} of {}", st.view.current + 1, st.view.pages.len());
                        } else {
                            st.view.current = 0;
                            // restore saved state for this document
                            if let Some(saved) = load_state_table(&st.state_file).get(&st.state_key).cloned() {
                                if let Some(z) = parse_zoom(&saved.zoom) {
                                    st.view.zoom = z;
                                }
                                st.view.mode = if saved.mode == "s" { Mode::Single } else { Mode::Continuous };
                                st.view.current = saved.page.min(st.view.pages.len().saturating_sub(1));
                                dlog!("[npdf] restored state: page {} zoom {} mode {}", st.view.current + 1, saved.zoom, saved.mode);
                            }
                            if let Some(p) = st.initial_page.take() {
                                st.view.current = p.min(st.view.pages.len().saturating_sub(1));
                                dlog!("[npdf] initial page: {}", st.view.current + 1);
                            }
                        }
                        dlog!("[npdf] opened in {} ms total (worker {} ms), {} pages", el, open_ms, st.view.pages.len());
                        win_msg.set_title(Some(&format!("npdf — {name}")));
                        let (aw, ah) = layout_dims(&area_msg, &vp_msg);
                        st.view.layout(aw, ah);
                        area_msg.set_size_request(st.view.doc_w.max(1.0) as i32, st.view.doc_h.max(1.0) as i32);
                        st.save_state();
                        area_msg.queue_draw();
                        if let Some(q) = st.initial_search.take() {
                            st.search_gen += 1;
                            let gen = st.search_gen;
                            let _ = st.job_tx.send(Job::Search { query: q, gen });
                        }
                        if st.view.mode == Mode::Continuous {
                            let page_idx = st.view.current;
                            let sw_idle = sw_msg.clone();
                            let st_idle = st_msg.clone();
                            // set the scroll position once GTK has updated the
                            // adjustment's upper bound after set_size_request
                            glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
                                let y = {
                                    let st = st_idle.borrow();
                                    if st.view.mode == Mode::Continuous {
                                        Some(st.view.page_at(page_idx).1)
                                    } else {
                                        None
                                    }
                                };
                                if let Some(y) = y {
                                    sw_idle.vadjustment().set_value((y - 8.0).max(0.0));
                                }
                            });
                        }
                    }
                    Msg::Outline { items } => {
                        let mut st = st_msg.borrow_mut();
                        st.outline = items;
                        while let Some(child) = toc_list_msg.first_child() {
                            toc_list_msg.remove(&child);
                        }
                        for it in &st.outline {
                            let label = gtk4::Label::new(Some(&format!("{}{}", "  ".repeat(it.depth), it.title)));
                            label.set_xalign(0.0);
                            label.set_margin_start(8);
                            label.set_margin_end(8);
                            label.set_margin_top(3);
                            label.set_margin_bottom(3);
                            let row = ListBoxRow::new();
                            row.set_child(Some(&label));
                            toc_list_msg.append(&row);
                        }
                        dlog!("[npdf] outline: {} items {:?}", st.outline.len(), st.outline.iter().map(|i| (&i.title, i.page, i.depth)).collect::<Vec<_>>());
                    }
                    Msg::Rendered { page, w, h, gen, mut rgba, render_ms, links, text } => {
                        let mut st = st_msg.borrow_mut();
                        st.inflight.remove(&(page, w, h));
                        if !text.chars.is_empty() {
                            st.page_texts.insert(page, text);
                        }
                        if gen == st.view.gen {
                            // R-01: PdfBackend hands us canonical RGBA; Cairo ARgb32 wants
                            // little-endian premultiplied BGRA.
                            rgba_to_cairo_argb(&mut rgba);
                            match cairo::ImageSurface::create_for_data(
                                rgba,
                                cairo::Format::ARgb32,
                                w as i32,
                                h as i32,
                                (w as i32) * 4,
                            ) {
                                Ok(surf) => st.cache.put((page, w, h), surf),
                                Err(e) => eprintln!("[npdf] surface build failed: {e}"),
                            }
                            if !links.is_empty() {
                                st.links.insert(page, links);
                            }
                            area_msg.queue_draw();
                            let (n, mb) = st.cache.stats();
                            let nlinks = st.links.get(&page).map(|v| v.len()).unwrap_or(0);
                            dlog!("[npdf] rendered p{page} {w}x{h} in {render_ms} ms ({nlinks} links, cache {n} pages / {mb} MB)");
                        }
                    }
                    Msg::SearchDone { hits, gen } => {
                        let mut st = st_msg.borrow_mut();
                        if gen == st.search_gen {
                            st.hits = hits;
                            st.hit_idx = None;
                            if !st.hits.is_empty() {
                                let idx = step_hit(&mut st, 1);
                                goto_hit(&mut st, idx, &area_msg, &sw_msg, &vp_msg);
                                update_title(&win_msg, &st);
                            }
                            area_msg.queue_draw();
                        }
                    }
                    Msg::Failed { context, message } => {
                        let mut st = st_msg.borrow_mut();
                        if context.starts_with("render p") {
                            if let Ok(n) = context.trim_start_matches("render p").parse::<usize>() {
                                let keys: Vec<(usize, u32, u32)> = st.inflight.iter().filter(|k| k.0 == n).cloned().collect();
                                for k in keys {
                                    st.inflight.remove(&k);
                                }
                            }
                        }
                        let prompt_pw = context == "open" && message.to_lowercase().contains("password");
                        let path = st.file.clone();
                        let job_tx = st.job_tx.clone();
                        drop(st);
                        if debug_on() {
                            eprintln!("[npdf] {context} failed: {message}");
                        } else {
                            eprintln!("[npdf] {context} failed (run with --debug for details)");
                        }
                        if prompt_pw {
                            // encrypted PDF: ask for a password and retry the open
                            let win_p = win_msg.clone();
                            let entry = Entry::new();
                            entry.set_placeholder_text(Some("PDF password"));
                            entry.set_visibility(false);
                            entry.set_width_request(260);
                            let btn = gtk4::Button::with_label("Open");
                            let bx = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
                            bx.set_margin_start(10);
                            bx.set_margin_end(10);
                            bx.set_margin_top(10);
                            bx.set_margin_bottom(10);
                            bx.append(&entry);
                            bx.append(&btn);
                            let dw = gtk4::Window::builder()
                                .title("Password required")
                                .modal(true)
                                .transient_for(&win_p)
                                .default_width(380)
                                .child(&bx)
                                .build();
                            let dw_btn = dw.clone();
                            let entry_btn = entry.clone();
                            let path_btn = path.clone();
                            let st_pw = st_msg.clone();
                            let btn_act = btn.clone();
                            btn.connect_clicked(move |_| {
                                let pw = entry_btn.text().to_string();
                                // R-03: keep the password so the 1 s mtime reload can reopen
                                // an encrypted document without prompting again.
                                if let Ok(mut s) = st_pw.try_borrow_mut() {
                                    s.password = Some(pw.clone());
                                }
                                let _ = job_tx.send(Job::Open { path: path_btn.clone(), password: Some(pw) });
                                dw_btn.close();
                            });
                            // R-03: Enter in the entry must submit like pressing "Open".
                            entry.connect_activate(move |_| {
                                btn_act.emit_clicked();
                            });
                            let entry_f = entry.clone();
                            dw.connect_map(move |_| {
                                entry_f.grab_focus();
                            });
                            dw.present();
                        }
                    }
                }
            }
            glib::ControlFlow::Continue
        });

        // ---- draw (cairo) ----
        let st_draw = st.clone();
        let sw_draw = sw.clone();
        let area_draw = area.clone();
        let vp_draw = viewport.clone();
        area.set_draw_func(move |area, cr, w, h| {
            let mut st = st_draw.borrow_mut();
            let off = sw_draw.vadjustment().value();
            cr.set_source_rgb(0.784, 0.784, 0.8);
            cr.rectangle(0.0, 0.0, w as f64, h as f64);
            cr.fill();
            if !st.opened {
                return;
            }
            let sdev = st.device_scale(area);
            let vh = area.height() as f64;
            for i in 0..st.view.pages.len() {
                let (px, py, pw, ph) = st.view.page_at(i);
                if py + ph < off || py > off + vh {
                    continue;
                }
                if st.view.mode == Mode::Single && i != st.view.current {
                    continue;
                }
                let wpx = ((pw * sdev) as u32).clamp(16, 8000);
                let hpx = ((ph * sdev) as u32).clamp(16, 8000);
                let key = (i, wpx, hpx);
                let y = py;
                let draw_one = |cr: &cairo::Context, surf: Option<&cairo::ImageSurface>| {
                    match surf {
                        Some(s) => {
                            // R-02: the surface is rendered at device pixels (wpx x hpx);
                            // scale it into the logical page rect (hi-DPI + placeholder).
                            let sw = s.width() as f64;
                            let sh = s.height() as f64;
                            if sw > 0.0 && sh > 0.0 {
                                cr.save();
                                let _ = cr.translate(px, y);
                                let _ = cr.scale(pw / sw, ph / sh);
                                let _ = cr.set_source_surface(s, 0.0, 0.0);
                                cr.rectangle(0.0, 0.0, sw, sh);
                                cr.fill();
                                let _ = cr.restore();
                            }
                        }
                        None => {
                            cr.rectangle(px, y, pw, ph);
                            cr.set_source_rgb(0.925, 0.925, 0.929);
                            cr.fill();
                            cr.set_source_rgb(0.69, 0.69, 0.71);
                            cr.rectangle(px, y, pw, 1.0);
                            cr.fill();
                        }
                    }
                };
                match st.cache.get(&key) {
                    Some(s) => draw_one(cr, Some(s)),
                    None => draw_one(cr, st.cache.get_for_page(i)),
                }
                let sc = st.view.scale();
                // T9: page content is rotated in the worker; overlays are stored in
                // unrotated page points, so transform each rect into rotated space.
                let page_pt = st.view.pages[i];
                let rot = st.view.rot;
                // search highlights
                for (hi, h) in st.hits.iter().enumerate() {
                    if h.page == i {
                        if st.hit_idx == Some(hi) {
                            cr.set_source_rgba(1.0, 0.55, 0.0, 0.55);
                        } else {
                            cr.set_source_rgba(1.0, 0.9, 0.0, 0.35);
                        }
                        let (l, t, r, b) = npdf_core::rotate_rect(
                            h.left, h.top, h.right, h.bottom, page_pt.width, page_pt.height, rot);
                        cr.rectangle(px + l * sc, py + t * sc, (r - l) * sc, (b - t) * sc);
                        cr.fill();
                    }
                }
                // text selection
                if let Some((sp, a, b)) = st.selection {
                    if sp == i {
                        if let Some(pt) = st.page_texts.get(&i) {
                            let (a, b) = if a <= b { (a, b) } else { (b, a) };
                            let end = b.min(pt.chars.len().saturating_sub(1));
                            if a < pt.chars.len() {
                                for c in &pt.chars[a..=end] {
                                    cr.set_source_rgba(0.1, 0.45, 1.0, 0.35);
                                    let (l, t, r, b) = npdf_core::rotate_rect(
                                        c.left, c.top, c.right, c.bottom, page_pt.width, page_pt.height, rot);
                                    cr.rectangle(px + l * sc, py + t * sc, (r - l) * sc, (b - t) * sc);
                                    cr.fill();
                                }
                            }
                        }
                    }
                }
            }
            drop(st);
            let st2 = st_draw.clone();
            let a2 = area_draw.clone();
            let s2 = sw_draw.clone();
            let vp2 = vp_draw.clone();
            glib::idle_add_local_once(move || {
                st2.borrow_mut().request_visible(&a2, &s2, &vp2);
            });
        });

        // ---- TOC row activation ----
        let st_toc = st.clone();
        let area_toc = area.clone();
        let sw_toc = sw.clone();
        let vp_toc = viewport.clone();
        toc_list.connect_row_activated(move |_, row| {
            let idx = row.index() as usize;
            let mut st = st_toc.borrow_mut();
            if let Some(item) = st.outline.get(idx) {
                if let Some(p) = item.page {
                    if p < st.view.pages.len() {
                        focus_page(&mut st, p, true, &area_toc, &sw_toc, &vp_toc);
                    }
                }
            }
        });

        // ---- link clicks ----
        let st_clk = st.clone();
        let area_clk = area.clone();
        let sw_clk = sw.clone();
        let vp_clk = viewport.clone();
        let win_clk = win.clone();
        let click = GestureClick::new();
        click.set_button(1);
        click.connect_pressed(move |_, _n, x, y| {
            let mut st = st_clk.borrow_mut();
            if !st.opened {
                return;
            }
            let scale = st.view.scale();
            let n = st.view.pages.len();
            let mut hit: Option<LinkDest> = None;
            for i in 0..n {
                let (px, py, pw, ph) = st.view.page_at(i);
                if x as f64 >= px && x as f64 <= px + pw && y as f64 >= py && y as f64 <= py + ph {
                    let rx = (x as f64 - px) / scale;
                    let ry = (y as f64 - py) / scale;
                    // T9: link rects are in unrotated page points.
                    let p = st.view.pages[i];
                    let (rx, ry) = npdf_core::unrotate_point(rx, ry, p.width, p.height, st.view.rot);
                    if let Some(links) = st.links.get(&i) {
                        for l in links {
                            if l.contains(rx, ry) {
                                hit = Some(l.dest.clone());
                                break;
                            }
                        }
                    }
                    break;
                }
            }
            let Some(dest) = hit else { return };
            match dest {
                LinkDest::Page(p) => {
                    if p < st.view.pages.len() {
                        focus_page(&mut st, p, true, &area_clk, &sw_clk, &vp_clk);
                    }
                }
                LinkDest::Uri(uri) => {
                    drop(st);
                    // Security: only plain http(s); reject control chars, whitespace
                    // and userinfo ("https://good@evil") to avoid display spoofing.
                    let lower = uri.to_ascii_lowercase();
                    let host_part = lower
                        .split_once("://")
                        .map(|(_, r)| r.split(['/', '?', '#']).next().unwrap_or(""))
                        .unwrap_or("");
                    let allowed = (lower.starts_with("https://") || lower.starts_with("http://"))
                        && !uri.chars().any(|c| c.is_control() || c.is_whitespace())
                        && !uri.contains('\\')
                        && !host_part.is_empty()
                        && !host_part.contains('@');
                    if !allowed {
                        let dlg = AlertDialog::builder()
                            .modal(true)
                            .message("Blocked link")
                            .detail(format!("Only plain http(s) links can be opened:\n{uri}"))
                            .buttons(["OK"])
                            .build();
                        dlg.show(Some(&win_clk));
                        return;
                    }
                    let dlg = AlertDialog::builder()
                        .modal(true)
                        .message("Open external link?")
                        .detail(&uri)
                        .buttons(["Cancel", "Open"])
                        .default_button(0)
                        .cancel_button(0)
                        .build();
                    dlg.choose(Some(&win_clk), None::<&gio::Cancellable>, move |res| {
                        if let Ok(1) = res {
                            if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>) {
                                eprintln!("[npdf] failed to open link (details with --debug)"); let _ = (uri, e);
                            }
                        }
                    });
                }
            }
        });
        area.add_controller(click);

        // ---- search entry behaviour ----
        {
            let sr_esc = search_revealer.clone();
            let area_esc = area.clone();
            let kc = gtk4::EventControllerKey::new();
            kc.connect_key_pressed(move |_, key, _, _| {
                if key.name().as_deref() == Some("Escape") {
                    sr_esc.set_reveal_child(false);
                    area_esc.grab_focus();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            search_entry.add_controller(kc);

            let st_changed = st.clone();
            search_entry.connect_changed(move |e| {
                let q = e.text().to_string();
                let gen = {
                    let mut st = st_changed.borrow_mut();
                    st.search_gen += 1;
                    st.search_gen
                };
                let st_c = st_changed.clone();
                // debounce: only the latest keystroke's timer launches a scan
                glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                    let mut st = st_c.borrow_mut();
                    if st.search_gen == gen {
                        let _ = st.job_tx.send(Job::Search { query: q, gen });
                    }
                });
            });

            let st_act = st.clone();
            let area_act = area.clone();
            let sw_act = sw.clone();
            let vp_act = viewport.clone();
            let win_act = win.clone();
            search_entry.connect_activate(move |_| {
                let mut st = st_act.borrow_mut();
                if let Some(idx) = step_hit(&mut st, 1) {
                    goto_hit(&mut st, Some(idx), &area_act, &sw_act, &vp_act);
                    update_title(&win_act, &st);
                }
            });
        }

        // ---- text selection by drag (single page) ----
        {
            let st_b = st.clone();
            let area_b = area.clone();
            let sel_start: Rc<RefCell<Option<(f64, f64)>>> = Rc::new(RefCell::new(None));
            let drag = GestureDrag::new();
            drag.set_button(1);
            {
                let ss = sel_start.clone();
                let st_d = st_b.clone();
                drag.connect_drag_begin(move |_g, x, y| {
                    *ss.borrow_mut() = Some((x, y));
                    let mut st = st_d.borrow_mut();
                    if !st.opened {
                        return;
                    }
                    st.selection = locate_char(&st, x, y).map(|(p, idx)| (p, idx, idx));
                });
            }
            {
                let ss = sel_start.clone();
                let st_d = st_b.clone();
                let area_u = area_b.clone();
                drag.connect_drag_update(move |_g, dx, dy| {
                    let Some((sx, sy)) = *ss.borrow() else { return };
                    let mut st = st_d.borrow_mut();
                    if !st.opened {
                        return;
                    }
                    let (x, y) = (sx + dx, sy + dy);
                    if let Some((page, idx)) = locate_char(&st, x, y) {
                        match st.selection {
                            Some((p, a, _)) if p == page => st.selection = Some((p, a, idx)),
                            _ => st.selection = Some((page, idx, idx)),
                        }
                    }
                    drop(st);
                    area_u.queue_draw();
                });
            }
            {
                let st_d = st_b.clone();
                let area_e = area_b.clone();
                drag.connect_drag_end(move |_g, _dx, _dy| {
                    let mut st = st_d.borrow_mut();
                    if let Some((page, a, b)) = st.selection {
                        if let Some(pt) = st.page_texts.get(&page) {
                            let text = selection_text(pt, a, b);
                            if !text.is_empty() {
                                if let Some(disp) = gdk::Display::default() {
                                    disp.clipboard().set_text(&text);
                                    dlog!("[npdf] copied {} chars", text.chars().count());
                                }
                            }
                        }
                    }
                    drop(st);
                    area_e.queue_draw();
                });
            }
            area.add_controller(drag);
        }

        // ---- resize: re-fit + invalidate renders only when effective scale changes ----
        let st_res = st.clone();
        let vp_res = viewport.clone();
        area.connect_resize(move |area, _w, _h| {
            let mut st = st_res.borrow_mut();
            if !st.opened {
                return;
            }
            let before = st.view.scale();
            let (aw, ah) = layout_dims(area, &vp_res);
            st.view.layout(aw, ah);
            area.set_size_request(st.view.doc_w.max(1.0) as i32, st.view.doc_h.max(1.0) as i32);
            if (st.view.scale() - before).abs() > 1e-6 {
                st.view.gen += 1;
                st.inflight.clear();
            }
            drop(st);
            area.queue_draw();
        });

        // ---- scroll: current page + title + lazy request ----
        let st_scroll = st.clone();
        let area_scroll = area.clone();
        let win_scroll = win.clone();
        let vp_scroll = viewport.clone();
        sw.vadjustment().connect_value_changed(move |adj| {
            // Setter may be invoked while another handler already holds the
            // borrow (e.g. focus_page sets the adjustment inside its own
            // borrow) -> skip the bookkeeping in that case.
            let Ok(mut st) = st_scroll.try_borrow_mut() else { return };
            if st.opened && st.view.mode == Mode::Continuous {
                let vh = vp_scroll.height() as f64;
                let mid = adj.value() + vh / 2.0;
                if let Some(i) = st.view.tops.iter().rposition(|&t| t <= mid) {
                    if i != st.view.current {
                        st.view.current = i;
                        st.mark_dirty();
                    }
                }
                update_title(&win_scroll, &st);
            }
            drop(st);
            area_scroll.queue_draw();
        });

        // ---- keys ----
        let st_key = st.clone();
        let area_key = area.clone();
        let win_key = win.clone();
        let sw_key = sw.clone();
        let vp_key = viewport.clone();
        let toc_key = toc_revealer.clone();
        let entry_key = search_entry.clone();
        let reveal_key = search_revealer.clone();
        let ctrl = gtk4::EventControllerKey::new();
        ctrl.set_propagation_phase(gtk4::PropagationPhase::Capture);
        ctrl.connect_key_pressed(move |_ctrl, key, _code, state| {
            // while typing in the search entry, let GTK handle keys
            if entry_key.has_focus() {
                return glib::Propagation::Proceed;
            }
            let mut st = st_key.borrow_mut();
            if !st.opened {
                return glib::Propagation::Proceed;
            }
            let ctrl_held = state.contains(gdk::ModifierType::CONTROL_MASK);
            let alt_held = state.contains(gdk::ModifierType::ALT_MASK);
            let name = key.name().unwrap_or_default();
            let cmd = key_cmd(&mut st.view, &name, ctrl_held, alt_held);
            match cmd {
                KeyCmd::Propagate => {
                    update_title(&win_key, &st);
                    glib::Propagation::Proceed
                }
                KeyCmd::Consumed => glib::Propagation::Stop,
                KeyCmd::Rerender => {
                    relayout(&mut st, &area_key, &vp_key);
                    area_key.queue_draw();
                    st.mark_dirty();
                    glib::Propagation::Stop
                }
                KeyCmd::Jump(i) => {
                    focus_page(&mut st, i, true, &area_key, &sw_key, &vp_key);
                    update_title(&win_key, &st);
                    glib::Propagation::Stop
                }
                KeyCmd::Back => {
                    if let Some(i) = st.view.back() {
                        focus_page(&mut st, i, false, &area_key, &sw_key, &vp_key);
                    }
                    update_title(&win_key, &st);
                    glib::Propagation::Stop
                }
                KeyCmd::Forward => {
                    if let Some(i) = st.view.forward() {
                        focus_page(&mut st, i, false, &area_key, &sw_key, &vp_key);
                    }
                    update_title(&win_key, &st);
                    glib::Propagation::Stop
                }
                KeyCmd::Scroll(frac) => {
                    let vh = vp_key.height() as f64;
                    let adj = sw_key.vadjustment();
                    let new = (adj.value() + frac * vh).clamp(adj.lower(), adj.upper() - adj.page_size());
                    adj.set_value(new.max(adj.lower()));
                    glib::Propagation::Stop
                }
                KeyCmd::ToggleToc => {
                    toc_key.set_reveal_child(!toc_key.reveals_child());
                    // R-04: the viewport width changes while the sidebar slides —
                    // re-layout with the new viewport dims once the animation settles.
                    let st_t = st_key.clone();
                    let area_t = area_key.clone();
                    let vp_t = vp_key.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(220), move || {
                        if let Ok(mut s) = st_t.try_borrow_mut() {
                            if s.opened {
                                relayout(&mut s, &area_t, &vp_t);
                                area_t.queue_draw();
                            }
                        }
                    });
                    glib::Propagation::Stop
                }
                KeyCmd::SearchToggle => {
                    let show = !reveal_key.reveals_child();
                    reveal_key.set_reveal_child(show);
                    if show {
                        entry_key.grab_focus();
                    } else {
                        area_key.grab_focus();
                    }
                    glib::Propagation::Stop
                }
                KeyCmd::NextHit | KeyCmd::PrevHit => {
                    let dir = if cmd == KeyCmd::NextHit { 1 } else { -1 };
                    if let Some(idx) = step_hit(&mut st, dir) {
                        goto_hit(&mut st, Some(idx), &area_key, &sw_key, &vp_key);
                    }
                    update_title(&win_key, &st);
                    glib::Propagation::Stop
                }
                KeyCmd::ToggleInvert => {
                    st.view.invert = !st.view.invert;
                    st.view.gen += 1;
                    st.inflight.clear();
                    st.cache.clear();
                    area_key.queue_draw();
                    glib::Propagation::Stop
                }
                KeyCmd::RotateCw | KeyCmd::RotateCcw => {
                    let delta: i32 = if cmd == KeyCmd::RotateCw { 90 } else { -90 };
                    let rot = (st.view.rot as i32 + delta).rem_euclid(360) as u16;
                    st.view.rot = rot;
                    relayout(&mut st, &area_key, &vp_key);
                    st.cache.clear();
                    area_key.queue_draw();
                    glib::Propagation::Stop
                }
                KeyCmd::Copy => {
                    if let Some((page, a, b)) = st.selection {
                        if let Some(pt) = st.page_texts.get(&page) {
                            let text = selection_text(pt, a, b);
                            if !text.is_empty() {
                                if let Some(disp) = gdk::Display::default() {
                                    disp.clipboard().set_text(&text);
                                    dlog!("[npdf] copied {} chars", text.chars().count());
                                }
                            }
                        }
                    }
                    glib::Propagation::Stop
                }
            }
        });
        win.add_controller(ctrl.clone().upcast::<gtk4::EventController>());

        // ---- file watch: reload on change (mtime poll, 1 s) ----
        {
            let st_w = st.clone();
            let area_w = area.clone();
            glib::timeout_add_seconds_local(1, move || {
                let mut st = match st_w.try_borrow_mut() {
                    Ok(s) => s,
                    Err(_) => return glib::ControlFlow::Continue,
                };
                if st.opened {
                    if let Ok(md) = std::fs::metadata(&st.file) {
                        if let Ok(mt) = md.modified() {
                            if st.file_mtime != Some(mt) {
                                st.file_mtime = Some(mt);
                                st.reloading = true;
                                let pw = st.password.clone();
                                let path = st.file.clone();
                                let _ = st.job_tx.send(Job::Open { path, password: pw });
                            }
                        }
                    }
                }
                drop(st);
                area_w.queue_draw();
                glib::ControlFlow::Continue
            });
        }

        // ---- drag & drop: open a dropped PDF ----
        {
            let drop = gtk4::DropTarget::new(gtk4::gdk::FileList::static_type(), gtk4::gdk::DragAction::COPY);
            let st_d = st.clone();
            drop.connect_drop(move |_dt, value, _x, _y| {
                let Ok(fl) = value.get::<gtk4::gdk::FileList>() else { return false };
                let files = fl.files();
                let Some(first) = files.first() else { return false };
                let Some(path) = first.path() else { return false };
                let mut st = match st_d.try_borrow_mut() {
                    Ok(s) => s,
                    Err(_) => return false,
                };
                dlog!("[npdf] dropped file: {}", path.display());
                st.file = path.clone();
                st.state_key = doc_key(&path);
                st.is_stdin = false; // dropped regular file: resume state saving
                st.password = None;
                st.file_mtime = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok());
                st.opened = false;
                st.reloading = false;
                st.cache.clear();
                st.inflight.clear();
                st.page_texts.clear();
                st.links.clear();
                st.hits.clear();
                st.selection = None;
                st.outline.clear();
                st.view.gen += 1;
                st.view.current = 0;
                let _ = st.job_tx.send(Job::Open { path, password: None });
                true
            });
            win.add_controller(drop);
        }

    });

    // strip real argv so Gio does not route the file arg to its "open" path
    app.run_with_args(&["npdf"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(n: usize) -> View {
        View {
            pages: vec![PageSize { width: 612.0, height: 792.0 }; n],
            tops: Vec::new(),
            doc_w: 900.0,
            doc_h: 1200.0,
            zoom: Zoom::FitWidth,
            effective_scale: 1.0,
            mode: Mode::Continuous,
            current: 0,
            gen: 0,
            jump_digits: None,
            history: Vec::new(),
            hist_pos: 0,
            rot: 0,
            invert: false,
        }
    }

    #[test]
    fn zoom_keys() {
        let mut v = view(10);
        v.layout(1000.0, 800.0);
        let s0 = v.scale();
        assert_eq!(key_cmd(&mut v, "plus", true, false), KeyCmd::Rerender);
        assert!(matches!(v.zoom, Zoom::Percent(_)));
        v.layout(1000.0, 800.0);
        assert!((v.scale() - s0 * 1.25).abs() < 1e-9, "{}", v.scale());
        assert_eq!(key_cmd(&mut v, "minus", true, false), KeyCmd::Rerender);
        v.layout(1000.0, 800.0);
        assert!((v.scale() - s0).abs() < 1e-9);
        assert_eq!(key_cmd(&mut v, "w", false, false), KeyCmd::Rerender);
        assert!(matches!(v.zoom, Zoom::FitWidth));
        assert_eq!(key_cmd(&mut v, "1", false, false), KeyCmd::Rerender);
        v.layout(1000.0, 800.0);
        assert_eq!(v.scale(), 1.0);
    }

    #[test]
    fn layout_keeps_fit_zoom_and_tracks_effective_scale() {
        // R-04: FitWidth/FitPage must survive layout() untouched so they persist
        // as "w"/"p" and re-fit correctly after a resize or TOC toggle.
        let mut v = view(3);
        v.zoom = Zoom::FitWidth;
        v.layout(1000.0, 800.0);
        assert!(matches!(v.zoom, Zoom::FitWidth));
        let s_wide = v.scale();
        assert!((s_wide - (1000.0 - 24.0) / 612.0).abs() < 1e-9);
        // narrower viewport (TOC opened) must shrink the effective scale
        v.layout(700.0, 800.0);
        assert!(matches!(v.zoom, Zoom::FitWidth));
        assert!((v.scale() - (700.0 - 24.0) / 612.0).abs() < 1e-9);
        // FitPage is bounded by height as well
        v.zoom = Zoom::FitPage;
        v.layout(1000.0, 400.0);
        assert!(matches!(v.zoom, Zoom::FitPage));
        assert!((v.scale() - (400.0 - 24.0) / 792.0).abs() < 1e-9);
    }

    #[test]
    fn rgba_to_cairo_argb_swaps_channels_and_premultiplies() {
        // opaque red  RGBA (255,0,0,255) -> Cairo ARgb32 memory [B,G,R,A]
        let mut op = vec![255u8, 0, 0, 255];
        rgba_to_cairo_argb(&mut op);
        assert_eq!(op, vec![0, 0, 255, 255]);
        // opaque blue (0,0,255,255) -> [255,0,0,255]
        let mut ob = vec![0u8, 0, 255, 255];
        rgba_to_cairo_argb(&mut ob);
        assert_eq!(ob, vec![255, 0, 0, 255]);
        // half-transparent red (255,0,0,128) -> premultiplied BGRA [0,0,128,128]
        let mut tr = vec![255u8, 0, 0, 128];
        rgba_to_cairo_argb(&mut tr);
        assert_eq!(tr, vec![0, 0, 128, 128]);
        // green stays put
        let mut gr = vec![0u8, 255, 0, 255];
        rgba_to_cairo_argb(&mut gr);
        assert_eq!(gr, vec![0, 255, 0, 255]);
    }

    #[test]
    fn goto_page_digits() {
        let mut v = view(500);
        assert_eq!(key_cmd(&mut v, "g", false, false), KeyCmd::Consumed);
        assert_eq!(key_cmd(&mut v, "2", false, false), KeyCmd::Consumed);
        assert_eq!(key_cmd(&mut v, "5", false, false), KeyCmd::Consumed);
        assert_eq!(key_cmd(&mut v, "Return", false, false), KeyCmd::Jump(24));
        assert!(v.jump_digits.is_none());
        // out-of-range is consumed, no jump
        assert_eq!(key_cmd(&mut v, "g", false, false), KeyCmd::Consumed);
        for _ in 0..3 {
            assert_eq!(key_cmd(&mut v, "9", false, false), KeyCmd::Consumed);
        }
        assert_eq!(key_cmd(&mut v, "Return", false, false), KeyCmd::Consumed);
        // G jumps to last page
        assert_eq!(key_cmd(&mut v, "G", false, false), KeyCmd::Jump(499));
        // Escape clears the jump buffer
        assert_eq!(key_cmd(&mut v, "g", false, false), KeyCmd::Consumed);
        assert_eq!(key_cmd(&mut v, "Escape", false, false), KeyCmd::Consumed);
        assert!(v.jump_digits.is_none());
    }

    #[test]
    fn mode_toggle_and_page_turning() {
        let mut v = view(10);
        assert_eq!(key_cmd(&mut v, "s", false, false), KeyCmd::Rerender);
        assert_eq!(v.mode, Mode::Single);
        assert_eq!(key_cmd(&mut v, "Page_Down", false, false), KeyCmd::Jump(1));
        assert_eq!(v.current, 1);
        assert_eq!(key_cmd(&mut v, "Page_Down", false, false), KeyCmd::Jump(2));
        assert_eq!(key_cmd(&mut v, "Page_Up", false, false), KeyCmd::Jump(1));
        assert_eq!(key_cmd(&mut v, "s", false, false), KeyCmd::Rerender);
        assert_eq!(v.mode, Mode::Continuous);
        // in continuous mode Page_Down scrolls by 0.9 viewport instead
        assert_eq!(key_cmd(&mut v, "Page_Down", false, false), KeyCmd::Scroll(0.9));
        assert_eq!(key_cmd(&mut v, "j", false, false), KeyCmd::Scroll(0.12));
    }

    #[test]
    fn unhandled_key_propagates() {
        let mut v = view(3);
        assert_eq!(key_cmd(&mut v, "z", false, false), KeyCmd::Propagate);
    }

    #[test]
    fn history_back_forward() {
        let mut v = view(10);
        v.record_jump(3);
        v.record_jump(6);
        assert_eq!(v.current, 6);
        assert_eq!(key_cmd(&mut v, "[", false, false), KeyCmd::Back);
        assert_eq!(key_cmd(&mut v, "]", false, false), KeyCmd::Forward);
        assert_eq!(key_cmd(&mut v, "Left", false, true), KeyCmd::Back);
        assert_eq!(key_cmd(&mut v, "Right", false, true), KeyCmd::Forward);
        assert_eq!(v.back(), Some(3));
        assert_eq!(v.back(), Some(0));
        assert_eq!(v.back(), None);
        assert_eq!(v.forward(), Some(3));
        // a new jump truncates the forward history
        v.record_jump(8);
        assert_eq!(v.forward(), None);
        assert_eq!(v.current, 8);
    }

    #[test]
    fn toc_and_home_end_keys() {
        let mut v = view(10);
        assert_eq!(key_cmd(&mut v, "t", false, false), KeyCmd::ToggleToc);
        assert_eq!(key_cmd(&mut v, "Home", false, false), KeyCmd::Jump(0));
        assert_eq!(key_cmd(&mut v, "End", false, false), KeyCmd::Jump(9));
    }

    #[test]
    fn text_search_keys() {
        let mut v = view(10);
        assert_eq!(key_cmd(&mut v, "f", true, false), KeyCmd::SearchToggle);
        assert_eq!(key_cmd(&mut v, "/", false, false), KeyCmd::SearchToggle);
        assert_eq!(key_cmd(&mut v, "n", false, false), KeyCmd::NextHit);
        assert_eq!(key_cmd(&mut v, "N", false, false), KeyCmd::PrevHit);
        assert_eq!(key_cmd(&mut v, "c", true, false), KeyCmd::Copy);
    }

    #[test]
    fn m4_keys() {
        let mut v = view(4);
        assert_eq!(key_cmd(&mut v, "i", false, false), KeyCmd::ToggleInvert);
        assert_eq!(key_cmd(&mut v, "r", false, false), KeyCmd::RotateCw);
        assert_eq!(key_cmd(&mut v, "R", false, false), KeyCmd::RotateCcw);
    }

    #[test]
    fn rotated_page_dims() {
        let mut v = view(2);
        v.rot = 90;
        // 612x792 page displayed rotated -> 792x612
        let (w, h) = v.oriented(PageSize { width: 612.0, height: 792.0 });
        assert_eq!((w, h), (792.0, 612.0));
        v.rot = 180;
        let (w, h) = v.oriented(PageSize { width: 612.0, height: 792.0 });
        assert_eq!((w, h), (612.0, 792.0));
    }

    #[test]
    fn zoom_code_roundtrip() {
        assert_eq!(zoom_code(Zoom::FitWidth), "w");
        assert_eq!(zoom_code(Zoom::Percent(1.25)), "%1.25");
        assert_eq!(parse_zoom("w"), Some(Zoom::FitWidth));
        assert_eq!(parse_zoom("%1.25"), Some(Zoom::Percent(1.25)));
        assert_eq!(parse_zoom("junk"), None);
    }
}
