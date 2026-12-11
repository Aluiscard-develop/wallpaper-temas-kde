//! Traduce los shaders de Wallpaper Engine (GLSL antiguo con macros al estilo HLSL y anotaciones
//! JSON en comentarios) a GLSL 450 para Vulkan, que wgpu compila con naga.
//!
//! Los shaders se leen de `assets/shaders` de la instalación de WE en tiempo de ejecución; aquí no
//! se incluye ninguno. Lo que se hace:
//!
//! - `#include "x"` se sustituye por `shaders/x` (una vez cada uno).
//! - `// [COMBO] {...}` define una macro con su valor (del material o el de por defecto).
//! - `uniform T nombre; // {...}` (no muestreadores) pasan a un bloque `std140` (grupo 0,
//!   enlace 0); su anotación dice de qué clave del material sale el valor.
//! - `uniform sampler2D g_TextureN` pasa a `texture2D` + `sampler` separados (enlaces `1+2N` y
//!   `2+2N`), y cada `texSample2D(g_TextureN, …)` a `texture(sampler2D(…), …)`.
//! - `attribute`/`varying` pasan a `in`/`out` con `location`; `gl_FragColor` a una salida.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::Value;

use crate::{Error, Resultado, preproceso, tipado};

/// Cabecera común: los nombres al estilo HLSL que usan los shaders de WE.
const CABECERA: &str = "\
#define GLSL 1
#define HLSL 0
#define highp
#define mediump
#define lowp
#define float2 vec2
#define float3 vec3
#define float4 vec4
#define float2x2 mat2
#define float3x3 mat3
#define float4x4 mat4
#define int2 ivec2
#define int3 ivec3
#define int4 ivec4
#define mul(x, y) ((y) * (x))
#define frac fract
#define lerp mix
#define saturate(x) clamp(x, 0.0, 1.0)
#define CAST2(x) (vec2(x))
#define CAST3(x) (vec3(x))
#define CAST4(x) (vec4(x))
#define CAST3X3(x) (mat3(x))
#define ddx dFdx
#define ddy dFdy
#define atan2 atan
#define fmod(x, y) ((x) - (y) * trunc((x) / (y)))
#define sample wallux_sample
#define log10(x) (log2(x) * 0.301029995663981)
";

/// Tipo GLSL de un uniforme del bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Float,
    Int,
    Vec2,
    Vec3,
    Vec4,
    Mat3,
    Mat4,
}

impl Tipo {
    fn desde(texto: &str) -> Option<Self> {
        Some(match texto {
            "float" => Self::Float,
            "int" | "bool" => Self::Int,
            "vec2" | "float2" => Self::Vec2,
            "vec3" | "float3" => Self::Vec3,
            "vec4" | "float4" => Self::Vec4,
            "mat3" | "float3x3" => Self::Mat3,
            "mat4" | "float4x4" => Self::Mat4,
            _ => return None,
        })
    }

    fn glsl(self) -> &'static str {
        match self {
            Self::Float => "float",
            Self::Int => "int",
            Self::Vec2 => "vec2",
            Self::Vec3 => "vec3",
            Self::Vec4 => "vec4",
            Self::Mat3 => "mat3",
            Self::Mat4 => "mat4",
        }
    }

    /// Número de componentes `f32` que tiene el valor.
    pub fn componentes(self) -> usize {
        match self {
            Self::Float | Self::Int => 1,
            Self::Vec2 => 2,
            Self::Vec3 => 3,
            Self::Vec4 => 4,
            Self::Mat3 => 9,
            Self::Mat4 => 16,
        }
    }

    /// Alineación y tamaño en `std140` (en bytes) de un elemento suelto.
    fn std140(self) -> (usize, usize) {
        match self {
            Self::Float | Self::Int => (4, 4),
            Self::Vec2 => (8, 8),
            Self::Vec3 => (16, 12),
            Self::Vec4 => (16, 16),
            Self::Mat3 => (16, 48),
            Self::Mat4 => (16, 64),
        }
    }
}

/// Un uniforme del bloque, con su posición en `std140`.
#[derive(Debug, Clone, PartialEq)]
pub struct Uniforme {
    pub nombre: String,
    pub tipo: Tipo,
    /// Elementos si es un array (`None` si no).
    pub array: Option<usize>,
    pub desplazamiento: usize,
    /// Anotación JSON del shader (`material`, `default`…), si la hay.
    pub anotacion: Option<Value>,
}

/// Un muestreador `g_TextureN`.
#[derive(Debug, Clone, PartialEq)]
pub struct Muestreador {
    pub ranura: usize,
    pub anotacion: Option<Value>,
}

/// Un atributo de vértice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Atributo {
    pub nombre: String,
    pub componentes: usize,
    pub posicion: u32,
}

#[derive(Debug, Clone)]
pub struct Traducido {
    pub vertice: String,
    pub fragmento: String,
    pub uniformes: Vec<Uniforme>,
    /// Tamaño del bloque de uniformes en bytes (múltiplo de 16, al menos 16).
    pub tam_bloque: usize,
    pub muestreadores: Vec<Muestreador>,
    pub atributos: Vec<Atributo>,
    /// Combos con el valor usado.
    pub combos: BTreeMap<String, i64>,
}

pub fn enlace_textura(ranura: usize) -> u32 {
    u32::try_from(1 + 2 * ranura).unwrap_or(u32::MAX)
}

pub fn enlace_muestreo(ranura: usize) -> u32 {
    u32::try_from(2 + 2 * ranura).unwrap_or(u32::MAX)
}

/// Sustituye los `#include` leyendo con `leer` (recibe el nombre tal cual va entre comillas).
/// Cada uno queda entre marcas de [`preproceso`], que al resolver los `#if` deja solo el primero
/// que se compila.
pub fn expandir_includes(
    fuente: &str,
    leer: &mut dyn FnMut(&str) -> Resultado<String>,
) -> Resultado<String> {
    fn paso(
        fuente: &str,
        leer: &mut dyn FnMut(&str) -> Resultado<String>,
        abiertos: &mut Vec<String>,
    ) -> Resultado<String> {
        let mut salida = String::with_capacity(fuente.len());
        for linea in fuente.lines() {
            let recortada = linea.trim_start();
            if let Some(resto) = recortada.strip_prefix("#include") {
                let nombre = resto
                    .trim()
                    .trim_matches(|c| c == '"' || c == '<' || c == '>');
                if !abiertos.iter().any(|a| a == nombre) {
                    let dentro = leer(nombre)?;
                    abiertos.push(nombre.to_owned());
                    let dentro = paso(&dentro, leer, abiertos)?;
                    abiertos.pop();
                    let _ = write!(
                        salida,
                        "{}{nombre}\n{dentro}{}{nombre}",
                        preproceso::INICIO_INCLUDE,
                        preproceso::FIN_INCLUDE
                    );
                }
                salida.push('\n');
            } else {
                salida.push_str(linea);
                salida.push('\n');
            }
        }
        Ok(salida)
    }
    paso(fuente, leer, &mut Vec::new())
}

/// Anotación JSON tras `//` en una línea, si la hay.
fn anotacion(linea: &str) -> Option<Value> {
    let (_, comentario) = linea.split_once("//")?;
    let json = comentario.trim();
    let json = json.strip_prefix("[COMBO]").unwrap_or(json).trim();
    json.starts_with('{')
        .then(|| serde_json::from_str(json).ok())
        .flatten()
}

/// Combos declarados con `// [COMBO]` y su valor por defecto.
pub fn combos_declarados(fuente: &str) -> BTreeMap<String, i64> {
    let mut combos = BTreeMap::new();
    for linea in fuente.lines() {
        if !linea.contains("[COMBO]") {
            continue;
        }
        if let Some(a) = anotacion(linea)
            && let Some(nombre) = a.get("combo").and_then(Value::as_str)
        {
            let defecto = a.get("default").and_then(Value::as_i64).unwrap_or(0);
            combos.insert(nombre.to_owned(), defecto);
        }
    }
    combos
}

/// Si una línea es `uniform T nombre[N]; // …`, devuelve tipo, nombre y tamaño del array.
fn declaracion_uniforme(linea: &str) -> Option<(&str, &str, Option<usize>)> {
    let codigo = linea.split("//").next()?.trim();
    let resto = codigo.strip_prefix("uniform")?.trim_start();
    let resto = resto.strip_suffix(';')?.trim();
    let mut partes = resto.split_whitespace();
    let mut tipo = partes.next()?;
    if matches!(tipo, "highp" | "mediump" | "lowp") {
        tipo = partes.next()?;
    }
    let nombre_array = partes.next()?;
    if partes.next().is_some() {
        return None;
    }
    match nombre_array.split_once('[') {
        Some((nombre, n)) => Some((tipo, nombre, n.trim_end_matches(']').parse().ok())),
        None => Some((tipo, nombre_array, None)),
    }
}

fn identificador(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Reescribe `texSample2D(g_TextureN, …)` y compañía a muestreo separado de Vulkan.
fn reescribir_muestreos(codigo: &str) -> String {
    const FUNCIONES: [(&str, &str); 4] = [
        ("texSample2DLod", "textureLod"),
        ("texture2DLod", "textureLod"),
        ("texSample2D", "texture"),
        ("texture2D", "texture"),
    ];
    let mut salida = String::with_capacity(codigo.len());
    let mut resto = codigo;
    'fuera: while !resto.is_empty() {
        for (de, a) in FUNCIONES {
            if let Some(tras) = resto.strip_prefix(de)
                && !salida.chars().last().is_some_and(identificador)
                && !tras.starts_with(identificador)
            {
                let tras_parentesis = tras.trim_start();
                if let Some(args) = tras_parentesis.strip_prefix('(') {
                    let args_sin = args.trim_start();
                    let fin = args_sin
                        .find(|c: char| !identificador(c))
                        .unwrap_or(args_sin.len());
                    let muestreador = &args_sin[..fin];
                    let despues = args_sin[fin..].trim_start();
                    if !muestreador.is_empty() && despues.starts_with(',') {
                        let _ = write!(salida, "{a}(sampler2D({muestreador}, {muestreador}_m)");
                        resto = despues;
                        continue 'fuera;
                    }
                }
            }
        }
        let mut letras = resto.chars();
        if let Some(c) = letras.next() {
            salida.push(c);
        }
        resto = letras.as_str();
    }
    salida
}

/// Quita comentarios de bloque `/* … */` (las anotaciones van en comentarios de línea).
fn sin_comentarios_de_bloque(fuente: &str) -> String {
    let mut salida = String::with_capacity(fuente.len());
    let mut resto = fuente;
    while let Some(inicio) = resto.find("/*") {
        // `//* …` es un comentario de línea: se deja entero.
        let linea = resto[..inicio].rfind('\n').map_or(0, |i| i + 1);
        if resto[linea..=inicio].contains("//") {
            let fin = resto[inicio..]
                .find('\n')
                .map_or(resto.len(), |i| inicio + i);
            salida.push_str(&resto[..fin]);
            resto = &resto[fin..];
            continue;
        }
        salida.push_str(&resto[..inicio]);
        match resto[inicio + 2..].find("*/") {
            Some(fin) => {
                // Se conservan los saltos de línea para que los errores den la línea buena.
                let dentro = &resto[inicio..inicio + 2 + fin + 2];
                salida.extend(dentro.chars().filter(|&c| c == '\n'));
                resto = &resto[inicio + 2 + fin + 2..];
            }
            None => {
                resto = "";
            }
        }
    }
    salida.push_str(resto);
    salida
}

/// Cambia los nombres que son otra forma de llamar a una textura (`#define X g_Texture1`).
fn sin_alias(codigo: &str) -> String {
    let mut codigo = codigo.to_owned();
    let alias: Vec<(String, String)> = codigo
        .lines()
        .filter_map(|l| {
            let mut p = l.trim().strip_prefix("#define ")?.split_whitespace();
            let (nombre, valor) = (p.next()?, p.next()?);
            let n = valor.strip_prefix("g_Texture")?;
            n.parse::<usize>().ok()?;
            Some((nombre.to_owned(), valor.to_owned()))
        })
        .collect();
    for (nombre, valor) in alias {
        let mut salida = String::with_capacity(codigo.len());
        for linea in codigo.lines() {
            if linea.trim_start().starts_with("#define") && linea.contains(&nombre) {
                salida.push('\n');
                continue;
            }
            let mut resto = linea;
            while let Some(i) = resto.find(&nombre) {
                let fin = i + nombre.len();
                let suelto = !resto[..i].ends_with(identificador)
                    && !resto[fin..].starts_with(identificador);
                salida.push_str(&resto[..i]);
                salida.push_str(if suelto { &valor } else { &nombre });
                resto = &resto[fin..];
            }
            salida.push_str(resto);
            salida.push('\n');
        }
        codigo = salida;
    }
    codigo
}

/// Traduce el par vértice/fragmento (ya con los `#include` expandidos). `combos` manda sobre los
/// valores por defecto; `texturas` dice qué ranuras tienen textura (para los combos de
/// muestreador, que valen 1 si hay textura).
pub fn traducir(
    vertice: &str,
    fragmento: &str,
    combos: &BTreeMap<String, i64>,
    texturas: &BTreeSet<usize>,
) -> Resultado<Traducido> {
    let vertice = sin_comentarios_de_bloque(vertice);
    let fragmento = sin_comentarios_de_bloque(fragmento);

    let mut valores = combos_declarados(&vertice);
    valores.extend(combos_declarados(&fragmento));
    // Combos de muestreador: 1 si la ranura tiene textura.
    for linea in vertice.lines().chain(fragmento.lines()) {
        if let Some((tipo, nombre, _)) = declaracion_uniforme(linea)
            && tipo == "sampler2D"
            && let Some(a) = anotacion(linea)
            && let Some(combo) = a.get("combo").and_then(Value::as_str)
        {
            let ranura = ranura_de(nombre);
            valores.insert(
                combo.to_owned(),
                i64::from(ranura.is_some_and(|r| texturas.contains(&r))),
            );
        }
    }
    for (k, v) in combos {
        valores.insert(k.clone(), *v);
    }

    // Lo que define la cabecera también cuenta en las condiciones.
    let mut macros = valores.clone();
    for (nombre, valor) in [("GLSL", 1), ("HLSL", 0)] {
        macros.insert(nombre.to_owned(), valor);
    }
    let vertice = preproceso::resolver(&vertice, &macros);
    let fragmento = preproceso::resolver(&fragmento, &macros);

    let vertice = sin_alias(&vertice);
    let fragmento = sin_alias(&fragmento);

    let mut t = Traductor::default();
    let mut cuerpo_v = String::new();
    let mut cuerpo_f = String::new();
    for linea in vertice.lines() {
        t.linea(true, linea, &mut cuerpo_v)?;
    }
    for linea in fragmento.lines() {
        t.linea(false, linea, &mut cuerpo_f)?;
    }
    let Traductor {
        uniformes,
        muestreadores,
        desplazamiento,
        atributos,
        al_salir,
        al_entrar,
        ..
    } = t;
    let tam_bloque = desplazamiento.next_multiple_of(16).max(16);
    let mut comun = String::from("#version 450\n");
    comun.push_str(CABECERA);
    for (nombre, valor) in &valores {
        let _ = writeln!(comun, "#define {nombre} {valor}");
    }
    comun.push_str("layout(std140, set=0, binding=0) uniform Wallux {\n");
    if uniformes.is_empty() {
        comun.push_str("    vec4 wallux_relleno;\n");
    }
    for u in &uniformes {
        // Los arrays del bloque (std140) no son del tipo que esperan las funciones: `main` los
        // copia a una variable normal.
        let (prefijo, array) = u
            .array
            .map(|n| (BLOQUE, format!("[{n}]")))
            .unwrap_or_default();
        let _ = writeln!(comun, "    {} {prefijo}{}{array};", u.tipo.glsl(), u.nombre);
    }
    comun.push_str("};\n");
    for m in muestreadores.values() {
        let _ = writeln!(
            comun,
            "layout(set=0, binding={}) uniform texture2D g_Texture{r};\n\
             layout(set=0, binding={}) uniform sampler g_Texture{r}_m;",
            enlace_textura(m.ranura),
            enlace_muestreo(m.ranura),
            r = m.ranura
        );
    }
    let vertice = componer(&comun, &cuerpo_v, &uniformes, "", &al_salir);
    comun.push_str("layout(location=0) out vec4 wallux_color;\n");
    comun.push_str("#define gl_FragColor wallux_color\n");
    let fragmento = componer(&comun, &cuerpo_f, &uniformes, &al_entrar, "");
    Ok(Traducido {
        vertice,
        fragmento,
        uniformes,
        tam_bloque,
        muestreadores: muestreadores.into_values().collect(),
        atributos,
        combos: valores,
    })
}

/// Prefijo de los uniformes array dentro del bloque.
const BLOQUE: &str = "wallux_b_";

/// Cómo se usa un array en un sitio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Uso {
    /// Lee un elemento.
    Lee,
    /// Escribe en un elemento.
    Escribe,
    /// Entero: se pasa o se copia.
    Entero,
}

/// Dónde empieza cada aparición de la palabra `nombre`.
fn apariciones<'a>(codigo: &'a str, nombre: &'a str) -> impl Iterator<Item = usize> + 'a {
    codigo.match_indices(nombre).map(|(i, _)| i).filter(|&i| {
        !codigo[..i].ends_with(identificador)
            && !codigo[i + nombre.len()..].starts_with(identificador)
    })
}

fn renombrar(codigo: &str, de: &str, a: &str) -> String {
    let mut salida = String::with_capacity(codigo.len());
    let mut desde = 0;
    for i in apariciones(codigo, de) {
        salida.push_str(&codigo[desde..i]);
        salida.push_str(a);
        desde = i + de.len();
    }
    salida.push_str(&codigo[desde..]);
    salida
}

fn usos<'a>(codigo: &'a str, nombre: &'a str) -> impl Iterator<Item = Uso> + 'a {
    apariciones(codigo, nombre).map(|i| {
        let tras = codigo[i + nombre.len()..].trim_start();
        if !tras.starts_with('[') {
            return Uso::Entero;
        }
        let mut hondo = 0;
        let fin = tras.find(|c| {
            hondo += match c {
                '[' => 1,
                ']' => -1,
                _ => 0,
            };
            hondo == 0
        });
        let sigue = fin.map_or("", |f| tras[f + 1..].trim_start());
        let asigna = sigue.starts_with('=') && !sigue.starts_with("==");
        let opera = ["+=", "-=", "*=", "/=", "++", "--", "."]
            .iter()
            .any(|o| sigue.starts_with(o));
        if asigna || opera {
            Uso::Escribe
        } else {
            Uso::Lee
        }
    })
}

/// Quita las copias locales del uniforme array `nombre` (`float a[64] = g_AudioSpectrum64Left;`)
/// que solo se leen: su sitio lo ocupa el uniforme.
fn sin_copias(codigo: &str, nombre: &str) -> String {
    let mut codigo = codigo.to_owned();
    let mut desde = 0;
    loop {
        let sitio = apariciones(&codigo, nombre).find(|&i| i >= desde);
        let Some(i) = sitio else {
            return codigo;
        };
        desde = i + nombre.len();
        let linea = codigo[..i].rfind('\n').map_or(0, |n| n + 1);
        // `tipo copia[N] = ` antes y `;` después.
        let Some(copia) = codigo[linea..i]
            .trim()
            .strip_suffix('=')
            .and_then(|d| d.trim_end().strip_suffix(']')?.split_once('['))
            .and_then(|(d, _)| d.trim_end().split_once(char::is_whitespace))
            .map(|(_, n)| n.trim().to_owned())
            .filter(|n| !n.is_empty() && n.chars().all(identificador))
        else {
            continue;
        };
        let Some(tras) = codigo[desde..].trim_start().strip_prefix(';') else {
            continue;
        };
        let inicio = codigo.len() - tras.len();
        // Hasta donde acaba su bloque.
        let mut hondo = 0;
        let fin = tras
            .find(|c| {
                hondo += match c {
                    '{' => 1,
                    '}' => -1,
                    _ => 0,
                };
                hondo < 0
            })
            .map_or(codigo.len(), |f| inicio + f);
        if usos(&codigo[inicio..fin], &copia).all(|u| u == Uso::Lee) {
            let bloque = renombrar(&codigo[inicio..fin], &copia, nombre);
            codigo = format!("{}{bloque}{}", &codigo[..linea], &codigo[fin..]);
            desde = linea;
        }
    }
}

/// Une la parte común y el cuerpo de una etapa, con un `main` que hace lo de `antes` y `despues`
/// alrededor del suyo.
fn componer(
    comun: &str,
    cuerpo: &str,
    uniformes: &[Uniforme],
    antes: &str,
    despues: &str,
) -> String {
    let mut globales = String::new();
    let mut entrada = String::new();
    let mut cuerpo = cuerpo.to_owned();
    for u in uniformes {
        let nombre = &u.nombre;
        let Some(n) = u.array.filter(|_| cuerpo.contains(nombre)) else {
            continue;
        };
        cuerpo = sin_copias(&cuerpo, nombre);
        // Si solo se lee por índice vale el del bloque: copiarlo en cada píxel es carísimo.
        if usos(&cuerpo, nombre).all(|u| u == Uso::Lee) {
            cuerpo = renombrar(&cuerpo, nombre, &format!("{BLOQUE}{nombre}"));
            continue;
        }
        let _ = writeln!(globales, "{} {nombre}[{n}];", u.tipo.glsl());
        let _ = writeln!(
            entrada,
            "for (int i = 0; i < {n}; i++) {{ {nombre}[i] = {BLOQUE}{nombre}[i]; }}"
        );
    }
    entrada.push_str(antes);
    let fuente = format!("{comun}{globales}{cuerpo}");
    tipado::tipar(&fuente, &entrada, despues).unwrap_or_else(|| {
        format!("{fuente}\n#undef main\nvoid main() {{\n{entrada}wallux_main();\n{despues}}}\n")
            .replacen(
                "#version 450\n",
                "#version 450\n#define main wallux_main\n",
                1,
            )
    })
}

/// Estado de la traducción línea a línea (vértice primero, luego fragmento).
#[derive(Default)]
struct Traductor {
    uniformes: Vec<Uniforme>,
    muestreadores: BTreeMap<usize, Muestreador>,
    desplazamiento: usize,
    atributos: Vec<Atributo>,
    variantes: Vec<Variante>,
    /// Lo que hace el `main` del vértice al acabar: pasar sus `varying`.
    al_salir: String,
    /// Lo que hace el `main` del fragmento al empezar: recogerlas.
    al_entrar: String,
}

/// Una `varying` que sale del vértice.
struct Variante {
    nombre: String,
    tipo: String,
    posicion: usize,
    /// Elementos si es un array: naga no los admite y van en variables sueltas.
    array: Option<usize>,
    en_fragmento: bool,
}

impl Traductor {
    fn linea(&mut self, es_vertice: bool, linea: &str, cuerpo: &mut String) -> Resultado<()> {
        let recortada = linea.trim_start();
        if recortada.starts_with("#version") || recortada.starts_with("#require") {
            cuerpo.push('\n');
            return Ok(());
        }
        if let Some((tipo, nombre, array)) = declaracion_uniforme(linea) {
            self.uniforme(tipo, nombre, array, anotacion(linea))?;
            cuerpo.push('\n');
            return Ok(());
        }
        let codigo = linea.split("//").next().unwrap_or("");
        if let Some(resto) = codigo.trim_start().strip_prefix("attribute ") {
            if es_vertice && let Some((tipo, nombre)) = tipo_y_nombre(resto) {
                let posicion = u32::try_from(self.atributos.len()).unwrap_or(0);
                let componentes = Tipo::desde(tipo).map_or(4, Tipo::componentes);
                let _ = writeln!(cuerpo, "layout(location={posicion}) in {tipo} {nombre};");
                self.atributos.push(Atributo {
                    nombre: nombre.to_owned(),
                    componentes,
                    posicion,
                });
            } else {
                cuerpo.push('\n');
            }
            return Ok(());
        }
        if let Some(resto) = codigo.trim_start().strip_prefix("varying ") {
            if let Some((tipo, nombre)) = tipo_y_nombre(resto) {
                self.variante(es_vertice, tipo, nombre, cuerpo);
            }
            cuerpo.push('\n');
            return Ok(());
        }
        cuerpo.push_str(&reescribir_muestreos(linea));
        cuerpo.push('\n');
        Ok(())
    }

    /// Declara una `varying` como variable normal (los shaders de WE también escriben en ellas
    /// desde el fragmento) y la pasa de una etapa a otra con una aparte. El fragmento se adapta a
    /// como la declaró el vértice (HLSL deja que difieran): si el tipo es otro se recorta o
    /// rellena, y si no existe vale cero.
    fn variante(&mut self, es_vertice: bool, tipo: &str, declarado: &str, cuerpo: &mut String) {
        let (nombre, array) = match declarado.split_once('[') {
            Some((n, resto)) => (n, resto.trim_end_matches(']').trim().parse().ok()),
            None => (declarado, None),
        };
        let corchetes = array.map(|n| format!("[{n}]")).unwrap_or_default();
        let indices = || (0..array.unwrap_or(1)).map(|i| (i, array.map(|_| format!("[{i}]"))));
        if es_vertice {
            if self.variantes.iter().any(|v| v.nombre == nombre) {
                return;
            }
            let posicion = self
                .variantes
                .last()
                .map_or(0, |v| v.posicion + v.array.unwrap_or(1));
            let _ = writeln!(cuerpo, "{tipo} {nombre}{corchetes};");
            for (i, indice) in indices() {
                let indice = indice.unwrap_or_default();
                let _ = writeln!(
                    cuerpo,
                    "layout(location={}) out {tipo} wallux_v_{nombre}_{i};",
                    posicion + i
                );
                let _ = writeln!(self.al_salir, "wallux_v_{nombre}_{i} = {nombre}{indice};");
            }
            self.variantes.push(Variante {
                nombre: nombre.to_owned(),
                tipo: tipo.to_owned(),
                posicion,
                array,
                en_fragmento: false,
            });
            return;
        }
        let Some(v) = self.variantes.iter_mut().find(|v| v.nombre == nombre) else {
            let _ = writeln!(cuerpo, "{tipo} {nombre}{corchetes};");
            if array.is_none() {
                let _ = writeln!(self.al_entrar, "{nombre} = {tipo}(0.0);");
            }
            return;
        };
        if std::mem::replace(&mut v.en_fragmento, true) {
            return;
        }
        let _ = writeln!(cuerpo, "{tipo} {nombre}{corchetes};");
        let cuantos = |t: &str| Tipo::desde(t).map_or(4, Tipo::componentes);
        let (tiene, pide) = (cuantos(&v.tipo), cuantos(tipo));
        for (i, indice) in indices().take(v.array.unwrap_or(1)) {
            let indice = indice.unwrap_or_default();
            let entrada = format!("wallux_v_{nombre}_{i}");
            let _ = writeln!(
                cuerpo,
                "layout(location={}) in {} {entrada};",
                v.posicion + i,
                v.tipo
            );
            let valor = if tiene == pide || tiene > 4 || pide > 4 {
                entrada
            } else if tiene > pide {
                format!("{entrada}.{}", &"xyzw"[..pide])
            } else {
                format!("{tipo}({entrada}{})", ", 0.0".repeat(pide - tiene))
            };
            let _ = writeln!(self.al_entrar, "{nombre}{indice} = {valor};");
        }
    }

    fn uniforme(
        &mut self,
        tipo: &str,
        nombre: &str,
        array: Option<usize>,
        anotacion: Option<Value>,
    ) -> Resultado<()> {
        if tipo == "sampler2D" {
            if let Some(ranura) = ranura_de(nombre) {
                self.muestreadores
                    .entry(ranura)
                    .or_insert(Muestreador { ranura, anotacion });
            }
            return Ok(());
        }
        let t =
            Tipo::desde(tipo).ok_or_else(|| Error::formato(format!("uniforme de tipo {tipo}")))?;
        if self.uniformes.iter().any(|u| u.nombre == nombre) {
            return Ok(());
        }
        let (alineacion, tam) = t.std140();
        let (alineacion, tam) = match array {
            Some(n) => (16, n * tam.div_ceil(16) * 16),
            None => (alineacion, tam),
        };
        self.desplazamiento = self.desplazamiento.next_multiple_of(alineacion);
        self.uniformes.push(Uniforme {
            nombre: nombre.to_owned(),
            tipo: t,
            array,
            desplazamiento: self.desplazamiento,
            anotacion,
        });
        self.desplazamiento += tam;
        Ok(())
    }
}

fn tipo_y_nombre(declaracion: &str) -> Option<(&str, &str)> {
    let mut partes = declaracion
        .trim()
        .trim_end_matches(';')
        .split_whitespace()
        .filter(|p| !matches!(*p, "highp" | "mediump" | "lowp"));
    let tipo = partes.next()?;
    let nombre = partes.next()?;
    Some((tipo, nombre))
}

fn ranura_de(nombre: &str) -> Option<usize> {
    nombre.strip_prefix("g_Texture")?.parse().ok()
}

/// Valores en `f32` de un uniforme para el bloque `std140`: escribe `valor` en `bloque`.
pub fn escribir(bloque: &mut [u8], u: &Uniforme, valor: &[f32]) {
    let elementos = u.array.unwrap_or(1);
    let por_elemento = u.tipo.componentes();
    for e in 0..elementos {
        let base = u.desplazamiento + e * if u.array.is_some() { 16 } else { 0 };
        for c in 0..por_elemento {
            let Some(&v) = valor.get(e * por_elemento + c) else {
                return;
            };
            let desplazamiento = match u.tipo {
                // Las matrices van por columnas de 16 bytes.
                Tipo::Mat3 => base + (c / 3) * 16 + (c % 3) * 4,
                Tipo::Mat4 => base + (c / 4) * 16 + (c % 4) * 4,
                _ => base + c * 4,
            };
            let bytes = if u.tipo == Tipo::Int {
                #[allow(clippy::cast_possible_truncation)] // índices y opciones pequeños
                (v.round() as i32).to_le_bytes()
            } else {
                v.to_le_bytes()
            };
            if let Some(destino) = bloque.get_mut(desplazamiento..desplazamiento + 4) {
                destino.copy_from_slice(&bytes);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const VERTICE: &str = r#"
#include "common.h"
uniform mat4 g_ModelViewProjectionMatrix;
uniform vec4 g_Texture0Resolution;
attribute vec3 a_Position;
attribute vec2 a_TexCoord;
varying vec2 v_TexCoord;
varying vec4 v_Mascara;
void main() {
    gl_Position = mul(vec4(a_Position, 1.0), g_ModelViewProjectionMatrix);
    v_TexCoord = a_TexCoord;
    v_Mascara = vec4(a_TexCoord * g_Texture0Resolution.zw / g_Texture0Resolution.xy, 0, 1);
}
"#;

    const FRAGMENTO: &str = r#"
// [COMBO] {"material":"ui_modo","combo":"MODO","type":"options","default":1}
#include "common.h"
varying vec4 v_Mascara;
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0; // {"material":"framebuffer","hidden":true}
uniform sampler2D g_Texture1; // {"combo":"MASCARA","default":"util/white","material":"mask"}
uniform float g_Time;
uniform float g_Velocidad; // {"material":"speed","default":2}
uniform vec3 g_Color; // {"material":"color","default":"1 0 0"}
uniform float g_Espectro[4];
/* comentario
   de bloque */
void main() {
    float2 uv = v_TexCoord;
#if MODO == 1
    uv.x += sin(g_Time * g_Velocidad + uv.y * 10.0) * 0.01 + g_Espectro[2];
#endif
    vec4 color = texSample2D(g_Texture0, frac(uv));
#if MASCARA
    color.a *= texSample2D(g_Texture1, v_Mascara.xy).r;
#endif
    gl_FragColor = vec4(color.rgb * g_Color, saturate(color.a));
}
"#;

    fn validar(codigo: &str, etapa: naga::ShaderStage) {
        let mut frontal = naga::front::glsl::Frontend::default();
        let modulo = frontal
            .parse(&naga::front::glsl::Options::from(etapa), codigo)
            .unwrap_or_else(|e| panic!("{}\n{codigo}", e.emit_to_string(codigo)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&modulo)
        .unwrap_or_else(|e| panic!("{e:?}\n{codigo}"));
    }

    fn traducido(texturas: &[usize]) -> Traducido {
        let mut leer = |nombre: &str| {
            assert_eq!(nombre, "common.h");
            Ok("#define M_PI 3.14159265359\n".to_owned())
        };
        let v = expandir_includes(VERTICE, &mut leer).unwrap();
        let f = expandir_includes(FRAGMENTO, &mut leer).unwrap();
        traducir(
            &v,
            &f,
            &BTreeMap::new(),
            &texturas.iter().copied().collect(),
        )
        .unwrap()
    }

    #[test]
    fn traduce_a_glsl_que_naga_acepta() {
        for texturas in [&[0][..], &[0, 1]] {
            let t = traducido(texturas);
            validar(&t.vertice, naga::ShaderStage::Vertex);
            validar(&t.fragmento, naga::ShaderStage::Fragment);
            assert_eq!(
                t.combos["MASCARA"],
                i64::try_from(texturas.len() - 1).unwrap()
            );
        }
    }

    #[test]
    fn interfaz_del_shader() {
        let t = traducido(&[0]);
        assert_eq!(t.combos["MODO"], 1);
        let nombres: Vec<_> = t.uniformes.iter().map(|u| u.nombre.as_str()).collect();
        assert_eq!(
            nombres,
            [
                "g_ModelViewProjectionMatrix",
                "g_Texture0Resolution",
                "g_Time",
                "g_Velocidad",
                "g_Color",
                "g_Espectro"
            ]
        );
        let desplazamientos: Vec<_> = t.uniformes.iter().map(|u| u.desplazamiento).collect();
        // mat4 0..64, vec4 64..80, float 80, float 84, vec3 96..108, float[4] 112..176.
        assert_eq!(desplazamientos, [0, 64, 80, 84, 96, 112]);
        assert_eq!(t.tam_bloque, 176);
        let velocidad = &t.uniformes[3];
        assert_eq!(velocidad.anotacion.as_ref().unwrap()["material"], "speed");
        assert_eq!(
            t.muestreadores.iter().map(|m| m.ranura).collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(
            t.atributos,
            [
                Atributo {
                    nombre: "a_Position".into(),
                    componentes: 3,
                    posicion: 0
                },
                Atributo {
                    nombre: "a_TexCoord".into(),
                    componentes: 2,
                    posicion: 1
                }
            ]
        );
        // Las variantes casan por nombre aunque el fragmento las declare en otro orden.
        let f: String = t.fragmento.split_whitespace().collect();
        assert!(f.contains("layout(location=1)invec4wallux_v_v_Mascara_0;"));
        assert!(f.contains("layout(location=0)invec2wallux_v_v_TexCoord_0;"));
        assert!(f.contains("texture(sampler2D(g_Texture0,g_Texture0_m),fract(uv))"));
    }

    #[test]
    fn los_combos_del_material_mandan() {
        let combos = BTreeMap::from([("MODO".to_owned(), 0)]);
        let t = traducir(VERTICE, FRAGMENTO, &combos, &BTreeSet::new());
        // Sin expandir el include «common.h» no hay problema: se deja la línea.
        let t = t.unwrap();
        assert_eq!(t.combos["MODO"], 0);
    }

    #[test]
    fn escribe_valores_en_std140() {
        let t = traducido(&[0]);
        let mut bloque = vec![0u8; t.tam_bloque];
        escribir(&mut bloque, &t.uniformes[4], &[0.5, 0.25, 1.0]);
        escribir(&mut bloque, &t.uniformes[5], &[1.0, 2.0, 3.0, 4.0]);
        let f = |o: usize| f32::from_le_bytes(bloque[o..o + 4].try_into().unwrap());
        assert!((f(96) - 0.5).abs() < 1e-6 && (f(104) - 1.0).abs() < 1e-6);
        assert!((f(112) - 1.0).abs() < 1e-6 && (f(128) - 2.0).abs() < 1e-6);
        assert!((f(160) - 4.0).abs() < 1e-6);
    }

    #[test]
    fn includes_una_vez_y_sin_bucles() {
        let mut leer = |nombre: &str| -> Resultado<String> {
            Ok(match nombre {
                "a.h" => "#include \"b.h\"\nint a;\n".into(),
                _ => "#include \"a.h\"\nint b;\n".into(),
            })
        };
        let s = expandir_includes("#include \"a.h\"\n#include \"a.h\"\n", &mut leer).unwrap();
        let s = preproceso::resolver(&s, &BTreeMap::new());
        assert_eq!(s.matches("int a;").count(), 1);
        assert_eq!(s.matches("int b;").count(), 1);
    }

    #[test]
    fn los_arrays_que_solo_se_leen_no_se_copian() {
        let traduce = |cuerpo: &str| {
            let f = format!(
                "varying vec2 v_TexCoord;\nuniform float g_AudioSpectrum16Left[16];\n{cuerpo}"
            );
            let v = "attribute vec3 a_Position;\nvarying vec2 v_TexCoord;\n\
                     void main() {\n v_TexCoord = a_Position.xy;\n \
                     gl_Position = vec4(a_Position, 1.0);\n}\n";
            traducir(v, &f, &BTreeMap::new(), &BTreeSet::new())
                .unwrap()
                .fragmento
        };
        let leido = traduce(
            "void main() {\n float a[16] = g_AudioSpectrum16Left;\n int i = int(v_TexCoord.x);\n \
             gl_FragColor = vec4(a[i] + g_AudioSpectrum16Left[i + 1]);\n}\n",
        );
        assert!(!leido.contains("for ("), "{leido}");
        assert!(!leido.contains("a[16]"), "{leido}");
        assert!(
            leido.contains("wallux_b_g_AudioSpectrum16Left[i]"),
            "{leido}"
        );
        // Si la copia se cambia, sigue siendo una copia.
        let escrito = traduce(
            "void main() {\n float a[16] = g_AudioSpectrum16Left;\n a[0] = 1.0;\n \
             gl_FragColor = vec4(a[1]);\n}\n",
        );
        assert!(escrito.contains("for ("), "{escrito}");
    }
}
