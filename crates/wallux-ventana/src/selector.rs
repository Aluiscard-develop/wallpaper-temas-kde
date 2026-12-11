//! Selector a pantalla completa (atajo de teclado): carrusel o rejilla de fondos para cambiar el
//! de la pantalla donde está el foco. Busca, filtra por tipo y favoritos, y ordena; lo que
//! recuerda entre usos está en `nucleo::selector`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;

use image::RgbaImage;
use nucleo::propias::{self, Propias};
use nucleo::protocolo::Peticion;
use nucleo::rutas::Rutas;
use nucleo::selector::{self as preferencias, Modo, Preferencias, Vista};
use nucleo::we::{self, Biblioteca, Fondo};
use nucleo::{Error, Resultado};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use wallux::cliente;

use crate::idioma::{self, tr, trf};
use crate::interfaz::{Carta, Selector};
use crate::miniaturas::Forma;
use crate::vivo::{self, Vivo};
use crate::{Fabrica, atender_local, miniaturas, plasma};

/// Tarjetas a cada lado del centro que tienen imagen cargada en el carrusel (el .slint muestra 8).
const ALCANCE: usize = 9;
/// Tiempo quieto en una tarjeta antes de que empiece su vista previa animada.
const ESPERA_VIVO: std::time::Duration = std::time::Duration::from_millis(350);
/// Lo que dura la animación al poner un fondo (`salida` en el .slint) antes de cerrar.
const DURA_PONER: std::time::Duration = std::time::Duration::from_millis(720);

/// Forma de las tarjetas de cada modo.
fn forma(modo: Modo) -> Forma {
    match modo {
        Modo::Carrusel => Forma::Inclinada,
        Modo::Rejilla => Forma::Cuadrada,
        Modo::Panal => Forma::Hexagono,
        Modo::Profundidad | Modo::Abanico | Modo::Rueda | Modo::Pila => Forma::Plana,
    }
}

/// Fecha de instalación de un fondo, para el orden «recién instalados».
fn instalado(fondo: &Fondo) -> Option<std::time::SystemTime> {
    std::fs::metadata(&fondo.carpeta)
        .and_then(|m| m.modified())
        .ok()
}

fn semilla() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| u64::from(d.subsec_nanos()) ^ d.as_secs())
}

pub struct OpcionesSelector {
    pub rutas: Rutas,
    pub shell: Fabrica,
    /// `None`: la pantalla donde está el foco (si no se puede saber, todas).
    pub pantalla: Option<i32>,
    pub miniaturas: bool,
    /// Esquema de color de Plasma, para la tecla T (las pruebas pasan un doble).
    pub colores: Rc<dyn kde::colores::Colores>,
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

/// Imagen de tarjeta que falta en caché, en la forma del modo en que se pidió.
struct Pedido {
    id: String,
    previa: PathBuf,
    forma: Forma,
}

struct Estado {
    rutas: Rutas,
    shell: Fabrica,
    colores: Rc<dyn kde::colores::Colores>,
    biblioteca: Biblioteca,
    listas: Vec<Lista>,
    lista: usize,
    /// Los ids de la lista que pasan la vista (búsqueda, tipo, favoritos), en su orden.
    visibles: Vec<String>,
    vista: Vista,
    preferencias: Preferencias,
    /// Tarjetas a cada lado de la elegida con imagen cargada; depende del modo y del tamaño.
    alcance: usize,
    volteada: bool,
    actual: usize,
    pantalla: Option<i32>,
    cartas: Rc<VecModel<Carta>>,
    /// Imágenes de tarjeta cargadas (inclinadas en el carrusel, cuadradas en la rejilla): solo
    /// las cercanas a la elegida, para no tener cientos en memoria.
    imagenes: HashMap<String, Image>,
    /// Ya pedidas al hilo que genera las que faltan en caché.
    pedidas: HashSet<String>,
    generador: Option<mpsc::Sender<Pedido>>,
    grandes: HashMap<String, Grande>,
    /// Animación de entrada de la última vez (para que «al azar» no la repita).
    entrada: Option<usize>,
    /// Vista previa animada de la elegida, si hay; la espera antes de arrancarla, y un número
    /// que cambia con cada tarjeta para tirar los cuadros que llegan tarde.
    vivo: Option<Vivo>,
    espera: slint::Timer,
    turno: u64,
    ui: slint::Weak<Selector>,
}

thread_local! {
    static SELECTOR: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

fn con_estado<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
    SELECTOR.with(|e| e.borrow_mut().as_mut().map(f))
}

fn buffer(rgba: &RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height())
}

fn imagen(rgba: &RgbaImage) -> Image {
    Image::from_rgba8(buffer(rgba))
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
        &self.visibles
    }

    fn modo(&self) -> Modo {
        self.preferencias.modo
    }

    fn guardar_preferencias(&self, ui: &Selector) {
        if let Err(error) = self.preferencias.guardar(&self.rutas.selector()) {
            ui.set_mensaje(error.to_string().into());
        }
    }

    fn previa(&self, id: &str) -> Option<PathBuf> {
        self.biblioteca.por_id(id)?.vista_previa.clone()
    }

    fn carta(&self, id: &str) -> Option<Carta> {
        let f = self.biblioteca.por_id(id)?;
        Some(Carta {
            id: id.into(),
            titulo: f.titulo.as_str().into(),
            tipo: tr(f.tipo.nombre()).into(),
            favorito: self.preferencias.es_favorito(id),
            miniatura: self.imagenes.get(id).cloned().unwrap_or_default(),
        })
    }

    fn pintar_lista(&self, ui: &Selector) {
        let cartas: Vec<Carta> = self.ids().iter().filter_map(|id| self.carta(id)).collect();
        self.cartas.set_vec(cartas);
        ui.set_lista(self.listas[self.lista].nombre.as_str().into());
        ui.set_modo(i32::try_from(self.modo().indice()).unwrap_or(0));
        let tipo = tr(self.vista.tipo.map_or("todos", |t| t.nombre()));
        let favoritos = if self.vista.solo_favoritos {
            tr("  ·  ★ solo favoritos")
        } else {
            ""
        };
        ui.set_filtros(
            trf(
                "{}  ·  Tipo: {}  ·  Orden: {}{}",
                &[
                    &tr(self.modo().nombre()),
                    &tipo,
                    &tr(self.vista.orden.nombre()),
                    &favoritos,
                ],
            )
            .into(),
        );
        self.pintar_actual(ui);
    }

    /// Texto del reverso de la tarjeta elegida.
    fn detalles(&self) -> String {
        let Some(f) = self
            .ids()
            .get(self.actual)
            .and_then(|id| self.biblioteca.por_id(id))
        else {
            return String::new();
        };
        let procedencia = match nucleo::desinstalar::procedencia(&self.rutas, f) {
            nucleo::desinstalar::Procedencia::Workshop => "Steam Workshop",
            nucleo::desinstalar::Procedencia::Propio => tr("Proyecto propio"),
            nucleo::desinstalar::Procedencia::Incluido => tr("Incluido con Wallpaper Engine"),
        };
        let etiquetas = if f.etiquetas.is_empty() {
            tr("sin etiquetas").to_owned()
        } else {
            f.etiquetas.join(", ")
        };
        let favorito = if self.preferencias.es_favorito(&f.id) {
            tr("\n★ Favorito")
        } else {
            ""
        };
        trf(
            "Tipo: {}\nEtiquetas: {}\nOrigen: {}\nId: {}\nCarpeta: {}{}",
            &[
                &tr(f.tipo.nombre()),
                &etiquetas,
                &procedencia,
                &f.id,
                &f.carpeta.display(),
                &favorito,
            ],
        )
    }

    fn pintar_actual(&self, ui: &Selector) {
        ui.set_actual(i32::try_from(self.actual).unwrap_or(0));
        ui.set_volteada(self.volteada);
        ui.set_detalles(if self.volteada {
            self.detalles().into()
        } else {
            "".into()
        });
        let g = self
            .ids()
            .get(self.actual)
            .and_then(|id| self.grandes.get(id));
        ui.set_fondo(g.map(|g| g.fondo.clone()).unwrap_or_default());
        ui.set_carta_grande(g.map(|g| g.carta.clone()).unwrap_or_default());
    }

    fn rango(&self) -> std::ops::Range<usize> {
        let desde = self.actual.saturating_sub(self.alcance);
        let hasta = (self.actual + self.alcance + 1).min(self.ids().len());
        desde..hasta
    }

    fn cerca(&self, id: &str) -> Option<usize> {
        self.rango().find(|&i| self.ids()[i] == id)
    }

    fn poner_imagen(&mut self, fila: usize, id: String, img: Image) {
        if let Some(mut c) = self.cartas.row_data(fila) {
            c.miniatura = img.clone();
            self.cartas.set_row_data(fila, c);
        }
        self.imagenes.insert(id, img);
    }

    /// Cuántas tarjetas a cada lado se cargan: en la rejilla, las de las filas a la vista y una
    /// fila más por arriba y por abajo.
    fn medir(&mut self, ui: &Selector) {
        self.alcance = if self.modo().es_cuadricula() {
            let columnas = usize::try_from(ui.get_columnas().max(1)).unwrap_or(1);
            let filas = usize::try_from(ui.get_filas().max(1)).unwrap_or(1);
            columnas * (filas + 1)
        } else {
            ALCANCE
        };
    }

    /// Imagen de la tarjeta elegida y de las cercanas: de la caché si están, si no se piden al
    /// hilo generador. Se sueltan las que se alejaron.
    fn precargar(&mut self) {
        let cercanas: Vec<String> = self.ids()[self.rango()].to_vec();
        let desde = self.rango().start;

        let lejanas: Vec<String> = self
            .imagenes
            .keys()
            .filter(|id| !cercanas.contains(id))
            .cloned()
            .collect();
        for id in lejanas {
            self.imagenes.remove(&id);
            if let Some(fila) = self.ids().iter().position(|i| *i == id)
                && let Some(mut c) = self.cartas.row_data(fila)
            {
                c.miniatura = Image::default();
                self.cartas.set_row_data(fila, c);
            }
        }

        let forma = forma(self.modo());
        let cache = forma.cache(&self.rutas.miniaturas());
        for (fila, id) in (desde..).zip(cercanas) {
            if self.imagenes.contains_key(&id) {
                continue;
            }
            let Some(previa) = self.previa(&id) else {
                continue;
            };
            if let Some(rgba) = miniaturas::en_cache(&cache, &id, &previa) {
                self.poner_imagen(fila, id, imagen(&rgba));
            } else if let Some(generador) = &self.generador
                && self.pedidas.insert(id.clone())
            {
                let _ = generador.send(Pedido { id, previa, forma });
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
        self.ir_a(
            ui,
            usize::try_from(nuevo.clamp(0, i64::try_from(total - 1).unwrap_or(0))).unwrap_or(0),
        );
    }

    fn ir_a(&mut self, ui: &Selector, indice: usize) {
        self.actual = indice;
        self.volteada = false;
        self.medir(ui);
        self.precargar();
        self.pintar_actual(ui);
        self.preparar_vivo(ui);
    }

    /// La ventana ya tiene su tamaño (o cambió): en la rejilla y el panal caben otras tantas.
    fn remedir(&mut self, ui: &Selector) {
        self.medir(ui);
        self.precargar();
    }

    /// Para la vista previa animada de la anterior y, si la elegida se queda un rato, arranca la
    /// suya.
    fn preparar_vivo(&mut self, ui: &Selector) {
        self.vivo = None;
        self.turno += 1;
        ui.set_hay_vivo(false);
        self.espera.stop();
        let Some(fuente) = self
            .ids()
            .get(self.actual)
            .and_then(|id| self.biblioteca.por_id(id))
            .and_then(vivo::Fuente::de)
        else {
            return;
        };
        if !self.miniaturas() {
            return;
        }
        let turno = self.turno;
        self.espera
            .start(slint::TimerMode::SingleShot, ESPERA_VIVO, move || {
                con_estado(|e| e.arrancar_vivo(fuente.clone(), turno));
            });
    }

    /// Con las miniaturas apagadas (pruebas) tampoco hay vista previa animada.
    fn miniaturas(&self) -> bool {
        self.generador.is_some()
    }

    fn arrancar_vivo(&mut self, fuente: vivo::Fuente, turno: u64) {
        if turno != self.turno {
            return;
        }
        let inclinar = self.modo() == Modo::Carrusel;
        let debil = self.ui.clone();
        // Si la interfaz no ha pintado el cuadro anterior se salta este, en vez de acumularlos.
        let en_camino = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.vivo = vivo::arrancar(fuente, move |cuadro| {
            use std::sync::atomic::Ordering;
            if en_camino.swap(true, Ordering::AcqRel) {
                return true;
            }
            let carta = inclinar.then(|| {
                let mut c = cuadro.clone();
                miniaturas::recortar_inclinada(&mut c);
                buffer(&c)
            });
            let plano = buffer(&cuadro);
            let listo = en_camino.clone();
            let debil = debil.clone();
            slint::invoke_from_event_loop(move || {
                listo.store(false, Ordering::Release);
                let vigente = con_estado(|e| e.turno == turno).unwrap_or(false);
                if let (true, Some(ui)) = (vigente, debil.upgrade()) {
                    let plano = Image::from_rgba8(plano);
                    ui.set_vivo_carta(carta.map_or_else(|| plano.clone(), Image::from_rgba8));
                    ui.set_vivo(plano);
                    ui.set_hay_vivo(true);
                }
            })
            .is_ok()
        });
    }

    /// Vuelve a calcular qué fondos se ven, quedándose en el elegido si sigue a la vista.
    fn recalcular(&mut self, ui: &Selector) {
        let elegido = self.ids().get(self.actual).cloned();
        self.visibles = self.vista.aplicar(
            &self.listas[self.lista].ids,
            &self.biblioteca,
            &self.preferencias,
            instalado,
        );
        self.actual = elegido
            .and_then(|id| self.visibles.iter().position(|v| *v == id))
            .unwrap_or(0);
        self.volteada = false;
        self.pintar_lista(ui);
        self.medir(ui);
        self.precargar();
        self.pintar_actual(ui);
        self.preparar_vivo(ui);
    }

    /// Repite la animación de entrada de las tarjetas con el estilo que toque.
    fn entrar(&mut self, ui: &Selector) {
        let estilo = self.preferencias.entrada.elegir(self.entrada, semilla());
        self.entrada = Some(estilo);
        ui.set_estilo_entrada(i32::try_from(estilo).unwrap_or(0));
        ui.invoke_entrar();
    }

    fn cambiar_entrada(&mut self, ui: &Selector, paso: i32) {
        self.preferencias.entrada = self.preferencias.entrada.mover(paso);
        self.guardar_preferencias(ui);
        ui.set_mensaje(
            trf(
                "Animación al abrir: {}",
                &[&tr(self.preferencias.entrada.nombre())],
            )
            .into(),
        );
        self.entrar(ui);
    }

    fn cambiar_al_poner(&mut self, ui: &Selector, paso: i32) {
        self.preferencias.al_poner = self.preferencias.al_poner.mover(paso);
        self.guardar_preferencias(ui);
        ui.set_mensaje(
            trf(
                "Animación al poner: {}",
                &[&tr(self.preferencias.al_poner.nombre())],
            )
            .into(),
        );
    }

    fn cambiar_lista(&mut self, ui: &Selector, paso: i32) {
        let n = i32::try_from(self.listas.len()).unwrap_or(1);
        let i = (i32::try_from(self.lista).unwrap_or(0) + paso).rem_euclid(n);
        self.lista = usize::try_from(i).unwrap_or(0);
        self.visibles.clear();
        self.recalcular(ui);
        self.entrar(ui);
    }

    fn azar(&mut self, ui: &Selector) {
        let i = preferencias::otro_al_azar(self.ids().len(), self.actual, semilla());
        self.ir_a(ui, i);
    }

    fn favorito(&mut self, ui: &Selector) {
        let Some(id) = self.ids().get(self.actual).cloned() else {
            return;
        };
        let marcado = self.preferencias.alternar_favorito(&id);
        self.guardar_preferencias(ui);
        if self.vista.solo_favoritos && !marcado {
            self.recalcular(ui);
            return;
        }
        if let Some(mut c) = self.cartas.row_data(self.actual) {
            c.favorito = marcado;
            self.cartas.set_row_data(self.actual, c);
        }
        self.pintar_actual(ui);
    }

    fn solo_favoritos(&mut self, ui: &Selector) {
        self.vista.solo_favoritos = !self.vista.solo_favoritos;
        self.recalcular(ui);
    }

    fn cambiar_tipo(&mut self, ui: &Selector, paso: i32) {
        self.vista.tipo = preferencias::mover_tipo(self.vista.tipo, paso);
        self.recalcular(ui);
    }

    fn cambiar_orden(&mut self, ui: &Selector, paso: i32) {
        self.vista.orden = self.vista.orden.mover(paso);
        self.preferencias.orden = self.vista.orden;
        self.guardar_preferencias(ui);
        self.recalcular(ui);
    }

    fn cambiar_modo(&mut self, ui: &Selector, paso: i32) {
        self.preferencias.modo = self.modo().mover(paso);
        self.guardar_preferencias(ui);
        // Las imágenes cargadas son de otra forma.
        self.imagenes.clear();
        self.pedidas.clear();
        self.recalcular(ui);
        self.entrar(ui);
    }

    fn voltear(&mut self, ui: &Selector) {
        self.volteada = !self.volteada && !self.ids().is_empty();
        self.pintar_actual(ui);
    }

    fn buscar(&mut self, ui: &Selector, texto: &str) {
        texto.clone_into(&mut self.vista.texto);
        self.recalcular(ui);
    }

    /// Pone los colores del fondo elegido como esquema de Plasma.
    fn tema(&mut self, ui: &Selector, oscuro: bool) {
        let Some(fondo) = self
            .ids()
            .get(self.actual)
            .and_then(|id| self.biblioteca.por_id(id))
        else {
            return;
        };
        let mensaje = match crate::tema::poner(&self.rutas, self.colores.as_ref(), fondo, oscuro) {
            Ok(_) => trf(
                "Colores de «{}» puestos ({}). «wallux tema --quitar» devuelve los de antes.",
                &[&fondo.titulo, &tr(if oscuro { "oscuro" } else { "claro" })],
            ),
            Err(error) => error.to_string(),
        };
        ui.set_mensaje(mensaje.into());
    }

    /// Anota el fondo recién puesto para el orden «usados hace poco».
    fn anotar_puesto(&mut self) {
        if let Some(id) = self.ids().get(self.actual).cloned() {
            self.preferencias.anotar_reciente(&id);
            let _ = self.preferencias.guardar(&self.rutas.selector());
        }
    }

    fn poner(&self, todas: bool) -> Resultado<()> {
        let fondo = self
            .ids()
            .get(self.actual)
            .cloned()
            .ok_or_else(|| Error::usuario(tr("no hay ningún fondo elegido")))?;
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

/// Hilo que genera las imágenes de tarjeta que faltan en caché, en el orden en que se piden.
fn generador(cache: PathBuf) -> Option<mpsc::Sender<Pedido>> {
    let (enviar, recibir) = mpsc::channel::<Pedido>();
    std::thread::Builder::new()
        .name("miniaturas".into())
        .spawn(move || {
            for Pedido { id, previa, forma } in recibir {
                let generada = miniaturas::con_forma(&cache, forma, &id, &previa);
                let Some(rgba) = generada else {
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
                        // Si entretanto se cambió de modo, la imagen ya no sirve.
                        if self::forma(e.modo()) == forma
                            && let Some(fila) = e.cerca(&id)
                        {
                            e.poner_imagen(fila, id, Image::from_rgba8(buffer));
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
        colores,
    } = opciones;
    let ui = Selector::new()?;
    idioma::aplicar_a_slint();
    let plasma = plasma(&rutas, &shell);
    let pantalla = pantalla.or_else(|| plasma.pantalla_activa());
    let biblioteca = nucleo::desinstalar::biblioteca_visible(&rutas);

    let mut listas = vec![Lista {
        nombre: tr("Biblioteca").into(),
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
            nombre: format!("{} ({})", p.nombre, tr(p.origen.nombre())),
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
    let preferencias = Preferencias::leer(&rutas.selector()).unwrap_or_default();
    let vista = Vista {
        orden: preferencias.orden,
        ..Vista::default()
    };
    let visibles = vista.aplicar(&listas[0].ids, &biblioteca, &preferencias, instalado);
    let actual = puesto
        .and_then(|id| visibles.iter().position(|i| *i == id))
        .unwrap_or(0);

    ui.set_pantalla(
        pantalla
            .map_or_else(
                || tr("Todas las pantallas").to_owned(),
                |p| trf("Pantalla {}", &[&p]),
            )
            .into(),
    );
    let mut estado = Estado {
        rutas: rutas.clone(),
        shell,
        colores,
        biblioteca,
        listas,
        lista: 0,
        visibles,
        vista,
        preferencias,
        alcance: ALCANCE,
        volteada: false,
        actual,
        pantalla,
        cartas: Rc::new(VecModel::default()),
        imagenes: HashMap::new(),
        pedidas: HashSet::new(),
        generador: if con_miniaturas {
            generador(rutas.miniaturas())
        } else {
            None
        },
        grandes: HashMap::new(),
        entrada: None,
        vivo: None,
        espera: slint::Timer::default(),
        turno: 0,
        ui: ui.as_weak(),
    };
    ui.set_cartas(ModelRc::from(estado.cartas.clone()));
    estado.pintar_lista(&ui);
    estado.medir(&ui);
    estado.precargar();
    estado.pintar_actual(&ui);
    estado.entrar(&ui);
    estado.preparar_vivo(&ui);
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
    conectar_vista(ui);
    let debil = ui.as_weak();
    ui.on_poner(move |todas| {
        let Some(ui) = debil.upgrade() else {
            return;
        };
        match con_estado(|e| e.poner(todas)) {
            Some(Ok(())) => {
                let estilo = con_estado(|e| {
                    e.anotar_puesto();
                    e.preferencias.al_poner.elegir(semilla())
                })
                .flatten();
                // Sin animación propia se cierra ya y se ve solo la transición del escritorio.
                let Some(estilo) = estilo else {
                    con_estado(|e| e.vivo = None);
                    let _ = ui.hide();
                    let _ = slint::quit_event_loop();
                    return;
                };
                // La animación y luego se cierra; la vista previa animada sigue mientras tanto.
                ui.set_estilo_poner(i32::try_from(estilo).unwrap_or(0));
                ui.invoke_animar_poner();
                let debil = ui.as_weak();
                slint::Timer::single_shot(DURA_PONER, move || {
                    if let Some(ui) = debil.upgrade() {
                        let _ = ui.hide();
                    }
                    con_estado(|e| e.vivo = None);
                    let _ = slint::quit_event_loop();
                });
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

/// Une un callback sin argumentos del .slint con un método del estado.
macro_rules! unir {
    ($ui:expr, $on:ident, $metodo:ident) => {{
        let debil = $ui.as_weak();
        $ui.$on(move || {
            if let Some(ui) = debil.upgrade() {
                con_estado(|e| e.$metodo(&ui));
            }
        });
    }};
    ($ui:expr, $on:ident, $metodo:ident, $tipo:ty) => {{
        let debil = $ui.as_weak();
        $ui.$on(move |valor: $tipo| {
            if let Some(ui) = debil.upgrade() {
                con_estado(|e| e.$metodo(&ui, valor));
            }
        });
    }};
}

/// Teclas que cambian qué se ve: azar, favoritos, tipo, orden, modo, detalles y búsqueda.
fn conectar_vista(ui: &Selector) {
    unir!(ui, on_azar, azar);
    unir!(ui, on_favorito, favorito);
    unir!(ui, on_solo_favoritos, solo_favoritos);
    unir!(ui, on_voltear, voltear);
    unir!(ui, on_cambiar_tipo, cambiar_tipo, i32);
    unir!(ui, on_cambiar_orden, cambiar_orden, i32);
    unir!(ui, on_cambiar_modo, cambiar_modo, i32);
    unir!(ui, on_tema, tema, bool);
    unir!(ui, on_medir, remedir);
    unir!(ui, on_cambiar_entrada, cambiar_entrada, i32);
    unir!(ui, on_cambiar_al_poner, cambiar_al_poner, i32);
    let debil = ui.as_weak();
    ui.on_buscar(move |texto| {
        if let Some(ui) = debil.upgrade() {
            con_estado(|e| e.buscar(&ui, &texto));
        }
    });
}
