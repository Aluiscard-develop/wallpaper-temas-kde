"""Orden de reproducción de una playlist (lógica pura, aleatoriedad inyectada).

En aleatorio se usa una «bolsa»: se reparten todos los fondos antes de repetir ninguno, y el primero
de una bolsa nueva nunca es el último de la anterior.
"""

from __future__ import annotations

import random
from collections.abc import Sequence

from wallpaper_temas.we import OrdenPlaylist

LIMITE_HISTORIAL = 50


class Reproductor:
    def __init__(
        self,
        ids: Sequence[str],
        orden: OrdenPlaylist,
        rng: random.Random,
        actual: str | None = None,
    ) -> None:
        if not ids:
            raise ValueError("la playlist no tiene fondos disponibles")
        self._ids = list(dict.fromkeys(ids))
        self._orden = orden
        self._rng = rng
        self._bolsa: list[str] = []
        self._historial: list[str] = []
        self._actual = actual if actual in self._ids else None

    @property
    def actual(self) -> str | None:
        return self._actual

    @property
    def ids(self) -> list[str]:
        return list(self._ids)

    def _llenar_bolsa(self) -> None:
        bolsa = [i for i in self._ids if i != self._actual] or list(self._ids)
        self._rng.shuffle(bolsa)
        self._bolsa = bolsa

    def siguiente(self) -> str:
        if self._orden == "secuencial":
            if self._actual is None:
                nuevo = self._ids[0]
            else:
                nuevo = self._ids[(self._ids.index(self._actual) + 1) % len(self._ids)]
        else:
            if not self._bolsa:
                self._llenar_bolsa()
            nuevo = self._bolsa.pop()
        return self._ir(nuevo)

    def anterior(self) -> str:
        if self._historial:
            nuevo = self._historial.pop()
            self._actual = nuevo
            self._bolsa = [i for i in self._bolsa if i != nuevo]
            return nuevo
        if self._orden == "secuencial" and self._actual is not None:
            self._actual = self._ids[(self._ids.index(self._actual) - 1) % len(self._ids)]
            return self._actual
        return self.siguiente()

    def ir_a(self, fondo_id: str) -> str:
        if fondo_id not in self._ids:
            raise ValueError(f"el fondo {fondo_id} no está en la playlist")
        return self._ir(fondo_id)

    def marcar_externo(self, fondo_id: str) -> None:
        """El fondo cambió fuera del demonio (a mano): se sigue desde ahí sin repetirlo pronto."""
        if fondo_id != self._actual:
            self._ir(fondo_id)

    def _ir(self, nuevo: str) -> str:
        if self._actual is not None and self._actual != nuevo:
            self._historial.append(self._actual)
            del self._historial[:-LIMITE_HISTORIAL]
        self._bolsa = [i for i in self._bolsa if i != nuevo]
        self._actual = nuevo
        return nuevo
