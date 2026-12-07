"""Muestreo de la vista previa de un fondo con Pillow, con caché en disco."""

from __future__ import annotations

import json
from pathlib import Path

from PIL import Image, UnidentifiedImageError

from wallpaper_temas.color import luminancia
from wallpaper_temas.paleta import Muestra, Paleta, calcular_paleta
from wallpaper_temas.tema import Tema
from wallpaper_temas.we import Fondo, Rgb

VERSION_CACHE = 1


def muestrear(ruta: Path, colores: int = 16) -> Muestra | None:
    try:
        with Image.open(ruta) as imagen:
            imagen.seek(0)  # primer fotograma de los gif
            rgb = imagen.convert("RGB")
    except (OSError, UnidentifiedImageError, EOFError):
        return None
    rgb.thumbnail((160, 160))
    reducida = rgb.quantize(
        colors=colores, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE
    )
    paleta = reducida.getpalette() or []
    cuentas = reducida.getcolors(maxcolors=256) or []
    total = sum(n for n, _ in cuentas) or 1
    lista: list[tuple[float, Rgb]] = []
    for n, indice in sorted(cuentas, reverse=True):
        if not isinstance(indice, int):
            continue
        r, g, b = paleta[indice * 3 : indice * 3 + 3]
        lista.append((n / total, Rgb(r, g, b)))
    media = sum(p * luminancia(c) for p, c in lista)
    return Muestra(tuple(lista), media)


def _a_json(m: Muestra) -> dict[str, object]:
    return {
        "v": VERSION_CACHE,
        "colores": [[p, c.hex] for p, c in m.colores],
        "luminancia": m.luminancia_media,
    }


def _desde_json(datos: object) -> Muestra | None:
    if not isinstance(datos, dict) or datos.get("v") != VERSION_CACHE:
        return None
    try:
        colores = tuple((float(p), Rgb.desde_hex(str(c))) for p, c in datos["colores"])
        return Muestra(colores, float(datos["luminancia"]))
    except (KeyError, TypeError, ValueError):
        return None


def muestra_de(fondo: Fondo, cache: Path) -> Muestra | None:
    if fondo.vista_previa is None or not fondo.vista_previa.is_file():
        return None
    marca = int(fondo.vista_previa.stat().st_mtime)
    archivo = cache / "muestras" / f"{fondo.id}-{marca}.json"
    try:
        guardada = _desde_json(json.loads(archivo.read_text(encoding="utf-8")))
        if guardada is not None:
            return guardada
    except (OSError, json.JSONDecodeError):
        pass
    muestra = muestrear(fondo.vista_previa)
    if muestra is not None:
        archivo.parent.mkdir(parents=True, exist_ok=True)
        archivo.write_text(json.dumps(_a_json(muestra)), encoding="utf-8")
    return muestra


def paleta_para(fondo: Fondo, tema: Tema, cache: Path) -> Paleta:
    return calcular_paleta(fondo, tema, muestra_de(fondo, cache))
