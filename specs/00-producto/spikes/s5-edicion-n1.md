# Spike S5 · Edición N1 con PDFium — informe

> **Tarea:** `tasks.md` S5 · **Decisiones afectadas:** `design.md` §7.2 (algoritmo N1, vías A y B), T4.7 · **Estado:** abierto — resultados de Linux; faltan los de las 4 plataformas (workflow `Spike S5 · edición N1`)
> **Código:** `spikes/s5-edicion-n1/` (desechable) · **Corpus de edición:** `spikes/s5-edicion-n1/corpus/`

## Pregunta

¿Se puede cambiar texto existente conservando su fuente con la **vía A** (`FPDFText_SetText` + `FPDFPage_GenerateContent` de PDFium) sin alterar el resto de la página?

**Criterio de éxito:** ≥ 95 % de los casos con SSIM ≥ 0,999 fuera de la zona editada, colores correctos y texto extraíble (round-trip).
**Plan B:** priorizar la vía B (parche quirúrgico del content stream con `lopdf`) en T4.7.

## Qué se construyó

- **Corpus de edición** (11 PDFs propios, versionados): carta, factura, notas, currículum, artículo e informe generados con LibreOffice Writer y Calc, Chrome, wkhtmltopdf, pdfLaTeX, LuaLaTeX, XeLaTeX y ReportLab (fuentes TrueType, CID, Type 1 y estándar sin incrustar). Se suman los 35 PDFs de la suite de pdf.js del corpus general.
- **`s5-bench`** agrupa los objetos de texto en **líneas** (objetos consecutivos con la misma fuente, tamaño, color y línea base: Chrome y Qt emiten un objeto por glifo) y elige hasta 3 líneas por documento (primeras 3 páginas). En cada línea prueba tres variantes:
  - `control`: reescribe cada objeto con **su mismo texto**. No debería cambiar nada; obliga a PDFium a regenerar el contenido de la página.
  - `errata`: intercambia dos letras contiguas (mismo juego de glifos, mismo ancho).
  - `crece`: duplica una letra (el texto se alarga).
  
  Edición: todo el texto de la línea va al primer objeto y se eliminan los demás → `GenerateContent` → guardar → recargar → render a 1 240 px.
- **Comprobaciones:** SSIM medio de los bloques 8×8 que no tocan la zona; **píxeles distintos fuera de la zona** (criterio estricto: ≤ 20); el texto nuevo se extrae y el antiguo no; se conservan fuente y color del objeto; color medio de la tinta dentro de la zona. Las imágenes antes/después/diferencia de cada caso que falla se guardan (artefacto del workflow).
- **`s5-debug`**: lista los objetos de texto de una página antes y después de editar uno.

## Resultados (Linux x64, contenedor de desarrollo)

79 líneas de 34 documentos con texto apto (12 documentos sin texto editable: imágenes, Type 3, vacíos).

| Variante | Casos | Aprueban (SSIM ≥ 0,999) | Aprueban (estricto) |
|---|---|---|---|
| control (sin cambios) | 79 | 63 (80 %) | 59 (75 %) |
| errata | 79 | 63 (80 %) | 61 (77 %) |
| crece | 79 | 63 (80 %) | 61 (77 %) |

Solo los 11 documentos propios (los más parecidos a los del usuario), variante `errata`: **27 de 33 (82 %)** con el criterio estricto. Todos los de LibreOffice, Chrome, wkhtmltopdf, ReportLab y XeLaTeX pasan; los de pdfLaTeX y LuaLaTeX fallan en todas las líneas probadas.

### Resultados en las 4 plataformas

_Pendiente: se completa con el resumen del workflow `Spike S5 · edición N1` del PR._

## Hallazgos

1. **`GenerateContent` reescribe toda la página, y daña objetos que no se tocaron.** Basta con marcar un objeto como modificado (variante `control`, sin cambiar el texto) para que PDFium regenere el content stream completo:
   - **pdfLaTeX/LuaLaTeX:** desaparecen las viñetas de las listas (el objeto `•` queda vacío) en cualquier edición de la página.
   - **`mixedfonts.pdf`:** una línea vecina en Times se recoloca: se pierde el espaciado de caracteres o palabras (`Tc`/`Tw`/ajustes de `TJ`).
   - **`cid_cff.pdf`:** el texto azul pasa a negro (se pierde el espacio de color).
   
   Es el fallo más grave: corrompe en silencio contenido que el usuario no editó. El SSIM medio de la página no lo detecta bien (las viñetas perdidas dan 0,9998, por encima del umbral); hace falta el criterio estricto por píxeles.
2. **Los espacios son ajustes de posición, no glifos.** LaTeX separa palabras con desplazamientos de `TJ`, y su fuente T1 no tiene un glifo de espacio en ese código: `SetText("negrita ")` dibuja una `ß`. Toda línea con espacios de un PDF de LaTeX falla.
3. **El texto puede dejar de ser extraíble.** En `highlight_popup.pdf` el objeto editado se extrae vacío tras recargar: los códigos nuevos no tienen entrada en `ToUnicode`. Rompe la búsqueda y la accesibilidad.
4. **Escrituras complejas y mapeos rotos, fuera del alcance de N1:** árabe (`ArabicCIDTrueType.pdf`, requiere shaping), vertical japonés (`vertical.pdf`) y `complex_ttf_font.pdf` (su `ToUnicode` no corresponde a los glifos). Coincide con lo que `Editability` ya marca como no editable en N1.
5. **Donde el productor es "limpio", la vía A funciona:** LibreOffice, Chrome, wkhtmltopdf, ReportLab y XeLaTeX pasan todos los casos, incluso uniendo una línea de 16 objetos de un glifo en uno solo.
6. **La unidad de edición es la línea, no el objeto de texto:** Chrome y Qt producen un objeto por glifo, así que el modelo `TextRun`/`TextLine` de `design.md` §7.1 es necesario desde el MVP.

## Decisión

**No se cumple el criterio (77–82 % frente a 95 %) → se aplica el plan B: la vía B (parche quirúrgico con `lopdf`) es la vía principal de N1 en T4.7.** La vía B solo reescribe los operadores `Tj`/`TJ` afectados, conserva los ajustes de `TJ` como espacios y no toca el resto del content stream, que es justo lo que rompe la vía A.

La vía A queda como **respaldo verificado**, porque funciona en la mayoría de los productores habituales:
- Antes de ofrecerla en una página, hacer el `control` (regenerar sin cambios) y comparar píxel a píxel con el original. Si cambia algo, la vía A no está disponible en esa página.
- Validar cada edición con el **criterio estricto** (píxeles distintos fuera de la zona, no solo SSIM medio), extracción del texto nuevo y ausencia del antiguo. Si falla, ofrecer N0.
- No usarla nunca si la línea tiene espacios y la fuente no tiene un glifo de espacio mapeado.

Cambios para `design.md` §7.2 y T4.7:
- Validación: SSIM ≥ 0,999 **y** ≤ 20 píxeles distintos fuera de la zona (a 1 240 px de ancho).
- El corpus de edición de T4.7 parte de `spikes/s5-edicion-n1/corpus/` y debe sumar PDFs exportados desde **Microsoft Word** y escaneos con OCR, que faltan aquí.
