"""Temas: carga, validación y guardado de los YAML de doc/02-formato-de-tema.md."""

from __future__ import annotations

import re
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Literal, cast

import yaml

from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.we import OrdenPlaylist, Rgb

Variante = Literal["oscuro", "claro", "segun_fondo"]
ModoColor = Literal["auto", "fijo"]
WIDGETS = ("reloj", "musica", "vtuber")
ESTILOS_RELOJ = ("clasico", "poster", "tech", "minimo")


@dataclass(frozen=True)
class Pieza:
    """Posición y estilo de un widget sobre un fondo. x, y en fracción de la pantalla (0–1)."""

    x: float
    y: float
    estilo: str | None = None
    color: Rgb | None = None
    escala: float = 1.0


@dataclass(frozen=True)
class AjusteFondo:
    acento: Rgb | None = None
    variante: Variante | None = None
    piezas: dict[str, Pieza] = field(default_factory=dict)


@dataclass(frozen=True)
class Widget:
    activo: bool = True
    estilo: str | None = None


@dataclass(frozen=True)
class Aplicar:
    esquema_plasma: bool = True
    acento: bool = True
    konsole: bool = True


@dataclass(frozen=True)
class Colores:
    modo: ModoColor = "auto"
    variante: Variante = "oscuro"
    acento: Rgb | None = None
    aplicar: Aplicar = field(default_factory=Aplicar)


@dataclass(frozen=True)
class Reproduccion:
    intervalo_min: int | None = None
    orden: OrdenPlaylist | None = None


@dataclass(frozen=True)
class Vtuber:
    carpeta: Path | None = None
    personaje: str | None = None
    fondo_auto: bool = True
    servidor: str = "ws://127.0.0.1:12393/client-ws"


@dataclass(frozen=True)
class Tema:
    nombre: str
    playlist: str
    reproduccion: Reproduccion = field(default_factory=Reproduccion)
    colores: Colores = field(default_factory=Colores)
    widgets: dict[str, Widget] = field(default_factory=dict)
    por_fondo: dict[str, AjusteFondo] = field(default_factory=dict)
    vtuber: Vtuber | None = None

    def con_pieza(self, fondo_id: str, widget: str, pieza: Pieza) -> Tema:
        actual = self.por_fondo.get(fondo_id, AjusteFondo())
        piezas = {**actual.piezas, widget: pieza}
        return replace(self, por_fondo={**self.por_fondo, fondo_id: replace(actual, piezas=piezas)})


def nombre_de_archivo(nombre: str) -> str:
    base = re.sub(r"[^\w-]+", "-", nombre.strip().lower(), flags=re.UNICODE).strip("-")
    return (base or "tema") + ".yaml"


# --- validación ---------------------------------------------------------------------------


class _Lector:
    """Lee un dict validando tipos; los errores dicen la ruta de la clave."""

    def __init__(self, datos: object, ruta: str) -> None:
        if datos is None:
            datos = {}
        if not isinstance(datos, dict):
            raise ErrorDeUsuario(f"{ruta or 'el tema'} debe ser un mapa de claves")
        self.datos: dict[str, object] = datos
        self.ruta = ruta

    def _clave(self, clave: str) -> str:
        return f"{self.ruta}.{clave}" if self.ruta else clave

    def sub(self, clave: str) -> _Lector:
        return _Lector(self.datos.get(clave), self._clave(clave))

    def texto(self, clave: str, defecto: str | None = None) -> str | None:
        valor = self.datos.get(clave, defecto)
        if valor is None or isinstance(valor, str):
            return valor
        if isinstance(valor, int | float):
            return str(valor)
        raise ErrorDeUsuario(f"{self._clave(clave)} debe ser texto")

    def obligatorio(self, clave: str) -> str:
        valor = self.texto(clave)
        if not valor:
            raise ErrorDeUsuario(f"falta {self._clave(clave)}")
        return valor

    def booleano(self, clave: str, defecto: bool) -> bool:
        valor = self.datos.get(clave, defecto)
        if not isinstance(valor, bool):
            raise ErrorDeUsuario(f"{self._clave(clave)} debe ser true o false")
        return valor

    def numero(self, clave: str, minimo: float, maximo: float) -> float | None:
        valor = self.datos.get(clave)
        if valor is None:
            return None
        if isinstance(valor, bool) or not isinstance(valor, int | float):
            raise ErrorDeUsuario(f"{self._clave(clave)} debe ser un número")
        if not minimo <= valor <= maximo:
            raise ErrorDeUsuario(f"{self._clave(clave)} debe estar entre {minimo} y {maximo}")
        return float(valor)

    def opcion(self, clave: str, opciones: tuple[str, ...], defecto: str | None) -> str | None:
        valor = self.texto(clave, defecto)
        if valor is not None and valor not in opciones:
            raise ErrorDeUsuario(f"{self._clave(clave)} debe ser uno de: {', '.join(opciones)}")
        return valor

    def color(self, clave: str) -> Rgb | None:
        valor = self.texto(clave)
        if valor is None:
            return None
        try:
            return Rgb.desde_hex(valor)
        except ValueError as error:
            raise ErrorDeUsuario(f"{self._clave(clave)}: {error}") from error


def _pieza(lector: _Lector) -> Pieza:
    x = lector.numero("x", 0, 1)
    y = lector.numero("y", 0, 1)
    if x is None or y is None:
        raise ErrorDeUsuario(f"{lector.ruta} necesita x e y")
    return Pieza(
        x=x,
        y=y,
        estilo=lector.texto("estilo"),
        color=lector.color("color"),
        escala=lector.numero("escala", 0.25, 4) or 1.0,
    )


def interpretar_tema(datos: object) -> Tema:
    raiz = _Lector(datos, "")
    rep = raiz.sub("reproduccion")
    intervalo = rep.numero("intervalo_min", 1, 24 * 60)
    col = raiz.sub("colores")
    apl = col.sub("aplicar")
    colores = Colores(
        modo=cast(ModoColor, col.opcion("modo", ("auto", "fijo"), "auto")),
        variante=cast(
            Variante, col.opcion("variante", ("oscuro", "claro", "segun_fondo"), "oscuro")
        ),
        acento=col.color("acento"),
        aplicar=Aplicar(
            esquema_plasma=apl.booleano("esquema_plasma", True),
            acento=apl.booleano("acento", True),
            konsole=apl.booleano("konsole", True),
        ),
    )
    if colores.modo == "fijo" and colores.acento is None:
        raise ErrorDeUsuario("colores.modo fijo necesita colores.acento")

    widgets: dict[str, Widget] = {}
    wid = raiz.sub("widgets")
    for nombre in wid.datos:
        if nombre not in WIDGETS:
            raise ErrorDeUsuario(f"widgets.{nombre}: widget desconocido ({', '.join(WIDGETS)})")
        w = wid.sub(nombre)
        widgets[nombre] = Widget(activo=w.booleano("activo", True), estilo=w.texto("estilo"))

    por_fondo: dict[str, AjusteFondo] = {}
    pf = raiz.sub("por_fondo")
    # YAML lee los ids del Workshop sin comillas como enteros: se normalizan a texto.
    for fondo_id, valor in pf.datos.items():
        f = _Lector(valor, f"por_fondo.{fondo_id}")
        piezas = {w: _pieza(f.sub(w)) for w in WIDGETS if w in f.datos}
        por_fondo[str(fondo_id)] = AjusteFondo(
            acento=f.color("acento"),
            variante=cast(Variante | None, f.opcion("variante", ("oscuro", "claro"), None)),
            piezas=piezas,
        )

    vtuber: Vtuber | None = None
    if "vtuber" in raiz.datos:
        vt = raiz.sub("vtuber")
        carpeta = vt.texto("carpeta")
        vtuber = Vtuber(
            carpeta=Path(carpeta).expanduser() if carpeta else None,
            personaje=vt.texto("personaje"),
            fondo_auto=vt.texto("fondo", "auto") == "auto",
            servidor=vt.texto("servidor") or Vtuber.servidor,
        )

    return Tema(
        nombre=raiz.obligatorio("nombre"),
        playlist=raiz.obligatorio("playlist"),
        reproduccion=Reproduccion(
            intervalo_min=int(intervalo) if intervalo is not None else None,
            orden=cast(
                OrdenPlaylist | None, rep.opcion("orden", ("aleatorio", "secuencial"), None)
            ),
        ),
        colores=colores,
        widgets=widgets,
        por_fondo=por_fondo,
        vtuber=vtuber,
    )


# --- serialización ------------------------------------------------------------------------


def _sin_nulos(d: dict[str, object]) -> dict[str, object]:
    return {k: v for k, v in d.items() if v is not None and v != {}}


def _pieza_a_dict(p: Pieza) -> dict[str, object]:
    return _sin_nulos(
        {
            "x": round(p.x, 4),
            "y": round(p.y, 4),
            "estilo": p.estilo,
            "color": p.color.hex if p.color else None,
            "escala": round(p.escala, 3) if p.escala != 1.0 else None,
        }
    )


def tema_a_dict(t: Tema) -> dict[str, object]:
    datos: dict[str, object] = {
        "nombre": t.nombre,
        "playlist": t.playlist,
        "reproduccion": _sin_nulos(
            {"intervalo_min": t.reproduccion.intervalo_min, "orden": t.reproduccion.orden}
        ),
        "colores": _sin_nulos(
            {
                "modo": t.colores.modo,
                "variante": t.colores.variante,
                "acento": t.colores.acento.hex if t.colores.acento else None,
                "aplicar": {
                    "esquema_plasma": t.colores.aplicar.esquema_plasma,
                    "acento": t.colores.aplicar.acento,
                    "konsole": t.colores.aplicar.konsole,
                },
            }
        ),
        "widgets": {
            n: _sin_nulos({"activo": w.activo, "estilo": w.estilo}) for n, w in t.widgets.items()
        },
        "por_fondo": {
            fid: _sin_nulos(
                {
                    "acento": a.acento.hex if a.acento else None,
                    "variante": a.variante,
                    **{w: _pieza_a_dict(p) for w, p in a.piezas.items()},
                }
            )
            for fid, a in t.por_fondo.items()
        },
    }
    if t.vtuber is not None:
        datos["vtuber"] = _sin_nulos(
            {
                "carpeta": str(t.vtuber.carpeta) if t.vtuber.carpeta else None,
                "personaje": t.vtuber.personaje,
                "fondo": "auto" if t.vtuber.fondo_auto else "no",
                "servidor": t.vtuber.servidor,
            }
        )
    return _sin_nulos(datos)


def tema_nuevo(nombre: str, playlist: str) -> Tema:
    return Tema(
        nombre=nombre,
        playlist=playlist,
        widgets={"reloj": Widget(estilo="clasico"), "musica": Widget()},
    )


# --- E/S ----------------------------------------------------------------------------------


def cargar_tema(ruta: Path) -> Tema:
    try:
        datos = yaml.safe_load(ruta.read_text(encoding="utf-8"))
    except OSError as error:
        raise ErrorDeUsuario(f"no puedo leer {ruta}: {error}") from error
    except yaml.YAMLError as error:
        raise ErrorDeUsuario(f"{ruta} no es YAML válido: {error}") from error
    try:
        return interpretar_tema(datos)
    except ErrorDeUsuario as error:
        raise ErrorDeUsuario(f"{ruta.name}: {error}") from error


def guardar_tema(tema: Tema, ruta: Path) -> None:
    ruta.parent.mkdir(parents=True, exist_ok=True)
    temporal = ruta.with_suffix(".yaml.tmp")
    temporal.write_text(
        yaml.safe_dump(tema_a_dict(tema), allow_unicode=True, sort_keys=False), encoding="utf-8"
    )
    temporal.replace(ruta)


def listar_temas(carpeta: Path) -> dict[str, Path]:
    """Nombre del tema → archivo. Los que no se pueden leer se omiten aquí."""
    temas: dict[str, Path] = {}
    if not carpeta.is_dir():
        return temas
    for ruta in sorted(carpeta.glob("*.yaml")):
        try:
            temas[cargar_tema(ruta).nombre] = ruta
        except ErrorDeUsuario:
            continue
    return temas


def buscar_tema(carpeta: Path, nombre: str) -> tuple[Tema, Path]:
    for clave, ruta in listar_temas(carpeta).items():
        if nombre in (clave, ruta.stem):
            return cargar_tema(ruta), ruta
    raise ErrorDeUsuario(f"no existe el tema «{nombre}» en {carpeta}")
