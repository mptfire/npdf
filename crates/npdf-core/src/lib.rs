//! npdf-core: engine-agnostic PDF backend contract + view-layer primitives.
//! No engine dependency here; engines implement [`PdfBackend`].

use std::collections::HashMap;
use std::collections::VecDeque;
use std::fmt;
use std::path::Path;

/// Page geometry in PDF points (1/72 inch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
}

/// RGBA8 bitmap (non-premultiplied), row stride = width * 4.
#[derive(Debug, Clone)]
pub struct RenderedBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RenderedBitmap {
    pub fn stride(&self) -> usize {
        self.width as usize * 4
    }
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

#[derive(Debug, Clone)]
pub struct OutlineItem {
    pub title: String,
    /// Resolved destination page, if the engine could resolve one.
    pub page: Option<usize>,
    pub depth: usize,
}

/// Destination of a link annotation.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkDest {
    /// Internal: 0-based page index.
    Page(usize),
    /// External URI (http/https/mailto/...); the UI must confirm before opening.
    Uri(String),
}

/// Link rectangle in PDF points with a **top-left origin** (already converted
/// from PDF space), so the UI can map it with `x_px = page_x + left * scale`.
#[derive(Debug, Clone)]
pub struct PageLink {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub dest: LinkDest,
}

impl PageLink {
    /// Point-in-rect test in the same top-left point space.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

#[derive(Debug)]
pub enum BackendError {
    Open(String),
    Render(String),
    Text(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::Open(m) => write!(f, "open failed: {m}"),
            BackendError::Render(m) => write!(f, "render failed: {m}"),
            BackendError::Text(m) => write!(f, "text failed: {m}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, BackendError>;

/// Engine-agnostic backend contract. Implementations live on a dedicated
/// render thread for their whole lifetime (the UI thread never parses); they
/// are created, used and dropped inside that thread, so no `Send` bound is
/// required on the trait object itself.
pub trait PdfBackend: 'static {
    fn open(path: &Path) -> Result<Self>
    where
        Self: Sized;
    /// Open with an optional user password (encrypted PDFs). Default ignores it.
    fn open_with_password(path: &Path, password: Option<&str>) -> Result<Self>
    where
        Self: Sized,
    {
        let _ = password;
        Self::open(path)
    }
    fn page_count(&self) -> usize;
    fn page_size(&self, index: usize) -> Result<PageSize>;
    /// All page sizes in one engine pass (default loops page_size; engines
    /// with cheap bulk loading should override).
    fn page_sizes(&mut self) -> Result<Vec<PageSize>> {
        let n = self.page_count();
        Ok((0..n).map(|i| self.page_size(i).unwrap_or(PageSize { width: 612.0, height: 792.0 })).collect())
    }
    /// Render one page into a bitmap of exactly `width_px` x `height_px` (RGBA8).
    fn render_page(&self, index: usize, width_px: u32, height_px: u32) -> Result<RenderedBitmap>;
    /// Extract page text (search/selection baseline; empty for image-only pages).
    fn page_text(&self, index: usize) -> Result<String>;
    fn outline(&self) -> Result<Vec<OutlineItem>> {
        Ok(Vec::new())
    }
    /// Link annotations on one page (converted to UI coordinates by the backend).
    fn page_links(&self, _index: usize) -> Result<Vec<PageLink>> {
        Ok(Vec::new())
    }
    /// Character boxes of one page (for search highlighting and text selection).
    fn page_chars(&self, _index: usize) -> Result<PageText> {
        Ok(PageText::default())
    }
}



// ---------- M4: config file + image rotation ----------

/// Simple TOML-subset configuration (key = value, # comments).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    pub cache_mb: Option<usize>,
    pub invert: Option<bool>,
}

/// Default config path: $XDG_CONFIG_HOME/npdf/config.toml or ~/.config/npdf/config.toml.
pub fn config_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into()))
                .join(".config")
        });
    base.join("npdf").join("config.toml")
}

/// Parse the tiny TOML subset npdf uses. Unknown keys and malformed lines are
/// ignored (a config file must never stop the viewer from starting).
pub fn parse_config(text: &str) -> Config {
    let mut cfg = Config::default();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim().trim_matches('"');
        match k {
            "cache_mb" => cfg.cache_mb = v.parse::<usize>().ok(),
            "invert" => cfg.invert = v.parse::<bool>().ok(),
            _ => {}
        }
    }
    cfg
}

/// Rotate an RGBA8 buffer clockwise by `deg` (0, 90, 180 or 270).
/// Returns (new buffer, new width, new height).
pub fn rotate_rgba(src: &[u8], w: u32, h: u32, deg: u16) -> (Vec<u8>, u32, u32) {
    let deg = deg % 360;
    if deg == 0 {
        return (src.to_vec(), w, h);
    }
    let (nw, nh) = if deg == 90 || deg == 270 { (h, w) } else { (w, h) };
    let mut dst = vec![0u8; (nw as usize) * (nh as usize) * 4];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = match deg {
                90 => (h - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                270 => (y, w - 1 - x),
                _ => (x, y),
            };
            let si = ((y as usize) * (w as usize) + x as usize) * 4;
            let di = ((dy as usize) * (nw as usize) + dx as usize) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    (dst, nw, nh)
}

// ---------- rotation coordinate transforms (T9) ----------

/// Transform an unrotated top-left PDF rect `(l, t, r, b)` (points) into rotated
/// page space, matching `rotate_rgba`'s clockwise convention on a page of
/// unrotated size `(w, h)`. Used for search highlights and selection overlays
/// when the view is rotated by 90 / 180 / 270 degrees.
pub fn rotate_rect(l: f64, t: f64, r: f64, b: f64, w: f64, h: f64, deg: u16) -> (f64, f64, f64, f64) {
    match deg % 360 {
        90 => (h - b, l, h - t, r),
        180 => (w - r, h - b, w - l, h - t),
        270 => (t, w - r, b, w - l),
        _ => (l, t, r, b),
    }
}

/// Inverse of [`rotate_rect`]: map a pointer position `(rx, ry)` in rotated page
/// space (points, top-left origin) back to unrotated page points for link
/// hit-testing and character lookup.
pub fn unrotate_point(rx: f64, ry: f64, w: f64, h: f64, deg: u16) -> (f64, f64) {
    match deg % 360 {
        90 => (ry, h - rx),
        180 => (w - rx, h - ry),
        270 => (w - ry, rx),
        _ => (rx, ry),
    }
}

// ---------- text: characters, search, selection ----------

/// One character with its bounding box, in PDF points, **top-left origin**.
#[derive(Debug, Clone, Copy)]
pub struct TextChar {
    pub ch: char,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// All characters of one page, in document order (includes '\n' etc.).
#[derive(Debug, Clone, Default)]
pub struct PageText {
    pub chars: Vec<TextChar>,
}

impl PageText {
    pub fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

/// One search match, with the union rectangle of its characters (points,
/// top-left origin).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchHit {
    pub page: usize,
    pub start: usize,
    pub len: usize,
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// Case-insensitive substring search over a page's characters.
/// Returns (start_char_index, char_len) pairs in document order.
///
/// Lowercasing can expand one char into several (e.g. `İ` -> `i` + combining
/// dot), so every lowered character keeps a pointer back to its source index
/// in `page.chars` — returned spans always index the original characters.
pub fn find_matches(page: &PageText, query: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hay: Vec<char> = Vec::new();
    let mut origin: Vec<usize> = Vec::new();
    for (idx, c) in page.chars.iter().enumerate() {
        for lc in c.ch.to_lowercase() {
            hay.push(lc);
            origin.push(idx);
        }
    }
    if hay.len() < q.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + q.len() <= hay.len() {
        if hay[i..i + q.len()] == q[..] {
            let start = origin[i];
            let end = origin[i + q.len() - 1];
            out.push((start, end - start + 1));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Union bounding rect of chars[start .. start+len] (points, top-left).
pub fn hit_rect(page: &PageText, start: usize, len: usize) -> Option<(f64, f64, f64, f64)> {
    let end = (start + len).min(page.chars.len());
    if start >= end {
        return None;
    }
    let mut l = f64::MAX;
    let mut t = f64::MAX;
    let mut r = f64::MIN;
    let mut b = f64::MIN;
    for c in &page.chars[start..end] {
        l = l.min(c.left);
        t = t.min(c.top);
        r = r.max(c.right);
        b = b.max(c.bottom);
    }
    Some((l, t, r, b))
}

/// Index of the character under a point (points, top-left); falls back to the
/// nearest character by distance if the point is not strictly inside a box.
pub fn char_at(page: &PageText, x: f64, y: f64) -> Option<usize> {
    if page.chars.is_empty() {
        return None;
    }
    let mut best: Option<(f64, usize)> = None;
    for (i, c) in page.chars.iter().enumerate() {
        let dx = if x < c.left { c.left - x } else if x > c.right { x - c.right } else { 0.0 };
        let dy = if y < c.top { c.top - y } else if y > c.bottom { y - c.bottom } else { 0.0 };
        let d = dx * dx + dy * dy;
        if best.map_or(true, |(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Concatenated text of an inclusive selection range on one page.
pub fn selection_text(page: &PageText, start: usize, end: usize) -> String {
    let (a, b) = if start <= end { (start, end) } else { (end, start) };
    let b = b.min(page.chars.len().saturating_sub(1));
    if page.chars.is_empty() || a >= page.chars.len() {
        return String::new();
    }
    page.chars[a..=b].iter().map(|c| c.ch).collect()
}

// ---------- view state persistence ----------

/// Persistent reading state for one document.
#[derive(Debug, Clone, PartialEq)]
pub struct DocState {
    pub page: usize,
    /// Zoom encoded like the UI: "w" fit-width, "p" fit-page, "%<f>" percent.
    pub zoom: String,
    /// "c" continuous, "s" single.
    pub mode: String,
}

/// Stable per-document key: FNV-1a 64 of (canonical path + "|" + file size).
/// Cheap (no full-file read) and stable across runs.
pub fn doc_key(path: &std::path::Path) -> String {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let size = std::fs::metadata(&canon).map(|m| m.len()).unwrap_or(0);
    let mut h: u64 = 0xcbf29ce484222325;
    for b in canon.to_string_lossy().as_bytes().iter().chain(b"|").chain(size.to_string().as_bytes()) {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Default state file path: $XDG_STATE_HOME/npdf/state or ~/.local/state/npdf/state.
pub fn state_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| "/tmp".into())).join(".local/state"));
    base.join("npdf").join("state")
}

/// Load the state table: key -> DocState. Unparseable lines are skipped.
pub fn load_state_table(path: &std::path::Path) -> HashMap<String, DocState> {
    let mut out = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else { return out };
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(k), Some(p), Some(z), Some(m)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        if let Ok(page) = p.parse::<usize>() {
            out.insert(k.to_string(), DocState { page, zoom: z.to_string(), mode: m.to_string() });
        }
    }
    out
}

/// Save one document's state, preserving all other entries. Best-effort.
pub fn save_state(path: &std::path::Path, key: &str, st: &DocState) {
    let mut table = load_state_table(path);
    table.insert(key.to_string(), st.clone());
    let mut body = String::new();
    for (k, v) in table {
        body.push_str(&format!("{k} {} {} {}\n", v.page, v.zoom, v.mode));
    }
    // S-09: atomic write, 0600. Write a sibling temp file with strict perms,
    // fsync, then rename over the target (a crash cannot leave a torn file,
    // and other local users cannot read the state file).
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let res: std::io::Result<()> = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut f = std::fs::OpenOptions::new()
            .write(true).create(true).truncate(true).mode(0o600)
            .open(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all().ok();
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// LRU cache of rendered page bitmaps, capped by estimated byte budget.
/// Key: (page index, pixel width, pixel height) — scale changes allocate anew.
pub struct LruBitmapCache {
    max_bytes: usize,
    bytes: usize,
    map: HashMap<(usize, u32, u32), RenderedBitmap>,
    order: VecDeque<(usize, u32, u32)>,
}

impl LruBitmapCache {
    pub fn new(max_bytes: usize) -> Self {
        Self { max_bytes, bytes: 0, map: HashMap::new(), order: VecDeque::new() }
    }

    pub fn get(&mut self, key: &(usize, u32, u32)) -> Option<RenderedBitmap> {
        let b = self.map.get(key)?;
        // touch: move key to most-recent end
        if let Some(pos) = self.order.iter().rposition(|k| k == key) {
            if let Some(k) = self.order.remove(pos) {
                self.order.push_back(k);
            }
        }
        Some(b.clone())
    }

    pub fn put(&mut self, key: (usize, u32, u32), bmp: RenderedBitmap) {
        if self.map.insert(key.clone(), bmp.clone()).is_none() {
            self.bytes += bmp.byte_len();
            self.order.push_back(key);
        }
        while self.bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else { break };
            if let Some(b) = self.map.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(b.byte_len());
            }
        }
    }


    /// Most recently used bitmap for a page, regardless of scale — used to
    /// draw scaled placeholders ("placeholder-then-replace") while a render
    /// at the new scale is in flight.
    pub fn get_for_page(&self, page: usize) -> Option<RenderedBitmap> {
        let mut best: Option<(u32, &RenderedBitmap)> = None;
        for ((i, w, _h), b) in &self.map {
            if *i == page {
                let replace = match best {
                    Some((bw, _)) => *w > bw,
                    None => true,
                };
                if replace {
                    best = Some((*w, b));
                }
            }
        }
        best.map(|(_, b)| b.clone())
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.bytes = 0;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_roundtrip() {
        let dir = std::env::temp_dir().join(format!("npdf-state-test-{}", std::process::id()));
        let f = dir.join("state");
        let _ = std::fs::remove_file(&f);
        save_state(&f, "aaaaaaaaaaaaaaaa", &DocState { page: 7, zoom: "%1.5".into(), mode: "c".into() });
        save_state(&f, "bbbbbbbbbbbbbbbb", &DocState { page: 2, zoom: "w".into(), mode: "s".into() });
        let t = load_state_table(&f);
        assert_eq!(t.len(), 2);
        assert_eq!(t["aaaaaaaaaaaaaaaa"].page, 7);
        assert_eq!(t["aaaaaaaaaaaaaaaa"].zoom, "%1.5");
        assert_eq!(t["bbbbbbbbbbbbbbbb"].mode, "s");
        // overwriting one key keeps the other
        save_state(&f, "aaaaaaaaaaaaaaaa", &DocState { page: 9, zoom: "p".into(), mode: "s".into() });
        let t = load_state_table(&f);
        assert_eq!(t.len(), 2);
        assert_eq!(t["aaaaaaaaaaaaaaaa"].page, 9);
        assert_eq!(t["bbbbbbbbbbbbbbbb"].page, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn link_hit_test() {
        let l = PageLink { left: 10.0, top: 20.0, right: 100.0, bottom: 50.0, dest: LinkDest::Page(3) };
        assert!(l.contains(10.0, 20.0));
        assert!(l.contains(55.0, 35.0));
        assert!(!l.contains(9.9, 35.0));
        assert!(!l.contains(55.0, 50.1));
    }

    #[test]
    fn doc_key_is_stable() {
        let p = std::path::Path::new("/etc/hostname");
        if p.exists() {
            assert_eq!(doc_key(p), doc_key(p));
            assert_eq!(doc_key(p).len(), 16);
        }
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    fn page(text: &str) -> PageText {
        let mut chars = Vec::new();
        let mut x = 0.0;
        for (i, ch) in text.chars().enumerate() {
            chars.push(TextChar { ch, left: i as f64 * 10.0, top: 0.0, right: i as f64 * 10.0 + 8.0, bottom: 10.0 });
            x = (i as f64) * 10.0;
        }
        let _ = x;
        PageText { chars }
    }

    #[test]
    fn find_matches_case_insensitive() {
        let p = page("Hello world, hello WORLD");
        let m = find_matches(&p, "hello world");
        assert_eq!(m, vec![(0, 11), (13, 11)]);
        let m2 = find_matches(&p, "hello");
        assert_eq!(m2, vec![(0, 5), (13, 5)]);
        assert!(find_matches(&p, "zzz").is_empty());
        assert!(find_matches(&p, "").is_empty());
    }

    #[test]
    fn find_matches_unicode_expansion_keeps_indices() {
        // U+0130 LATIN CAPITAL I WITH DOT ABOVE lowercases to two chars
        // ('i' + U+0307), which used to shift every later match by one.
        let p = page("A\u{0130}BC");
        let m = find_matches(&p, "bc");
        assert_eq!(m, vec![(2, 2)]);
        let m2 = find_matches(&p, "a");
        assert_eq!(m2, vec![(0, 1)]);
        let m3 = find_matches(&p, "\u{0130}");
        assert_eq!(m3, vec![(1, 1)]);
    }

    #[test]
    fn hit_rect_unions_chars() {
        let p = page("abcdef");
        let (l, t, r, b) = hit_rect(&p, 1, 3).unwrap(); // b c d
        assert_eq!((l, t, r, b), (10.0, 0.0, 38.0, 10.0));
        assert!(hit_rect(&p, 9, 2).is_none());
    }

    #[test]
    fn char_at_hits_and_nearest() {
        let p = page("abcdef");
        assert_eq!(char_at(&p, 15.0, 5.0), Some(1)); // inside b
        assert_eq!(char_at(&p, 20.0, 15.0), Some(2)); // nearest c (x 20..28)
        assert!(char_at(&PageText::default(), 1.0, 1.0).is_none());
    }

    #[test]
    fn selection_text_inclusive() {
        let p = page("abcdef");
        assert_eq!(selection_text(&p, 1, 3), "bcd");
        assert_eq!(selection_text(&p, 3, 1), "bcd");
        assert_eq!(selection_text(&p, 0, 99), "abcdef");
        assert_eq!(selection_text(&p, 99, 99), "");
    }
}

#[cfg(test)]
mod m4_tests {
    use super::*;

    #[test]
    fn config_parses() {
        let c = parse_config("# npdf config\ncache_mb = 128\ninvert = true\nbogus = 1\n");
        assert_eq!(c.cache_mb, Some(128));
        assert_eq!(c.invert, Some(true));
        let c2 = parse_config("bad line\ncache_mb = nope\n");
        assert_eq!(c2.cache_mb, None);
        assert_eq!(c2.invert, None);
    }

    #[test]
    fn rotate_rect_and_point_roundtrip_all_angles() {
        // 200 x 100 page; rect (l,t,r,b) = (10, 20, 40, 50)
        let (w, h) = (200.0_f64, 100.0_f64);
        let (l, t, r, b) = (10.0, 20.0, 40.0, 50.0);
        for deg in [0u16, 90, 180, 270] {
            let (rl, rt, rr, rb) = rotate_rect(l, t, r, b, w, h, deg);
            // the rotated box must stay ordered and keep its size (possibly swapped)
            assert!(rl <= rr && rt <= rb, "deg {deg}: unordered rect");
            if deg == 90 || deg == 270 {
                assert!((rr - rl - (b - t)).abs() < 1e-9);
                assert!((rb - rt - (r - l)).abs() < 1e-9);
            } else {
                assert!((rr - rl - (r - l)).abs() < 1e-9);
                assert!((rb - rt - (b - t)).abs() < 1e-9);
            }
            // a point inside the unrotated rect must map inside the rotated rect
            let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
            let (pl, pt, pr, pb) = rotate_rect(cx, cy, cx, cy, w, h, deg);
            let (rx, ry) = (pl, pt);
            assert!(pr == pl && pb == pt, "deg {deg}: point rect not degenerate");
            assert!(rx >= rl && rx <= rr && ry >= rt && ry <= rb, "deg {deg}: centre outside rect");
            // inverse point transform recovers the original coordinate
            let (ux, uy) = unrotate_point(rx, ry, w, h, deg);
            assert!((ux - cx).abs() < 1e-9 && (uy - cy).abs() < 1e-9, "deg {deg}: roundtrip failed");
        }
    }

    #[test]
    fn rotate_90_cw() {
        // 2x1 image: [A, B] -> rotated 90 cw is 1x2: [A; B]
        let src = vec![1, 0, 0, 255, 2, 0, 0, 255];
        let (dst, w, h) = rotate_rgba(&src, 2, 1, 90);
        assert_eq!((w, h), (1, 2));
        assert_eq!(dst[0], 1);
        assert_eq!(dst[4], 2);
        // 4x 90 = identity
        let (back, bw, bh) = rotate_rgba(&dst, w, h, 270);
        assert_eq!((bw, bh), (2, 1));
        assert_eq!(back, src);
    }

    #[test]
    fn rotate_180() {
        let src = vec![1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, 4, 0, 0, 255];
        let (dst, w, h) = rotate_rgba(&src, 2, 2, 180);
        assert_eq!((w, h), (2, 2));
        assert_eq!(&dst[0..4], &[4, 0, 0, 255]);
        assert_eq!(&dst[12..16], &[1, 0, 0, 255]);
    }
}
