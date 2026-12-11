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

/// Si dos destinos (`None` = todas las pantallas) comparten alguna.
fn se_pisan(a: Option<i32>, b: Option<i32>) -> bool {
    a.is_none() || b.is_none() || a == b
}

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
    /// Una para todas las pantallas, o una por pantalla.
    en_curso: Vec<EnCurso>,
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
            en_curso: Vec::new(),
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

    /// Si cambió el intervalo de una playlist en curso, el próximo cambio se recalcula desde el
    /// último: con un intervalo más corto que lo ya esperado, cambia en la siguiente vuelta.
    /// El orden nuevo se usa al volver a reproducirla (no se baraja a mitad de vuelta).
    fn actualizar_intervalo(&mut self, ahora: u64) {
        for e in &mut self.en_curso {
            let Some(nueva) = self
                .playlists
                .iter()
                .find(|p| p.nombre == e.playlist.nombre && p.origen == e.playlist.origen)
            else {
                continue;
            };
            let antes_s = u64::from(e.playlist.ajustes.intervalo_min) * 60;
            let ahora_s = u64::from(nueva.ajustes.intervalo_min) * 60;
            if antes_s == ahora_s {
                continue;
            }
            let ultimo_cambio = e.proximo.saturating_sub(antes_s);
            e.proximo = (ultimo_cambio + ahora_s).max(ahora);
            e.playlist.ajustes.intervalo_min = nueva.ajustes.intervalo_min;
        }
    }

    /// Si a una playlist en curso le añadiste o quitaste fondos (o se instaló o desinstaló alguno),
    /// sigue con la lista nueva desde donde iba, sin cambiar el fondo ni la hora del próximo.
    fn actualizar_fondos(&mut self, ahora: u64) {
        let viejos = std::mem::take(&mut self.en_curso);
        for e in viejos {
            let (hay, _) = self.biblioteca.resolver(
                propias::buscar(&self.playlists, &e.playlist.nombre, Some(e.playlist.origen))
                    .map(|p| p.ids.as_slice())
                    .unwrap_or_default(),
            );
            let ids: Vec<&str> = hay.iter().map(|f| f.id.as_str()).collect();
            if ids
                == e.reproductor
                    .ids()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
            {
                self.en_curso.push(e);
                continue;
            }
            match self.preparar(
                &e.playlist.nombre,
                Some(e.playlist.origen),
                e.pantalla,
                e.reproductor.posicion().clone(),
                ahora,
            ) {
                Ok(nueva) => self.en_curso.push(EnCurso {
                    proximo: e.proximo,
                    ..nueva
                }),
                // Sin fondos instalados: sigue con lo que tenía hasta que se pare.
                Err(_) => self.en_curso.push(e),
            }
        }
    }

    /// Retoma las playlists que sonaban antes de reiniciar, sin cambiar el fondo ahora.
    pub fn reanudar(&mut self, ahora: u64) -> Resultado<()> {
        let guardadas: Vec<Reproduccion> = (self.estado.reproduccion.iter())
            .chain(&self.estado.otras)
            .cloned()
            .collect();
        let mut resultado = Ok(());
        for r in guardadas {
            match self.preparar(&r.nombre, Some(r.origen), r.pantalla, r.posicion, ahora) {
                Ok(e) => self.en_curso.push(e),
                Err(e) => resultado = Err(e),
            }
        }
        if resultado.is_err() {
            self.guardar_posicion()?;
        }
        self.ultimo = self
            .en_curso
            .first()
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
            Peticion::Siguiente => self.mover(ahora, |_| true, |r, azar| r.siguiente(azar))?,
            Peticion::Anterior => self.mover(ahora, |_| true, |r, azar| r.anterior(azar))?,
            Peticion::IrA { fondo } => {
                self.requiere_en_curso()?;
                let esta = |e: &EnCurso| e.reproductor.ids().contains(&fondo);
                if !self.en_curso.iter().any(esta) {
                    let nombres: Vec<&str> = self
                        .en_curso
                        .iter()
                        .map(|e| e.playlist.nombre.as_str())
                        .collect();
                    return Err(Error::usuario(format!(
                        "el fondo {fondo} no está en la playlist «{}»",
                        nombres.join("» ni en «")
                    )));
                }
                self.mover(ahora, esta, |r, _| {
                    r.ir_a(&fondo);
                    fondo.clone()
                })?;
            }
            Peticion::Detener => self.detener()?,
            Peticion::Restaurar => self.restaurar()?,
            Peticion::Recargar => {
                self.recargar();
                self.actualizar_intervalo(ahora);
                self.actualizar_fondos(ahora);
            }
        }
        Ok(self.estado_actual(ahora))
    }

    /// Segundos hasta el próximo cambio programado.
    pub fn espera(&self, ahora: u64) -> Option<u64> {
        self.en_curso
            .iter()
            .map(|e| e.proximo.saturating_sub(ahora))
            .min()
    }

    /// Cambia de fondo si toca. Devuelve el error del intento, si lo hubo.
    pub fn tick(&mut self, ahora: u64) -> Resultado<()> {
        if self.espera(ahora) != Some(0) {
            return Ok(());
        }
        let resultado = self.mover(ahora, |e| e.proximo <= ahora, |r, azar| r.siguiente(azar));
        if resultado.is_err() {
            for e in &mut self.en_curso {
                e.proximo = e.proximo.max(ahora + REINTENTO_S);
            }
        }
        resultado
    }

    /// Mira qué fondo hay puesto; si alguien lo cambió a mano, cada playlist sigue desde ahí.
    pub fn comprobar_externo(&mut self) -> Resultado<()> {
        let escritorios = self.plasma.escritorios()?;
        let puesto = |pantalla: Option<i32>| {
            escritorios
                .iter()
                .filter(|e| kde::es_nuestro(&e.plugin) && pantalla.is_none_or(|p| e.pantalla == p))
                .find_map(kde::id_de)
        };
        let mut cambio = false;
        for e in &mut self.en_curso {
            if let Some(id) = puesto(e.pantalla)
                && e.reproductor.actual() != Some(id.as_str())
            {
                e.reproductor.marcar_externo(&id);
                cambio = true;
            }
        }
        if let Some(id) = puesto(self.en_curso.first().and_then(|e| e.pantalla)) {
            self.ultimo = Some(id);
        }
        if cambio {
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
        let mut infos = self.en_curso.iter().map(|e| InfoReproduccion {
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
            reproduccion: infos.next(),
            otras: infos.collect(),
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

    fn requiere_en_curso(&self) -> Resultado<()> {
        if self.en_curso.is_empty() {
            return Err(Error::usuario(
                "no se está reproduciendo ninguna playlist (usa: wallux reproducir <playlist>)",
            ));
        }
        Ok(())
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
        // Con un fondo distinto en cada pantalla ya no hay nada que extender.
        if pantalla.is_some() {
            self.extender(false)?;
        }
        let mut cambio = false;
        for e in &mut self.en_curso {
            if se_pisan(e.pantalla, pantalla) {
                e.reproductor.marcar_externo(id);
                e.proximo = ahora + u64::from(e.playlist.ajustes.intervalo_min) * 60;
                cambio = true;
            }
        }
        if cambio {
            self.guardar_posicion()?;
        }
        Ok(())
    }

    /// Extiende el fondo por todas las pantallas, o deja de hacerlo. Si ya está así, no hace nada.
    fn extender(&mut self, si: bool) -> Resultado<()> {
        let distinto = (self.plasma.destinos(None)?.iter())
            .any(|e| e.ajustes.is_some_and(|a| a.extender != si));
        if !distinto {
            return Ok(());
        }
        self.ajustar(
            None,
            &CambioPantalla {
                extender: Some(si),
                ..CambioPantalla::default()
            },
        )
    }

    fn preparar(
        &mut self,
        nombre: &str,
        origen: Option<Origen>,
        pantalla: Option<i32>,
        posicion: Posicion,
        ahora: u64,
    ) -> Resultado<EnCurso> {
        let playlist = propias::buscar(&self.playlists, nombre, origen)?.clone();
        let (hay, faltan) = self.biblioteca.resolver(&playlist.ids);
        let ids: Vec<String> = hay.iter().map(|f| f.id.clone()).collect();
        let faltan = faltan.len();
        let reproductor =
            Reproductor::nuevo(&ids, playlist.ajustes.orden, posicion).ok_or_else(|| {
                Error::usuario(format!("la playlist «{nombre}» no tiene fondos instalados"))
            })?;
        let proximo = ahora + u64::from(playlist.ajustes.intervalo_min) * 60;
        Ok(EnCurso {
            playlist,
            pantalla,
            reproductor,
            faltan,
            proximo,
        })
    }

    fn reproducir(
        &mut self,
        nombre: &str,
        origen: Option<Origen>,
        pantalla: Option<i32>,
        ahora: u64,
    ) -> Resultado<()> {
        let playlist = propias::buscar(&self.playlists, nombre, origen)?;
        let extendida = playlist.extender;
        let pantalla = if extendida {
            None
        } else {
            pantalla.or(playlist.pantalla)
        };
        self.plasma.destinos_para_poner(pantalla)?;
        let nueva = self.preparar(nombre, origen, pantalla, Posicion::default(), ahora)?;
        // La nueva sustituye a las que usan su pantalla; las de otras pantallas siguen.
        let (pisadas, siguen): (Vec<_>, Vec<_>) = std::mem::take(&mut self.en_curso)
            .into_iter()
            .partition(|e| se_pisan(e.pantalla, pantalla));
        let venia_extendida = pisadas.iter().any(|e| e.playlist.extender);
        self.en_curso = siguen;
        self.en_curso.push(nueva);
        let n = self.en_curso.len() - 1;
        let mut resultado = self.mover_una(n, ahora, |r, azar| r.siguiente(azar));
        // Un «extender» puesto a mano se respeta en las playlists que no dicen nada.
        if resultado.is_ok() && (extendida || pantalla.is_some() || venia_extendida) {
            resultado = self.extender(extendida);
        }
        if resultado.is_err() {
            self.en_curso.pop();
            self.en_curso.extend(pisadas);
        }
        self.guardar_posicion()?;
        resultado
    }

    /// Mueve las playlists en curso que cumplan `cuales`.
    fn mover(
        &mut self,
        ahora: u64,
        cuales: impl Fn(&EnCurso) -> bool,
        paso: impl Fn(&mut Reproductor, &mut dyn Azar) -> String,
    ) -> Resultado<()> {
        self.requiere_en_curso()?;
        let mut resultado = Ok(());
        // Al revés, para que el «último fondo» sea el de la primera.
        for i in (0..self.en_curso.len()).rev() {
            if cuales(&self.en_curso[i])
                && let Err(e) = self.mover_una(i, ahora, &paso)
            {
                resultado = Err(e);
            }
        }
        self.guardar_posicion()?;
        resultado
    }

    fn mover_una(
        &mut self,
        i: usize,
        ahora: u64,
        paso: impl Fn(&mut Reproductor, &mut dyn Azar) -> String,
    ) -> Resultado<()> {
        let e = &mut self.en_curso[i];
        let id = paso(&mut e.reproductor, &mut *self.azar);
        e.proximo = ahora + u64::from(e.playlist.ajustes.intervalo_min) * 60;
        let pantalla = e.pantalla;
        self.aplicar(&id, pantalla)
    }

    fn guardar_posicion(&mut self) -> Resultado<()> {
        let mut todas = self.en_curso.iter().map(|e| Reproduccion {
            nombre: e.playlist.nombre.clone(),
            origen: e.playlist.origen,
            pantalla: e.pantalla,
            posicion: e.reproductor.posicion().clone(),
        });
        self.estado.reproduccion = todas.next();
        self.estado.otras = todas.collect();
        self.guardar()
    }

    fn detener(&mut self) -> Resultado<()> {
        self.en_curso.clear();
        self.estado.reproduccion = None;
        self.estado.otras.clear();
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
