//! La ventana del gestor. Se abre cuando hace falta y, al cerrarla, no deja nada en memoria; el
//! rotador es otro proceso.

mod ajustes;
pub mod idioma;
mod miniaturas;
mod selector;
pub mod tema;
mod vivo;

pub use selector::{OpcionesSelector, montar_selector};

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use kde::atajo::{self, GlobalAccel};
use kde::{Plasma, Shell};
use nucleo::estado::{CambioPantalla, Encaje};
use nucleo::filtro::Filtro;
use nucleo::propias::{self, Origen, Playlist, Propias};
use nucleo::protocolo::{EstadoRotador, Peticion};
use nucleo::reproductor::Xorshift;
use nucleo::rutas::Rutas;
use nucleo::we::{self, Ajustes, Biblioteca, Orden, Tipo};
use nucleo::{Error, Resultado};
use slint::{
    ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};
use wallux::desinstalar::{self, Sistema};
use wallux::{Servicio, cliente, segundos_monotonos, semilla};

use crate::idioma::{tr, trf};

#[allow(unsafe_code, clippy::all, clippy::pedantic)] // código generado por Slint
mod interfaz {
    slint::include_modules!();
}
pub use interfaz::{Carta, ItemPantalla, ItemPlaylist, ItemPropiedad, Selector, Tarjeta, Ventana};

/// Crea el acceso a plasmashell. En la ventana real, D-Bus; en las pruebas, un doble.
pub type Fabrica = Rc<dyn Fn() -> Box<dyn Shell>>;

pub struct Opciones {
    pub rutas: Rutas,
    pub shell: Fabrica,
    /// Generar miniaturas en segundo plano (las pruebas no lo necesitan).
    pub miniaturas: bool,
    /// Abrir Steam y usar la papelera al desinstalar (las pruebas pasan un doble).
    pub sistema: Rc<dyn Sistema>,
    /// Atajo del selector en kglobalaccel (las pruebas pasan un doble).
    pub atajos: Rc<dyn GlobalAccel>,
}

struct App {
    /// Copia de `Opciones::miniaturas`, para los fondos que se agregan con la ventana abierta.
    generar_miniaturas: bool,
    rutas: Rutas,
    shell: Fabrica,
    biblioteca: Biblioteca,
    playlists: Vec<Playlist>,
    etiquetas: Vec<String>,
    pantallas: Vec<i32>,
    filtro: Filtro,
    vista: Option<usize>,
    /// La sección «Pantallas» está abierta (en vez de la biblioteca o una playlist).
    en_pantallas: bool,
    /// Fondo cuyos ajustes están abiertos (sección «Ajustes»).
    ajustes_de: Option<String>,
    /// Vistas previas a tamaño medio para la sección «Pantallas».
    previas: HashMap<String, Image>,
    pantalla: Option<i32>,
    miniaturas: HashMap<String, Image>,
    tarjetas: Rc<VecModel<Tarjeta>>,
    estado: EstadoRotador,
    rotador: bool,
    sistema: Rc<dyn Sistema>,
    atajos: Rc<dyn GlobalAccel>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn plasma(rutas: &Rutas, shell: &Fabrica) -> Plasma<Box<dyn Shell>> {
    Plasma::nuevo(shell(), rutas.global_del_plugin(), home())
}

/// Atiende una petición sin rotador (sirve para `poner` y `restaurar`).
fn atender_local(rutas: &Rutas, shell: &Fabrica, peticion: Peticion) -> Resultado<EstadoRotador> {
    let mut servicio = Servicio::nuevo(
        rutas.clone(),
        plasma(rutas, shell),
        Box::new(Xorshift::nuevo(semilla())),
    );
    servicio.atender(peticion, segundos_monotonos())
}

fn mostrar(ui: &Ventana, resultado: Resultado<String>) {
    match resultado {
        Ok(texto) => {
            ui.set_mensaje(texto.into());
            ui.set_mensaje_error(false);
        }
        Err(e) => {
            ui.set_mensaje(e.to_string().into());
            ui.set_mensaje_error(true);
        }
    }
}

impl App {
    fn nueva(
        rutas: Rutas,
        shell: Fabrica,
        sistema: Rc<dyn Sistema>,
        atajos: Rc<dyn GlobalAccel>,
    ) -> Self {
        let mut app = Self {
            generar_miniaturas: false,
            rutas,
            shell,
            biblioteca: Biblioteca::default(),
            playlists: Vec::new(),
            etiquetas: Vec::new(),
            pantallas: Vec::new(),
            filtro: Filtro::default(),
            vista: None,
            en_pantallas: false,
            ajustes_de: None,
            previas: HashMap::new(),
            pantalla: None,
            miniaturas: HashMap::new(),
            tarjetas: Rc::new(VecModel::default()),
            estado: EstadoRotador::default(),
            rotador: false,
            sistema,
            atajos,
        };
        app.recargar_biblioteca();
        app
    }

    fn recargar_biblioteca(&mut self) {
        self.biblioteca = nucleo::desinstalar::biblioteca_visible(&self.rutas);
        self.etiquetas = self
            .biblioteca
            .etiquetas()
            .into_iter()
            .map(|(e, _)| e)
            .collect();
    }

    /// Relee las playlists; devuelve el aviso si alguna no se pudo leer.
    fn recargar_playlists(&mut self) -> Option<String> {
        let mut aviso = None;
        let de_we = we::leer_playlists(&self.rutas.config_we()).unwrap_or_else(|e| {
            aviso = Some(e.to_string());
            Vec::new()
        });
        let mias = Propias::leer(&self.rutas.playlists_propias()).unwrap_or_else(|e| {
            aviso = Some(e.to_string());
            Propias::default()
        });
        let anterior = self
            .vista
            .and_then(|i| self.playlists.get(i))
            .map(|p| (p.nombre.clone(), p.origen));
        self.playlists = propias::todas(&de_we, &mias);
        self.vista = anterior.and_then(|(n, o)| {
            self.playlists
                .iter()
                .position(|p| p.nombre == n && p.origen == o)
        });
        aviso
    }

    fn ids_visibles(&self) -> Vec<String> {
        let fondos: Vec<&we::Fondo> = match self.vista.and_then(|i| self.playlists.get(i)) {
            Some(p) => self.biblioteca.resolver(&p.ids).0,
            None => self.biblioteca.fondos().iter().collect(),
        };
        self.filtro
            .aplicar(fondos)
            .into_iter()
            .map(|f| f.id.clone())
            .collect()
    }

    fn tarjeta(&self, id: &str) -> Option<Tarjeta> {
        let f = self.biblioteca.por_id(id)?;
        Some(Tarjeta {
            id: id.into(),
            titulo: f.titulo.as_str().into(),
            tipo: tr(f.tipo.nombre()).into(),
            etiquetas: f.etiquetas.join(", ").into(),
            miniatura: self.miniaturas.get(id).cloned().unwrap_or_default(),
            actual: self.estado.fondo.as_ref().is_some_and(|a| a.id == id),
        })
    }

    fn pintar(&self, ui: &Ventana) {
        let tarjetas: Vec<Tarjeta> = self
            .ids_visibles()
            .iter()
            .filter_map(|id| self.tarjeta(id))
            .collect();
        self.tarjetas.set_vec(tarjetas);
        ui.set_total(i32::try_from(self.biblioteca.len()).unwrap_or(i32::MAX));
        let items: Vec<ItemPlaylist> = self
            .playlists
            .iter()
            .map(|p| {
                let (hay, faltan) = self.biblioteca.resolver(&p.ids);
                let origen = if p.origen == Origen::We {
                    "WE"
                } else {
                    tr("propia")
                };
                let mut detalle = trf(
                    "{} · {} fondos · {} min",
                    &[&origen, &hay.len(), &p.ajustes.intervalo_min],
                );
                if !faltan.is_empty() {
                    detalle.push_str(&trf(" · {} faltan", &[&faltan.len()]));
                }
                ItemPlaylist {
                    nombre: p.nombre.as_str().into(),
                    detalle: detalle.into(),
                    propia: p.origen == Origen::Propia,
                    sonando: self.estado.suena(&p.nombre, p.origen),
                }
            })
            .collect();
        ui.set_playlists(ModelRc::new(VecModel::from(items)));
        let propias: Vec<SharedString> = self
            .playlists
            .iter()
            .filter(|p| p.origen == Origen::Propia)
            .map(|p| p.nombre.as_str().into())
            .collect();
        ui.set_propias(ModelRc::new(VecModel::from(propias)));

        let vista = self.vista.and_then(|i| self.playlists.get(i));
        ui.set_vista(if self.ajustes_de.is_some() {
            -3
        } else if self.en_pantallas {
            -2
        } else {
            vista.map_or(-1, |_| i32::try_from(self.vista.unwrap_or(0)).unwrap_or(-1))
        });
        if let Some(p) = vista {
            ui.set_vista_titulo(p.nombre.as_str().into());
            let origen = match (p.origen, p.ajustada) {
                (Origen::We, false) => tr("Playlist de Wallpaper Engine"),
                (Origen::We, true) => {
                    tr("Playlist de Wallpaper Engine (tiempo ajustado en Wallux)")
                }
                (Origen::Propia, _) => tr("Playlist propia"),
            };
            ui.set_vista_detalle(
                trf(
                    "{} · cada {} min · {}",
                    &[
                        &origen,
                        &p.ajustes.intervalo_min,
                        &tr(p.ajustes.orden.nombre()),
                    ],
                )
                .into(),
            );
            ui.set_vista_propia(p.origen == Origen::Propia);
            ui.set_vista_ajustada(p.ajustada);
            ui.set_vista_sonando(self.estado.suena(&p.nombre, p.origen));
            ui.set_vista_intervalo(i32::try_from(p.ajustes.intervalo_min).unwrap_or(30));
            ui.set_vista_orden(i32::from(p.ajustes.orden == Orden::Secuencial));
        } else {
            ui.set_vista_titulo(tr("Biblioteca").into());
            ui.set_vista_detalle(tr("Todos los fondos instalados de Wallpaper Engine").into());
            ui.set_vista_propia(false);
            ui.set_vista_ajustada(false);
            ui.set_vista_sonando(false);
        }
        self.pintar_estado(ui);
    }

    fn pintar_estado(&self, ui: &Ventana) {
        ui.set_rotador_activo(self.rotador);
        ui.set_reproduciendo(self.estado.reproduccion.is_some());
        ui.set_hay_respaldo(self.estado.hay_respaldo);
        let titulo = self
            .estado
            .fondo
            .as_ref()
            .map_or_else(|| tr("Sin fondo conocido").to_owned(), |f| f.titulo.clone());
        ui.set_estado_titulo(titulo.into());
        let detalle = match (&self.estado.reproduccion, self.rotador) {
            (Some(r), _) => trf(
                "{} · {}/{} · siguiente en {} min {} s",
                &[
                    &r.nombre,
                    &r.lugar,
                    &r.total,
                    &(r.segundos_restantes / 60),
                    &format!("{:02}", r.segundos_restantes % 60),
                ],
            ),
            (None, true) => tr("Rotador en marcha, sin playlist").to_owned(),
            (None, false) => tr("Rotador parado: las playlists no avanzan").to_owned(),
        };
        ui.set_estado_detalle(detalle.into());
        let seleccion = ui.get_seleccion();
        let titulo = self
            .biblioteca
            .por_id(&seleccion)
            .map_or_else(String::new, |f| {
                format!("{} · {} · {}", f.titulo, tr(f.tipo.nombre()), f.id)
            });
        ui.set_seleccion_titulo(titulo.into());
    }

    /// Marca la tarjeta del fondo actual sin rehacer el modelo.
    fn marcar_actual(&self) {
        let actual = self.estado.fondo.as_ref().map(|f| f.id.as_str());
        for i in 0..self.tarjetas.row_count() {
            if let Some(mut t) = self.tarjetas.row_data(i) {
                let es = Some(t.id.as_str()) == actual;
                if t.actual != es {
                    t.actual = es;
                    self.tarjetas.set_row_data(i, t);
                }
            }
        }
    }

    /// Pregunta al rotador; `false` si no está en marcha.
    fn consultar(&mut self) -> bool {
        match cliente::pedir(&self.rutas.socket(), Peticion::Estado) {
            Ok(Some(estado)) => {
                self.estado = estado;
                self.rotador = true;
            }
            _ => self.rotador = false,
        }
        self.rotador
    }

    /// Envía una petición al rotador; sin rotador, `poner` y `restaurar` se hacen aquí mismo.
    fn pedir(&mut self, peticion: Peticion) -> Resultado<()> {
        if let Some(estado) = cliente::pedir(&self.rutas.socket(), peticion.clone())? {
            self.estado = estado;
            self.rotador = true;
            return Ok(());
        }
        self.rotador = false;
        if !matches!(
            peticion,
            Peticion::Poner { .. }
                | Peticion::Restaurar
                | Peticion::Ajustar { .. }
                | Peticion::Motor { .. }
        ) {
            return Err(Error::usuario(tr(
                "el rotador no está en marcha: pulsa «Iniciar rotador»",
            )));
        }
        self.estado = atender_local(&self.rutas, &self.shell, peticion)?;
        Ok(())
    }

    fn editar_propias(
        &mut self,
        cambio: impl FnOnce(&mut Propias) -> Resultado<()>,
    ) -> Resultado<()> {
        let ruta = self.rutas.playlists_propias();
        let mut propias = Propias::leer(&ruta)?;
        cambio(&mut propias)?;
        propias.guardar(&ruta)?;
        let _ = cliente::pedir(&self.rutas.socket(), Peticion::Recargar);
        self.recargar_playlists();
        Ok(())
    }

    /// Lee de KDE el atajo actual del selector (solo al abrir «Pantallas» o al cambiarlo).
    fn pintar_atajo(&self, ui: &Ventana) {
        let texto = match atajo::actual(&*self.atajos) {
            Ok(Some(t)) => atajo::describir(t),
            Ok(None) | Err(_) => String::new(),
        };
        ui.set_atajo(texto.as_str().into());
        ui.set_atajo_escrito(texto.into());
    }

    fn vista_playlist(&self) -> Resultado<(String, Origen)> {
        self.vista
            .and_then(|i| self.playlists.get(i))
            .map(|p| (p.nombre.clone(), p.origen))
            .ok_or_else(|| Error::usuario(tr("elige antes una playlist")))
    }

    fn vista_propia(&self) -> Resultado<String> {
        self.vista
            .and_then(|i| self.playlists.get(i))
            .filter(|p| p.origen == Origen::Propia)
            .map(|p| p.nombre.clone())
            .ok_or_else(|| Error::usuario(tr("elige antes una playlist propia")))
    }
}

/// Genera las miniaturas en un hilo y las va pasando a la interfaz.
fn cargar_miniaturas(ui: &Ventana, pendientes: Vec<(String, PathBuf)>, cache: PathBuf) {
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
                    con_app(|app| {
                        for i in 0..app.tarjetas.row_count() {
                            if let Some(mut t) = app.tarjetas.row_data(i)
                                && t.id == id.as_str()
                            {
                                t.miniatura = imagen.clone();
                                app.tarjetas.set_row_data(i, t);
                            }
                        }
                        app.miniaturas.insert(id, imagen);
                    });
                });
                if enviado.is_err() {
                    return;
                }
            }
        });
}

fn iniciar_rotador() -> Resultado<String> {
    let systemd = std::process::Command::new("systemctl")
        .args(["--user", "start", "wallux.service"])
        .stderr(std::process::Stdio::null())
        .status();
    if systemd.is_ok_and(|s| s.success()) {
        return Ok(tr("Rotador iniciado con systemd.").into());
    }
    let junto = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("wallux")));
    let programa = junto
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("wallux"));
    std::process::Command::new(programa)
        .arg("rotador")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| Error::sistema(trf("no se pudo lanzar el rotador: {}", &[&e])))?;
    std::thread::sleep(Duration::from_millis(300));
    Ok(tr("Rotador iniciado (sin systemd: se parará al cerrar la sesión).").into())
}

/// Envoltorio para los callbacks: da la ventana y el estado de la app, si siguen vivos.
type Accion<'a> = &'a dyn Fn(&Ventana, &mut App);

fn con_ui(ui: &Ventana) -> impl Fn(Accion) + Clone + 'static {
    let debil = ui.as_weak();
    move |f: Accion| {
        if let Some(ui) = debil.upgrade() {
            con_app(|app| f(&ui, app));
        }
    }
}

/// Vista previa (primer fotograma) reducida, con su proporción, para la sección «Pantallas».
fn previa_media(ruta: &std::path::Path) -> Option<Image> {
    let rgba = image::open(ruta).ok()?.thumbnail(480, 480).to_rgba8();
    Some(Image::from_rgba8(
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
        ),
    ))
}

impl App {
    /// Lee las pantallas con un fondo nuestro y las pinta en la sección «Pantallas».
    fn pintar_pantallas(&mut self, ui: &Ventana) -> Resultado<()> {
        let escritorios: Vec<_> = plasma(&self.rutas, &self.shell)
            .escritorios()?
            .into_iter()
            .filter(|e| kde::es_nuestro(&e.plugin))
            .collect();
        let mut items = Vec::new();
        for e in &escritorios {
            let a = e.ajustes.unwrap_or_default();
            let id = kde::id_de(e);
            let fondo = id.as_ref().and_then(|id| self.biblioteca.por_id(id));
            if let Some(f) = fondo
                && !self.previas.contains_key(&f.id)
                && let Some(img) = f.vista_previa.as_deref().and_then(previa_media)
            {
                self.previas.insert(f.id.clone(), img);
            }
            let (ancho, alto) = e.tamano.unwrap_or((16, 9));
            #[allow(clippy::cast_precision_loss)] // tamaños de pantalla
            let proporcion = alto as f32 / ancho.max(1) as f32;
            let detalle = e.tamano.map_or_else(String::new, |(an, al)| {
                format!(
                    "{an} × {al} · {}",
                    tr(if al > an { "vertical" } else { "horizontal" })
                )
            });
            items.push(ItemPantalla {
                pantalla: e.pantalla,
                titulo: trf("Pantalla {}", &[&e.pantalla]).into(),
                detalle: detalle.into(),
                fondo: fondo
                    .map_or_else(|| id.clone().unwrap_or_default(), |f| f.titulo.clone())
                    .into(),
                vista_previa: fondo
                    .and_then(|f| self.previas.get(&f.id).cloned())
                    .unwrap_or_default(),
                proporcion,
                encaje: i32::try_from(a.encaje.modo()).unwrap_or(0),
                fps: i32::try_from(a.fps).unwrap_or(15),
                silencio: a.silencio,
                volumen: i32::try_from(a.volumen).unwrap_or(100),
            });
        }
        ui.set_extendido(
            escritorios
                .iter()
                .any(|e| e.ajustes.is_some_and(|a| a.extender)),
        );
        ui.set_lista_pantallas(ModelRc::new(VecModel::from(items)));
        Ok(())
    }
}

fn conectar_pantallas(ui: &Ventana) {
    let c = con_ui(ui);
    ui.on_abrir_pantallas(move || {
        c(&|ui, app| {
            app.en_pantallas = true;
            app.ajustes_de = None;
            ui.set_vista(-2);
            ui.set_mensaje("".into());
            app.pintar_atajo(ui);
            if let Err(e) = app.pintar_pantallas(ui) {
                mostrar(ui, Err(e));
            }
        });
    });
    let c = con_ui(ui);
    ui.on_cambiar_atajo(move |texto| {
        c(&|ui, app| {
            let r = atajo::interpretar(&texto)
                .and_then(|t| atajo::cambiar(&*app.atajos, Some(t)).map(|()| t))
                .map(|t| trf("El selector se abre con {}.", &[&atajo::describir(t)]));
            app.pintar_atajo(ui);
            mostrar(ui, r);
        });
    });
    let c = con_ui(ui);
    ui.on_quitar_atajo(move || {
        c(&|ui, app| {
            let r = atajo::cambiar(&*app.atajos, None)
                .map(|()| tr("El selector ya no tiene atajo.").to_owned());
            app.pintar_atajo(ui);
            mostrar(ui, r);
        });
    });
    let c = con_ui(ui);
    ui.on_ajustar_pantalla(move |pantalla, encaje, fps, silencio, volumen| {
        c(&|ui, app| {
            let cambio = CambioPantalla {
                encaje: Some(Encaje::desde_modo(i64::from(encaje))),
                fps: u32::try_from(fps).ok(),
                silencio: Some(silencio),
                volumen: u32::try_from(volumen).ok(),
                extender: None,
                pausa: None,
            };
            let r = app.pedir(Peticion::Ajustar {
                pantalla: Some(pantalla),
                cambio,
            });
            let r = r.and_then(|()| app.pintar_pantallas(ui));
            app.pintar_estado(ui);
            mostrar(ui, r.map(|()| trf("Pantalla {} ajustada.", &[&pantalla])));
        });
    });
    let c = con_ui(ui);
    ui.on_extender(move |si| {
        c(&|ui, app| {
            let cambio = CambioPantalla {
                extender: Some(si),
                ..CambioPantalla::default()
            };
            let r = app
                .pedir(Peticion::Ajustar {
                    pantalla: None,
                    cambio,
                })
                .and_then(|()| app.pintar_pantallas(ui));
            app.pintar_estado(ui);
            let texto = tr(if si {
                "Extendido: pon un fondo en «Todas las pantallas» para que cruce los monitores."
            } else {
                "Cada pantalla vuelve a dibujar su fondo entero."
            });
            mostrar(ui, r.map(|()| texto.into()));
        });
    });
}

fn conectar(ui: &Ventana) {
    conectar_filtros(ui);
    conectar_reproduccion(ui);
    conectar_playlists(ui);
    conectar_desinstalar(ui);
    conectar_agregar(ui);
    conectar_pantallas(ui);
    ajustes::conectar_ajustes(ui);
}

/// «Agregar fondo…» copia lo elegido a la carpeta de Wallux; «Workshop» abre Steam para
/// suscribirse (Steam lo descarga y sale al volver a abrir la ventana).
fn conectar_agregar(ui: &Ventana) {
    let c = con_ui(ui);
    ui.on_agregar_fondo(move || {
        c(&|ui, app| {
            let ruta = match app.sistema.elegir_fondo() {
                Ok(Some(ruta)) => ruta,
                Ok(None) => return,
                Err(e) => return mostrar(ui, Err(e)),
            };
            let r = nucleo::agregar::agregar(&ruta, &app.rutas.fondos_agregados(), None, &[]);
            let r = r.map(|fondo| {
                let _ = cliente::pedir(&app.rutas.socket(), Peticion::Recargar);
                app.recargar_biblioteca();
                app.vista = None;
                app.en_pantallas = false;
                app.ajustes_de = None;
                ui.set_seleccion(fondo.id.as_str().into());
                app.pintar(ui);
                if app.generar_miniaturas
                    && let Some(previa) = fondo.vista_previa.clone()
                {
                    cargar_miniaturas(ui, vec![(fondo.id.clone(), previa)], app.rutas.miniaturas());
                }
                trf(
                    "«{}» agregado a la biblioteca. Pulsa «Poner» para usarlo.",
                    &[&fondo.titulo],
                )
            });
            mostrar(ui, r);
        });
    });
    let c = con_ui(ui);
    ui.on_abrir_workshop(move || {
        c(&|ui, app| {
            let r = app.sistema.abrir(desinstalar::WORKSHOP).map(|()| {
                "Workshop abierto en Steam: lo que suscribas se descarga y sale aquí al volver a \
                 abrir Wallux."
                    .to_owned()
            });
            mostrar(ui, r);
        });
    });
}

fn conectar_desinstalar(ui: &Ventana) {
    let c = con_ui(ui);
    ui.on_desinstalar(move |id| {
        c(&|ui, app| {
            let r = plasma(&app.rutas, &app.shell)
                .fondos_puestos()
                .and_then(|puestos| {
                    desinstalar::desinstalar(&app.rutas, &id, &puestos, true, &*app.sistema)
                })
                .map(|hecho| hecho.mensaje());
            if r.is_ok() {
                let _ = cliente::pedir(&app.rutas.socket(), Peticion::Recargar);
                app.recargar_biblioteca();
                ui.set_seleccion("".into());
                app.pintar(ui);
            }
            mostrar(ui, r);
        });
    });
}

fn conectar_filtros(ui: &Ventana) {
    let con_ui = con_ui(ui);

    let c = con_ui.clone();
    ui.on_buscar(move |texto| {
        c(&|ui, app| {
            app.filtro.texto = texto.to_string();
            app.pintar(ui);
        });
    });
    let c = con_ui.clone();
    ui.on_filtrar_tipo(move |i| {
        c(&|ui, app| {
            app.filtro.tipos = usize::try_from(i - 1)
                .ok()
                .and_then(|i| Tipo::TODOS.get(i))
                .copied()
                .into_iter()
                .collect();
            app.pintar(ui);
        });
    });
    let c = con_ui.clone();
    ui.on_filtrar_etiqueta(move |i| {
        c(&|ui, app| {
            app.filtro.etiquetas = usize::try_from(i - 1)
                .ok()
                .and_then(|i| app.etiquetas.get(i))
                .cloned()
                .into_iter()
                .collect();
            app.pintar(ui);
        });
    });
    let c = con_ui.clone();
    ui.on_elegir_pantalla(move |i| {
        c(&|_, app| {
            app.pantalla = usize::try_from(i - 1)
                .ok()
                .and_then(|i| app.pantallas.get(i))
                .copied();
        });
    });
    let c = con_ui.clone();
    ui.on_abrir_vista(move |i| {
        c(&|ui, app| {
            app.vista = usize::try_from(i).ok();
            app.en_pantallas = false;
            app.ajustes_de = None;
            ui.set_mensaje("".into());
            app.pintar(ui);
        });
    });
}

fn conectar_reproduccion(ui: &Ventana) {
    let con_ui = con_ui(ui);
    let c = con_ui.clone();
    ui.on_poner(move |id| {
        c(&|ui, app| {
            let pantalla = app.pantalla;
            let r = app.pedir(Peticion::Poner {
                fondo: id.to_string(),
                pantalla,
            });
            app.marcar_actual();
            app.pintar_estado(ui);
            mostrar(ui, r.map(|()| tr("Fondo puesto.").into()));
        });
    });
    let c = con_ui.clone();
    ui.on_reproducir(move || {
        c(&|ui, app| {
            let Some(p) = app.vista.and_then(|i| app.playlists.get(i)).cloned() else {
                return;
            };
            let peticion = Peticion::Reproducir {
                playlist: p.nombre.clone(),
                origen: Some(p.origen),
                pantalla: app.pantalla,
            };
            let r = app.pedir(peticion);
            app.pintar(ui);
            mostrar(ui, r.map(|()| trf("Reproduciendo «{}».", &[&p.nombre])));
        });
    });
    for (registrar, peticion, texto) in [
        (
            Ventana::on_siguiente as fn(&Ventana, _),
            Peticion::Siguiente,
            "",
        ),
        (
            Ventana::on_anterior as fn(&Ventana, _),
            Peticion::Anterior,
            "",
        ),
        (
            Ventana::on_detener as fn(&Ventana, _),
            Peticion::Detener,
            "Playlist detenida; el fondo se queda.",
        ),
        (
            Ventana::on_restaurar as fn(&Ventana, _),
            Peticion::Restaurar,
            "Escritorio restaurado como estaba.",
        ),
    ] {
        let c = con_ui.clone();
        registrar(ui, move || {
            c(&|ui, app| {
                let r = app.pedir(peticion.clone());
                app.pintar(ui);
                mostrar(ui, r.map(|()| texto.to_owned()));
            });
        });
    }
    let c = con_ui.clone();
    ui.on_iniciar_rotador(move || {
        c(&|ui, app| {
            let r = iniciar_rotador();
            app.consultar();
            app.pintar_estado(ui);
            mostrar(ui, r);
        });
    });
}

fn conectar_playlists(ui: &Ventana) {
    let con_ui = con_ui(ui);
    let c = con_ui.clone();
    ui.on_crear_playlist(move |nombre| {
        c(&|ui, app| {
            let nombre = nombre.trim().to_owned();
            let r = app.editar_propias(|p| p.crear(&nombre));
            if r.is_ok() {
                app.vista = app
                    .playlists
                    .iter()
                    .position(|p| p.origen == Origen::Propia && p.nombre == nombre);
            }
            app.pintar(ui);
            mostrar(
                ui,
                r.map(|()| {
                    trf(
                        "Playlist «{}» creada: añade fondos desde la biblioteca.",
                        &[&nombre],
                    )
                }),
            );
        });
    });
    let c = con_ui.clone();
    ui.on_renombrar_playlist(move |nuevo| {
        c(&|ui, app| {
            let r = app.vista_propia().and_then(|viejo| {
                let nuevo = nuevo.trim().to_owned();
                app.editar_propias(|p| p.renombrar(&viejo, &nuevo))?;
                app.vista = app
                    .playlists
                    .iter()
                    .position(|p| p.origen == Origen::Propia && p.nombre == nuevo);
                Ok(tr("Playlist renombrada.").to_owned())
            });
            app.pintar(ui);
            mostrar(ui, r);
        });
    });
    let c = con_ui.clone();
    ui.on_borrar_playlist(move || {
        c(&|ui, app| {
            let r = app.vista_propia().and_then(|nombre| {
                app.editar_propias(|p| p.borrar(&nombre))?;
                app.vista = None;
                Ok(trf("Playlist «{}» borrada.", &[&nombre]))
            });
            app.pintar(ui);
            mostrar(ui, r);
        });
    });
    let c = con_ui.clone();
    ui.on_ajustar_playlist(move |intervalo, orden| {
        c(&|ui, app| {
            let ajustes = Ajustes {
                intervalo_min: u32::try_from(intervalo).unwrap_or(30),
                orden: if orden == 1 {
                    Orden::Secuencial
                } else {
                    Orden::Aleatorio
                },
            };
            let r = app.vista_playlist().and_then(|(nombre, origen)| {
                app.editar_propias(|p| match origen {
                    Origen::We => p.ajustar_we(&nombre, ajustes),
                    Origen::Propia => p.ajustar(&nombre, ajustes),
                })
            });
            app.pintar(ui);
            mostrar(ui, r.map(|()| tr("Ajustes guardados.").into()));
        });
    });
    let c = con_ui.clone();
    ui.on_intervalo_original(move || {
        c(&|ui, app| {
            let r = app.vista_playlist().and_then(|(nombre, _)| {
                app.editar_propias(|p| {
                    p.olvidar_we(&nombre);
                    Ok(())
                })
            });
            app.pintar(ui);
            mostrar(
                ui,
                r.map(|()| tr("Vuelve a usar el tiempo de Wallpaper Engine.").into()),
            );
        });
    });
    conectar_fondos_de_playlist(ui);
}

fn conectar_fondos_de_playlist(ui: &Ventana) {
    let con_ui = con_ui(ui);
    let c = con_ui.clone();
    ui.on_anadir_a(move |indice, id| {
        c(&|ui, app| {
            let propias: Vec<String> = app
                .playlists
                .iter()
                .filter(|p| p.origen == Origen::Propia)
                .map(|p| p.nombre.clone())
                .collect();
            let r = usize::try_from(indice)
                .ok()
                .and_then(|i| propias.get(i))
                .ok_or_else(|| Error::usuario(tr("elige la playlist de destino")))
                .and_then(|nombre| {
                    let mut nuevos = 0;
                    app.editar_propias(|p| {
                        nuevos = p.anadir(nombre, &[id.to_string()])?;
                        Ok(())
                    })?;
                    Ok(if nuevos == 0 {
                        trf("Ya estaba en «{}».", &[&nombre])
                    } else {
                        trf("Añadido a «{}».", &[&nombre])
                    })
                });
            app.pintar(ui);
            mostrar(ui, r);
        });
    });
    let c = con_ui;
    ui.on_quitar(move |id| {
        c(&|ui, app| {
            let r = app
                .vista_propia()
                .and_then(|nombre| app.editar_propias(|p| p.quitar(&nombre, &id)));
            ui.set_seleccion("".into());
            app.pintar(ui);
            mostrar(ui, r.map(|()| tr("Quitado de la playlist.").into()));
        });
    });
}

const SIN_FONDOS: &str = "No encuentro fondos de Wallpaper Engine en {}. Indica tu carpeta de Steam en ~/.config/wallux/config.toml (steam = \"…\").";

/// El fondo puesto y las playlists en marcha: si cambian, hay que repintar la lista.
fn que_suena(estado: &EstadoRotador) -> (Option<String>, Vec<String>) {
    (
        estado.fondo.as_ref().map(|f| f.id.clone()),
        estado.reproducciones().map(|r| r.nombre.clone()).collect(),
    )
}

/// Crea la ventana con sus datos y callbacks. El temporizador devuelto refresca el estado del
/// rotador; hay que mantenerlo vivo mientras la ventana esté abierta.
pub fn montar(opciones: Opciones) -> Result<(Ventana, slint::Timer), slint::PlatformError> {
    let Opciones {
        rutas,
        shell,
        miniaturas: con_miniaturas,
        sistema,
        atajos,
    } = opciones;
    let ui = Ventana::new()?;
    idioma::aplicar_a_slint();
    let mut app = App::nueva(rutas.clone(), shell.clone(), sistema, atajos);
    app.generar_miniaturas = con_miniaturas;
    let aviso = app.recargar_playlists();
    app.consultar();
    if !app.rotador {
        let mut servicio = Servicio::nuevo(
            rutas.clone(),
            plasma(&rutas, &shell),
            Box::new(Xorshift::nuevo(1)),
        );
        if servicio.leer_fondo_puesto().is_ok() {
            app.estado = servicio.estado_actual(0);
        }
    }
    app.pantallas = plasma(&rutas, &shell)
        .escritorios()
        .map(|lista| {
            lista
                .iter()
                .filter(|e| e.pantalla >= 0)
                .map(|e| e.pantalla)
                .collect()
        })
        .unwrap_or_default();
    let mut nombres_pantallas: Vec<SharedString> = vec![tr("Todas las pantallas").into()];
    nombres_pantallas.extend(
        app.pantallas
            .iter()
            .map(|p| SharedString::from(trf("Pantalla {}", &[p]))),
    );
    ui.set_pantallas(ModelRc::new(VecModel::from(nombres_pantallas)));
    let mut etiquetas: Vec<SharedString> = vec![tr("Todas las etiquetas").into()];
    etiquetas.extend(
        app.biblioteca
            .etiquetas()
            .into_iter()
            .map(|(e, n)| SharedString::from(format!("{e} ({n})"))),
    );
    ui.set_etiquetas(ModelRc::new(VecModel::from(etiquetas)));
    ui.set_tarjetas(ModelRc::from(app.tarjetas.clone()));
    app.pintar(&ui);
    if let Some(aviso) = aviso {
        mostrar(&ui, Err(Error::usuario(aviso)));
    } else if app.biblioteca.is_empty() {
        mostrar(
            &ui,
            Err(Error::usuario(trf(SIN_FONDOS, &[&rutas.steam.display()]))),
        );
    }
    let pendientes: Vec<(String, PathBuf)> = app
        .biblioteca
        .fondos()
        .iter()
        .filter_map(|f| f.vista_previa.clone().map(|p| (f.id.clone(), p)))
        .collect();
    APP.with(|a| *a.borrow_mut() = Some(app));
    conectar(&ui);
    if con_miniaturas {
        cargar_miniaturas(&ui, pendientes, rutas.miniaturas());
    }

    // Estado del rotador cada 2 s mientras la ventana está abierta (una petición por el socket).
    let temporizador = slint::Timer::default();
    let debil = ui.as_weak();
    temporizador.start(
        slint::TimerMode::Repeated,
        Duration::from_secs(2),
        move || {
            if let Some(ui) = debil.upgrade() {
                con_app(|app| {
                    let antes = que_suena(&app.estado);
                    if app.consultar() {
                        let ahora = que_suena(&app.estado);
                        if antes != ahora {
                            app.marcar_actual();
                            app.pintar(&ui);
                            return;
                        }
                    }
                    app.pintar_estado(&ui);
                });
            }
        },
    );
    Ok((ui, temporizador))
}
