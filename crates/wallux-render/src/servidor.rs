//! `wallux-render servir`: proceso residente que pinta las escenas de las pantallas con el motor
//! Wallux y se las manda al plugin puente por `PipeWire`.
//!
//! No tiene socket propio: la configuración de Plasma es la fuente de verdad. Cada segundo mira
//! la fecha de `plasma-org.kde.plasma.desktop-appletsrc` (un `stat`); si cambió, relee los
//! escritorios por D-Bus y crea, cambia o quita las salidas. Vídeo y web los pinta el propio
//! plugin, así que aquí solo entran las escenas.
//!
//! Dos hilos: este lleva `PipeWire` y Plasma; el de pintado ([`crate::hilo`]) tiene la GPU y pinta a
//! los FPS de cada pantalla solo lo que se mueve y alguien mira.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::AtomicI32;
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime};

use kde::{PLUGIN_WALLUX, Plasma, Shell, archivo_de};
use nucleo::estado::{Encaje, Escritorio};
use pipewire as pw;

use crate::audio::{Audio, Captura};
use crate::geometria::Trozo;
pub use crate::hilo::Pedido;
use crate::hilo::{Cuadro, Envio, Orden};
use crate::raton::Raton;
use crate::salida::{Aviso, Salida};

/// Dónde cae cada escritorio si su fondo se extiende por varias pantallas: las que tienen
/// «extender» y el mismo fondo.
fn trozo_de(e: &Escritorio, todos: &[Escritorio]) -> Option<Trozo> {
    let extendido = |x: &Escritorio| {
        x.plugin == PLUGIN_WALLUX && x.fuente == e.fuente && x.ajustes.is_some_and(|a| a.extender)
    };
    if !extendido(e) {
        return None;
    }
    let cajas: Vec<[i32; 4]> = todos
        .iter()
        .filter(|x| extendido(x))
        .filter_map(|x| {
            let ((px, py), (w, h)) = (x.posicion?, x.tamano?);
            Some([px, py, px + w, py + h])
        })
        .collect();
    let [x0, y0, x1, y1] = cajas.iter().copied().reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })?;
    let (px, py) = e.posicion?;
    let positivo = |v: i32| u32::try_from(v).ok();
    (cajas.len() > 1).then_some(Trozo {
        desfase: [positivo(px - x0)?, positivo(py - y0)?],
        total: [positivo(x1 - x0)?, positivo(y1 - y0)?],
    })
}

/// Escritorios con el plugin de Wallux y una escena puesta.
pub fn pedidos(escritorios: &[Escritorio]) -> BTreeMap<i64, Pedido> {
    escritorios
        .iter()
        .filter(|e| e.plugin == PLUGIN_WALLUX)
        .filter_map(|e| {
            let (ruta, tipo) = archivo_de(&e.fuente.replace("$HOME", &home()))?;
            if !tipo.eq_ignore_ascii_case("scene") {
                return None;
            }
            let trozo = trozo_de(e, escritorios);
            let encaje = e.ajustes.map_or(Encaje::Recortar, |a| a.encaje);
            let tam = e
                .tamano
                .and_then(|(w, h)| Some([u32::try_from(w).ok()?, u32::try_from(h).ok()?]))
                .filter(|[w, h]| *w > 0 && *h > 0)
                .unwrap_or([1920, 1080]);
            Some((
                e.id,
                Pedido {
                    pantalla: e.pantalla,
                    carpeta: ruta.parent()?.to_path_buf(),
                    archivo: ruta.file_name()?.to_string_lossy().into_owned(),
                    tam,
                    // Extendido no hay bandas: las dos pantallas tienen que casar.
                    encaje: if trozo.is_some() && encaje == Encaje::Ajustar {
                        Encaje::Recortar
                    } else {
                        encaje
                    },
                    trozo,
                    propias: String::new(),
                    volumen: e
                        .ajustes
                        .filter(|a| !a.silencio)
                        .map_or(0, |a| a.volumen.min(100)),
                    fps: e.ajustes.map_or(30, |a| a.fps.clamp(1, 240)),
                    origen: e.posicion.map_or([0, 0], |(x, y)| [x, y]),
                },
            ))
        })
        .collect()
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

struct Pantalla {
    pedido: Pedido,
    /// Se crea con el primer envío del hilo de pintado: así ya se sabe si hay dmabuf.
    salida: Option<Salida>,
    nodo_anotado: Option<u32>,
    mirando: bool,
}

pub struct Servidor<S: Shell> {
    plasma: Plasma<S>,
    core: pw::core::CoreRc,
    appletsrc: PathBuf,
    visto: Option<SystemTime>,
    pantallas: BTreeMap<i64, Pantalla>,
    hilo: mpsc::Sender<Orden>,
    audio: Arc<Audio>,
    /// Viva solo mientras alguna escena visible usa el audio.
    captura: Option<Captura>,
    /// Carpeta de los ajustes de cada fondo (`nucleo::ajustes_fondo`) y cuándo cambió.
    propiedades: PathBuf,
    visto_propiedades: Option<SystemTime>,
}

impl<S: Shell> Servidor<S> {
    /// Cada segundo: mira si Plasma cambió, anota nodos nuevos y avisa al hilo de quién mira.
    fn tick(&mut self) {
        let fecha = std::fs::metadata(&self.appletsrc)
            .and_then(|m| m.modified())
            .ok();
        // Al guardar unos ajustes cambia la carpeta (se escribe un temporal y se renombra).
        let propias = std::fs::metadata(&self.propiedades)
            .and_then(|m| m.modified())
            .ok();
        if fecha.is_none() || fecha != self.visto || propias != self.visto_propiedades {
            self.visto = fecha;
            self.visto_propiedades = propias;
            if let Err(e) = self.reconciliar() {
                eprintln!("wallux-render: {e}");
            }
        }
        for (id, p) in &mut self.pantallas {
            let Some(salida) = &p.salida else { continue };
            let nodo = salida.nodo();
            if nodo.is_some() && nodo != p.nodo_anotado {
                match self.plasma.anotar_nodo(*id, nodo.unwrap_or(0)) {
                    Ok(()) => p.nodo_anotado = nodo,
                    Err(e) => eprintln!("wallux-render: {e}"),
                }
            }
            let mirando = salida.recibiendo();
            if mirando != p.mirando {
                p.mirando = mirando;
                let _ = self.hilo.send(Orden::Mirando {
                    id: *id,
                    si: mirando,
                });
            }
            salida.refrescar();
        }
        match (self.audio.quiere(), self.captura.is_some()) {
            (true, false) => match Captura::nueva(&self.core, Arc::clone(&self.audio)) {
                Ok(c) => self.captura = Some(c),
                Err(e) => eprintln!("wallux-render: captura de audio: {e}"),
            },
            (false, true) => self.captura = None,
            _ => {}
        }
    }

    fn reconciliar(&mut self) -> Result<(), String> {
        let escritorios = self.plasma.escritorios().map_err(|e| e.to_string())?;
        let mut pedidos = pedidos(&escritorios);
        for p in pedidos.values_mut() {
            if let Some(id) = p.carpeta.file_name() {
                let ruta = self.propiedades.join(id).with_extension("json");
                p.propias = std::fs::read_to_string(ruta).unwrap_or_default();
            }
        }
        let hilo = &self.hilo;
        let mut sin_nodo = Vec::new();
        self.pantallas.retain(|id, p| {
            let sigue = pedidos.get(id).is_some_and(|nuevo| *nuevo == p.pedido);
            if !sigue {
                let _ = hilo.send(Orden::Quitar { id: *id });
                if p.nodo_anotado.is_some() {
                    sin_nodo.push(*id);
                }
            }
            sigue
        });
        // El nodo quitado se borra de la configuración: PipeWire reusa los números, así que la
        // escena nueva puede salir con el mismo y el fondo no se enteraría del cambio (se quedaría
        // conectado a un nodo muerto). Pasando por 0 el fondo se reconecta y sabe cuándo destapar
        // la transición. Solo si la pantalla sigue con el fondo de Wallux: no se escribe en otro.
        // Lo mismo con las pantallas nuevas: pueden traer anotado un nodo de antes (se puso otro
        // plugin un rato, o el servicio acaba de arrancar) y que ahora le toque ese mismo número.
        sin_nodo.extend(pedidos.keys().filter(|id| !self.pantallas.contains_key(id)));
        sin_nodo.sort_unstable();
        sin_nodo.dedup();
        for id in sin_nodo {
            let sigue_wallux = escritorios
                .iter()
                .any(|e| e.id == id && e.plugin == PLUGIN_WALLUX);
            if sigue_wallux && let Err(e) = self.plasma.anotar_nodo(id, 0) {
                eprintln!("wallux-render: {e}");
            }
        }
        pedidos.retain(|id, _| !self.pantallas.contains_key(id));
        for (id, pedido) in pedidos {
            let _ = self.hilo.send(Orden::Poner {
                id,
                pedido: pedido.clone(),
            });
            self.pantallas.insert(
                id,
                Pantalla {
                    pedido,
                    salida: None,
                    nodo_anotado: None,
                    mirando: true,
                },
            );
        }
        Ok(())
    }

    fn recibir(&mut self, cuadro: Cuadro) {
        let id = cuadro.id;
        let Some(p) = self.pantallas.get_mut(&id) else {
            return;
        };
        let abrir =
            |planos, libre| nueva_salida(&self.core, &self.hilo, id, &p.pedido, planos, libre);
        match cuadro.envio {
            Envio::Anillo { planos, libre } => p.salida = abrir(planos, libre),
            Envio::Rgba(rgba) => {
                if p.salida.is_none() {
                    p.salida = abrir(Vec::new(), Arc::default());
                }
                if let Some(s) = &p.salida {
                    s.enviar(rgba);
                }
            }
            Envio::Listo(k) => {
                if let Some(s) = &p.salida {
                    s.listo(k);
                }
            }
            Envio::Pide => {
                if let Some(s) = &p.salida {
                    s.refrescar();
                }
            }
        }
    }

    /// Al salir, el plugin vuelve a negro en vez de quedarse esperando un nodo que ya no existe.
    fn cerrar(&mut self) {
        for (id, p) in &self.pantallas {
            if p.nodo_anotado.is_some() {
                let _ = self.plasma.anotar_nodo(*id, 0);
            }
        }
        self.pantallas.clear();
        self.captura = None;
    }
}

/// Abre el nodo de `PipeWire` de una pantalla. Lo que negocia se lo cuenta al hilo de pintado.
fn nueva_salida(
    core: &pw::core::CoreRc,
    hilo: &mpsc::Sender<Orden>,
    id: i64,
    pedido: &Pedido,
    planos: Vec<crate::salida::Plano>,
    libre: Arc<AtomicI32>,
) -> Option<Salida> {
    let hilo = hilo.clone();
    let avisar = Box::new(move |aviso| {
        let _ = hilo.send(match aviso {
            Aviso::Modo(dmabuf) => Orden::Modo { id, dmabuf },
            Aviso::Libre => Orden::Libre { id },
        });
    });
    Salida::nueva(
        core,
        &format!("wallux-pantalla-{}", pedido.pantalla),
        pedido.tam,
        planos,
        libre,
        avisar,
    )
    .map_err(|e| eprintln!("wallux-render: PipeWire: {e}"))
    .ok()
}

pub fn servir<S: Shell + 'static>(
    plasma: Plasma<S>,
    assets: &Path,
    appletsrc: &Path,
    anotacion_audio: &Path,
    propiedades: &Path,
) -> Result<(), String> {
    pw::init();
    let error = |e: pw::Error| format!("PipeWire: {e}");
    let bucle = pw::main_loop::MainLoopRc::new(None).map_err(error)?;
    let contexto = pw::context::ContextRc::new(&bucle, None).map_err(error)?;
    let core = contexto.connect_rc(None).map_err(error)?;
    // Si PipeWire se reinicia, esta conexión queda muerta (ni escenas ni audio) y no se rehace:
    // se sale con error y systemd vuelve a arrancar el servicio.
    let perdido = Rc::new(std::cell::Cell::new(false));
    let (para_salir, marca) = (bucle.clone(), Rc::clone(&perdido));
    let _vigia_core = core
        .add_listener_local()
        .error(move |id, _, res, mensaje| {
            if id == pw::core::PW_ID_CORE && res == -libc::EPIPE {
                eprintln!("wallux-render: se perdió PipeWire ({mensaje})");
                marca.set(true);
                para_salir.quit();
            }
        })
        .register();

    let (a_hilo, ordenes) = mpsc::channel();
    let (cuadros_tx, cuadros_rx) = pw::channel::channel::<Cuadro>();
    let assets = assets.to_path_buf();
    let audio = Arc::new(Audio::default());
    let raton = Arc::new(Raton::nuevo());
    // Sin él los fondos web no oyen la música ni siguen al ratón tras las ventanas; las escenas
    // siguen igual.
    if let Err(e) = crate::oyentes::servir(Arc::clone(&audio), Arc::clone(&raton), anotacion_audio)
    {
        eprintln!("wallux-render: sin audio ni ratón para los fondos web: {e}");
    }
    let audio_hilo = Arc::clone(&audio);
    let raton_hilo = Arc::clone(&raton);
    // El script de KWin «wallux-raton» manda aquí el cursor; sin él no hay parallax con el ratón.
    let _bus = match crate::raton::publicar(raton) {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("wallux-render: sin ratón para el parallax (D-Bus: {e})");
            None
        }
    };
    let hilo = std::thread::Builder::new()
        .name("pintado".into())
        .spawn(move || {
            crate::hilo::ejecutar(
                &ordenes,
                &|c| cuadros_tx.send(c).is_ok(),
                &assets,
                &audio_hilo,
                &raton_hilo,
            );
        })
        .map_err(|e| format!("no se pudo crear el hilo de pintado: {e}"))?;

    let servidor = Rc::new(RefCell::new(Servidor {
        plasma,
        core,
        appletsrc: appletsrc.to_path_buf(),
        visto: None,
        pantallas: BTreeMap::new(),
        hilo: a_hilo,
        audio,
        captura: None,
        propiedades: propiedades.to_path_buf(),
        visto_propiedades: None,
    }));
    let para_cuadros = Rc::clone(&servidor);
    let _recepcion =
        cuadros_rx.attach(bucle.loop_(), move |c| para_cuadros.borrow_mut().recibir(c));
    let para_tick = Rc::clone(&servidor);
    let temporizador = bucle
        .loop_()
        .add_timer(move |_| para_tick.borrow_mut().tick());
    let _ = temporizador.update_timer(Some(Duration::from_millis(1)), Some(Duration::from_secs(1)));
    let para_salir = bucle.clone();
    let _termino = bucle
        .loop_()
        .add_signal_local(pw::loop_::Signal::TERM, move || para_salir.quit());
    let para_salir = bucle.clone();
    let _interrupcion = bucle
        .loop_()
        .add_signal_local(pw::loop_::Signal::INT, move || para_salir.quit());
    eprintln!("wallux-render: esperando pantallas con el fondo «Wallux»");
    bucle.run();
    let mut s = servidor.borrow_mut();
    s.cerrar();
    // Cerrar el canal termina el hilo de pintado.
    let (cerrado, _) = mpsc::channel();
    s.hilo = cerrado;
    drop(s);
    let _ = hilo.join();
    if perdido.get() {
        return Err("PipeWire se reinició; systemd vuelve a arrancar wallux-render".into());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::estado::AjustesPantalla;

    fn escritorio(id: i64, plugin: &str, fuente: &str) -> Escritorio {
        Escritorio {
            id,
            pantalla: i32::try_from(id - 500).unwrap(),
            plugin: plugin.into(),
            fuente: fuente.into(),
            workshop_id: String::new(),
            aleatorio: false,
            ajustes: Some(AjustesPantalla {
                encaje: Encaje::Estirar,
                ..AjustesPantalla::default()
            }),
            tamano: Some((1080, 1920)),
            posicion: Some((0, 0)),
        }
    }

    #[test]
    fn solo_las_escenas_con_el_plugin_de_wallux() {
        let lista = [
            escritorio(500, PLUGIN_WALLUX, "file:///w/1/scene.json+scene"),
            escritorio(501, PLUGIN_WALLUX, "file:///w/2/v.mp4+video"),
            escritorio(502, kde::PLUGIN, "file:///w/3/scene.json+scene"),
            escritorio(503, PLUGIN_WALLUX, ""),
        ];
        let p = pedidos(&lista);
        assert_eq!(p.len(), 1);
        assert_eq!(
            p[&500],
            Pedido {
                pantalla: 0,
                carpeta: PathBuf::from("/w/1"),
                archivo: "scene.json".into(),
                tam: [1080, 1920],
                encaje: Encaje::Estirar,
                volumen: 0,
                fps: 15,
                origen: [0, 0],
                trozo: None,
                propias: String::new(),
            }
        );
    }

    #[test]
    fn extendido_reparte_el_mismo_fondo_entre_las_pantallas() {
        let mut lista = [
            escritorio(500, PLUGIN_WALLUX, "file:///w/1/scene.json+scene"),
            escritorio(501, PLUGIN_WALLUX, "file:///w/1/scene.json+scene"),
        ];
        for e in &mut lista {
            e.ajustes = Some(AjustesPantalla {
                extender: true,
                ..AjustesPantalla::default()
            });
        }
        lista[0].tamano = Some((1920, 1080));
        lista[0].posicion = Some((1080, 513));
        let p = pedidos(&lista);
        let total = [3000, 1920];
        assert_eq!(
            p[&500].trozo,
            Some(Trozo {
                desfase: [1080, 513],
                total
            })
        );
        assert_eq!(
            p[&501].trozo,
            Some(Trozo {
                desfase: [0, 0],
                total
            })
        );
        assert_eq!(p[&500].encaje, Encaje::Recortar);
        // Con fondos distintos no hay nada que repartir.
        lista[1].fuente = "file:///w/2/scene.json+scene".into();
        assert_eq!(pedidos(&lista)[&500].trozo, None);
    }
}
