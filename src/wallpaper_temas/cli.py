"""Línea de órdenes `temas`."""

from __future__ import annotations

import argparse
import asyncio
import logging
import sys
from collections.abc import Callable, Sequence

from wallpaper_temas import __version__
from wallpaper_temas.cliente import pedir
from wallpaper_temas.daemon import ejecutar_demonio, puerto
from wallpaper_temas.errores import ErrorDeSistema, ErrorDeUsuario
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.tema import guardar_tema, listar_temas, nombre_de_archivo, tema_nuevo
from wallpaper_temas.we import buscar_playlist, fondos_de, leer_playlists


def _playlists(args: argparse.Namespace, rutas: Rutas) -> int:
    for playlist in leer_playlists(rutas.config_we):
        fondos, faltan = fondos_de(playlist)
        a = playlist.ajustes
        print(
            f"{playlist.nombre}  ({len(fondos)} fondos, cada {a.intervalo_min} min, {a.orden})"
            + (f"  ⚠ {len(faltan)} no disponibles" if faltan else "")
        )
        if args.detalle:
            for fondo in fondos:
                color = fondo.color_esquema.hex if fondo.color_esquema else "-------"
                print(f"  {fondo.id:>10}  {fondo.tipo:<5}  {color}  {fondo.titulo}")
            for carpeta in faltan:
                print(f"  {carpeta.name:>10}  falta: {carpeta}")
    return 0


def _temas(args: argparse.Namespace, rutas: Rutas) -> int:
    temas = listar_temas(rutas.temas)
    if not temas:
        print(f"No hay temas en {rutas.temas}. Crea uno con: temas nuevo --playlist <nombre>")
    for nombre, ruta in temas.items():
        print(f"{nombre}  ({ruta.name})")
    return 0


def _nuevo(args: argparse.Namespace, rutas: Rutas) -> int:
    playlist = buscar_playlist(leer_playlists(rutas.config_we), args.playlist)
    nombre = args.nombre or playlist.nombre
    ruta = rutas.temas / nombre_de_archivo(nombre)
    if ruta.exists():
        raise ErrorDeUsuario(f"ya existe {ruta}")
    guardar_tema(tema_nuevo(nombre, playlist.nombre), ruta)
    print(f"Tema creado: {ruta}")
    return 0


def describir(evento: dict[str, object]) -> str:
    if evento.get("tipo") != "fondo":
        return "Ningún tema activo."
    fondo = evento.get("fondo")
    paleta = evento.get("paleta")
    titulo = fondo.get("titulo") if isinstance(fondo, dict) else "?"
    fid = fondo.get("id") if isinstance(fondo, dict) else "?"
    lineas = [
        f"Tema: {evento.get('tema')}  (playlist «{evento.get('playlist')}»)",
        f"Fondo {evento.get('posicion')}/{evento.get('total')}: {titulo}  [{fid}]",
    ]
    restante = evento.get("segundos_restantes")
    if isinstance(restante, int):
        lineas.append(f"Siguiente en {restante // 60} min {restante % 60} s")
    if isinstance(paleta, dict):
        lineas.append(
            f"Colores: acento {paleta.get('acento')} ({paleta.get('origen')}), "
            f"variante {paleta.get('variante')}"
        )
    return "\n".join(lineas)


def _remoto(accion: str) -> Callable[[argparse.Namespace, Rutas], int]:
    def ejecutar_accion(args: argparse.Namespace, rutas: Rutas) -> int:
        datos: dict[str, object] = {}
        if accion == "activar":
            datos["tema"] = args.tema
        if accion == "ir_a":
            datos["fondo"] = args.fondo
        if accion == "ui":
            datos["abrir"] = args.abrir
        print(describir(pedir(args.puerto, accion, datos)))
        return 0

    return ejecutar_accion


def _demonio(args: argparse.Namespace, rutas: Rutas) -> int:
    logging.basicConfig(level=logging.INFO, format="%(levelname)s %(message)s")
    try:
        asyncio.run(ejecutar_demonio(rutas, args.puerto))
    except KeyboardInterrupt:
        pass
    except OSError as error:
        raise ErrorDeUsuario(f"no puedo escuchar en el puerto {args.puerto}: {error}") from error
    return 0


def construir_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="temas",
        description="Temas de KDE Plasma a partir de las playlists de Wallpaper Engine.",
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    sub = parser.add_subparsers(dest="orden", metavar="ORDEN")

    p = sub.add_parser("playlists", help="lista las playlists de Wallpaper Engine")
    p.add_argument("-d", "--detalle", action="store_true", help="muestra cada fondo")
    p.set_defaults(funcion=_playlists)

    p = sub.add_parser("temas", help="lista los temas creados")
    p.set_defaults(funcion=_temas)

    p = sub.add_parser("nuevo", help="crea un tema a partir de una playlist")
    p.add_argument("--playlist", required=True)
    p.add_argument("--nombre", help="nombre del tema (por defecto, el de la playlist)")
    p.set_defaults(funcion=_nuevo)

    p = sub.add_parser("activar", help="activa un tema (necesita el demonio)")
    p.add_argument("tema", help="nombre del tema o de su archivo")
    p.set_defaults(funcion=_remoto("activar"))
    for orden, ayuda, accion in (
        ("siguiente", "pasa al siguiente fondo", "siguiente"),
        ("anterior", "vuelve al fondo anterior", "anterior"),
        ("estado", "muestra el tema y el fondo actuales", "estado"),
        ("desactivar", "desactiva el tema y deja el escritorio como estaba", "desactivar"),
    ):
        sub.add_parser(orden, help=ayuda).set_defaults(funcion=_remoto(accion))
    p = sub.add_parser("ir", help="pone un fondo concreto de la playlist")
    p.add_argument("fondo", help="id del Workshop")
    p.set_defaults(funcion=_remoto("ir_a"))

    for orden, ayuda, abrir in (
        ("elegir", "abre el selector de temas en el widget del escritorio", "selector"),
        ("colocar", "activa o desactiva el modo de colocar widgets", "editar"),
    ):
        sp = sub.add_parser(orden, help=ayuda)
        sp.set_defaults(funcion=_remoto("ui"), abrir=abrir)

    p = sub.add_parser("demonio", help="arranca el servicio (lo usa systemd)")
    p.set_defaults(funcion=_demonio)

    for nombre, sp in sub.choices.items():
        if nombre not in ("playlists", "temas", "nuevo"):
            sp.add_argument("--puerto", type=int, default=puerto(), help=argparse.SUPPRESS)

    return parser


def main(argv: Sequence[str] | None = None, rutas: Rutas | None = None) -> int:
    parser = construir_parser()
    args = parser.parse_args(argv)
    if args.orden is None:
        parser.print_help()
        return 0
    try:
        codigo: int = args.funcion(args, rutas or Rutas.por_defecto())
        return codigo
    except ErrorDeUsuario as error:
        print(f"temas: {error}", file=sys.stderr)
        return 2
    except ErrorDeSistema as error:
        print(f"temas: error del sistema: {error}", file=sys.stderr)
        return 3


if __name__ == "__main__":
    sys.exit(main())
