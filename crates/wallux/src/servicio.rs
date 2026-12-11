//! Orquestación síncrona: biblioteca, playlists, reproducción y escritorio.
//! El rotador la llama por cada mensaje y en cada vuelta del temporizador; la CLI y la ventana la
//! usan directamente cuando el rotador no está en marcha.

use kde::{Plasma, Shell};
use nucleo::estado::{CambioPantalla, Estado, Reproduccion};
use nucleo::propias::{self, Origen, Playlist, Propias};
use nucleo::protocolo::{EstadoRotador, FondoActual, InfoReproduccion, Peticion};
use nucleo::reproductor::{Azar, Posicion, Reproductor};
use nucleo::rutas::Rutas;
use nucleo::we::{self, Biblioteca, Fondo};
use nucleo::{Error, Resultado};

/// Reintento si un cambio programado falla (plasmashell reiniciándose, por ejemplo).
const REINTENTO_S: u64 = 60;

struct EnCurso {
    playlist: Playlist,
    pantalla: Option<i32>,
    reproductor: Reproductor,
    faltan: usize,
    proximo: u64,
}

pub struct Servicio<S: Shell> {
    rutas: Rutas,
    plasma: Plasma<S>,
    azar: Box<dyn Azar + Send>,
    estado: Estado,
    biblioteca: Biblioteca,
    playlists: Vec<Playlist>,
    en_curso: Option<EnCurso>,
    /// Último fondo que se sabe puesto (para notar cambios hechos a mano).
    ultimo: Option<String>,
    avisos: Vec<String>,
}

impl<S: Shell> Servicio<S> {
    pub fn nuevo(rutas: Rutas, plasma: Plasma<S>, azar: Box<dyn Azar + Send>) -> Self {
        let (estado, aviso) = Estado::cargar(&rutas.archivo_estado());
        let mut servicio = Self {
            rutas,
            plasma,
            azar,
            estado,
            biblioteca: Biblioteca::default(),
            playlists: Vec::new(),
            en_curso: None,
            ultimo: None,
            avisos: aviso.map(|e| e.to_string()).into_iter().collect(),
        };
        servicio.recargar();
        servicio
    }

    /// Avisos no fatales acumulados (archivo dañado, playlists ilegibles…); se vacían al leerlos.
    pub fn tomar_avisos(&mut self) -> Vec<String> {
        std::mem::take(&mut self.avisos)
    }

    pub fn biblioteca(&self) -> &Biblioteca {
        &self.biblioteca
    }

    pub fn playlists(&self) -> &[Playlist] {
        &self.playlists
    }

    pub fn rutas(&self) -> &Rutas {
        &self.rutas
    }

    /// Relee biblioteca y playlists. Un fallo de lectura deja la lista vacía y un aviso.
    pub fn recargar(&mut self) {
        self.biblioteca = nucleo::desinstalar::biblioteca_visible(&self.rutas);
        let de_we = we::leer_playlists(&self.rutas.config_we()).unwrap_or_else(|e| {
            self.avisos.push(e.to_string());
            Vec::new()
        });
        let mias = Propias::leer(&self.rutas.playlists_propias()).unwrap_or_else(|e| {
            self.avisos.push(e.to_string());
            Propias::default()
        });
        self.playlists = propias::todas(&de_we, &mias);
    }

    /// Si cambió el intervalo de la playlist en curso, el próximo cambio se recalcula desde el
    /// último: con un intervalo más corto que lo ya esperado, cambia en la siguiente vuelta.
    /// El orden nuevo se usa al volver a reproducirla (no se baraja a mitad de vuelta).
    fn actualizar_intervalo(&mut self, ahora: u64) {
        let Some(e) = self.en_curso.as_mut() else {
            return;
        };
        let Some(nueva) = self
            .playlists
            .iter()
            .find(|p| p.nombre == e.playlist.nombre && p.origen == e.playlist.origen)
        else {
            return;
        };
        let antes_s = u64::from(e.playlist.ajustes.intervalo_min) * 60;
        let ahora_s = u64::from(nueva.ajustes.intervalo_min) * 60;
        if antes_s == ahora_s {
            return;
        }
        let ultimo_cambio = e.proximo.saturating_sub(antes_s);
        e.proximo = (ultimo_cambio + ahora_s).max(ahora);
        e.playlist.ajustes.intervalo_min = nueva.ajustes.intervalo_min;
    }

    /// Retoma la playlist que sonaba antes de reiniciar, sin cambiar el fondo ahora.
    pub fn reanudar(&mut self, ahora: u64) -> Resultado<()> {
        let Some(r) = self.estado.reproduccion.clone() else {
            return Ok(());
        };
        let resultado = self.preparar(&r.nombre, Some(r.origen), r.pantalla, r.posicion, ahora);
        if resultado.is_err() {
            self.estado.reproduccion = None;
            self.guardar()?;
        }
        self.ultimo = self
            .en_curso
            .as_ref()
            .and_then(|e| e.reproductor.actual().map(str::to_owned));
        resultado
    }

    pub fn atender(&mut self, peticion: Peticion, ahora: u64) -> Resultado<EstadoRotador> {
        match peticion {
            Peticion::Estado => {}
            Peticion::Poner { fondo, pantalla } => self.poner(&fondo, pantalla, ahora)?,
            Peticion::Ajustar { pantalla, cambio } => self.ajustar(pantalla, &cambio)?,
            Peticion::Motor { pantalla, motor } => self.motor(pantalla, motor)?,
            Peticion::Reproducir {
                playlist,
                origen,
                pantalla,
            } => {
                self.reproducir(&playlist, origen, pantalla, ahora)?;
            }
            Peticion::Siguiente => self.mover(ahora, |r, azar| r.siguiente(azar))?,
            Peticion::Anterior => self.mover(ahora, |r, azar| r.anterior(azar))?,
            Peticion::IrA { fondo } => {
                let en_curso = self.requiere_en_curso()?;
                if !en_curso.reproductor.ids().contains(&fondo) {
                    return Err(Error::usuario(format!(
                        "el fondo {fondo} no está en la playlist «{}»",
                        en_curso.playlist.nombre
                    )));
                }
                self.mover(ahora, |r, _| {
                    r.ir_a(&fondo);
                    fondo.clone()
                })?;
            }
            Peticion::Detener => self.detener()?,
            Peticion::Restaurar => self.restaurar()?,
            Peticion::Recargar => {
                self.recargar();
                self.actualizar_intervalo(ahora);
            }
        }
        Ok(self.estado_actual(ahora))
    }

    /// Segundos hasta el próximo cambio programado.
    pub fn espera(&self, ahora: u64) -> Option<u64> {
        self.en_curso
            .as_ref()
            .map(|e| e.proximo.saturating_sub(ahora))
    }

    /// Cambia de fondo si toca. Devuelve el error del intento, si lo hubo.
    pub fn tick(&mut self, ahora: u64) -> Resultado<()> {
        if self.espera(ahora) != Some(0) {
            return Ok(());
        }
        let resultado = self.mover(ahora, |r, azar| r.siguiente(azar));
        if resultado.is_err()
            && let Some(e) = self.en_curso.as_mut()
        {
            e.proximo = ahora + REINTENTO_S;
        }
        resultado
    }

    /// Mira qué fondo hay puesto; si alguien lo cambió a mano, la playlist sigue desde ahí.
    pub fn comprobar_externo(&mut self) -> Resultado<()> {
        let pantalla = self.en_curso.as_ref().and_then(|e| e.pantalla);
        let escritorios = self.plasma.escritorios()?;
        let actual = escritorios
            .iter()
            .filter(|e| kde::es_nuestro(&e.plugin) && pantalla.is_none_or(|p| e.pantalla == p))
            .find_map(kde::id_de);
        if actual.is_none() || actual == self.ultimo {
            return Ok(());
        }
        self.ultimo.clone_from(&actual);
        if let (Some(id), Some(e)) = (actual, self.en_curso.as_mut()) {
            e.reproductor.marcar_externo(&id);
            self.guardar_posicion()?;
        }
        Ok(())
    }

    pub fn estado_actual(&self, ahora: u64) -> EstadoRotador {
        let fondo = self.ultimo.as_deref().map(|id| FondoActual {
            id: id.to_owned(),
            titulo: self
                .biblioteca
                .por_id(id)
                .map_or_else(|| id.to_owned(), |f| f.titulo.clone()),
        });
        let reproduccion = self.en_curso.as_ref().map(|e| InfoReproduccion {
            nombre: e.playlist.nombre.clone(),
            origen: e.playlist.origen,
            pantalla: e.pantalla,
            lugar: e.reproductor.lugar().unwrap_or(0),
            total: e.reproductor.ids().len(),
            faltan: e.faltan,
            intervalo_min: e.playlist.ajustes.intervalo_min,
            orden: e.playlist.ajustes.orden,
            segundos_restantes: e.proximo.saturating_sub(ahora),
        });
        EstadoRotador {
            fondo,
            reproduccion,
            hay_respaldo: self.estado.respaldo.is_some(),
        }
    }

    /// Lee del escritorio qué fondo hay (para `estado` sin rotador).
    pub fn leer_fondo_puesto(&mut self) -> Resultado<()> {
        let escritorios = self.plasma.escritorios()?;
        self.ultimo = escritorios
            .iter()
            .filter(|e| kde::es_nuestro(&e.plugin))
            .find_map(kde::id_de);
        Ok(())
    }

    // --- interno ---------------------------------------------------------------------------

    fn fondo(&self, id: &str) -> Resultado<Fondo> {
        self.biblioteca
            .por_id(id)
            .cloned()
            .ok_or_else(|| Error::usuario(format!("no encuentro el fondo {id} (¿está instalado?)")))
    }

    fn requiere_en_curso(&self) -> Resultado<&EnCurso> {
        self.en_curso.as_ref().ok_or_else(|| {
            Error::usuario(
                "no se está reproduciendo ninguna playlist (usa: wallux reproducir <playlist>)",
            )
        })
    }

    /// Guarda el fondo de cada pantalla antes del primer cambio, para poder volver a ella.
    fn respaldar(&mut self) -> Resultado<()> {
        if self.estado.respaldo.is_none() {
            let escritorios = self.plasma.escritorios()?;
            self.estado.respaldo = Some(escritorios);
            self.guardar()?;
        }
        Ok(())
    }

    /// Pasa las pantallas al motor pedido con el mismo fondo; `restaurar` devuelve el plugin.
    fn motor(&mut self, pantalla: Option<i32>, motor: kde::Motor) -> Resultado<()> {
        let destinos = self.plasma.destinos(pantalla)?;
        self.respaldar()?;
        self.plasma.cambiar_motor(motor, &destinos)?;
        Ok(())
    }

    fn ajustar(&mut self, pantalla: Option<i32>, cambio: &CambioPantalla) -> Resultado<()> {
        cambio.validar()?;
        if cambio.vacio() {
            return Err(Error::usuario("no se indicó ningún ajuste que cambiar"));
        }
        let destinos = self.plasma.destinos(pantalla)?;
        self.respaldar()?;
        // Un respaldo de antes de que existieran los ajustes no los tiene: se completan con los de
        // ahora, que aún no se han tocado, para que «restaurar» también los devuelva.
        if let Some(respaldo) = self.estado.respaldo.as_mut()
            && respaldo.iter().any(|e| e.ajustes.is_none())
        {
            for e in respaldo.iter_mut().filter(|e| e.ajustes.is_none()) {
                e.ajustes = destinos
                    .iter()
                    .find(|d| d.id == e.id)
                    .and_then(|d| d.ajustes);
            }
            self.guardar()?;
        }
        // «Extender» solo tiene sentido en todas las pantallas a la vez.
        let destinos = if cambio.extender.is_some() && pantalla.is_some() {
            self.plasma.destinos(None)?
        } else {
            destinos
        };
        self.plasma.ajustar(cambio, &destinos)
    }

    fn aplicar(&mut self, id: &str, pantalla: Option<i32>) -> Resultado<()> {
        let fondo = self.fondo(id)?;
        let destinos = self.plasma.destinos_para_poner(pantalla)?;
        self.respaldar()?;
        self.plasma.poner(&fondo, &destinos)?;
        self.ultimo = Some(fondo.id);
        Ok(())
    }

    fn poner(&mut self, id: &str, pantalla: Option<i32>, ahora: u64) -> Resultado<()> {
        self.aplicar(id, pantalla)?;
        if let Some(e) = self.en_curso.as_mut() {
            if pantalla.is_none_or(|p| e.pantalla.is_none_or(|q| p == q)) {
                e.reproductor.marcar_externo(id);
            }
            e.proximo = ahora + u64::from(e.playlist.ajustes.intervalo_min) * 60;
            self.guardar_posicion()?;
        }
        Ok(())
    }

    fn preparar(
        &mut self,
        nombre: &str,
        origen: Option<Origen>,
        pantalla: Option<i32>,
        posicion: Posicion,
        ahora: u64,
    ) -> Resultado<()> {
        let playlist = propias::buscar(&self.playlists, nombre, origen)?.clone();
        let (hay, faltan) = self.biblioteca.resolver(&playlist.ids);
        let ids: Vec<String> = hay.iter().map(|f| f.id.clone()).collect();
        let faltan = faltan.len();
        let reproductor =
            Reproductor::nuevo(&ids, playlist.ajustes.orden, posicion).ok_or_else(|| {
                Error::usuario(format!("la playlist «{nombre}» no tiene fondos instalados"))
            })?;
        let proximo = ahora + u64::from(playlist.ajustes.intervalo_min) * 60;
        self.en_curso = Some(EnCurso {
            playlist,
            pantalla,
            reproductor,
            faltan,
            proximo,
        });
        Ok(())
    }

    fn reproducir(
        &mut self,
        nombre: &str,
        origen: Option<Origen>,
        pantalla: Option<i32>,
        ahora: u64,
    ) -> Resultado<()> {
        self.plasma.destinos_para_poner(pantalla)?;
        let anterior = self.en_curso.take();
        if let Err(e) = self.preparar(nombre, origen, pantalla, Posicion::default(), ahora) {
            self.en_curso = anterior;
            return Err(e);
        }
        let resultado = self.mover(ahora, |r, azar| r.siguiente(azar));
        if resultado.is_err() {
            self.en_curso = anterior;
        }
        resultado
    }

    fn mover(
        &mut self,
        ahora: u64,
        paso: impl FnOnce(&mut Reproductor, &mut dyn Azar) -> String,
    ) -> Resultado<()> {
        let azar = &mut *self.azar;
        let en_curso = self.en_curso.as_mut().ok_or_else(|| {
            Error::usuario(
                "no se está reproduciendo ninguna playlist (usa: wallux reproducir <playlist>)",
            )
        })?;
        let id = paso(&mut en_curso.reproductor, azar);
        en_curso.proximo = ahora + u64::from(en_curso.playlist.ajustes.intervalo_min) * 60;
        let pantalla = en_curso.pantalla;
        self.aplicar(&id, pantalla)?;
        self.guardar_posicion()
    }

    fn guardar_posicion(&mut self) -> Resultado<()> {
        self.estado.reproduccion = self.en_curso.as_ref().map(|e| Reproduccion {
            nombre: e.playlist.nombre.clone(),
            origen: e.playlist.origen,
            pantalla: e.pantalla,
            posicion: e.reproductor.posicion().clone(),
        });
        self.guardar()
    }

    fn detener(&mut self) -> Resultado<()> {
        self.en_curso = None;
        self.estado.reproduccion = None;
        self.guardar()
    }

    fn restaurar(&mut self) -> Resultado<()> {
        self.detener()?;
        let Some(respaldo) = self.estado.respaldo.clone() else {
            return Err(Error::usuario(
                "no hay nada que restaurar: el gestor no ha cambiado el fondo",
            ));
        };
        self.plasma.restaurar(&respaldo)?;
        self.estado.respaldo = None;
        self.ultimo = respaldo
            .iter()
            .filter(|e| kde::es_nuestro(&e.plugin))
            .find_map(kde::id_de);
        self.guardar()
    }

    fn guardar(&self) -> Resultado<()> {
        self.estado.guardar(&self.rutas.archivo_estado())
    }
}
