"""Orquestación: tema activo, rotación, cambios externos, aplicadores y avisos a los widgets.

Síncrono y sin red: el demonio lo envuelve en asyncio. Todo lo que toca el sistema entra por
`MotorDeFondo` y `Aplicador`, así que se prueba con dobles.
"""

from __future__ import annotations

import random
from collections.abc import Callable
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Protocol

from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.estado import Estado, Respaldo, cargar_estado, guardar_estado
from wallpaper_temas.imagen import paleta_para
from wallpaper_temas.motor_kde import PLUGIN, MotorDeFondo
from wallpaper_temas.paleta import Paleta
from wallpaper_temas.reproductor import Reproductor
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.tema import (
    Pieza,
    Tema,
    buscar_tema,
    cargar_tema,
    guardar_tema,
    listar_temas,
)
from wallpaper_temas.we import Fondo, buscar_playlist, fondos_de, leer_playlists

Evento = dict[str, object]


class Aplicador(Protocol):
    nombre: str

    def respaldar(self) -> dict[str, str]: ...

    def aplicar(self, fondo: Fondo, paleta: Paleta, tema: Tema) -> None: ...

    def restaurar(self, respaldo: dict[str, str]) -> None: ...


@dataclass
class _Activo:
    tema: Tema
    ruta: Path
    fondos: dict[str, Fondo]
    reproductor: Reproductor
    intervalo_s: float
    ultimo_cambio: float


def _fondo_a_dict(f: Fondo) -> dict[str, object]:
    return {
        "id": f.id,
        "titulo": f.titulo,
        "tipo": f.tipo,
        "vista_previa": str(f.vista_previa) if f.vista_previa else None,
    }


def _pieza_a_dict(p: Pieza) -> dict[str, object]:
    return {
        "x": p.x,
        "y": p.y,
        "estilo": p.estilo,
        "color": p.color.hex if p.color else None,
        "escala": p.escala,
    }


class Servicio:
    def __init__(
        self,
        rutas: Rutas,
        motor: MotorDeFondo,
        aplicadores: list[Aplicador],
        *,
        reloj: Callable[[], float],
        rng: random.Random | None = None,
        notificar: Callable[[Evento], None] = lambda _: None,
        paletas: Callable[[Fondo, Tema, Path], Paleta] = paleta_para,
    ) -> None:
        self._rutas = rutas
        self._motor = motor
        self._aplicadores = aplicadores
        self._reloj = reloj
        self._rng = rng or random.Random()
        self._notificar = notificar
        self._paletas = paletas
        self._activo: _Activo | None = None
        self._paleta: Paleta | None = None
        self._ruta_estado = rutas.estado / "estado.json"
        self._estado = cargar_estado(self._ruta_estado)

    # --- ciclo de vida ----------------------------------------------------------------------

    def reanudar(self) -> None:
        """Al arrancar el demonio: si había un tema activo, se retoma sin volver a respaldar."""
        if self._estado.tema is None:
            return
        try:
            self._cargar(self._estado.tema, self._estado.fondo)
        except ErrorDeUsuario:
            self._estado = Estado(respaldo=self._estado.respaldo)
            return
        if self._activo and self._activo.reproductor.actual:
            self._mostrar(self._activo.fondos[self._activo.reproductor.actual])

    def activar(self, nombre: str) -> Evento:
        _, ruta = buscar_tema(self._rutas.temas, nombre)
        if self._estado.respaldo is None:
            self._estado.respaldo = Respaldo(
                escritorios=self._motor.escritorios(),
                colores={
                    f"{a.nombre}.{k}": v
                    for a in self._aplicadores
                    for k, v in a.respaldar().items()
                },
            )
        self._cargar(ruta, None)
        return self._cambiar(self._reproductor().siguiente())

    def desactivar(self) -> Evento:
        respaldo = self._estado.respaldo
        if respaldo is not None:
            self._motor.restaurar(respaldo.escritorios)
            for a in self._aplicadores:
                prefijo = f"{a.nombre}."
                propio = {
                    k.removeprefix(prefijo): v
                    for k, v in respaldo.colores.items()
                    if k.startswith(prefijo)
                }
                a.restaurar(propio)
        self._activo = None
        self._paleta = None
        self._estado = Estado()
        guardar_estado(self._estado, self._ruta_estado)
        evento: Evento = {"tipo": "inactivo"}
        self._notificar(evento)
        return evento

    # --- navegación -------------------------------------------------------------------------

    def siguiente(self) -> Evento:
        return self._cambiar(self._reproductor().siguiente())

    def anterior(self) -> Evento:
        return self._cambiar(self._reproductor().anterior())

    def ir_a(self, fondo_id: str) -> Evento:
        try:
            return self._cambiar(self._reproductor().ir_a(fondo_id))
        except ValueError as error:
            raise ErrorDeUsuario(str(error)) from error

    def tick(self) -> Evento | None:
        """Llamado cada pocos segundos: rota si venció el intervalo."""
        if self._activo is None:
            return None
        if self._reloj() - self._activo.ultimo_cambio >= self._activo.intervalo_s:
            return self.siguiente()
        return None

    def comprobar_externo(self) -> Evento | None:
        """Si alguien cambió el fondo a mano, recolorea con el nuevo sin pelear con él."""
        if self._activo is None:
            return None
        propios = [e for e in self._motor.escritorios() if e.plugin == PLUGIN]
        if not propios:
            return None
        fondo_id = propios[0].workshop_id
        if fondo_id == self._activo.reproductor.actual:
            return None
        fondo = self._activo.fondos.get(fondo_id)
        if fondo is None:
            return None
        self._activo.reproductor.marcar_externo(fondo_id)
        self._activo.ultimo_cambio = self._reloj()
        return self._mostrar(fondo)

    # --- edición ----------------------------------------------------------------------------

    def guardar_pieza(self, widget: str, pieza: Pieza, fondo_id: str | None = None) -> Evento:
        activo = self._requiere_activo()
        destino = fondo_id or activo.reproductor.actual
        if destino is None:
            raise ErrorDeUsuario("no hay fondo actual")
        activo.tema = activo.tema.con_pieza(destino, widget, pieza)
        guardar_tema(activo.tema, activo.ruta)
        return self._difundir_actual()

    def borrar_piezas(self, fondo_id: str | None = None) -> Evento:
        activo = self._requiere_activo()
        destino = fondo_id or activo.reproductor.actual
        if destino is not None and destino in activo.tema.por_fondo:
            ajuste = activo.tema.por_fondo[destino]
            activo.tema = replace(
                activo.tema,
                por_fondo={**activo.tema.por_fondo, destino: replace(ajuste, piezas={})},
            )
            guardar_tema(activo.tema, activo.ruta)
        return self._difundir_actual()

    def mostrar_ui(self, abrir: str) -> Evento:
        """Pide a los widgets abrir el selector o el modo edición (atajos de teclado, pruebas)."""
        if abrir not in ("selector", "editar", "barra", "nada"):
            raise ErrorDeUsuario(f"no sé abrir «{abrir}»")
        self._notificar({"tipo": "ui", "abrir": abrir})
        return self.evento_actual()

    # --- consultas --------------------------------------------------------------------------

    def temas(self) -> Evento:
        lista: list[dict[str, object]] = []
        playlists = {p.nombre: p for p in leer_playlists(self._rutas.config_we)}
        for nombre, ruta in listar_temas(self._rutas.temas).items():
            tema = cargar_tema(ruta)
            playlist = playlists.get(tema.playlist)
            previas: list[str] = []
            total = 0
            if playlist is not None:
                fondos, _ = fondos_de(playlist)
                total = len(fondos)
                previas = [str(f.vista_previa) for f in fondos[:4] if f.vista_previa]
            reloj = tema.widgets.get("reloj")
            lista.append(
                {
                    "nombre": nombre,
                    "archivo": ruta.stem,
                    "playlist": tema.playlist,
                    "fondos": total,
                    "previas": previas,
                    "activo": self._activo is not None and self._activo.ruta == ruta,
                    "variante": tema.colores.variante,
                    "intervalo_min": tema.reproduccion.intervalo_min
                    or (playlist.ajustes.intervalo_min if playlist else None),
                    "acento_fijo": tema.colores.acento.hex
                    if tema.colores.modo == "fijo" and tema.colores.acento
                    else None,
                    "reloj": (reloj.estilo or "clasico") if reloj and reloj.activo else None,
                    "vtuber": tema.vtuber is not None,
                }
            )
        return {"tipo": "temas", "temas": lista}

    def fondos(self) -> Evento:
        activo = self._requiere_activo()
        return {
            "tipo": "fondos",
            "fondos": [
                {**_fondo_a_dict(f), "actual": f.id == activo.reproductor.actual}
                for f in activo.fondos.values()
            ],
        }

    def evento_actual(self) -> Evento:
        activo = self._activo
        actual = activo.reproductor.actual if activo else None
        if activo is None or actual is None:
            return {"tipo": "inactivo"}
        fondo = activo.fondos[actual]
        ajuste = activo.tema.por_fondo.get(fondo.id)
        piezas = {w: _pieza_a_dict(p) for w, p in (ajuste.piezas if ajuste else {}).items()}
        restante = max(0.0, activo.intervalo_s - (self._reloj() - activo.ultimo_cambio))
        return {
            "tipo": "fondo",
            "tema": activo.tema.nombre,
            "playlist": activo.tema.playlist,
            "posicion": activo.reproductor.ids.index(fondo.id) + 1,
            "total": len(activo.reproductor.ids),
            "segundos_restantes": round(restante),
            "fondo": _fondo_a_dict(fondo),
            "paleta": self._paleta.a_dict() if self._paleta else None,
            "widgets": {
                n: {"activo": w.activo, "estilo": w.estilo} for n, w in activo.tema.widgets.items()
            },
            "piezas": piezas,
        }

    # --- interno ----------------------------------------------------------------------------

    def _difundir_actual(self) -> Evento:
        evento = self.evento_actual()
        self._notificar(evento)
        return evento

    def _requiere_activo(self) -> _Activo:
        if self._activo is None:
            raise ErrorDeUsuario("no hay ningún tema activo (usa: temas activar <tema>)")
        return self._activo

    def _reproductor(self) -> Reproductor:
        return self._requiere_activo().reproductor

    def _cargar(self, ruta: Path, actual: str | None) -> None:
        tema, ruta = buscar_tema(ruta.parent, ruta.stem)
        playlist = buscar_playlist(leer_playlists(self._rutas.config_we), tema.playlist)
        fondos, _ = fondos_de(playlist)
        if not fondos:
            raise ErrorDeUsuario(f"la playlist «{playlist.nombre}» no tiene fondos instalados")
        orden = tema.reproduccion.orden or playlist.ajustes.orden
        minutos = tema.reproduccion.intervalo_min or playlist.ajustes.intervalo_min
        self._activo = _Activo(
            tema=tema,
            ruta=ruta,
            fondos={f.id: f for f in fondos},
            reproductor=Reproductor([f.id for f in fondos], orden, self._rng, actual),
            intervalo_s=minutos * 60.0,
            ultimo_cambio=self._reloj(),
        )
        self._estado.tema = ruta

    def _cambiar(self, fondo_id: str) -> Evento:
        activo = self._requiere_activo()
        fondo = activo.fondos[fondo_id]
        self._motor.poner_fondo(fondo)
        activo.ultimo_cambio = self._reloj()
        return self._mostrar(fondo)

    def _mostrar(self, fondo: Fondo) -> Evento:
        activo = self._requiere_activo()
        self._paleta = self._paletas(fondo, activo.tema, self._rutas.cache)
        for aplicador in self._aplicadores:
            aplicador.aplicar(fondo, self._paleta, activo.tema)
        self._estado.fondo = fondo.id
        guardar_estado(self._estado, self._ruta_estado)
        evento = self.evento_actual()
        self._notificar(evento)
        return evento
