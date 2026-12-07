"""Estado persistente del demonio: tema activo, fondo actual y la copia para deshacer."""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass, field
from pathlib import Path

from wallpaper_temas.motor_kde import Escritorio


@dataclass
class Respaldo:
    escritorios: list[Escritorio] = field(default_factory=list)
    colores: dict[str, str] = field(default_factory=dict)


@dataclass
class Estado:
    tema: Path | None = None
    fondo: str | None = None
    respaldo: Respaldo | None = None

    def a_dict(self) -> dict[str, object]:
        return {
            "tema": str(self.tema) if self.tema else None,
            "fondo": self.fondo,
            "respaldo": asdict(self.respaldo) if self.respaldo else None,
        }

    @classmethod
    def desde_dict(cls, datos: object) -> Estado:
        if not isinstance(datos, dict):
            return cls()
        respaldo: Respaldo | None = None
        crudo = datos.get("respaldo")
        if isinstance(crudo, dict):
            escritorios = [
                Escritorio(**e) for e in crudo.get("escritorios", []) if isinstance(e, dict)
            ]
            colores = crudo.get("colores")
            respaldo = Respaldo(
                escritorios,
                {str(k): str(v) for k, v in colores.items()} if isinstance(colores, dict) else {},
            )
        tema = datos.get("tema")
        fondo = datos.get("fondo")
        return cls(
            tema=Path(tema) if isinstance(tema, str) else None,
            fondo=fondo if isinstance(fondo, str) else None,
            respaldo=respaldo,
        )


def cargar_estado(ruta: Path) -> Estado:
    try:
        return Estado.desde_dict(json.loads(ruta.read_text(encoding="utf-8")))
    except (OSError, json.JSONDecodeError, TypeError):
        return Estado()


def guardar_estado(estado: Estado, ruta: Path) -> None:
    ruta.parent.mkdir(parents=True, exist_ok=True)
    temporal = ruta.with_suffix(".tmp")
    temporal.write_text(json.dumps(estado.a_dict(), ensure_ascii=False, indent=2), encoding="utf-8")
    temporal.replace(ruta)
