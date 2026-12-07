"""Dobles de prueba compartidos."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, field

from wallpaper_temas.motor_kde import PLUGIN, Escritorio
from wallpaper_temas.paleta import Paleta
from wallpaper_temas.tema import Tema
from wallpaper_temas.we import Fondo


@dataclass
class MotorFalso:
    actual: list[Escritorio] = field(
        default_factory=lambda: [
            Escritorio(500, 0, PLUGIN, "file:$HOME/x/1/scene.json+scene", "1", True),
            Escritorio(501, 1, "org.kde.image", "", "", False),
        ]
    )
    puestos: list[str] = field(default_factory=list)
    restaurados: list[list[Escritorio]] = field(default_factory=list)

    def escritorios(self) -> list[Escritorio]:
        return list(self.actual)

    def poner_fondo(self, fondo: Fondo) -> None:
        self.puestos.append(fondo.id)
        self.actual = [
            Escritorio(e.id, e.pantalla, e.plugin, f"file://{fondo.carpeta}", fondo.id, False)
            if e.plugin == PLUGIN
            else e
            for e in self.actual
        ]

    def restaurar(self, escritorios: list[Escritorio]) -> None:
        self.restaurados.append(escritorios)
        self.actual = list(escritorios)

    def cambiar_a_mano(self, fondo_id: str) -> None:
        self.actual = [
            Escritorio(e.id, e.pantalla, e.plugin, "", fondo_id, False) if e.plugin == PLUGIN else e
            for e in self.actual
        ]


@dataclass
class AplicadorFalso:
    nombre: str = "falso"
    aplicados: list[tuple[str, str]] = field(default_factory=list)
    restaurado: dict[str, str] | None = None

    def respaldar(self) -> dict[str, str]:
        return {"esquema": "BreezeDark"}

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None:
        self.aplicados.append((fondo.id, paleta.acento.hex))

    def restaurar(self, respaldo: dict[str, str]) -> None:
        self.restaurado = respaldo


@dataclass
class EjecutorFalso:
    respuestas: dict[str, str] = field(default_factory=dict)
    llamadas: list[list[str]] = field(default_factory=list)

    def __call__(self, args: Sequence[str], timeout: float = 15) -> str:
        self.llamadas.append(list(args))
        for prefijo, salida in self.respuestas.items():
            if " ".join(args).startswith(prefijo):
                return salida
        return ""


class Reloj:
    def __init__(self) -> None:
        self.t = 1000.0

    def __call__(self) -> float:
        return self.t
