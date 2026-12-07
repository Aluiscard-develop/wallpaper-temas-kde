"""Control del fondo a través de wallpaper-engine-kde-plugin con el scripting de Plasma (ADR 0001).

Se habla con plasmashell por `qdbus6 … evaluateScript`. Los valores viajan como JSON incrustado
en el script, así nunca se interpolan textos sin escapar.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Protocol
from urllib.parse import quote, unquote

from wallpaper_temas.errores import ErrorDeSistema, ErrorDeUsuario
from wallpaper_temas.sistema import Ejecutor, ejecutar
from wallpaper_temas.we import Fondo

PLUGIN = "com.github.catsout.wallpaperEngineKde"
GRUPO = ["Wallpaper", PLUGIN, "General"]


@dataclass(frozen=True)
class Escritorio:
    id: int
    pantalla: int
    plugin: str
    fuente: str
    workshop_id: str
    aleatorio: bool


class MotorDeFondo(Protocol):
    def escritorios(self) -> list[Escritorio]: ...

    def poner_fondo(self, fondo: Fondo) -> None: ...

    def restaurar(self, escritorios: list[Escritorio]) -> None: ...


def _codificar(ruta: PurePosixPath | Path) -> str:
    # Igual que encodeURIComponent por segmento (Common.localFileUrl del plugin).
    return "/".join(quote(parte, safe="!'()*") for parte in str(ruta).split("/"))


def fuente_para(fondo: Fondo) -> str:
    """Valor de `WallpaperSource` que el plugin genera para este fondo."""
    return f"file://{_codificar(fondo.carpeta)}/{_codificar(PurePosixPath(fondo.archivo))}+{fondo.tipo}"


def id_de_fuente(fuente: str, workshop_id: str = "") -> str | None:
    if workshop_id:
        return workshop_id
    sin_tipo, _, _ = fuente.rpartition("+")
    if not sin_tipo:
        return None
    ruta = unquote(sin_tipo.removeprefix("file://").removeprefix("file:"))
    nombre = PurePosixPath(ruta).parent.name
    return nombre or None


def _booleano(valor: object) -> bool:
    if isinstance(valor, bool):
        return valor
    return str(valor).lower() == "true"


def script_leer() -> str:
    return (
        f"var G={json.dumps(GRUPO)};var r=[];"
        "desktops().forEach(function(d){d.currentConfigGroup=G;r.push({id:d.id,"
        "pantalla:d.screen,plugin:d.wallpaperPlugin,"
        'fuente:String(d.readConfig("WallpaperSource","")),'
        'workshop:String(d.readConfig("WallpaperWorkShopId","")),'
        'aleatorio:d.readConfig("RandomizeWallpaper",false)})});'
        "print(JSON.stringify(r));"
    )


def script_escribir(cambios: dict[int, dict[str, object]]) -> str:
    """Escribe claves del plugin solo en los escritorios indicados que usan el plugin."""
    datos = {str(k): v for k, v in cambios.items()}
    return (
        f"var G={json.dumps(GRUPO)};var C={json.dumps(datos)};var n=0;"
        "desktops().forEach(function(d){var c=C[String(d.id)];"
        f'if(!c||d.wallpaperPlugin!=="{PLUGIN}")return;'
        "d.currentConfigGroup=G;for(var k in c){d.writeConfig(k,c[k]);}n++;});"
        "print(n);"
    )


def interpretar_escritorios(salida: str) -> list[Escritorio]:
    try:
        datos = json.loads(salida.strip().splitlines()[-1])
    except (IndexError, json.JSONDecodeError) as error:
        raise ErrorDeSistema(f"respuesta inesperada de plasmashell: {salida!r}") from error
    if not isinstance(datos, list):
        raise ErrorDeSistema(f"respuesta inesperada de plasmashell: {salida!r}")
    return [
        Escritorio(
            id=int(d["id"]),
            pantalla=int(d["pantalla"]),
            plugin=str(d["plugin"]),
            fuente=str(d["fuente"]),
            workshop_id=str(d["workshop"]),
            aleatorio=_booleano(d["aleatorio"]),
        )
        for d in datos
        if isinstance(d, dict)
    ]


def modo_global_activo(global_json: Path) -> bool:
    try:
        datos = json.loads(global_json.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return False
    return isinstance(datos, dict) and datos.get("enabled") is True


class MotorKde:
    def __init__(
        self,
        ejecutor: Ejecutor = ejecutar,
        global_json: Path | None = None,
    ) -> None:
        self._ejecutar = ejecutor
        self._global_json = global_json or Path.home() / ".config" / "wekde" / "global.json"

    def _evaluar(self, script: str) -> str:
        return self._ejecutar(
            [
                "qdbus6",
                "org.kde.plasmashell",
                "/PlasmaShell",
                "org.kde.PlasmaShell.evaluateScript",
                script,
            ]
        )

    def escritorios(self) -> list[Escritorio]:
        return interpretar_escritorios(self._evaluar(script_leer()))

    def _con_plugin(self) -> list[Escritorio]:
        propios = [e for e in self.escritorios() if e.plugin == PLUGIN]
        if not propios:
            raise ErrorDeUsuario(
                "ningún escritorio usa el fondo «Wallpaper Engine for Kde». "
                "Actívalo en Configurar escritorio y fondo → Tipo de fondo."
            )
        if modo_global_activo(self._global_json):
            raise ErrorDeUsuario(
                "el «modo global» del plugin está activo y pisaría los cambios. "
                "Desactívalo en los ajustes del plugin."
            )
        return propios

    def poner_fondo(self, fondo: Fondo) -> None:
        valores: dict[str, object] = {
            "WallpaperSource": fuente_para(fondo),
            "WallpaperWorkShopId": fondo.id,
            "RandomizeWallpaper": False,
        }
        self._evaluar(script_escribir({e.id: valores for e in self._con_plugin()}))

    def restaurar(self, escritorios: list[Escritorio]) -> None:
        cambios: dict[int, dict[str, object]] = {
            e.id: {
                # KDE guarda la ruta como «file:$HOME/…» con expansión; al reescribirla se
                # perdería la marca [$e], así que se expande aquí.
                "WallpaperSource": e.fuente.replace("$HOME", str(Path.home())),
                "WallpaperWorkShopId": e.workshop_id,
                "RandomizeWallpaper": e.aleatorio,
            }
            for e in escritorios
            if e.plugin == PLUGIN
        }
        if cambios:
            self._evaluar(script_escribir(cambios))
