//! Selector a pantalla completa (atajo de teclado): carrusel de fondos para cambiar el de la
//! pantalla donde está el foco.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use nucleo::propias::{self, Propias};
use nucleo::protocolo::Peticion;
use nucleo::rutas::Rutas;
use nucleo::we::{self, Biblioteca};
use nucleo::{Error, Resultado};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use wegestor::cliente;

use crate::interfaz::{Carta, Selector};
use crate::{Fabrica, atender_local, miniaturas, plasma};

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

struct Estado {
    rutas: Rutas,
    shell: Fabrica,
    biblioteca: Biblioteca,
    listas: Vec<Lista>,
    lista: usize,
    actual: usize,
    pantalla: Option<i32>,
    cartas: Rc<VecModel<Carta>>,
    miniaturas: HashMap<String, Image>,
    grandes: HashMap<String, Image>,
}

thread_local! {
    static SELECTOR: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

fn con_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
    SELECTOR.with(|e| e.borrow_mut().as_mut().map(f))
}

/// Vista previa a tamaño completo (primer fotograma) para la carta del centro y el fondo.
fn imagen_grande(ruta: &PathBuf) -> Option<Image> {
    let rgba = image::open(ruta).ok()?.to_rgba8();
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        rgba.as_raw(),
        rgba.width(),
        rgba.height(),
    );
    Some(Image::from_rgba8(buffer))
}

impl Estado {
    fn ids(&self) -> &[String] {
        &self.listas[self.lista].ids
    }

    fn carta(&self, id: &str) -> Option<Carta> {
        let f = self.biblioteca.por_id(id)?;
        Some(Carta {
            id: id.into(),
            titulo: f.titulo.as_str().into(),
            tipo: f.tipo.nombre().into(),
            miniatura: self.miniaturas.get(id).cloned().unwrap_or_default(),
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
        let id = self.ids().get(self.actual).cloned();
        let fondo = id
            .as_deref()
            .and_then(|id| self.grandes.get(id).or_else(|| self.miniaturas.get(id)));
        ui.set_fondo(fondo.cloned().unwrap_or_default());
    }

    /// Carga la vista previa grande del actual y de sus vecinos inmediatos (las que se ven).
    fn precargar(&mut self) {
        let ids = self.ids();
        let desde = self.actual.saturating_sub(1);
        let hasta = (self.actual + 2).min(ids.len());
        let cercanos: Vec<String> = ids[desde..hasta].to_vec();
        for id in cercanos {
            if self.grandes.contains_key(&id) {
                continue;
            }
            if let Some(img) = self
                .biblioteca
                .por_id(&id)
                .and_then(|f| f.vista_previa.as_ref())
                .and_then(imagen_grande)
            {
                self.grandes.insert(id, img);
            }
        }
        // Solo se guardan unas pocas: cada una ocupa hasta 4 MB.
        if self.grandes.len() > 12 {
            let actual = self.ids().get(self.actual).cloned();
            self.grandes.retain(|id, _| Some(id) == actual.as_ref());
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
        self.precargar();
        self.pintar_lista(ui);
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

fn cargar_miniaturas(ui: &Selector, pendientes: Vec<(String, PathBuf)>, cache: PathBuf) {
    let debil = ui.as_weak();
    let _ = std::thread::Builder::new()
        .name("miniaturas".into())
        .spawn(move || {
            for (id, previa) in pendientes {
                let Some(rgba) = miniaturas::miniatura(&cache, &id, &previa) else {
                    continue;
                };
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                );
                let debil = debil.clone();
                let enviado = slint::invoke_from_event_loop(move || {
                    if debil.upgrade().is_none() {
                        return;
                    }
                    let imagen = Image::from_rgba8(buffer);
                    con_estado(|e| {
                        for i in 0..e.cartas.row_count() {
                            if let Some(mut c) = e.cartas.row_data(i)
                                && c.id == id.as_str()
                            {
                                c.miniatura = imagen.clone();
                                e.cartas.set_row_data(i, c);
                            }
                        }
                        e.miniaturas.insert(id, imagen);
                    });
                });
                if enviado.is_err() {
                    return;
                }
            }
        });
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
    let biblioteca = Biblioteca::leer(&rutas.carpetas_de_fondos());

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
            .filter(|e| e.plugin == kde::PLUGIN && pantalla.is_none_or(|p| e.pantalla == p))
            .find_map(kde::id_de)
    });
    let actual = puesto
        .and_then(|id| listas[0].ids.iter().position(|i| *i == id))
        .unwrap_or(0);

    // Las miniaturas en caché se leen ya (son PNG pequeños); las que faltan, en segundo plano.
    let mut cargadas = HashMap::new();
    let mut pendientes = Vec::new();
    for f in biblioteca.fondos() {
        let Some(previa) = f.vista_previa.clone() else {
            continue;
        };
        match miniaturas::en_cache(&rutas.miniaturas(), &f.id, &previa) {
            Some(rgba) => {
                let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                );
                cargadas.insert(f.id.clone(), Image::from_rgba8(buffer));
            }
            None => pendientes.push((f.id.clone(), previa)),
        }
    }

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
        miniaturas: cargadas,
        grandes: HashMap::new(),
    };
    ui.set_cartas(ModelRc::from(estado.cartas.clone()));
    estado.precargar();
    estado.pintar_lista(&ui);
    SELECTOR.with(|s| *s.borrow_mut() = Some(estado));

    conectar(&ui);
    if con_miniaturas {
        cargar_miniaturas(&ui, pendientes, rutas.miniaturas());
    }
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
