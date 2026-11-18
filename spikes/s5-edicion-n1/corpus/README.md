# Corpus de edición de S5

PDFs de una o dos páginas con contenido propio (sin datos reales; dominio público, CC0), generados con productores habituales para probar la edición de texto existente:

| Archivo | Productor | Fuentes |
|---|---|---|
| `carta-writer.pdf` | LibreOffice Writer (desde .docx) | TrueType WinAnsi incrustadas (subconjunto) |
| `factura-writer.pdf` | LibreOffice Writer/Web (desde HTML) | TrueType WinAnsi y Type 1 |
| `notas-calc.pdf` | LibreOffice Calc (desde CSV) | TrueType WinAnsi |
| `factura-chrome.pdf`, `curriculum-chrome.pdf` | Chrome headless (Skia) | CID TrueType |
| `curriculum-wkhtml.pdf` | wkhtmltopdf (Qt) | CID TrueType sin subconjunto |
| `articulo-pdflatex.pdf`, `articulo-lualatex.pdf` | pdfLaTeX / LuaLaTeX (Latin Modern, T1) | Type 1 |
| `informe-xelatex.pdf` | XeLaTeX (DejaVu) | CID TrueType |
| `reportlab-estandar.pdf` | ReportLab | Helvetica/Times **no incrustadas** |
| `reportlab-ttf.pdf` | ReportLab | TrueType incrustada (subconjunto) |

Las fuentes de cada documento están en `fuentes/`; `fuentes/generar.sh` los regenera (necesita LibreOffice, pandoc, Chrome, wkhtmltopdf, TeX Live y ReportLab). Los PDFs se versionan porque el resultado depende de la versión de cada productor.

Falta un productor importante: **Microsoft Word**. Antes de T4.7 conviene sumar PDFs exportados desde Word (y escaneos con OCR) aportados a mano.
