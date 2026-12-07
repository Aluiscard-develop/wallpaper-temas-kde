"""Integración opcional con Open-LLM-VTuber: el escenario usa la vista previa del fondo actual.

Open-LLM-VTuber sirve `backgrounds/` en `/bg/` y su frontend deja elegir el fondo por nombre.
Se escribe siempre el mismo archivo (`wallpaper-temas.jpg`) para que, elegido una vez, siga al
escritorio. También se deja la paleta en `wallpaper-temas.json` para quien quiera usarla.
"""

from __future__ import annotations

import json
from pathlib import Path

from PIL import Image, UnidentifiedImageError

from wallpaper_temas.paleta import Paleta
from wallpaper_temas.tema import Tema
from wallpaper_temas.we import Fondo

ARCHIVO_FONDO = "wallpaper-temas.jpg"
ARCHIVO_PALETA = "wallpaper-temas.json"


def exportar_fondo(vista_previa: Path, destino: Path, ancho_max: int = 1920) -> bool:
    try:
        with Image.open(vista_previa) as imagen:
            imagen.seek(0)
            rgb = imagen.convert("RGB")
    except (OSError, UnidentifiedImageError, EOFError):
        return False
    rgb.thumbnail((ancho_max, ancho_max))
    destino.parent.mkdir(parents=True, exist_ok=True)
    temporal = destino.with_name(f".{destino.name}.tmp")
    rgb.save(temporal, "JPEG", quality=90)
    temporal.replace(destino)
    return True


class VtuberAplicador:
    nombre = "vtuber"

    def __init__(self, cache: Path) -> None:
        self._cache = cache

    def respaldar(self) -> dict[str, str]:
        return {}

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None:
        if tema.vtuber is None or not tema.vtuber.fondo_auto:
            return
        carpeta = tema.vtuber.carpeta / "backgrounds"
        if not carpeta.is_dir() or fondo.vista_previa is None:
            return
        exportar_fondo(fondo.vista_previa, carpeta / ARCHIVO_FONDO)
        datos = {"fondo": fondo.id, "titulo": fondo.titulo, "paleta": paleta.a_dict()}
        (carpeta / ARCHIVO_PALETA).write_text(json.dumps(datos, ensure_ascii=False), "utf-8")

    def restaurar(self, respaldo: dict[str, str]) -> None:
        return
