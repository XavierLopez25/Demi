#!/usr/bin/env bash
# Regenera el corpus de edición de S5 (los PDFs se versionan: la salida depende de la versión de cada productor).
set -euo pipefail
cd "$(dirname "$0")"; OUT=..; T=$(mktemp -d)
pandoc carta.md -o "$T/carta-writer.docx"
soffice --headless --convert-to pdf --outdir "$T" "$T/carta-writer.docx" >/dev/null
soffice --headless --convert-to pdf --outdir "$T" notas.csv >/dev/null && mv "$T/notas.pdf" "$T/notas-calc.pdf"
cp factura.html "$T/factura-writer.html" && soffice --headless --convert-to pdf:writer_web_pdf_Export --outdir "$T" "$T/factura-writer.html" >/dev/null
google-chrome --headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf="$T/factura-chrome.pdf" "file://$PWD/factura.html" 2>/dev/null
google-chrome --headless --no-sandbox --disable-gpu --no-pdf-header-footer --print-to-pdf="$T/curriculum-chrome.pdf" "file://$PWD/curriculum.html" 2>/dev/null
wkhtmltopdf -q curriculum.html "$T/curriculum-wkhtml.pdf" || true
(cd "$T" && cp "$OLDPWD/articulo.tex" . && pdflatex -interaction=batchmode articulo.tex >/dev/null && mv articulo.pdf articulo-pdflatex.pdf)
(cd "$T" && cp "$OLDPWD/informe-xe.tex" . && xelatex -interaction=batchmode informe-xe.tex >/dev/null && mv informe-xe.pdf informe-xelatex.pdf)
(cd "$T" && cp "$OLDPWD/articulo.tex" articulo-lua.tex && lualatex -interaction=batchmode articulo-lua.tex >/dev/null && mv articulo-lua.pdf articulo-lualatex.pdf)
python3 reportlab_gen.py "$T"
for f in carta-writer notas-calc factura-writer factura-chrome curriculum-chrome curriculum-wkhtml articulo-pdflatex informe-xelatex articulo-lualatex reportlab-estandar reportlab-ttf; do
  [ -f "$T/$f.pdf" ] && cp "$T/$f.pdf" "$OUT/$f.pdf"
done
rm -rf "$T"
