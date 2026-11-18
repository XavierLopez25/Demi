//! Depuración: lista los objetos de texto de una página antes y después de editar uno.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use demi_engine::pdfium_lib;
use demi_engine::pdfium_render::prelude::*;

fn dump(doc: &PdfDocument, p: i32, tag: &str) {
    let page = doc.pages().get(p).unwrap();
    for (i, o) in page.objects().iter().enumerate() {
        if let Some(t) = o.as_text_object() {
            let b = o.bounds().unwrap();
            println!(
                "{tag} #{i:3} {:>6.1},{:>6.1} font={} [{}]",
                b.left().value,
                b.bottom().value,
                t.font().name(),
                t.text()
            );
        } else {
            println!("{tag} #{i:3} {:?}", o.object_type());
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (path, p, idx, new) = (
        &a[1],
        a[2].parse::<i32>().unwrap(),
        a[3].parse::<usize>().unwrap(),
        &a[4],
    );
    let pdfium = pdfium_lib::bind(&pdfium_lib::default_library_dir().unwrap()).unwrap();
    let bytes = std::fs::read(path).unwrap();
    let doc = pdfium.load_pdf_from_byte_slice(&bytes, None).unwrap();
    dump(&doc, p, "antes  ");
    let mut page = doc.pages().get(p).unwrap();
    page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
    {
        let mut o = page.objects().get(idx).unwrap();
        println!(
            "SetText -> {:?}",
            o.as_text_object_mut().unwrap().set_text(new)
        );
    }
    page.regenerate_content().unwrap();
    drop(page);
    let saved = doc.save_to_bytes().unwrap();
    std::fs::write("/tmp/s5-debug.pdf", &saved).unwrap();
    let doc2 = pdfium.load_pdf_from_byte_slice(&saved, None).unwrap();
    dump(&doc2, p, "después");
}
