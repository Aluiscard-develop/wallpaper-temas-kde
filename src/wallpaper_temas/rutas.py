"""Rutas por defecto (XDG). Todas se pueden sobrescribir con variables de entorno para pruebas."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path


def _xdg(variable: str, por_defecto: str) -> Path:
    valor = os.environ.get(variable)
    return Path(valor) if valor else Path.home() / por_defecto


@dataclass(frozen=True)
class Rutas:
    steam: Path
    config: Path
    estado: Path
    cache: Path
    datos: Path

    @property
    def wallpaper_engine(self) -> Path:
        return self.steam / "steamapps" / "common" / "wallpaper_engine"

    @property
    def config_we(self) -> Path:
        return self.wallpaper_engine / "config.json"

    @property
    def workshop(self) -> Path:
        return self.steam / "steamapps" / "workshop" / "content" / "431960"

    @property
    def temas(self) -> Path:
        return self.config / "temas"

    @property
    def esquemas_color(self) -> Path:
        return self.datos.parent / "color-schemes"

    @property
    def konsole(self) -> Path:
        return self.datos.parent / "konsole"

    @classmethod
    def por_defecto(cls) -> Rutas:
        datos = _xdg("XDG_DATA_HOME", ".local/share")
        return cls(
            steam=Path(os.environ.get("WT_STEAM", str(datos / "Steam"))),
            config=_xdg("XDG_CONFIG_HOME", ".config") / "wallpaper-temas",
            estado=_xdg("XDG_STATE_HOME", ".local/state") / "wallpaper-temas",
            cache=_xdg("XDG_CACHE_HOME", ".cache") / "wallpaper-temas",
            datos=datos / "wallpaper-temas",
        )
