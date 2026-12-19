//! PDFium backend for npdf. Owned by a single render thread (Pdfium is not
//! thread-safe per document; the backend never crosses threads — the worker
//! creates it, uses it, and drops it there).
//!
//! The document is re-loaded per operation on purpose: `load_pdf_from_file`
//! measured 0 ms on a 500-page doc in the M0 spike, and not storing
//! `PdfDocument<'a>` inside the struct avoids a self-referential type.

use npdf_core::{BackendError, LinkDest, OutlineItem, PageLink, PageSize, PageText, PdfBackend, RenderedBitmap, Result, TextChar};
use pdfium_render::prelude::*;
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};

enum Source {
    Path(PathBuf),
    /// Document held as an already-open (read-only) file descriptor — used by
    /// the sandboxed render worker so it never needs filesystem path access.
    Fd(File),
}

pub struct PdfiumBackend {
    pdfium: Pdfium,
    source: Source,
    password: Option<String>,
}

impl PdfiumBackend {
    pub fn open_with_lib(path: &Path, lib: &Path) -> Result<Self> {
        let bindings = bind_pdfium(Some(lib))?;
        Ok(Self { pdfium: bindings, source: Source::Path(path.to_path_buf()), password: None })
    }

    /// Open from an already-open fd/file (no path). The library is loaded
    /// before the caller applies Landlock/seccomp.
    pub fn open_with_file(file: File, lib: Option<&Path>, password: Option<&str>) -> Result<Self> {
        let pdfium = bind_pdfium(lib)?;
        let be = Self {
            pdfium,
            source: Source::Fd(file),
            password: password.map(|s| s.to_string()),
        };
        // verify we can actually open (surfaces password errors immediately)
        drop(be.load_doc()?);
        Ok(be)
    }

    fn load_doc(&self) -> std::result::Result<PdfDocument<'_>, BackendError> {
        match &self.source {
            Source::Path(p) => self
                .pdfium
                .load_pdf_from_file(p, self.password.as_deref())
                .map_err(|e| BackendError::Open(format!("{p:?}: {e}"))),
            Source::Fd(f) => {
                let mut clone = f
                    .try_clone()
                    .map_err(|e| BackendError::Open(format!("fd clone: {e}")))?;
                clone
                    .seek(SeekFrom::Start(0))
                    .map_err(|e| BackendError::Open(format!("fd seek: {e}")))?;
                self.pdfium
                    .load_pdf_from_reader(clone, self.password.as_deref())
                    .map_err(|e| BackendError::Open(format!("reader: {e}")))
            }
        }
    }
}

/// R-08: `PdfPageIndex` is 16-bit; never truncate a `usize` page index.
fn page_index(index: usize) -> Result<PdfPageIndex> {
    PdfPageIndex::try_from(index)
        .map_err(|_| BackendError::Render(format!("page {index}: index exceeds engine limit")))
}

/// S-04/W-01: bind the engine library WITHOUT touching any document, so the
/// worker can apply its sandbox in between (dlopen needs filesystem +
/// PROT_EXEC; parsing untrusted bytes must not happen before the sandbox).
pub struct PreparedEngine {
    pdfium: Pdfium,
    password: Option<String>,
}

/// Load `libpdfium.so` only (no document access).
pub fn prepare_engine(lib: Option<&Path>, password: Option<&str>) -> Result<PreparedEngine> {
    let pdfium = bind_pdfium(lib)?;
    Ok(PreparedEngine { pdfium, password: password.map(|s| s.to_string()) })
}

impl PreparedEngine {
    /// Open the document from an already-open read-only fd. Call this only
    /// AFTER the sandbox has been applied.
    pub fn open_file(self, file: File) -> Result<PdfiumBackend> {
        let be = PdfiumBackend {
            pdfium: self.pdfium,
            source: Source::Fd(file),
            password: self.password,
        };
        drop(be.load_doc()?);
        Ok(be)
    }
}

fn bind_pdfium(lib: Option<&Path>) -> Result<Pdfium> {
    let bindings = match lib {
        Some(l) => Pdfium::bind_to_library(l)
            .map_err(|e| BackendError::Open(format!("load {l:?}: {e}")))?,
        None => Pdfium::bind_to_system_library()
            .map_err(|e| BackendError::Open(format!("no pdfium library: {e}")))?,
    };
    Ok(Pdfium::new(bindings))
}

impl PdfBackend for PdfiumBackend {
    fn open(path: &Path) -> Result<Self> {
        Self::open_with_password(path, None)
    }

    fn open_with_password(path: &Path, password: Option<&str>) -> Result<Self> {
        let mut be = {
            let pdfium = bind_pdfium(std::env::var_os("NPDF_PDFIUM_LIB").map(PathBuf::from).as_deref())?;
            Self { pdfium, source: Source::Path(path.to_path_buf()), password: None }
        };
        be.password = password.map(|s| s.to_string());
        // verify we can actually open (surfaces password errors immediately)
        drop(be.load_doc()?);
        Ok(be)
    }

    fn page_count(&self) -> usize {
        match self.load_doc() {
            Ok(doc) => doc.pages().len() as usize,
            Err(_) => 0,
        }
    }

    fn page_sizes(&mut self) -> Result<Vec<PageSize>> {
        let doc = self.load_doc()?;
        let mut out = Vec::with_capacity(doc.pages().len() as usize);
        for page in doc.pages().iter() {
            out.push(PageSize { width: page.width().value as f64, height: page.height().value as f64 });
        }
        Ok(out)
    }

    fn page_size(&self, index: usize) -> Result<PageSize> {
        let doc = self.load_doc()?;
        let page = doc
            .pages()
            .get(page_index(index)?)
            .map_err(|e| BackendError::Render(format!("page {index}: {e}")))?;
        Ok(PageSize {
            width: page.width().value as f64,
            height: page.height().value as f64,
        })
    }

    fn render_page(&self, index: usize, width_px: u32, height_px: u32) -> Result<RenderedBitmap> {
        let doc = self.load_doc()?;
        let page = doc
            .pages()
            .get(page_index(index)?)
            .map_err(|e| BackendError::Render(format!("page {index}: {e}")))?;
        let cfg = PdfRenderConfig::new()
            .set_target_width((width_px.max(1)) as i32)
            .set_target_height((height_px.max(1)) as i32);
        let bitmap = page
            .render_with_config(&cfg)
            .map_err(|e| BackendError::Render(format!("render {index}: {e}")))?;
        let w = bitmap.width() as u32;
        let h = bitmap.height() as u32;
        // R-01: pdfium-render's default PdfRenderConfig sets FPDF_REVERSE_BYTE_ORDER,
        // so the raw buffer is already RGBA (a manual 0<->2 swap turned red into blue).
        // as_rgba_bytes() normalizes whatever format/flags the engine used.
        let rgba = bitmap.as_rgba_bytes();
        Ok(RenderedBitmap { width: w, height: h, rgba })
    }

    fn page_text(&self, index: usize) -> Result<String> {
        let doc = self.load_doc()?;
        let page = doc
            .pages()
            .get(page_index(index)?)
            .map_err(|e| BackendError::Text(format!("page {index}: {e}")))?;
        let text = page.text().map_err(|e| BackendError::Text(format!("{e}")))?;
        Ok(text.all())
    }

    fn outline(&self) -> Result<Vec<OutlineItem>> {
        // Depth-first bookmark walk with destination -> page resolution.
        // `doc.bookmarks().iter()` yields the top-level bookmarks (following
        // sibling links itself), so we only recurse into children here.
        let doc = self.load_doc()?;
        fn page_of(bm: &PdfBookmark<'_>) -> Option<usize> {
            bm.destination().and_then(|d| d.page_index().ok()).map(|i| i as usize)
        }
        fn walk_siblings(
            mut cur: Option<PdfBookmark<'_>>,
            depth: usize,
            out: &mut Vec<OutlineItem>,
        ) {
            while let Some(bm) = cur {
                if let Some(t) = bm.title() {
                    out.push(OutlineItem { title: t, page: page_of(&bm), depth });
                }
                if let Some(child) = bm.first_child() {
                    walk_siblings(Some(child), depth + 1, out);
                }
                cur = bm.next_sibling();
            }
        }
        let mut items = Vec::new();
        for bm in doc.bookmarks().iter() {
            if let Some(t) = bm.title() {
                items.push(OutlineItem { title: t, page: page_of(&bm), depth: 0 });
            }
            if let Some(child) = bm.first_child() {
                walk_siblings(Some(child), 1, &mut items);
            }
        }
        Ok(items)
    }

    fn page_links(&self, index: usize) -> Result<Vec<PageLink>> {
        let doc = self.load_doc()?;
        let page = doc
            .pages()
            .get(page_index(index)?)
            .map_err(|e| BackendError::Render(format!("page {index}: {e}")))?;
        let page_h = page.height().value as f64;
        let mut out = Vec::new();
        for a in page.annotations().iter() {
            let Some(la) = a.as_link_annotation() else { continue };
            let Ok(link) = la.link() else { continue };
            let Ok(rect) = link.rect() else { continue };

            // dest resolution: action first, then direct destination
            let dest: Option<LinkDest> = if let Some(action) = link.action() {
                if let Some(ua) = action.as_uri_action() {
                    ua.uri().ok().map(LinkDest::Uri)
                } else if let Some(ld) = action.as_local_destination_action() {
                    ld.destination().ok().and_then(|d| d.page_index().ok()).map(|p| LinkDest::Page(p as usize))
                } else {
                    None
                }
            } else {
                link.destination()
                    .and_then(|d| d.page_index().ok())
                    .map(|p| LinkDest::Page(p as usize))
            };
            let Some(dest) = dest else { continue };

            // PDF space (bottom-left origin) -> UI space (top-left origin)
            out.push(PageLink {
                left: rect.left().value as f64,
                right: rect.right().value as f64,
                top: page_h - rect.top().value as f64,
                bottom: page_h - rect.bottom().value as f64,
                dest,
            });
        }
        Ok(out)
    }


    fn page_chars(&self, index: usize) -> Result<PageText> {
        let doc = self.load_doc()?;
        let page = doc
            .pages()
            .get(page_index(index)?)
            .map_err(|e| BackendError::Text(format!("page {index}: {e}")))?;
        let page_h = page.height().value as f64;
        let text = page.text().map_err(|e| BackendError::Text(format!("{e}")))?;
        let mut chars = Vec::new();
        for c in text.chars().iter() {
            let Some(ch) = c.unicode_char() else { continue };
            let rect = match c.loose_bounds() {
                Ok(r) => r,
                Err(_) => continue,
            };
            chars.push(TextChar {
                ch,
                left: rect.left().value as f64,
                right: rect.right().value as f64,
                top: page_h - rect.top().value as f64,
                bottom: page_h - rect.bottom().value as f64,
            });
        }
        Ok(PageText { chars })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal one-page PDF with a red page, a blue box and a green box.
    fn colour_pdf_bytes() -> Vec<u8> {
        let stream = "1 0 0 rg 0 0 400 300 re f 0 0 1 rg 20 20 120 120 re f 0 1 0 rg 260 160 120 120 re f\n";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R /Resources << >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}endstream", stream.len(), stream),
        ];
        let mut out = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.push_str(&format!("{} 0 obj\n{}\nendobj\n", i + 1, o));
        }
        let xref_pos = out.len();
        out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for off in offsets {
            out.push_str(&format!("{off:010} 00000 n \n"));
        }
        out.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objs.len() + 1
        ));
        out.into_bytes()
    }

    /// R-01: the backend contract is RGBA (not BGRA). Renders a colour page and
    /// checks channel order. Skipped when no libpdfium is configured.
    #[test]
    fn render_page_is_rgba_channel_order() {
        if std::env::var("NPDF_PDFIUM_LIB").is_err() {
            return; // engine not configured in this environment
        }
        let path = std::env::temp_dir().join(format!("npdf-colour-test-{}.pdf", std::process::id()));
        std::fs::write(&path, colour_pdf_bytes()).unwrap();
        let be = PdfiumBackend::open_with_password(&path, None).expect("open colour pdf");
        let bmp = be.render_page(0, 400, 300).expect("render");
        let _ = std::fs::remove_file(&path);
        assert_eq!((bmp.width, bmp.height), (400, 300));
        let px = |x: usize, y: usize| -> (u8, u8, u8) {
            let i = (y * 400 + x) * 4;
            (bmp.rgba[i], bmp.rgba[i + 1], bmp.rgba[i + 2])
        };
        // red page background (top-left area away from the boxes)
        let (r, g, b) = px(200, 280);
        assert!(r > 200 && g < 60 && b < 60, "red background wrong: {:?}", (r, g, b));
        // blue box: PDF (20..140, 20..140) -> top-left y = 160..280
        let (r, g, b) = px(80, 220);
        assert!(b > 200 && r < 60 && g < 60, "blue box wrong: {:?}", (r, g, b));
        // green box: PDF (260..380, 160..280) -> top-left y = 20..140
        let (r, g, b) = px(320, 80);
        assert!(g > 200 && r < 60 && b < 60, "green box wrong: {:?}", (r, g, b));
    }
}
