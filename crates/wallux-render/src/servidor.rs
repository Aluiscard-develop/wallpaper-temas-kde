//! `wallux-render servir`: proceso residente que pinta las escenas de las pantallas con el motor
//! Wallux y se las manda al plugin puente por `PipeWire`.
//!
//! No tiene socket propio: la configuración de Plasma es la fuente de verdad. Cada segundo mira
//! la fecha de `plasma-org.kde.plasma.desktop-appletsrc` (un `stat`); si cambió, relee los
//! escritorios por D-Bus y crea, cambia o quita las salidas. Vídeo y web los pinta el propio
//! plugin, así que aquí solo entran las escenas.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use kde::{PLUGIN_WALLUX, Plasma, Shell, archivo_de};
use nucleo::estado::{Encaje, Escritorio};
use pipewire as pw;

use crate::gpu::{EscenaGpu, Gpu, Lienzo};
use crate::salida::Salida;

/// Lo que una pantalla pide: qué escena, a qué tamaño y con qué encaje.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedido {
    pub pantalla: i32,
    pub carpeta: PathBuf,
    pub archivo: String,
    pub tam: [u32; 2],
    pub encaje: Encaje,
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
                    encaje: e.ajustes.map_or(Encaje::Recortar, |a| a.encaje),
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
    /// `None` si la escena no se pudo cargar (ya se avisó).
    salida: Option<Salida>,
    nodo_anotado: Option<u32>,
}

pub struct Servidor<S: Shell> {
    plasma: Plasma<S>,
    core: pw::core::CoreRc,
    assets: PathBuf,
    appletsrc: PathBuf,
    visto: Option<SystemTime>,
    gpu: Option<Gpu>,
    pantallas: BTreeMap<i64, Pantalla>,
    ticks: u64,
}

impl<S: Shell> Servidor<S> {
    fn nuevo(
        plasma: Plasma<S>,
        core: pw::core::CoreRc,
        assets: PathBuf,
        appletsrc: PathBuf,
    ) -> Self {
        Self {
            plasma,
            core,
            assets,
            appletsrc,
            visto: None,
            gpu: None,
            pantallas: BTreeMap::new(),
            ticks: 0,
        }
    }

    /// Cada 250 ms: anota nodos nuevos; cada segundo, mira Plasma y reenvía el último cuadro.
    fn tick(&mut self) {
        self.ticks += 1;
        if self.ticks % 4 == 1 {
            let fecha = std::fs::metadata(&self.appletsrc)
                .and_then(|m| m.modified())
                .ok();
            if fecha.is_none() || fecha != self.visto {
                self.visto = fecha;
                if let Err(e) = self.reconciliar() {
                    eprintln!("wallux-render: {e}");
                }
            }
            for p in self.pantallas.values() {
                if let Some(s) = &p.salida {
                    s.refrescar();
                }
            }
        }
        for (id, p) in &mut self.pantallas {
            let nodo = p.salida.as_ref().and_then(Salida::nodo);
            if nodo.is_some() && nodo != p.nodo_anotado {
                match self.plasma.anotar_nodo(*id, nodo.unwrap_or(0)) {
                    Ok(()) => p.nodo_anotado = nodo,
                    Err(e) => eprintln!("wallux-render: {e}"),
                }
            }
        }
    }

    fn reconciliar(&mut self) -> Result<(), String> {
        let escritorios = self.plasma.escritorios().map_err(|e| e.to_string())?;
        let mut pedidos = pedidos(&escritorios);
        self.pantallas
            .retain(|id, p| pedidos.get(id).is_some_and(|nuevo| *nuevo == p.pedido));
        pedidos.retain(|id, _| !self.pantallas.contains_key(id));
        for (id, pedido) in pedidos {
            let salida = match self.preparar(&pedido) {
                Ok(s) => Some(s),
                Err(e) => {
                    eprintln!(
                        "wallux-render: pantalla {}: {}: {e}",
                        pedido.pantalla,
                        pedido.carpeta.display()
                    );
                    None
                }
            };
            self.pantallas.insert(
                id,
                Pantalla {
                    pedido,
                    salida,
                    nodo_anotado: None,
                },
            );
        }
        Ok(())
    }

    /// Carga la escena, la pinta y abre su salida de `PipeWire`.
    fn preparar(&mut self, pedido: &Pedido) -> Result<Salida, String> {
        let fuente = escena::archivos::Fuente::abrir(&pedido.carpeta, Some(&self.assets))
            .map_err(|e| e.to_string())?;
        let escena = escena::escena::cargar(&fuente, &pedido.archivo).map_err(|e| e.to_string())?;
        if !escena.omitido.is_empty() {
            let lista: Vec<String> = escena
                .omitido
                .iter()
                .map(|(que, n)| format!("{que} ×{n}"))
                .collect();
            eprintln!(
                "wallux-render: pantalla {}: aún no se pinta: {}",
                pedido.pantalla,
                lista.join(", ")
            );
        }
        if self.gpu.is_none() {
            let gpu = Gpu::nueva().map_err(|e| e.to_string())?;
            eprintln!("wallux-render: GPU {}", gpu.nombre);
            self.gpu = Some(gpu);
        }
        let gpu = self.gpu.as_ref().ok_or("sin GPU")?;
        let escena = EscenaGpu::subir(gpu, escena);
        let lienzo = Lienzo::nuevo(gpu, pedido.tam);
        escena.pintar(gpu, &lienzo.vista, pedido.tam, pedido.encaje);
        let rgba = lienzo.leer(gpu).map_err(|e| e.to_string())?;
        let salida = Salida::nueva(
            &self.core,
            &format!("wallux-pantalla-{}", pedido.pantalla),
            pedido.tam,
        )
        .map_err(|e| format!("PipeWire: {e}"))?;
        salida.enviar(rgba);
        Ok(salida)
    }

    /// Al salir, el plugin vuelve a negro en vez de quedarse esperando un nodo que ya no existe.
    fn cerrar(&mut self) {
        for (id, p) in &self.pantallas {
            if p.nodo_anotado.is_some() {
                let _ = self.plasma.anotar_nodo(*id, 0);
            }
        }
        self.pantallas.clear();
    }
}

pub fn servir<S: Shell + 'static>(
    plasma: Plasma<S>,
    assets: &Path,
    appletsrc: &Path,
) -> Result<(), String> {
    pw::init();
    let error = |e: pw::Error| format!("PipeWire: {e}");
    let bucle = pw::main_loop::MainLoopRc::new(None).map_err(error)?;
    let contexto = pw::context::ContextRc::new(&bucle, None).map_err(error)?;
    let core = contexto.connect_rc(None).map_err(error)?;
    let servidor = Rc::new(RefCell::new(Servidor::nuevo(
        plasma,
        core,
        assets.to_path_buf(),
        appletsrc.to_path_buf(),
    )));

    let para_tick = Rc::clone(&servidor);
    let temporizador = bucle
        .loop_()
        .add_timer(move |_| para_tick.borrow_mut().tick());
    let _ = temporizador.update_timer(
        Some(Duration::from_millis(1)),
        Some(Duration::from_millis(250)),
    );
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
    servidor.borrow_mut().cerrar();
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
            }
        );
    }
}
