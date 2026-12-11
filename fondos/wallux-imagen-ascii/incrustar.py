#!/usr/bin/env python3
"""Mete una imagen dentro de index.html (como data:) para que el fondo no
dependa de cargar archivos por file://.

Uso: python3 incrustar.py mi-imagen.jpg   (desde la carpeta del fondo)
Conviene una imagen de hasta ~1920 px de ancho: se ve como ASCII igual.
"""
import base64
import mimetypes
import pathlib
import re
import sys

if len(sys.argv) != 2:
    sys.exit("uso: python3 incrustar.py <imagen>")
imagen = pathlib.Path(sys.argv[1])
tipo = mimetypes.guess_type(imagen.name)[0] or "image/png"
datos = base64.b64encode(imagen.read_bytes()).decode()
html = pathlib.Path(__file__).with_name("index.html")
texto = html.read_text(encoding="utf-8")
nuevo, n = re.subn(r'const IMAGEN_INCRUSTADA = "[^"]*";',
                   f'const IMAGEN_INCRUSTADA = "data:{tipo};base64,{datos}";', texto, count=1)
if n != 1:
    sys.exit("no encontré IMAGEN_INCRUSTADA en index.html")
html.write_text(nuevo, encoding="utf-8")
print(f"listo: {imagen.name} incrustada ({len(datos) // 1024} KB)")
