"""Línea de órdenes `temas`."""

from __future__ import annotations

import argparse
import sys
from collections.abc import Sequence

from wallpaper_temas import __version__
from wallpaper_temas.errores import ErrorDeUsuario


def construir_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="temas",
        description="Temas de KDE Plasma a partir de las playlists de Wallpaper Engine.",
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_subparsers(dest="orden", metavar="ORDEN")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = construir_parser()
    args = parser.parse_args(argv)
    if args.orden is None:
        parser.print_help()
        return 0
    try:
        return 0
    except ErrorDeUsuario as error:
        print(f"temas: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
