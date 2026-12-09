//! Selector a pantalla completa (atajo de teclado): carrusel de fondos para cambiar el de la
//! pantalla donde está el foco.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;

use image::RgbaImage;
use nucleo::propias::{self, Propias};
use nucleo::protocolo::Peticion;
use nucleo::rutas::Rutas;
use nucleo::we::{self, Biblioteca};
use nucleo::{Error, Resultado};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use wallux::cliente;

use crate::interfaz::{Carta, Selector};
use crate::{Fabrica, atender_local, miniaturas, plasma};

/// Tarjetas a cada lado del centro que tienen imagen cargada (el .slint muestra 8).
const ALCANCE: usize = 9;

pub struct OpcionesSelector {
    pub rutas: Rutas,
    pub shell: Fabrica,
    /// `None`: la pantalla donde está el foco (si no se puede saber, todas).
    pub pantalla: Option<i32>,
    pub miniaturas: bool,
}

/// Una lista que se puede recorrer con ↑ ↓: la biblioteca y cada playlist.
struct Lista {
    nombre: String,
    ids: Vec<String>,
}

/// Vista previa del centro: entera para el fondo y recortada en tarjeta inclinada.
struct Grande {
    fondo: Image,
    carta: Image,
}

struct Estado {
    rutas: Rutas,
    shell: Fabrica,
    biblioteca: Biblioteca,
    listas: Vec<Lista>,
    lista: usize,
    actual: usize,
    pantalla: Option<i32>,
    cartas: Rc<VecModel<Carta>>,
    /// Tarjetas inclinadas cargadas: solo las cercanas al centro, para no tener 100 en memoria.
    inclinadas: HashMap<String, Image>,
    /// Ya pedidas al hilo que genera las que faltan en caché.
    pedidas: HashSet<String>,
    generador: Option<mpsc::Sender<(String, PathBuf)>>,
    grandes: HashMap<String, Grande>,
}

thread_local! {
    static SELECTOR: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

fn con_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
    SELECTOR.with(|e| e.borrow_mut().as_mut().map(f))
}

fn imagen(rgba: &RgbaImage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    ))
}

/// Vista previa del centro (primer fotograma): entera para el fondo y en tarjeta inclinada.
fn grande(ruta: &PathBuf) -> Option<Grande> {
    let original = image::open(ruta).ok()?;
    let carta = imagen(&miniaturas::inclinar(&original, miniaturas::GRANDE));
    Some(Grande {
        fondo: imagen(&original.to_rgba8()),
        carta,
    })
}

impl Estado {
    fn ids(&self) -> &[String] {
        &self.listas[self.lista].ids
    }

    fn previa(&self, id: &str) -> Option<PathBuf> {
        self.biblioteca.por_id(id)?.vista_previa.clone()
    }

    fn carta(&self, id: &str) -> Option<Carta> {
        let f = self.biblioteca.por_id(id)?;
        Some(Carta {
            id: id.into(),
            titulo: f.titulo.as_str().into(),
            tipo: f.tipo.nombre().into(),
            miniatura: self.inclinadas.get(id).cloned().unwrap_or_default(),
        })
    }

    fn pintar_lista(&self, ui: &Selector) {
        let cartas: Vec<Carta> = self.ids().iter().filter_map(|id| self.carta(id)).collect();
        self.cartas.set_vec(cartas);
        ui.set_lista(self.listas[self.lista].nombre.as_str().into());
        self.pintar_actual(ui);
    }

    fn pintar_actual(&self, ui: &Selector) {
        ui.set_actual(i32::try_from(self.actual).unwrap_or(0));
        let g = self
            .ids()
            .get(self.actual)
            .and_then(|id| self.grandes.get(id));
        ui.set_fondo(g.map(|g| g.fondo.clone()).unwrap_or_default());
        ui.set_carta_grande(g.map(|g| g.carta.clone()).unwrap_or_default());
    }

    fn cerca(&self, id: &str) -> Option<usize> {
        let desde = self.actual.saturating_sub(ALCANCE);
        let hasta = (self.actual + ALCANCE + 1).min(self.ids().len());
        (desde..hasta).find(|&i| self.ids()[i] == id)
    }

    fn poner_inclinada(&mut self, fila: usize, id: String, img: Image) {
        if let Some(mut c) = self.cartas.row_data(fila) {
            c.miniatura = img.clone();
            self.cartas.set_row_data(fila, c);
        }
        self.inclinadas.insert(id, img);
    }

    /// Imagen de la tarjeta del centro y de las cercanas: de la caché si están, si no se piden al
    /// hilo generador. Se sueltan las que se alejaron.
    fn precargar(&mut self) {
        let desde = self.actual.saturating_sub(ALCANCE);
        let hasta = (self.actual + ALCANCE + 1).min(self.ids().len());
        let cercanas: Vec<String> = self.ids()[desde..hasta].to_vec();

        let lejanas: Vec<String> = self
            .inclinadas
            .keys()
            .filter(|id| !cercanas.contains(id))
            .cloned()
            .collect();
        for id in lejanas {
            self.inclinadas.remove(&id);
            if let Some(fila) = self.ids().iter().position(|i| *i == id)
                && let Some(mut c) = self.cartas.row_data(fila)
            {
                c.miniatura = Image::default();
                self.cartas.set_row_data(fila, c);
            }
        }

        let cache = self.rutas.miniaturas();
        for (fila, id) in (desde..).zip(cercanas) {
            if self.inclinadas.contains_key(&id) {
                continue;
            }
            let Some(previa) = self.previa(&id) else {
                continue;
            };
            let guardada =
                miniaturas::en_cache(&miniaturas::cache_inclinadas(&cache), &id, &previa);
            if let Some(rgba) = guardada {
                self.poner_inclinada(fila, id, imagen(&rgba));
            } else if let Some(generador) = &self.generador
                && self.pedidas.insert(id.clone())
            {
                let _ = generador.send((id, previa));
            }
        }

        if let Some(id) = self.ids().get(self.actual).cloned()
            && !self.grandes.contains_key(&id)
            && let Some(g) = self.previa(&id).as_ref().and_then(grande)
        {
            // Cada una ocupa hasta 4 MB: se guardan solo las últimas vistas.
            if self.grandes.len() >= 6 {
                self.grandes.clear();
            }
            self.grandes.insert(id, g);
        }
    }

    fn mover(&mut self, ui: &Selector, paso: i32) {
        let total = self.ids().len();
        if total == 0 {
            return;
        }
        let nuevo = i64::try_from(self.actual).unwrap_or(0) + i64::from(paso);
        self.actual =
            usize::try_from(nuevo.clamp(0, i64::try_from(total - 1).unwrap_or(0))).unwrap_or(0);
        self.precargar();
        self.pintar_actual(ui);
    }

    fn cambiar_lista(&mut self, ui: &Selector, paso: i32) {
        let n = i32::try_from(self.listas.len()).unwrap_or(1);
        let i = (i32::try_from(self.lista).unwrap_or(0) + paso).rem_euclid(n);
        self.lista = usize::try_from(i).unwrap_or(0);
        self.actual = 0;
        self.inclinadas.clear();
        self.pintar_lista(ui);
        self.precargar();
        self.pintar_actual(ui);
    }

    fn poner(&self, todas: bool) -> Resultado<()> {
        let fondo = self
            .ids()
            .get(self.actual)
            .cloned()
            .ok_or_else(|| Error::usuario("no hay ningún fondo elegido"))?;
        let peticion = Peticion::Poner {
            fondo,
            pantalla: if todas { None } else { self.pantalla },
        };
        if cliente::pedir(&self.rutas.socket(), peticion.clone())?.is_none() {
            atender_local(&self.rutas, &self.shell, peticion)?;
        }
        Ok(())
    }
}

/// Hilo que genera las tarjetas inclinadas que faltan en caché, en el orden en que se piden.
fn generador(cache: PathBuf) -> Option<mpsc::Sender<(String, PathBuf)>> {
    let (enviar, recibir) = mpsc::channel::<(String, PathBuf)>();
    std::thread::Builder::new()
        .name("miniaturas".into())
        .spawn(move || {
            for (id, previa) in recibir {
                let Some(rgba) = miniaturas::inclinada(&cache, &id, &previa) else {
                    continue;
                };
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                );
                let enviado = slint::invoke_from_event_loop(move || {
                    con_estado(|e| {
                        e.pedidas.remove(&id);
                        if let Some(fila) = e.cerca(&id) {
                            e.poner_inclinada(fila, id, Image::from_rgba8(buffer));
                        }
                    });
                });
                if enviado.is_err() {
                    return;
                }
            }
        })
        .ok()?;
    Some(enviar)
}

pub fn montar_selector(opciones: OpcionesSelector) -> Result<Selector, slint::PlatformError> {
    let OpcionesSelector {
        rutas,
        shell,
        pantalla,
        miniaturas: con_miniaturas,
    } = opciones;
    let ui = Selector::new()?;
    let plasma = plasma(&rutas, &shell);
    let pantalla = pantalla.or_else(|| plasma.pantalla_activa());
    let biblioteca = nucleo::desinstalar::biblioteca_visible(&rutas);

    let mut listas = vec![Lista {
        nombre: "Biblioteca".into(),
        ids: biblioteca.fondos().iter().map(|f| f.id.clone()).collect(),
    }];
    let de_we = we::leer_playlists(&rutas.config_we()).unwrap_or_default();
    let mias = Propias::leer(&rutas.playlists_propias()).unwrap_or_default();
    for p in propias::todas(&de_we, &mias) {
        let ids = biblioteca
            .resolver(&p.ids)
            .0
            .iter()
            .map(|f| f.id.clone())
            .collect();
        listas.push(Lista {
            nombre: format!("{} ({})", p.nombre, p.origen.nombre()),
            ids,
        });
    }

    // Se empieza en el fondo que ya tiene la pantalla.
    let puesto = plasma.escritorios().ok().and_then(|lista| {
        lista
            .iter()
            .filter(|e| kde::es_nuestro(&e.plugin) && pantalla.is_none_or(|p| e.pantalla == p))
            .find_map(kde::id_de)
    });
    let actual = puesto
        .and_then(|id| listas[0].ids.iter().position(|i| *i == id))
        .unwrap_or(0);

    ui.set_pantalla(
        pantalla
            .map_or_else(
                || "Todas las pantallas".to_owned(),
                |p| format!("Pantalla {p}"),
            )
            .into(),
    );
    let mut estado = Estado {
        rutas: rutas.clone(),
        shell,
        biblioteca,
        listas,
        lista: 0,
        actual,
        pantalla,
        cartas: Rc::new(VecModel::default()),
        inclinadas: HashMap::new(),
        pedidas: HashSet::new(),
        generador: if con_miniaturas {
            generador(rutas.miniaturas())
        } else {
            None
        },
        grandes: HashMap::new(),
    };
    ui.set_cartas(ModelRc::from(estado.cartas.clone()));
    estado.pintar_lista(&ui);
    estado.precargar();
    estado.pintar_actual(&ui);
    SELECTOR.with(|s| *s.borrow_mut() = Some(estado));

    conectar(&ui);
    Ok(ui)
}

fn conectar(ui: &Selector) {
    let debil = ui.as_weak();
    ui.on_mover(move |paso| {
        if let Some(ui) = debil.upgrade() {
            con_estado(|e| e.mover(&ui, paso));
        }
    });
    let debil = ui.as_weak();
    ui.on_cambiar_lista(move |paso| {
        if let Some(ui) = debil.upgrade() {
            con_estado(|e| e.cambiar_lista(&ui, paso));
        }
    });
    let debil = ui.as_weak();
    ui.on_poner(move |todas| {
        let Some(ui) = debil.upgrade() else {
            return;
        };
        match con_estado(|e| e.poner(todas)) {
            Some(Ok(())) => {
                let _ = ui.hide();
                let _ = slint::quit_event_loop();
            }
            Some(Err(error)) => ui.set_mensaje(error.to_string().into()),
            None => {}
        }
    });
    let debil = ui.as_weak();
    ui.on_cerrar(move || {
        if let Some(ui) = debil.upgrade() {
            let _ = ui.hide();
        }
        let _ = slint::quit_event_loop();
    });
}
