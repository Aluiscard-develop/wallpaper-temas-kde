"""Aplicadores que tocan el escritorio: colores de Plasma y esquema de Konsole."""

from __future__ import annotations

from pathlib import Path

from wallpaper_temas.errores import ErrorDeSistema
from wallpaper_temas.esquema_kde import generar_colors, generar_konsole
from wallpaper_temas.paleta import Paleta
from wallpaper_temas.sistema import Ejecutor, ejecutar
from wallpaper_temas.tema import Tema
from wallpaper_temas.we import Fondo

NOMBRES = ("WallpaperTemasA", "WallpaperTemasB")
BASES = Path("/usr/share/color-schemes")


def esquema_actual(salida_lista: str) -> str | None:
    """Esquema marcado como actual en `plasma-apply-colorscheme --list-schemes`."""
    for linea in salida_lista.splitlines():
        limpia = linea.strip().removeprefix("*").strip()
        if "(" in limpia and limpia.endswith(")"):
            return limpia.split(" (", 1)[0].strip()
    return None


class ColoresPlasma:
    nombre = "plasma"

    def __init__(
        self, carpeta_esquemas: Path, ejecutor: Ejecutor = ejecutar, bases: Path = BASES
    ) -> None:
        self._carpeta = carpeta_esquemas
        self._ejecutar = ejecutor
        self._bases = bases
        self._turno = 0

    def respaldar(self) -> dict[str, str]:
        esquema = esquema_actual(self._ejecutar(["plasma-apply-colorscheme", "--list-schemes"]))
        acento = self._ejecutar(
            ["kreadconfig6", "--file", "kdeglobals", "--group", "General", "--key", "AccentColor"]
        ).strip()
        datos = {"acento": acento}
        if esquema and esquema not in NOMBRES:
            datos["esquema"] = esquema
        return datos

    def _base(self, variante: str) -> str:
        archivo = self._bases / (
            "BreezeLight.colors" if variante == "claro" else "BreezeDark.colors"
        )
        try:
            return archivo.read_text(encoding="utf-8")
        except OSError as error:
            raise ErrorDeSistema(f"no encuentro el esquema base {archivo}") from error

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None:
        if not tema.colores.aplicar.esquema_plasma and not tema.colores.aplicar.acento:
            return
        if tema.colores.aplicar.acento:
            # Antes de aplicar el esquema: si no, plasma-apply-colorscheme pone el acento viejo.
            self._ejecutar(
                [
                    "kwriteconfig6", "--file", "kdeglobals", "--group", "General",
                    "--key", "AccentColor", paleta.acento.kde,
                ]
            )  # fmt: skip
        if tema.colores.aplicar.esquema_plasma:
            # Alternar el nombre fuerza a Plasma a recargar aunque el archivo sea el mismo.
            nombre = NOMBRES[self._turno % 2]
            self._turno += 1
            self._carpeta.mkdir(parents=True, exist_ok=True)
            texto = generar_colors(self._base(paleta.variante), paleta, nombre)
            (self._carpeta / f"{nombre}.colors").write_text(texto, encoding="utf-8")
            self._ejecutar(["plasma-apply-colorscheme", nombre])
        else:
            self._ejecutar(["plasma-apply-colorscheme", "--accent-color", paleta.acento.hex])

    def restaurar(self, respaldo: dict[str, str]) -> None:
        acento = respaldo.get("acento", "")
        if acento:
            self._ejecutar(
                [
                    "kwriteconfig6", "--file", "kdeglobals", "--group", "General",
                    "--key", "AccentColor", acento,
                ]
            )  # fmt: skip
        else:
            self._ejecutar(
                [
                    "kwriteconfig6", "--file", "kdeglobals", "--group", "General",
                    "--key", "AccentColor", "--delete",
                ]
            )  # fmt: skip
        self._ejecutar(["plasma-apply-colorscheme", respaldo.get("esquema", "BreezeDark")])
        for nombre in NOMBRES:
            (self._carpeta / f"{nombre}.colors").unlink(missing_ok=True)


class EsquemaKonsole:
    """Deja `WallpaperTemas.colorscheme` al día; se elige una vez en el perfil de Konsole."""

    nombre = "konsole"

    def __init__(self, carpeta_konsole: Path) -> None:
        self._carpeta = carpeta_konsole

    def respaldar(self) -> dict[str, str]:
        return {}

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None:
        if not tema.colores.aplicar.konsole:
            return
        self._carpeta.mkdir(parents=True, exist_ok=True)
        archivo = self._carpeta / "WallpaperTemas.colorscheme"
        temporal = archivo.with_suffix(".tmp")
        temporal.write_text(generar_konsole(paleta, "Wallpaper Temas"), encoding="utf-8")
        temporal.replace(archivo)

    def restaurar(self, respaldo: dict[str, str]) -> None:
        # El archivo se deja: si un perfil lo usa, borrarlo dejaría Konsole sin colores.
        return
