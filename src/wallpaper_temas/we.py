"""Lectura (solo lectura) de los datos de Wallpaper Engine: playlists y proyectos de fondo.

La lógica de interpretación es pura (recibe dicts/strings); `leer_*` hacen la E/S mínima.
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from typing import Literal

from wallpaper_temas.errores import ErrorDeUsuario

TipoFondo = Literal["scene", "video", "web"]
TIPOS: tuple[TipoFondo, ...] = ("scene", "video", "web")

OrdenPlaylist = Literal["aleatorio", "secuencial"]


@dataclass(frozen=True)
class Rgb:
    r: int
    g: int
    b: int

    def __post_init__(self) -> None:
        for canal in (self.r, self.g, self.b):
            if not 0 <= canal <= 255:
                raise ValueError(f"canal fuera de rango: {canal}")

    @property
    def hex(self) -> str:
        return f"#{self.r:02x}{self.g:02x}{self.b:02x}"

    @property
    def kde(self) -> str:
        return f"{self.r},{self.g},{self.b}"

    @classmethod
    def desde_hex(cls, texto: str) -> Rgb:
        limpio = texto.strip().lstrip("#")
        if len(limpio) != 6:
            raise ValueError(f"color hexadecimal no válido: {texto!r}")
        try:
            return cls(int(limpio[0:2], 16), int(limpio[2:4], 16), int(limpio[4:6], 16))
        except ValueError as error:
            raise ValueError(f"color hexadecimal no válido: {texto!r}") from error


@dataclass(frozen=True)
class Fondo:
    id: str
    titulo: str
    tipo: TipoFondo
    carpeta: Path
    archivo: str
    vista_previa: Path | None
    color_esquema: Rgb | None

    @property
    def ruta_archivo(self) -> Path:
        return self.carpeta / self.archivo


@dataclass(frozen=True)
class AjustesPlaylist:
    intervalo_min: int = 30
    orden: OrdenPlaylist = "aleatorio"
    modo: str = "timer"


@dataclass(frozen=True)
class Playlist:
    nombre: str
    carpetas: tuple[Path, ...]
    ajustes: AjustesPlaylist = field(default_factory=AjustesPlaylist)


def ruta_de_wallpaper_engine(item: str) -> Path:
    """Convierte una ruta guardada por WE bajo Proton (`Z:/home/...`) a ruta de Linux."""
    texto = item.replace("\\", "/")
    if texto.startswith("file:"):
        texto = texto.removeprefix("file:").lstrip("/")
        texto = "/" + texto
    elif len(texto) >= 2 and texto[1] == ":":
        unidad = texto[0].upper()
        if unidad != "Z":
            raise ValueError(f"unidad {unidad}: no se puede traducir a una ruta de Linux")
        texto = texto[2:]
    return Path(PurePosixPath(texto))


def color_de_wallpaper_engine(valor: str) -> Rgb | None:
    """`schemecolor` viene como «r g b» en 0–1. Devuelve None si no se entiende."""
    partes = valor.split()
    if len(partes) != 3:
        return None
    try:
        canales = [round(float(p) * 255) for p in partes]
    except ValueError:
        return None
    if not all(0 <= c <= 255 for c in canales):
        return None
    return Rgb(canales[0], canales[1], canales[2])


def interpretar_proyecto(carpeta: Path, datos: object) -> Fondo | None:
    """Construye un Fondo desde el contenido de project.json; None si no es utilizable."""
    if not isinstance(datos, dict):
        return None
    tipo = str(datos.get("type", "")).lower()
    archivo = datos.get("file")
    if tipo not in TIPOS or not isinstance(archivo, str) or not archivo:
        return None
    titulo = datos.get("title")
    preview = datos.get("preview")
    color: Rgb | None = None
    general = datos.get("general")
    if isinstance(general, dict):
        propiedades = general.get("properties")
        if isinstance(propiedades, dict):
            esquema = propiedades.get("schemecolor")
            if isinstance(esquema, dict) and isinstance(esquema.get("value"), str):
                color = color_de_wallpaper_engine(esquema["value"])
    return Fondo(
        id=carpeta.name,
        titulo=titulo if isinstance(titulo, str) and titulo else carpeta.name,
        tipo=tipo,
        carpeta=carpeta,
        archivo=archivo,
        vista_previa=carpeta / preview if isinstance(preview, str) and preview else None,
        color_esquema=color,
    )


def _ajustes(datos: object) -> AjustesPlaylist:
    if not isinstance(datos, dict):
        return AjustesPlaylist()
    retraso = datos.get("delay")
    intervalo = retraso if isinstance(retraso, int) and retraso > 0 else 30
    orden: OrdenPlaylist = "aleatorio" if datos.get("order") == "random" else "secuencial"
    modo = datos.get("mode")
    return AjustesPlaylist(intervalo, orden, modo if isinstance(modo, str) else "timer")


def interpretar_config(datos: object) -> list[Playlist]:
    """Extrae las playlists de todos los usuarios de WE en config.json, sin duplicar nombres."""
    if not isinstance(datos, dict):
        raise ErrorDeUsuario("config.json de Wallpaper Engine no tiene el formato esperado")
    playlists: dict[str, Playlist] = {}
    for usuario in datos.values():
        if not isinstance(usuario, dict):
            continue
        general = usuario.get("general")
        if not isinstance(general, dict):
            continue
        for crudo in general.get("playlists") or []:
            if not isinstance(crudo, dict) or not isinstance(crudo.get("name"), str):
                continue
            carpetas: list[Path] = []
            for item in crudo.get("items") or []:
                if not isinstance(item, str):
                    continue
                try:
                    carpeta = ruta_de_wallpaper_engine(item).parent
                except ValueError:
                    continue
                if carpeta not in carpetas:
                    carpetas.append(carpeta)
            nombre = crudo["name"]
            playlists.setdefault(
                nombre, Playlist(nombre, tuple(carpetas), _ajustes(crudo.get("settings")))
            )
    return list(playlists.values())


def leer_playlists(config_we: Path) -> list[Playlist]:
    if not config_we.is_file():
        raise ErrorDeUsuario(
            f"no encuentro {config_we}. ¿Está instalado Wallpaper Engine en Steam? "
            "Puedes indicar otra carpeta de Steam con la variable WT_STEAM."
        )
    try:
        datos = json.loads(config_we.read_text(encoding="utf-8-sig"))
    except json.JSONDecodeError as error:
        raise ErrorDeUsuario(f"{config_we} no es JSON válido: {error}") from error
    return interpretar_config(datos)


def leer_fondo(carpeta: Path) -> Fondo | None:
    proyecto = carpeta / "project.json"
    try:
        datos = json.loads(proyecto.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError):
        return None
    return interpretar_proyecto(carpeta, datos)


def buscar_playlist(playlists: list[Playlist], nombre: str) -> Playlist:
    for playlist in playlists:
        if playlist.nombre == nombre:
            return playlist
    disponibles = ", ".join(p.nombre for p in playlists) or "ninguna"
    raise ErrorDeUsuario(f"no existe la playlist «{nombre}» (disponibles: {disponibles})")


def fondos_de(playlist: Playlist) -> tuple[list[Fondo], list[Path]]:
    """Fondos utilizables de la playlist y carpetas que faltan o no se entienden."""
    fondos: list[Fondo] = []
    faltan: list[Path] = []
    for carpeta in playlist.carpetas:
        fondo = leer_fondo(carpeta)
        if fondo is None:
            faltan.append(carpeta)
        else:
            fondos.append(fondo)
    return fondos, faltan
