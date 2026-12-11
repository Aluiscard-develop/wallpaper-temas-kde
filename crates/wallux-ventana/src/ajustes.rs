//! Sección «Ajustes» de un fondo: sus propiedades de usuario (colores, deslizadores, interruptores,
//! desplegables) con lo que cambiaste encima. Se guardan con `nucleo::ajustes_fondo` y el fondo,
//! si está puesto, los recoge solo (la página web o wallux-render miran ese archivo).

use nucleo::ajustes_fondo::{self as af, Propiedad, Tipo};
use nucleo::{Error, Resultado};
use serde_json::{Map, Value};
use slint::{Color, ModelRc, SharedString, VecModel};

use crate::idioma::tr;
use crate::interfaz::{ItemPropiedad, Ventana};
use crate::{App, con_ui, mostrar};

/// `"r g b"` de 0 a 1 → color y `#rrggbb`.
fn color(v: &Value) -> (Color, String) {
    let canales: Vec<f64> = af::en_texto(v)
        .split_whitespace()
        .filter_map(|c| c.parse().ok())
        .collect();
    let [r, g, b] = match canales.as_slice() {
        [r, g, b] => [*r, *g, *b],
        _ => [0.0; 3],
    }
    .map(|c| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255 tras clamp
        let c = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        c
    });
    (
        Color::from_rgb_u8(r, g, b),
        format!("#{r:02x}{g:02x}{b:02x}"),
    )
}

#[allow(clippy::cast_possible_truncation)] // f32 basta para un deslizador
fn fila(p: &Propiedad, actual: &Value, cambiada: bool) -> ItemPropiedad {
    let mut item = ItemPropiedad {
        clave: p.clave.as_str().into(),
        texto: p.texto.as_str().into(),
        cambiada,
        valor: af::en_texto(actual).into(),
        ..ItemPropiedad::default()
    };
    match &p.tipo {
        Tipo::Rotulo => item.tipo = 0,
        Tipo::Interruptor => {
            item.tipo = 1;
            item.activo = actual.as_bool().unwrap_or(false);
        }
        Tipo::Deslizador { min, max, paso } => {
            item.tipo = 2;
            item.minimo = *min as f32;
            item.maximo = *max as f32;
            item.paso = paso.unwrap_or(0.0) as f32;
            item.numero = af::en_texto(actual).parse::<f64>().unwrap_or(*min) as f32;
        }
        Tipo::Color => {
            item.tipo = 3;
            let (c, hex) = color(actual);
            item.color = c;
            item.valor = hex.into();
        }
        Tipo::Desplegable(ops) => {
            item.tipo = 4;
            let v = af::en_texto(actual);
            let nombres: Vec<SharedString> = ops.iter().map(|(_, e)| e.as_str().into()).collect();
            item.opciones = ModelRc::new(VecModel::from(nombres));
            item.indice = ops
                .iter()
                .position(|(o, _)| *o == v)
                .and_then(|i| i32::try_from(i).ok())
                .unwrap_or(-1);
        }
        Tipo::Texto => item.tipo = 5,
    }
    item
}

impl App {
    fn lista_de(&self, id: &str) -> Resultado<(String, Vec<Propiedad>)> {
        let fondo = self
            .biblioteca
            .por_id(id)
            .ok_or_else(|| Error::usuario(format!("no hay ningún fondo {id}")))?;
        Ok((fondo.titulo.clone(), af::leer_proyecto(&fondo.carpeta)?))
    }

    pub(crate) fn pintar_ajustes(&self, ui: &Ventana) -> Resultado<()> {
        let Some(id) = &self.ajustes_de else {
            return Ok(());
        };
        let (titulo, lista) = self.lista_de(id)?;
        let cambios = af::cargar(&af::ruta(&self.rutas, id));
        let mut valores: Map<String, Value> = lista
            .iter()
            .map(|p| (p.clave.clone(), p.original.clone()))
            .collect();
        valores.extend(cambios.clone());
        let filas: Vec<ItemPropiedad> = lista
            .iter()
            .filter(|p| af::visible(p.condicion.as_deref(), &valores))
            .map(|p| {
                let actual = valores.get(&p.clave).unwrap_or(&p.original);
                fila(p, actual, cambios.contains_key(&p.clave))
            })
            .collect();
        ui.set_ajustes_titulo(titulo.into());
        ui.set_lista_propiedades(ModelRc::new(VecModel::from(filas)));
        ui.set_vista(-3);
        Ok(())
    }

    /// `valor` como llega de la interfaz: índice en un desplegable, `rgb R G B` (0–255) de una
    /// muestra de color, o el texto escrito.
    fn cambiar_propiedad(&self, clave: &str, valor: &str) -> Resultado<()> {
        let Some(id) = &self.ajustes_de else {
            return Ok(());
        };
        let (_, lista) = self.lista_de(id)?;
        let p = lista
            .iter()
            .find(|p| p.clave == clave)
            .ok_or_else(|| Error::usuario(format!("no existe el ajuste {clave}")))?;
        let texto = match (&p.tipo, valor.strip_prefix("rgb ")) {
            (Tipo::Desplegable(ops), _) => valor
                .parse::<usize>()
                .ok()
                .and_then(|i| ops.get(i))
                .map_or_else(|| valor.to_owned(), |(v, _)| v.clone()),
            (Tipo::Color, Some(rgb)) => {
                let c: Vec<u8> = rgb
                    .split_whitespace()
                    .filter_map(|c| c.parse().ok())
                    .collect();
                c.iter()
                    .fold(String::from("#"), |t, c| format!("{t}{c:02x}"))
            }
            _ => valor.to_owned(),
        };
        let nuevo = af::interpretar(p, &texto)?;
        let ruta = af::ruta(&self.rutas, id);
        let mut cambios = af::cargar(&ruta);
        if nuevo == p.original {
            cambios.remove(clave);
        } else {
            cambios.insert(clave.to_owned(), nuevo);
        }
        af::guardar(&ruta, &cambios)
    }

    fn propiedad_original(&self, clave: &str) -> Resultado<()> {
        let Some(id) = &self.ajustes_de else {
            return Ok(());
        };
        let ruta = af::ruta(&self.rutas, id);
        let mut cambios = af::cargar(&ruta);
        if clave.is_empty() {
            cambios.clear();
        } else {
            cambios.remove(clave);
        }
        af::guardar(&ruta, &cambios)
    }
}

pub(crate) fn conectar_ajustes(ui: &Ventana) {
    let c = con_ui(ui);
    ui.on_abrir_ajustes(move |id| {
        c(&|ui, app| {
            app.ajustes_de = Some(id.to_string());
            ui.set_mensaje("".into());
            if let Err(e) = app.pintar_ajustes(ui) {
                app.ajustes_de = None;
                mostrar(ui, Err(e));
            }
        });
    });
    let c = con_ui(ui);
    ui.on_cerrar_ajustes(move || {
        c(&|ui, app| {
            app.ajustes_de = None;
            ui.set_mensaje("".into());
            app.pintar(ui);
        });
    });
    let c = con_ui(ui);
    ui.on_cambiar_propiedad(move |clave, valor| {
        c(&|ui, app| {
            let r = app.cambiar_propiedad(&clave, &valor);
            let r = r.and_then(|()| app.pintar_ajustes(ui));
            mostrar(ui, r.map(|()| tr("Guardado.").into()));
        });
    });
    let c = con_ui(ui);
    ui.on_propiedad_original(move |clave| {
        c(&|ui, app| {
            let r = app.propiedad_original(&clave);
            let r = r.and_then(|()| app.pintar_ajustes(ui));
            mostrar(ui, r.map(|()| tr("Guardado.").into()));
        });
    });
}
