import sys
from reportlab.lib.pagesizes import letter
from reportlab.pdfgen import canvas
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
out = sys.argv[1]
# 1) fuentes estándar no incrustadas (Helvetica/Times), típico de facturas generadas por sistemas
c = canvas.Canvas(f"{out}/reportlab-estandar.pdf", pagesize=letter, invariant=1)
c.setFont("Helvetica-Bold", 16); c.drawString(72, 720, "Recibo de pago 000981")
c.setFont("Helvetica", 11)
for i, l in enumerate(["Recibimos de: Juan Carlos Herrera", "La cantidad de: Q 2,350.00",
                       "Concepto: Mensualidad de noviembre", "Forma de pago: Transferencia"]):
    c.drawString(72, 690 - i * 18, l)
c.setFillColorRGB(0.17, 0.37, 0.38); c.setFont("Times-Roman", 12)
c.drawString(72, 590, "Firma y sello de la institución")
c.save()
# 2) TrueType incrustada con subconjunto
pdfmetrics.registerFont(TTFont("LibSans", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"))
pdfmetrics.registerFont(TTFont("LibSerif", "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf"))
c = canvas.Canvas(f"{out}/reportlab-ttf.pdf", pagesize=letter, invariant=1)
c.setFont("LibSerif", 18); c.drawString(72, 720, "Constancia de participación")
c.setFont("LibSans", 12)
c.drawString(72, 680, "Se hace constar que Lucía Fernández asistió al taller")
c.drawString(72, 662, "de encuadernación artesanal los días 3, 4 y 5 de octubre.")
c.setFillColorRGB(0.6, 0.1, 0.1); c.drawString(72, 630, "Duración total: doce horas.")
c.save()
