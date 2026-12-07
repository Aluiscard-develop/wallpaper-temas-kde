from __future__ import annotations

import random
from pathlib import Path

import pytest

from tests.dobles import AplicadorFalso, MotorFalso, Reloj
from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.paleta import Paleta, construir_paleta
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.servicio import Evento, Servicio
from wallpaper_temas.tema import Pieza, Tema, cargar_tema, guardar_tema, tema_nuevo
from wallpaper_temas.we import Fondo, Rgb


def paleta_fija(fondo: Fondo, tema: Tema, cache: Path) -> Paleta:
    return construir_paleta("oscuro", fondo.color_esquema or Rgb(0, 128, 255), "prueba")


class Montaje:
    def __init__(self, rutas: Rutas) -> None:
        guardar_tema(tema_nuevo("Noche", "Noche"), rutas.temas / "noche.yaml")
        self.rutas = rutas
        self.motor = MotorFalso()
        self.aplicador = AplicadorFalso()
        self.reloj = Reloj()
        self.eventos: list[Evento] = []
        self.servicio = self.nuevo()

    def nuevo(self) -> Servicio:
        return Servicio(
            self.rutas,
            self.motor,
            [self.aplicador],
            reloj=self.reloj,
            rng=random.Random(0),
            notificar=self.eventos.append,
            paletas=paleta_fija,
        )


@pytest.fixture
def m(rutas: Rutas) -> Montaje:
    return Montaje(rutas)


def test_activar_respalda_pone_fondo_y_notifica(m: Montaje) -> None:
    evento = m.servicio.activar("Noche")
    assert m.motor.puestos == ["111"]  # playlist secuencial
    assert evento["tipo"] == "fondo"
    assert evento["posicion"] == 1 and evento["total"] == 3
    assert m.eventos[-1] == evento
    assert m.aplicador.aplicados == [("111", m.aplicador.aplicados[0][1])]
    estado = (m.rutas.estado / "estado.json").read_text(encoding="utf-8")
    assert '"fondo": "111"' in estado and "BreezeDark" in estado


def test_rota_al_vencer_el_intervalo(m: Montaje) -> None:
    m.servicio.activar("noche")
    m.reloj.t += 14 * 60
    assert m.servicio.tick() is None
    m.reloj.t += 61
    evento = m.servicio.tick()
    assert evento is not None
    assert m.motor.puestos == ["111", "222"]


def test_siguiente_anterior_ir_a(m: Montaje) -> None:
    m.servicio.activar("Noche")
    m.servicio.siguiente()
    m.servicio.anterior()
    m.servicio.ir_a("333")
    assert m.motor.puestos == ["111", "222", "111", "333"]
    with pytest.raises(ErrorDeUsuario):
        m.servicio.ir_a("999")


def test_cambio_a_mano_recolorea_sin_mover_el_fondo(m: Montaje) -> None:
    m.servicio.activar("Noche")
    assert m.servicio.comprobar_externo() is None
    m.motor.cambiar_a_mano("333")
    evento = m.servicio.comprobar_externo()
    assert evento is not None
    assert m.motor.puestos == ["111"]  # no se volvió a escribir el fondo
    assert m.aplicador.aplicados[-1][0] == "333"
    m.motor.cambiar_a_mano("fuera-de-la-playlist")
    assert m.servicio.comprobar_externo() is None


def test_desactivar_restaura_todo(m: Montaje) -> None:
    original = m.motor.escritorios()
    m.servicio.activar("Noche")
    m.servicio.siguiente()
    assert m.servicio.desactivar() == {"tipo": "inactivo"}
    assert m.motor.restaurados == [original]
    assert m.aplicador.restaurado == {"esquema": "BreezeDark"}
    assert m.servicio.evento_actual() == {"tipo": "inactivo"}
    with pytest.raises(ErrorDeUsuario, match="ningún tema activo"):
        m.servicio.siguiente()


def test_activar_otro_tema_no_pisa_el_respaldo_original(m: Montaje) -> None:
    original = m.motor.escritorios()
    m.servicio.activar("Noche")
    guardar_tema(tema_nuevo("Otro", "Noche"), m.rutas.temas / "otro.yaml")
    m.servicio.activar("Otro")
    m.servicio.desactivar()
    assert m.motor.restaurados == [original]


def test_reanudar_tras_reiniciar_el_demonio(m: Montaje) -> None:
    m.servicio.activar("Noche")
    m.servicio.siguiente()
    nuevo = m.nuevo()
    nuevo.reanudar()
    assert nuevo.evento_actual()["fondo"] == m.servicio.evento_actual()["fondo"]
    nuevo.desactivar()
    assert m.motor.restaurados  # el respaldo sobrevivió al reinicio


def test_guardar_y_borrar_piezas(m: Montaje) -> None:
    m.servicio.activar("Noche")
    evento = m.servicio.guardar_pieza("reloj", Pieza(0.3, 0.4, "tech", Rgb(255, 255, 255)))
    assert evento["piezas"] == {
        "reloj": {"x": 0.3, "y": 0.4, "estilo": "tech", "color": "#ffffff", "escala": 1.0}
    }
    assert m.eventos[-1] == evento  # los demás widgets también se enteran
    tema = cargar_tema(m.rutas.temas / "noche.yaml")
    assert tema.por_fondo["111"].piezas["reloj"].estilo == "tech"
    m.servicio.siguiente()
    assert m.servicio.evento_actual()["piezas"] == {}
    assert m.servicio.borrar_piezas("111")["piezas"] == {}
    assert cargar_tema(m.rutas.temas / "noche.yaml").por_fondo["111"].piezas == {}


def test_temas_y_fondos(m: Montaje) -> None:
    lista = m.servicio.temas()["temas"]
    assert isinstance(lista, list)
    assert lista[0]["nombre"] == "Noche" and lista[0]["fondos"] == 3
    assert lista[0]["activo"] is False
    assert lista[0]["intervalo_min"] == 15  # el de la playlist
    assert lista[0]["variante"] == "oscuro" and lista[0]["acento_fijo"] is None
    assert lista[0]["reloj"] == "clasico"
    m.servicio.activar("Noche")
    assert m.servicio.temas()["temas"][0]["activo"] is True  # type: ignore[index]  # lista de dicts
    fondos = m.servicio.fondos()["fondos"]
    assert isinstance(fondos, list)
    assert [f["actual"] for f in fondos] == [True, False, False]


def test_tema_de_playlist_borrada(m: Montaje) -> None:
    guardar_tema(tema_nuevo("Roto", "No existe"), m.rutas.temas / "roto.yaml")
    with pytest.raises(ErrorDeUsuario, match="no existe la playlist"):
        m.servicio.activar("Roto")


def test_mostrar_ui_avisa_a_los_widgets(m: Montaje) -> None:
    m.servicio.mostrar_ui("selector")
    assert m.eventos[-1] == {"tipo": "ui", "abrir": "selector"}
    with pytest.raises(ErrorDeUsuario):
        m.servicio.mostrar_ui("borrar")
