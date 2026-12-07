from __future__ import annotations

import json
from collections.abc import Sequence
from pathlib import Path

import pytest
from PIL import Image

from wallpaper_temas.imagen import muestra_de, muestrear, paleta_para
from wallpaper_temas.paleta import construir_paleta
from wallpaper_temas.tema import interpretar_tema
from wallpaper_temas.vtuber import ARCHIVO_FONDO, ARCHIVO_PALETA, VtuberAplicador
from wallpaper_temas.we import Fondo, Rgb


def _imagen(ruta: Path) -> Path:
    imagen = Image.new("RGB", (100, 100), (15, 15, 20))
    imagen.paste((220, 40, 60), (0, 0, 100, 30))  # franja roja (30 %)
    imagen.save(ruta)
    return ruta


def _gif(ruta: Path) -> Path:
    marcos = [Image.new("RGB", (40, 40), c) for c in ((30, 160, 220), (250, 250, 0))]
    marcos[0].save(ruta, save_all=True, append_images=marcos[1:], duration=100, loop=0)
    return ruta


def _fondo(previa: Path | None) -> Fondo:
    return Fondo("42", "Prueba", "scene", Path("/x/42"), "scene.json", previa, None)


def test_muestrear_jpg(tmp_path: Path) -> None:
    muestra = muestrear(_imagen(tmp_path / "p.png"))
    assert muestra is not None
    proporcion, color = muestra.colores[0]
    assert 0.65 <= proporcion <= 0.75 and color.r < 40
    assert any(c.r > 180 and c.g < 80 for _, c in muestra.colores)
    assert abs(sum(p for p, _ in muestra.colores) - 1) < 1e-9


def test_muestrear_gif_usa_el_primer_fotograma(tmp_path: Path) -> None:
    muestra = muestrear(_gif(tmp_path / "p.gif"))
    assert muestra is not None
    assert muestra.colores[0][1].b > 180


def test_muestrear_archivo_roto(tmp_path: Path) -> None:
    (tmp_path / "roto.jpg").write_bytes(b"no soy una imagen")
    assert muestrear(tmp_path / "roto.jpg") is None


def test_cache_de_muestras(tmp_path: Path) -> None:
    fondo = _fondo(_imagen(tmp_path / "p.png"))
    primera = muestra_de(fondo, tmp_path / "cache")
    assert len(list((tmp_path / "cache" / "muestras").glob("42-*.json"))) == 1
    assert muestra_de(fondo, tmp_path / "cache") == primera


def test_paleta_para_toma_el_rojo(tmp_path: Path) -> None:
    tema = interpretar_tema({"nombre": "a", "playlist": "p"})
    paleta = paleta_para(_fondo(_imagen(tmp_path / "p.png")), tema, tmp_path / "c")
    assert paleta.origen == "imagen"
    assert paleta.acento.r > paleta.acento.g
    assert paleta_para(_fondo(None), tema, tmp_path / "c").origen == "defecto"


def test_vtuber_exporta_fondo_y_paleta(tmp_path: Path) -> None:
    (tmp_path / "vt" / "backgrounds").mkdir(parents=True)
    tema = interpretar_tema(
        {"nombre": "a", "playlist": "p", "vtuber": {"carpeta": str(tmp_path / "vt")}}
    )
    paleta = construir_paleta("oscuro", Rgb(200, 0, 0), "prueba")
    VtuberAplicador(tmp_path).aplicar(_fondo(_gif(tmp_path / "p.gif")), paleta, tema)
    destino = tmp_path / "vt" / "backgrounds"
    with Image.open(destino / ARCHIVO_FONDO) as imagen:
        assert imagen.format == "JPEG"
    assert json.loads((destino / ARCHIVO_PALETA).read_text("utf-8"))["fondo"] == "42"
    assert sorted(p.name for p in destino.iterdir()) == [ARCHIVO_FONDO, ARCHIVO_PALETA]


def test_vtuber_sin_configurar_no_hace_nada(tmp_path: Path) -> None:
    tema = interpretar_tema({"nombre": "a", "playlist": "p"})
    paleta = construir_paleta("oscuro", Rgb(200, 0, 0), "prueba")
    VtuberAplicador(tmp_path).aplicar(_fondo(_gif(tmp_path / "p.gif")), paleta, tema)
    sin_carpeta = interpretar_tema(
        {"nombre": "a", "playlist": "p", "vtuber": {"carpeta": str(tmp_path / "no")}}
    )
    VtuberAplicador(tmp_path).aplicar(_fondo(_gif(tmp_path / "q.gif")), paleta, sin_carpeta)
    assert not (tmp_path / "no").exists()


def test_vtuber_usa_un_fotograma_si_es_video(tmp_path: Path) -> None:
    (tmp_path / "vt" / "backgrounds").mkdir(parents=True)
    tema = interpretar_tema(
        {"nombre": "a", "playlist": "p", "vtuber": {"carpeta": str(tmp_path / "vt")}}
    )
    llamadas: list[list[str]] = []

    def ffmpeg_falso(args: Sequence[str], timeout: float = 15) -> str:
        llamadas.append(list(args))
        Image.new("RGB", (1920, 1080), (1, 2, 3)).save(args[-1], "JPEG")
        return ""

    video = Fondo("9", "V", "video", tmp_path / "9", "v.mp4", _gif(tmp_path / "p.gif"), None)
    paleta = construir_paleta("oscuro", Rgb(200, 0, 0), "prueba")
    VtuberAplicador(tmp_path, ffmpeg_falso).aplicar(video, paleta, tema)
    if not llamadas:
        pytest.skip("ffmpeg no está instalado")
    assert llamadas[0][0] == "ffmpeg" and str(tmp_path / "9" / "v.mp4") in llamadas[0]
    with Image.open(tmp_path / "vt" / "backgrounds" / ARCHIVO_FONDO) as imagen:
        assert imagen.size == (1920, 1080)
