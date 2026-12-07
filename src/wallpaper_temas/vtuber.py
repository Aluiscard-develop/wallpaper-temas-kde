"""Integración opcional con Open-LLM-VTuber: el escenario usa la vista previa del fondo actual.

Open-LLM-VTuber sirve `backgrounds/` en `/bg/` y su frontend deja elegir el fondo por nombre.
Se escribe siempre el mismo archivo (`wallpaper-temas.jpg`) para que, elegido una vez, siga al
escritorio. También se deja la paleta en `wallpaper-temas.json` para quien quiera usarla.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path

from PIL import Image, UnidentifiedImageError

from wallpaper_temas.errores import ErrorDeSistema
from wallpaper_temas.paleta import Paleta
from wallpaper_temas.sistema import Ejecutor, ejecutar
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


def fotograma_de_video(video: Path, destino: Path, ejecutor: Ejecutor) -> bool:
    """Las vistas previas del Workshop suelen medir 200–256 px; un fotograma del vídeo no."""
    if shutil.which("ffmpeg") is None:
        return False
    destino.parent.mkdir(parents=True, exist_ok=True)
    temporal = destino.with_name(f".{destino.name}.tmp.jpg")
    try:
        ejecutor(
            [
                "ffmpeg", "-y", "-loglevel", "error", "-ss", "2", "-i", str(video),
                "-frames:v", "1", "-vf", "scale='min(1920,iw)':-2", "-q:v", "3", str(temporal),
            ],
            timeout=30,
        )  # fmt: skip
    except ErrorDeSistema:
        temporal.unlink(missing_ok=True)
        return False
    if not temporal.is_file():
        return False
    temporal.replace(destino)
    return True


class VtuberAplicador:
    nombre = "vtuber"

    def __init__(self, cache: Path, ejecutor: Ejecutor = ejecutar) -> None:
        self._cache = cache
        self._ejecutar = ejecutor

    def respaldar(self) -> dict[str, str]:
        return {}

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None:
        if tema.vtuber is None or not tema.vtuber.fondo_auto:
            return
        carpeta = tema.vtuber.carpeta / "backgrounds"
        if not carpeta.is_dir():
            return
        destino = carpeta / ARCHIVO_FONDO
        video = fondo.tipo == "video" and fotograma_de_video(
            fondo.ruta_archivo, destino, self._ejecutar
        )
        if not video and fondo.vista_previa is not None:
            exportar_fondo(fondo.vista_previa, destino)
        datos = {"fondo": fondo.id, "titulo": fondo.titulo, "paleta": paleta.a_dict()}
        (carpeta / ARCHIVO_PALETA).write_text(json.dumps(datos, ensure_ascii=False), "utf-8")

    def restaurar(self, respaldo: dict[str, str]) -> None:
        return
