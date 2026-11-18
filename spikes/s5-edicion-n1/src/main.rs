//! Spike S5 de Demi: edición N1 (cambiar texto existente conservando fuente) con PDFium.
//! design.md §7, research/edicion-texto-existente.md, tasks.md S5.
//!
//! Para cada objeto de texto elegido: `FPDFText_SetText` + `FPDFPage_GenerateContent`,
//! guardar, recargar y comparar con el original:
//! - SSIM fuera de la zona editada (bloques 8×8 que no tocan la zona) ≥ 0,999;
//! - el texto nuevo se extrae y el antiguo ya no;
//! - el color de la tinta y del objeto se conserva.
//!
//! Tres variantes por objeto: `control` (solo regenerar el contenido, sin cambiar nada),
//! `errata` (intercambiar dos letras: mismo juego de glifos) y `crece` (duplicar una letra).
//! Uso: `s5-bench` (PDFium en `DEMI_PDFIUM_DIR` o `vendor/pdfium/<plataforma>/…`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use demi_engine::pdfium_lib;
use demi_engine::pdfium_render::prelude::*;

/// Ancho del render para comparar (≈ 145 ppp en carta/A4).
const RENDER_W: i32 = 1240;
const SSIM_MIN: f64 = 0.999;
/// Píxeles distintos tolerados fuera de la zona en el criterio estricto.
const PX_TOL: usize = 20;
/// Objetos editados como máximo por documento y páginas exploradas.
const MAX_OBJS: usize = 3;
const MAX_PAGES: i32 = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edit {
    Control,
    Errata,
    Crece,
}

impl Edit {
    fn name(self) -> &'static str {
        match self {
            Edit::Control => "control",
            Edit::Errata => "errata",
            Edit::Crece => "crece",
        }
    }
}

struct Doc {
    name: String,
    producer: String,
    bytes: Vec<u8>,
}

/// Una "línea" editable: objetos de texto consecutivos con la misma fuente, tamaño,
/// color y línea base (Chrome y Qt emiten un objeto por glifo).
struct Candidate {
    page: i32,
    indices: Vec<usize>,
    texts: Vec<String>,
    text: String,
}

#[derive(Default)]
struct Outcome {
    set_ok: bool,
    ssim_out: f64,
    px_out: usize,
    extract_ok: bool,
    old_gone: Option<bool>,
    color_ok: Option<bool>,
    attrs_ok: bool,
    error: Option<String>,
}

impl Outcome {
    fn pass(&self) -> bool {
        self.error.is_none()
            && self.set_ok
            && self.ssim_out >= SSIM_MIN
            && self.extract_ok
            && self.old_gone != Some(false)
            && self.color_ok != Some(false)
            && self.attrs_ok
    }
    /// Criterio estricto: además, ningún píxel cambia fuera de la zona (el SSIM medio
    /// de la página puede ocultar daños pequeños, como una viñeta que desaparece).
    fn pass_strict(&self) -> bool {
        self.pass() && self.px_out <= PX_TOL
    }
}

// ---------------------------------------------------------------- imagen

struct Img {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

impl Img {
    fn gray(&self, x: usize, y: usize) -> f64 {
        let i = (y * self.w + x) * 4;
        let p = &self.rgba[i..i + 3];
        0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])
    }
}

#[derive(Clone, Copy, Debug)]
struct Rect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Rect {
    fn union(self, o: Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }
    fn grow(self, m: f64) -> Rect {
        Rect {
            x0: self.x0 - m,
            y0: self.y0 - m,
            x1: self.x1 + m,
            y1: self.y1 + m,
        }
    }
    fn hits(self, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
        x0 < self.x1 && x1 > self.x0 && y0 < self.y1 && y1 > self.y0
    }
    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
}

/// SSIM medio de los bloques 8×8 que no tocan la máscara y nº de píxeles distintos fuera.
fn ssim_outside(a: &Img, b: &Img, mask: Rect) -> (f64, usize) {
    if a.w != b.w || a.h != b.h {
        return (0.0, usize::MAX);
    }
    let (c1, c2) = ((0.01f64 * 255.0).powi(2), (0.03f64 * 255.0).powi(2));
    let (mut sum, mut n) = (0.0, 0usize);
    for by in (0..a.h.saturating_sub(7)).step_by(8) {
        for bx in (0..a.w.saturating_sub(7)).step_by(8) {
            if mask.hits(bx as f64, by as f64, (bx + 8) as f64, (by + 8) as f64) {
                continue;
            }
            let (mut ma, mut mb) = (0.0, 0.0);
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    ma += a.gray(x, y);
                    mb += b.gray(x, y);
                }
            }
            ma /= 64.0;
            mb /= 64.0;
            let (mut va, mut vb, mut cov) = (0.0, 0.0, 0.0);
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    let (da, db) = (a.gray(x, y) - ma, b.gray(x, y) - mb);
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            va /= 63.0;
            vb /= 63.0;
            cov /= 63.0;
            sum += ((2.0 * ma * mb + c1) * (2.0 * cov + c2))
                / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            n += 1;
        }
    }
    let mut px = 0;
    for y in 0..a.h {
        for x in 0..a.w {
            if mask.contains(x as f64, y as f64) {
                continue;
            }
            let i = (y * a.w + x) * 4;
            if (0..3).any(|c| a.rgba[i + c].abs_diff(b.rgba[i + c]) > 16) {
                px += 1;
            }
        }
    }
    (if n == 0 { 1.0 } else { sum / n as f64 }, px)
}

/// Color medio de la "tinta" (píxeles lejos del fondo blanco) dentro de una zona.
fn ink(img: &Img, r: Rect) -> Option<[f64; 3]> {
    let (mut s, mut n) = ([0.0; 3], 0.0);
    let ys = r.y0.max(0.0) as usize..(r.y1.min(img.h as f64)) as usize;
    for y in ys {
        for x in r.x0.max(0.0) as usize..(r.x1.min(img.w as f64)) as usize {
            let i = (y * img.w + x) * 4;
            let p = &img.rgba[i..i + 3];
            let d: u32 = p.iter().map(|&c| u32::from(255 - c)).sum();
            if d > 180 {
                for c in 0..3 {
                    s[c] += f64::from(p[c]);
                }
                n += 1.0;
            }
        }
    }
    (n >= 20.0).then(|| [s[0] / n, s[1] / n, s[2] / n])
}

fn save_png(path: &Path, img: &Img) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.w as u32, img.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header()
        .unwrap()
        .write_image_data(&img.rgba)
        .unwrap();
}

/// Diferencia visual: gris claro = igual, rojo = distinto fuera de la zona, azul = zona.
fn diff_img(a: &Img, b: &Img, mask: Rect) -> Img {
    let mut out = vec![255u8; a.w * a.h * 4];
    for y in 0..a.h {
        for x in 0..a.w {
            let i = (y * a.w + x) * 4;
            let differs = (0..3).any(|c| a.rgba[i + c].abs_diff(b.rgba[i + c]) > 16);
            let g = (a.gray(x, y) * 0.3 + 178.0) as u8;
            let px = match (mask.contains(x as f64, y as f64), differs) {
                (_, false) => [g, g, g],
                (true, true) => [40, 90, 220],
                (false, true) => [220, 30, 30],
            };
            out[i..i + 3].copy_from_slice(&px);
            out[i + 3] = 255;
        }
    }
    Img {
        w: a.w,
        h: a.h,
        rgba: out,
    }
}

// ---------------------------------------------------------------- PDFium

struct PageGeom {
    left: f64,
    bottom: f64,
    height: f64,
    scale: f64,
}

impl PageGeom {
    fn of(page: &PdfPage) -> PageGeom {
        let mb = page.boundaries().media().map(|b| b.bounds).ok();
        let (left, bottom) = mb.map_or((0.0, 0.0), |r| {
            (f64::from(r.left().value), f64::from(r.bottom().value))
        });
        PageGeom {
            left,
            bottom,
            height: f64::from(page.height().value),
            scale: f64::from(RENDER_W) / f64::from(page.width().value),
        }
    }
    fn to_px(&self, q: PdfQuadPoints) -> Rect {
        let (l, r) = (f64::from(q.left().value), f64::from(q.right().value));
        let (b, t) = (f64::from(q.bottom().value), f64::from(q.top().value));
        Rect {
            x0: (l - self.left) * self.scale,
            x1: (r - self.left) * self.scale,
            y0: (self.height - (t - self.bottom)) * self.scale,
            y1: (self.height - (b - self.bottom)) * self.scale,
        }
    }
}

fn render(page: &PdfPage) -> Img {
    let bmp = page
        .render_with_config(&PdfRenderConfig::new().set_target_width(RENDER_W))
        .unwrap();
    Img {
        w: bmp.width() as usize,
        h: bmp.height() as usize,
        rgba: bmp.as_rgba_bytes(),
    }
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{2}')
        .collect()
}

struct Obj {
    index: usize,
    text: String,
    key: String,
    base: f64,
    left: f64,
    right: f64,
    size: f64,
}

fn candidates(pdfium: &Pdfium, bytes: &[u8]) -> Vec<Candidate> {
    let Ok(doc) = pdfium.load_pdf_from_byte_slice(bytes, None) else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for p in 0..doc.pages().len().min(MAX_PAGES) {
        let page = doc.pages().get(p).unwrap();
        if page
            .rotation()
            .map_or(true, |r| r != PdfPageRenderRotation::None)
        {
            continue;
        }
        // Agrupar objetos de texto consecutivos en líneas.
        let mut runs: Vec<Vec<Obj>> = Vec::new();
        for (i, obj) in page.objects().iter().enumerate() {
            let Some(t) = obj.as_text_object() else {
                runs.push(Vec::new());
                continue;
            };
            let (Ok(b), Ok(m)) = (obj.bounds(), obj.matrix()) else {
                continue;
            };
            let size = f64::from(t.scaled_font_size().value);
            let o = Obj {
                index: i,
                text: t.text(),
                key: format!(
                    "{}|{:.2}|{:?}|{}",
                    t.font().name(),
                    size,
                    obj.fill_color().ok().map(|c| c.to_hex()),
                    t.is_visible()
                ),
                base: f64::from(m.f()),
                left: f64::from(b.left().value),
                right: f64::from(b.right().value),
                size,
            };
            let joins = runs.last().and_then(|r| r.last()).is_some_and(|prev| {
                prev.key == o.key
                    && (prev.base - o.base).abs() < 0.1 * o.size.max(1.0)
                    && o.left >= prev.left
                    && o.left - prev.right < 1.5 * o.size.max(1.0)
            });
            if joins {
                runs.last_mut().unwrap().push(o);
            } else {
                runs.push(vec![o]);
            }
        }
        for r in runs {
            if r.is_empty() || !r[0].key.ends_with("true") {
                continue;
            }
            let text: String = r.iter().map(|o| o.text.as_str()).collect();
            let letters: HashSet<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
            if text.trim().chars().count() >= 4 && letters.len() >= 3 {
                all.push(Candidate {
                    page: p,
                    indices: r.iter().map(|o| o.index).collect(),
                    texts: r.iter().map(|o| o.text.clone()).collect(),
                    text,
                });
            }
        }
    }
    // Repartidos: primero, centro y último.
    let n = all.len();
    let picks: Vec<usize> = match n {
        0 => vec![],
        1..=3 => (0..n).collect(),
        _ => vec![0, n / 2, n - 1],
    };
    all.into_iter()
        .enumerate()
        .filter(|(k, _)| picks.contains(k))
        .map(|(_, c)| c)
        .take(MAX_OBJS)
        .collect()
}

fn edited_text(old: &str, edit: Edit) -> Option<String> {
    // El espacio final lo sintetiza la extracción de PDFium: no forma parte del contenido.
    let mut ch: Vec<char> = old.trim_end().chars().collect();
    let mid = ch.len() / 2;
    let pos = (0..ch.len().saturating_sub(1))
        .map(|d| (mid + d) % (ch.len() - 1))
        .find(|&i| ch[i].is_alphabetic() && ch[i + 1].is_alphabetic() && ch[i] != ch[i + 1])?;
    match edit {
        Edit::Control => {}
        Edit::Errata => ch.swap(pos, pos + 1),
        Edit::Crece => ch.insert(pos, ch[pos]),
    }
    Some(ch.into_iter().collect())
}

fn count(hay: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    hay.matches(needle).count()
}

fn run_case(
    pdfium: &Pdfium,
    bytes: &[u8],
    c: &Candidate,
    edit: Edit,
    new_text: &str,
    diff_dir: Option<(&Path, String)>,
) -> Outcome {
    let mut o = Outcome::default();
    // Original
    let doc = pdfium.load_pdf_from_byte_slice(bytes, None).unwrap();
    let page = doc.pages().get(c.page).unwrap();
    let geom = PageGeom::of(&page);
    let before = render(&page);
    let text_before = norm(&page.text().unwrap().all());
    let mut old_rect: Option<Rect> = None;
    for &i in &c.indices {
        let r = geom.to_px(page.objects().get(i).unwrap().bounds().unwrap());
        old_rect = Some(old_rect.map_or(r, |o| o.union(r)));
    }
    let old_rect = old_rect.unwrap();
    let obj = page.objects().get(c.indices[0]).unwrap();
    let old_fill = obj.fill_color().ok();
    let old_font = obj.as_text_object().unwrap().font().name();
    drop(obj);
    drop(page);
    drop(doc);

    // Edición
    let doc = pdfium.load_pdf_from_byte_slice(bytes, None).unwrap();
    let mut page = doc.pages().get(c.page).unwrap();
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    o.set_ok = true;
    if edit == Edit::Control {
        // Control: reescribir cada objeto con su propio texto (sin espacio sintético final).
        // Marca los objetos como modificados y obliga a PDFium a regenerar el contenido.
        for (&i, t) in c.indices.iter().zip(&c.texts) {
            let mut obj = page.objects().get(i).unwrap();
            let t = t.trim_end();
            if !t.is_empty() {
                o.set_ok &= obj.as_text_object_mut().unwrap().set_text(t).is_ok();
            }
        }
    } else {
        // Edición: todo el texto de la línea en el primer objeto; el resto se elimina.
        let mut obj = page.objects().get(c.indices[0]).unwrap();
        o.set_ok = obj.as_text_object_mut().unwrap().set_text(new_text).is_ok();
        drop(obj);
        for &i in c.indices[1..].iter().rev() {
            o.set_ok &= page.objects_mut().remove_object_at_index(i).is_ok();
        }
    }
    if let Err(e) = page.regenerate_content() {
        o.error = Some(format!("GenerateContent: {e:?}"));
        return o;
    }
    drop(page);
    let saved = match doc.save_to_bytes() {
        Ok(b) => b,
        Err(e) => {
            o.error = Some(format!("guardar: {e:?}"));
            return o;
        }
    };
    drop(doc);

    // Recarga
    let doc = match pdfium.load_pdf_from_byte_slice(&saved, None) {
        Ok(d) => d,
        Err(e) => {
            o.error = Some(format!("recargar: {e:?}"));
            return o;
        }
    };
    let page = doc.pages().get(c.page).unwrap();
    let after = render(&page);
    let text_after = norm(&page.text().unwrap().all());
    // Objeto editado: el de texto igual al nuevo más cercano a la posición original.
    let mut best: Option<(f64, Rect, Option<PdfColor>, String)> = None;
    for obj in page.objects().iter() {
        let Some(t) = obj.as_text_object() else {
            continue;
        };
        let want = if edit == Edit::Control && c.indices.len() > 1 {
            norm(&c.texts[0])
        } else {
            norm(new_text)
        };
        if norm(&t.text()) != want {
            continue;
        }
        let r = geom.to_px(obj.bounds().unwrap());
        let d = (r.x0 - old_rect.x0).abs() + (r.y0 - old_rect.y0).abs();
        if best.as_ref().is_none_or(|b| d < b.0) {
            best = Some((d, r, obj.fill_color().ok(), t.font().name()));
        }
    }
    // En el control la línea conserva sus objetos: la zona es la original.
    let new_rect = if edit == Edit::Control {
        old_rect
    } else {
        best.as_ref().map_or(old_rect, |b| b.1)
    };
    let mask = old_rect.union(new_rect).grow(3.0);
    (o.ssim_out, o.px_out) = ssim_outside(&before, &after, mask);

    let (nn, on) = (norm(new_text), norm(c.text.trim_end()));
    o.extract_ok = best.is_some() && text_after.contains(&nn);
    if edit != Edit::Control && count(&text_before, &on) == 1 && !nn.contains(&on) {
        o.old_gone = Some(count(&text_after, &on) == 0);
    }
    o.attrs_ok = best.as_ref().is_some_and(|b| {
        b.3 == old_font && b.2.map(|c| c.to_hex()) == old_fill.map(|c| c.to_hex())
    });
    if let (Some(a), Some(b)) = (ink(&before, old_rect), ink(&after, new_rect)) {
        let d = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
        o.color_ok = Some(d < 40.0);
    }

    if let Some((dir, stem)) = diff_dir {
        if !o.pass_strict() {
            std::fs::create_dir_all(dir).unwrap();
            save_png(&dir.join(format!("{stem}-antes.png")), &before);
            save_png(&dir.join(format!("{stem}-despues.png")), &after);
            save_png(
                &dir.join(format!("{stem}-diferencia.png")),
                &diff_img(&before, &after, mask),
            );
        }
    }
    o
}

// ---------------------------------------------------------------- main

fn vendor_pdfium() -> PathBuf {
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("windows", "x86_64") => "win-x64",
        ("windows", "aarch64") => "win-arm64",
        ("macos", "aarch64") => "mac-arm64",
        _ => "mac-x64",
    };
    let sub = if platform.starts_with("win") {
        "bin"
    } else {
        "lib"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../vendor/pdfium")
        .join(platform)
        .join(sub)
}

fn producer_of(name: &str) -> String {
    let p = match name.rsplit_once('-').map_or("", |(_, b)| b) {
        "writer" => "LibreOffice Writer",
        "calc" => "LibreOffice Calc",
        "chrome" => "Chrome (Skia)",
        "wkhtml" => "wkhtmltopdf (Qt)",
        "pdflatex" => "pdfLaTeX",
        "xelatex" => "XeLaTeX",
        "lualatex" => "LuaLaTeX",
        "estandar" | "ttf" => "ReportLab",
        _ => "suite pdf.js",
    };
    p.to_string()
}

fn main() {
    let lib = pdfium_lib::default_library_dir()
        .filter(|d| pdfium_lib::library_path(d).exists())
        .unwrap_or_else(vendor_pdfium);
    let pdfium = pdfium_lib::bind(&lib).expect("PDFium");
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let diff_dir = here.join("target/s5-diferencias");
    let _ = std::fs::remove_dir_all(&diff_dir);

    let mut docs = Vec::new();
    for dir in [here.join("corpus"), here.join("../../corpus/pdfjs")] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            eprintln!(
                "aviso: falta {} (¿cargo xtask corpus fetch --set full?)",
                dir.display()
            );
            continue;
        };
        let mut paths: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "pdf"))
            .collect();
        paths.sort();
        for p in paths {
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            docs.push(Doc {
                producer: if dir.ends_with("corpus") {
                    producer_of(&name)
                } else {
                    "suite pdf.js".into()
                },
                name,
                bytes: std::fs::read(&p).unwrap(),
            });
        }
    }

    let mut md = String::new();
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    writeln!(md, "## Spike S5 · edición N1 con PDFium ({os})\n").unwrap();
    writeln!(
        md,
        "Render a {RENDER_W} px. Pasa si: `SetText` acepta el texto, SSIM fuera de la zona ≥ {SSIM_MIN}, \
         el texto nuevo se extrae, el antiguo desaparece, y se conservan fuente, color del objeto y color de la tinta.\n"
    )
    .unwrap();
    writeln!(
        md,
        "| Documento | Productor | Pág. | Texto original | Objetos | Variante | SetText | SSIM fuera | Píx. distintos fuera | Extrae nuevo | Antiguo fuera | Color tinta | Fuente y color | **Resultado** |"
    )
    .unwrap();
    writeln!(
        md,
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|"
    )
    .unwrap();

    // (variante) -> (casos, aprobados); y por productor solo para "errata".
    let mut totals: Vec<(Edit, usize, usize, usize)> = vec![
        (Edit::Control, 0, 0, 0),
        (Edit::Errata, 0, 0, 0),
        (Edit::Crece, 0, 0, 0),
    ];
    let mut by_prod: Vec<(String, usize, usize, usize)> = Vec::new();
    let mut sin_candidatos = Vec::new();
    let yn = |b: bool| if b { "sí" } else { "**no**" };
    let opt = |b: Option<bool>| match b {
        Some(true) => "sí",
        Some(false) => "**no**",
        None => "—",
    };

    for d in &docs {
        let cands = candidates(&pdfium, &d.bytes);
        if cands.is_empty() {
            sin_candidatos.push(d.name.clone());
            continue;
        }
        for (ci, c) in cands.iter().enumerate() {
            for edit in [Edit::Control, Edit::Errata, Edit::Crece] {
                let Some(new_text) = edited_text(&c.text, edit) else {
                    continue;
                };
                let stem = format!("{}-{}-{}", d.name, ci, edit.name());
                let o = run_case(
                    &pdfium,
                    &d.bytes,
                    c,
                    edit,
                    &new_text,
                    Some((&diff_dir, stem)),
                );
                let (pass, strict) = (o.pass(), o.pass_strict());
                for t in &mut totals {
                    if t.0 == edit {
                        t.1 += 1;
                        t.2 += usize::from(pass);
                        t.3 += usize::from(strict);
                    }
                }
                if edit == Edit::Errata {
                    match by_prod.iter_mut().find(|p| p.0 == d.producer) {
                        Some(p) => {
                            p.1 += 1;
                            p.2 += usize::from(pass);
                            p.3 += usize::from(strict);
                        }
                        None => by_prod.push((
                            d.producer.clone(),
                            1,
                            usize::from(pass),
                            usize::from(strict),
                        )),
                    }
                }
                let shown: String = c
                    .text
                    .trim()
                    .chars()
                    .take(28)
                    .collect::<String>()
                    .replace('|', "/");
                let result = match &o.error {
                    Some(e) => format!("**falla** ({e})"),
                    None if strict => "✅".into(),
                    None if pass => "⚠️ SSIM sí, estricto no".into(),
                    None => "❌".into(),
                };
                writeln!(
                    md,
                    "| {} | {} | {} | `{}` | {} | {} | {} | {:.4} | {} | {} | {} | {} | {} | {} |",
                    d.name,
                    d.producer,
                    c.page + 1,
                    shown,
                    c.indices.len(),
                    edit.name(),
                    yn(o.set_ok),
                    o.ssim_out,
                    o.px_out,
                    yn(o.extract_ok),
                    opt(o.old_gone),
                    opt(o.color_ok),
                    yn(o.attrs_ok),
                    result
                )
                .unwrap();
                print!(".");
                std::io::stdout().flush().ok();
            }
        }
    }
    println!();

    writeln!(md, "\n### Resumen\n").unwrap();
    let pct = |ok: usize, n: usize| {
        if n == 0 {
            0.0
        } else {
            100.0 * ok as f64 / n as f64
        }
    };
    writeln!(
        md,
        "| Variante | Casos | Aprueban (SSIM ≥ {SSIM_MIN}) | Aprueban (estricto: ≤ {PX_TOL} píx. fuera) |"
    )
    .unwrap();
    writeln!(md, "|---|---|---|---|").unwrap();
    for (e, n, ok, st) in &totals {
        writeln!(
            md,
            "| {} | {n} | {ok} ({:.0} %) | {st} ({:.0} %) |",
            e.name(),
            pct(*ok, *n),
            pct(*st, *n)
        )
        .unwrap();
    }
    writeln!(
        md,
        "\n**Errata por productor**\n\n| Productor | Casos | Aprueban (SSIM) | Aprueban (estricto) |\n|---|---|---|---|"
    )
    .unwrap();
    for (p, n, ok, st) in &by_prod {
        writeln!(md, "| {p} | {n} | {ok} | {st} |").unwrap();
    }
    writeln!(
        md,
        "\nSin objetos de texto aptos: {}.",
        if sin_candidatos.is_empty() {
            "ninguno".to_string()
        } else {
            sin_candidatos.join(", ")
        }
    )
    .unwrap();

    println!("{md}");
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path) {
            let _ = f.write_all(md.as_bytes());
        }
    }
}
