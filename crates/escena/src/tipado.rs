//! Segunda pasada sobre los shaders ya traducidos: expande las macros y añade las conversiones de
//! tipo que HLSL hace solo y GLSL no (`vec2 a = v4;`, `max(0, v3)`, `float x = entero / 2`…).
//!
//! Es un analizador de expresiones con tipos, lo justo para los shaders de efectos. Lo que no
//! entiende lo deja como está; si se pierde del todo devuelve `None` y se usa el texto original.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
enum Tipo {
    Vacio,
    Bool(usize),
    Entero(usize),
    Natural(usize),
    Real(usize),
    Matriz(usize),
    Estructura(String),
    Array(Box<Tipo>),
    /// No se sabe: no se convierte nada.
    Otro,
}

use Tipo::{Array, Bool, Entero, Estructura, Matriz, Natural, Otro, Real, Vacio};

impl Tipo {
    fn desde(nombre: &str) -> Option<Self> {
        Some(match nombre {
            "void" => Vacio,
            "bool" => Bool(1),
            "bvec2" => Bool(2),
            "bvec3" => Bool(3),
            "bvec4" => Bool(4),
            "int" => Entero(1),
            "ivec2" => Entero(2),
            "ivec3" => Entero(3),
            "ivec4" => Entero(4),
            "uint" => Natural(1),
            "uvec2" => Natural(2),
            "uvec3" => Natural(3),
            "uvec4" => Natural(4),
            "float" => Real(1),
            "vec2" => Real(2),
            "vec3" => Real(3),
            "vec4" => Real(4),
            "mat2" | "mat2x2" => Matriz(2),
            "mat3" | "mat3x3" => Matriz(3),
            "mat4" | "mat4x4" => Matriz(4),
            "mat2x3" | "mat2x4" | "mat3x2" | "mat3x4" | "mat4x2" | "mat4x3" | "texture2D"
            | "sampler" => Otro,
            _ => return None,
        })
    }

    fn glsl(&self) -> Option<String> {
        let (escalar, vector, n) = match self {
            Bool(n) => ("bool", "bvec", n),
            Entero(n) => ("int", "ivec", n),
            Natural(n) => ("uint", "uvec", n),
            Real(n) => ("float", "vec", n),
            _ => return None,
        };
        Some(if *n == 1 {
            escalar.to_owned()
        } else {
            format!("{vector}{n}")
        })
    }

    /// Componentes de un escalar o vector.
    fn tam(&self) -> Option<usize> {
        match self {
            Bool(n) | Entero(n) | Natural(n) | Real(n) => Some(*n),
            _ => None,
        }
    }

    fn con_tam(&self, n: usize) -> Self {
        match self {
            Bool(_) => Bool(n),
            Entero(_) => Entero(n),
            Natural(_) => Natural(n),
            Real(_) => Real(n),
            otro => otro.clone(),
        }
    }

    /// Orden de promoción: booleano < entero < natural < real.
    fn rango(&self) -> usize {
        match self {
            Bool(_) => 0,
            Entero(_) => 1,
            Natural(_) => 2,
            _ => 3,
        }
    }
}

/// Una expresión ya escrita en GLSL, con su tipo.
#[derive(Debug, Clone)]
struct Expr {
    texto: String,
    tipo: Tipo,
}

fn expr(texto: impl Into<String>, tipo: Tipo) -> Expr {
    Expr {
        texto: texto.into(),
        tipo,
    }
}

/// Escribe `e` como un valor de tipo `a`.
fn convertir(e: &Expr, a: &Tipo) -> String {
    let (Some(tiene), Some(pide)) = (e.tipo.tam(), a.tam()) else {
        return e.texto.clone();
    };
    if e.tipo == *a {
        return e.texto.clone();
    }
    let Some(constructor) = a.glsl() else {
        return e.texto.clone();
    };
    let texto = &e.texto;
    if tiene == 1 && e.tipo.rango() == 1 && a.rango() == 3 {
        // Literal entero suelto.
        if texto.bytes().all(|b| b.is_ascii_digit()) {
            return if pide == 1 {
                format!("{texto}.0")
            } else {
                format!("{constructor}({texto}.0)")
            };
        }
    }
    if tiene > pide {
        let corto = format!("{texto}.{}", &"xyzw"[..pide]);
        return if e.tipo.rango() == a.rango() {
            corto
        } else {
            format!("{constructor}({corto})")
        };
    }
    if tiene > 1 && tiene < pide {
        let relleno = ", 0.0".repeat(pide - tiene);
        return format!("{constructor}({texto}{relleno})");
    }
    format!("{constructor}({texto})")
}

// --- Fichas y macros -------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Macro {
    /// `None` si no lleva argumentos.
    parametros: Option<Vec<String>>,
    cuerpo: Vec<String>,
}

fn es_nombre(ficha: &str) -> bool {
    ficha.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
}

fn fichas(linea: &str) -> Vec<String> {
    const DOBLES: [&str; 20] = [
        "<<=", ">>=", "&&", "||", "^^", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "&=",
        "|=", "^=", "++", "--", "<<",
    ];
    let mut lista = Vec::new();
    let mut resto = linea.trim_start();
    while let Some(c) = resto.chars().next() {
        let punto_decimal = c == '.' && resto[1..].starts_with(|c: char| c.is_ascii_digit());
        let fin = if c.is_ascii_digit() || punto_decimal {
            let b = resto.as_bytes();
            let mut i = 1;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'.'
                    || (matches!(b[i], b'+' | b'-')
                        && matches!(b[i - 1], b'e' | b'E')
                        && !resto.starts_with("0x")))
            {
                i += 1;
            }
            i
        } else if c.is_alphanumeric() || c == '_' {
            resto
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(resto.len())
        } else if let Some(d) = DOBLES.iter().find(|d| resto.starts_with(**d)) {
            d.len()
        } else if resto.starts_with(">>") {
            2
        } else {
            c.len_utf8()
        };
        lista.push(resto[..fin].to_owned());
        resto = resto[fin..].trim_start();
    }
    lista
}

/// Fichas de todo el texto sin comentarios y con las macros expandidas.
fn preparar(fuente: &str) -> Vec<String> {
    let mut macros: HashMap<String, Macro> = HashMap::new();
    // Funciones del shader que se llaman como una macro de la cabecera: manda la del shader.
    let propias: HashSet<String> = fuente
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let f = fichas(l.split("//").next()?);
            (f.len() > 2 && Tipo::desde(&f[0]).is_some() && es_nombre(&f[1]) && f[2] == "(")
                .then(|| f[1].clone())
        })
        .collect();
    let mut salida = Vec::new();
    // Tramo entre directivas, pendiente de expandir: una llamada puede ocupar varias líneas.
    let mut tramo: VecDeque<String> = VecDeque::new();
    let mut lineas = fuente.lines();
    while let Some(linea) = lineas.next() {
        let mut linea = linea.split("//").next().unwrap_or("").to_owned();
        if !linea.trim_start().starts_with('#') {
            tramo.extend(fichas(&linea));
            continue;
        }
        while linea.trim_end().ends_with('\\') {
            let corte = linea.trim_end().len() - 1;
            linea.truncate(corte);
            let Some(otra) = lineas.next() else { break };
            linea.push_str(otra.split("//").next().unwrap_or(""));
        }
        expandir(&mut tramo, &macros, &HashSet::new(), &mut salida);
        let directiva = linea.trim_start()[1..].trim_start();
        if let Some(resto) = directiva.strip_prefix("define") {
            let resto = resto.trim_start();
            let fin = resto
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(resto.len());
            let (nombre, resto) = resto.split_at(fin);
            let (parametros, cuerpo) = match resto.strip_prefix('(').and_then(|r| r.split_once(')'))
            {
                Some((p, cuerpo)) => (
                    Some(
                        p.split(',')
                            .map(|p| p.trim().to_owned())
                            .filter(|p| !p.is_empty())
                            .collect::<Vec<_>>(),
                    ),
                    cuerpo,
                ),
                None => (None, resto),
            };
            if !propias.contains(nombre) {
                macros.insert(
                    nombre.to_owned(),
                    Macro {
                        parametros,
                        cuerpo: fichas(cuerpo),
                    },
                );
            }
        } else if let Some(nombre) = directiva.strip_prefix("undef") {
            macros.remove(nombre.trim());
        }
    }
    expandir(&mut tramo, &macros, &HashSet::new(), &mut salida);
    salida
}

fn expandir(
    entrada: &mut VecDeque<String>,
    macros: &HashMap<String, Macro>,
    activas: &HashSet<String>,
    salida: &mut Vec<String>,
) {
    while let Some(ficha) = entrada.pop_front() {
        // `a.sample`: lo que va tras un punto no es una macro.
        let campo = salida.last().is_some_and(|s| s == ".");
        let Some(m) = macros
            .get(&ficha)
            .filter(|_| !campo && !activas.contains(&ficha))
        else {
            salida.push(ficha);
            continue;
        };
        let mut dentro = activas.clone();
        dentro.insert(ficha.clone());
        let mut cuerpo = VecDeque::new();
        if let Some(parametros) = &m.parametros {
            if entrada.front().is_none_or(|f| f != "(") {
                salida.push(ficha);
                continue;
            }
            entrada.pop_front();
            let mut argumentos: Vec<Vec<String>> = vec![Vec::new()];
            let mut nivel = 0;
            while let Some(f) = entrada.pop_front() {
                match f.as_str() {
                    ")" if nivel == 0 => break,
                    "," if nivel == 0 => {
                        argumentos.push(Vec::new());
                        continue;
                    }
                    "(" | "[" => nivel += 1,
                    ")" | "]" => nivel -= 1,
                    _ => {}
                }
                if let Some(a) = argumentos.last_mut() {
                    a.push(f);
                }
            }
            for f in &m.cuerpo {
                match parametros.iter().position(|p| p == f) {
                    Some(i) => {
                        let mut a: VecDeque<String> =
                            argumentos.get(i).cloned().unwrap_or_default().into();
                        let mut hecho = Vec::new();
                        expandir(&mut a, macros, activas, &mut hecho);
                        cuerpo.extend(hecho);
                    }
                    None => cuerpo.push_back(f.clone()),
                }
            }
        } else {
            cuerpo.extend(m.cuerpo.iter().cloned());
            // `#define f mix`: el cuerpo puede ser el nombre de una macro con argumentos.
            if cuerpo.len() == 1
                && macros
                    .get(&cuerpo[0])
                    .is_some_and(|m| m.parametros.is_some())
                && !dentro.contains(&cuerpo[0])
            {
                entrada.push_front(cuerpo.remove(0).unwrap_or_default());
                continue;
            }
        }
        expandir(&mut cuerpo, macros, &dentro, salida);
    }
}

// --- Análisis ----------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Funcion {
    devuelve: Tipo,
    /// Tipo y si es de salida (`out`/`inout`).
    parametros: Vec<(Tipo, bool)>,
}

struct Analizador {
    fichas: Vec<String>,
    pos: usize,
    ambitos: Vec<HashMap<String, Tipo>>,
    funciones: HashMap<String, Vec<Funcion>>,
    estructuras: HashMap<String, HashMap<String, Tipo>>,
    devuelve: Tipo,
    salida: String,
    /// Variables globales con valor inicial que no es constante: se asignan al empezar.
    iniciales: String,
}

/// Añade las conversiones que faltan. `antes` y `despues` son lo que hace `main` alrededor del
/// `main` del shader (que pasa a llamarse `wallux_main`).
pub fn tipar(fuente: &str, antes: &str, despues: &str) -> Option<String> {
    let mut a = Analizador {
        fichas: preparar(fuente),
        pos: 0,
        ambitos: vec![HashMap::from([
            ("gl_Position".to_owned(), Real(4)),
            ("gl_FragCoord".to_owned(), Real(4)),
        ])],
        funciones: HashMap::new(),
        estructuras: HashMap::new(),
        devuelve: Vacio,
        salida: String::from("#version 450\n"),
        iniciales: String::new(),
    };
    while a.pos < a.fichas.len() {
        a.nivel_global()?;
    }
    let Analizador {
        salida, iniciales, ..
    } = a;
    Some(format!(
        "{salida}\nvoid main() {{\n{antes}{iniciales}wallux_main();\n{despues}}}\n"
    ))
}

/// Precedencia de los operadores binarios.
fn precedencia(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 1,
        "^^" => 2,
        "&&" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "==" | "!=" => 7,
        "<" | ">" | "<=" | ">=" => 8,
        "<<" | ">>" => 9,
        "+" | "-" => 10,
        "*" | "/" | "%" => 11,
        _ => return None,
    })
}

const CALIFICADORES: [&str; 8] = [
    "static", "highp", "mediump", "lowp", "inline", "in", "uniform", "precise",
];

impl Analizador {
    fn ver(&self) -> &str {
        self.mirar(0)
    }

    fn mirar(&self, n: usize) -> &str {
        self.fichas.get(self.pos + n).map_or("", String::as_str)
    }

    fn sacar(&mut self) -> Option<String> {
        let f = self.fichas.get(self.pos).cloned();
        self.pos += 1;
        f
    }

    fn comer(&mut self, ficha: &str) -> bool {
        let es = self.ver() == ficha;
        self.pos += usize::from(es);
        es
    }

    fn exigir(&mut self, ficha: &str) -> Option<()> {
        self.comer(ficha).then_some(())
    }

    fn tipo_de(&self, nombre: &str) -> Option<Tipo> {
        Tipo::desde(nombre).or_else(|| {
            self.estructuras
                .contains_key(nombre)
                .then(|| Estructura(nombre.to_owned()))
        })
    }

    fn variable(&self, nombre: &str) -> Tipo {
        self.ambitos
            .iter()
            .rev()
            .find_map(|a| a.get(nombre))
            .cloned()
            .unwrap_or(Otro)
    }

    fn declarar(&mut self, nombre: &str, tipo: Tipo) {
        if let Some(a) = self.ambitos.last_mut() {
            a.insert(nombre.to_owned(), tipo);
        }
    }

    fn escribir(&mut self, texto: &str) {
        self.salida.push_str(texto);
    }

    /// Texto hasta la ficha `fin` (que se consume).
    fn hasta(&mut self, fin: &str) -> Option<String> {
        let mut texto = String::new();
        loop {
            let f = self.sacar()?;
            if f == fin {
                return Some(texto);
            }
            if !texto.is_empty() {
                texto.push(' ');
            }
            texto.push_str(&f);
        }
    }

    fn nivel_global(&mut self) -> Option<()> {
        match self.ver() {
            ";" => {
                self.pos += 1;
                Some(())
            }
            "layout" => self.interfaz(),
            "precision" => self.hasta(";").map(drop),
            "struct" => self.estructura(),
            _ => self.declaracion_global(),
        }
    }

    /// `layout(…) in/out/uniform …;` y el bloque de uniformes.
    fn interfaz(&mut self) -> Option<()> {
        let inicio = self.pos;
        while !matches!(self.ver(), ";" | "{") {
            self.sacar()?;
        }
        let cabecera = self.fichas[inicio..self.pos].join(" ");
        if self.comer("{") {
            self.escribir(&cabecera);
            self.escribir(" {\n");
            while !self.comer("}") {
                let tipo = self.sacar()?;
                let nombre = self.sacar()?;
                let resto = self.hasta(";")?;
                let t = self.tipo_de(&tipo).unwrap_or(Otro);
                let t = if resto.is_empty() {
                    t
                } else {
                    Array(Box::new(t))
                };
                self.declarar(&nombre, t);
                self.escribir(&format!("    {tipo} {nombre}{resto};\n"));
            }
            self.escribir("}");
            let nombre = self.hasta(";")?;
            self.escribir(&format!("{nombre};\n"));
        } else {
            let nombre = self.fichas[self.pos - 1].clone();
            let t = self.tipo_de(&self.fichas[self.pos - 2].clone());
            self.declarar(&nombre, t.unwrap_or(Otro));
            self.pos += 1;
            self.escribir(&format!("{cabecera};\n"));
        }
        Some(())
    }

    fn estructura(&mut self) -> Option<()> {
        self.exigir("struct")?;
        let nombre = self.sacar()?;
        self.exigir("{")?;
        let mut campos = HashMap::new();
        let mut texto = format!("struct {nombre} {{\n");
        while !self.comer("}") {
            while CALIFICADORES.contains(&self.ver()) {
                self.pos += 1;
            }
            let tipo = self.sacar()?;
            let t = self.tipo_de(&tipo)?;
            loop {
                let campo = self.sacar()?;
                let mut array = String::new();
                if self.comer("[") {
                    array = format!("[{}]", self.hasta("]")?);
                }
                let t = if array.is_empty() {
                    t.clone()
                } else {
                    Array(Box::new(t.clone()))
                };
                let _ = writeln!(texto, "    {tipo} {campo}{array};");
                campos.insert(campo, t);
                if !self.comer(",") {
                    break;
                }
            }
            self.exigir(";")?;
        }
        texto.push_str("};\n");
        self.escribir(&texto);
        self.estructuras.insert(nombre, campos);
        self.exigir(";")
    }

    fn declaracion_global(&mut self) -> Option<()> {
        let inicio = self.pos;
        let mut constante = false;
        loop {
            if self.comer("const") {
                constante = true;
            } else if CALIFICADORES.contains(&self.ver()) {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.mirar(2) == "(" && es_nombre(self.mirar(1)) {
            return self.funcion();
        }
        if constante || inicio == self.pos {
            let texto = self.declaracion(constante, true)?;
            self.exigir(";")?;
            self.escribir(&texto);
            self.escribir(";\n");
            return Some(());
        }
        let texto = self.declaracion(false, true)?;
        self.exigir(";")?;
        self.escribir(&format!("{texto};\n"));
        Some(())
    }

    fn funcion(&mut self) -> Option<()> {
        let tipo = self.sacar()?;
        let devuelve = self.tipo_de(&tipo)?;
        let mut nombre = self.sacar()?;
        self.exigir("(")?;
        let mut parametros = Vec::new();
        let mut textos = Vec::new();
        let mut ambito = HashMap::new();
        if self.ver() == "void" && self.mirar(1) == ")" {
            self.pos += 1;
        } else {
            while self.ver() != ")" {
                let mut calificador = String::new();
                while matches!(
                    self.ver(),
                    "in" | "out" | "inout" | "const" | "highp" | "mediump" | "lowp" | "uniform"
                ) {
                    let q = self.sacar()?;
                    if matches!(q.as_str(), "out" | "inout") {
                        calificador = format!("{q} ");
                    }
                }
                let tipo = self.sacar()?;
                let mut t = self.tipo_de(&tipo)?;
                let mut nombre = String::new();
                if es_nombre(self.ver()) {
                    nombre = self.sacar()?;
                }
                let mut array = String::new();
                if self.comer("[") {
                    array = format!("[{}]", self.hasta("]")?);
                    t = Array(Box::new(t));
                }
                textos.push(format!("{calificador}{tipo} {nombre}{array}"));
                ambito.insert(nombre, t.clone());
                parametros.push((t, !calificador.is_empty()));
                if !self.comer(",") {
                    break;
                }
            }
        }
        self.exigir(")")?;
        if nombre == "main" {
            "wallux_main".clone_into(&mut nombre);
        }
        self.escribir(&format!("{tipo} {nombre}({})", textos.join(", ")));
        let f = Funcion {
            devuelve: devuelve.clone(),
            parametros,
        };
        self.funciones.entry(nombre).or_default().push(f);
        if self.comer(";") {
            self.escribir(";\n");
            return Some(());
        }
        self.exigir("{")?;
        self.devuelve = devuelve;
        self.ambitos.push(ambito);
        self.escribir(" {\n");
        let mut vuelve = tipo == "void";
        while !self.comer("}") {
            vuelve |= self.ver() == "return";
            self.sentencia()?;
        }
        // HLSL perdona que falte el `return`.
        if !vuelve && self.devuelve.tam().is_some() {
            self.escribir(&format!("return {tipo}(0);\n"));
        }
        self.ambitos.pop();
        self.escribir("}\n");
        Some(())
    }

    fn bloque(&mut self) -> Option<()> {
        self.ambitos.push(HashMap::new());
        self.escribir("{\n");
        while !self.comer("}") {
            self.sentencia()?;
        }
        self.escribir("}\n");
        self.ambitos.pop();
        Some(())
    }

    /// Cuerpo de un `if` o un bucle: siempre entre llaves.
    fn cuerpo(&mut self) -> Option<()> {
        if self.comer("{") {
            return self.bloque();
        }
        self.ambitos.push(HashMap::new());
        self.escribir("{\n");
        self.sentencia()?;
        self.escribir("}\n");
        self.ambitos.pop();
        Some(())
    }

    fn condicion(&mut self) -> Option<String> {
        let e = self.expresion()?;
        Some(convertir(&e, &Bool(1)))
    }

    #[allow(clippy::too_many_lines)] // un caso por palabra clave
    fn sentencia(&mut self) -> Option<()> {
        match self.ver() {
            ";" => {
                self.pos += 1;
            }
            "{" => {
                self.pos += 1;
                self.bloque()?;
            }
            "if" => {
                self.pos += 1;
                self.exigir("(")?;
                let c = self.condicion()?;
                self.exigir(")")?;
                self.escribir(&format!("if ({c}) "));
                self.cuerpo()?;
                if self.comer("else") {
                    self.escribir("else ");
                    if self.ver() == "if" {
                        self.sentencia()?;
                    } else {
                        self.cuerpo()?;
                    }
                }
            }
            "for" => {
                self.pos += 1;
                self.exigir("(")?;
                self.ambitos.push(HashMap::new());
                let inicio = if self.ver() == ";" {
                    String::new()
                } else {
                    self.declaracion_o_expresion()?
                };
                self.exigir(";")?;
                let c = if self.ver() == ";" {
                    String::from("true")
                } else {
                    self.condicion()?
                };
                self.exigir(";")?;
                let paso = if self.ver() == ")" {
                    String::new()
                } else {
                    self.expresiones()?
                };
                self.exigir(")")?;
                self.escribir(&format!("for ({inicio}; {c}; {paso}) "));
                self.cuerpo()?;
                self.ambitos.pop();
            }
            "while" => {
                self.pos += 1;
                self.exigir("(")?;
                let c = self.condicion()?;
                self.exigir(")")?;
                self.escribir(&format!("while ({c}) "));
                self.cuerpo()?;
            }
            "do" => {
                self.pos += 1;
                self.escribir("do ");
                self.cuerpo()?;
                self.exigir("while")?;
                self.exigir("(")?;
                let c = self.condicion()?;
                self.exigir(")")?;
                self.exigir(";")?;
                self.escribir(&format!(" while ({c});\n"));
            }
            "switch" => {
                self.pos += 1;
                self.exigir("(")?;
                let e = self.expresion()?;
                self.exigir(")")?;
                self.exigir("{")?;
                let e = if e.tipo.rango() == 3 {
                    convertir(&e, &Entero(1))
                } else {
                    e.texto
                };
                self.escribir(&format!("switch ({e}) "));
                self.bloque()?;
            }
            "case" | "default" => {
                let texto = self.hasta(":")?;
                self.escribir(&format!("{texto}:\n"));
            }
            "return" => {
                self.pos += 1;
                if self.comer(";") {
                    self.escribir("return;\n");
                } else {
                    let e = self.expresion()?;
                    self.exigir(";")?;
                    let v = convertir(&e, &self.devuelve);
                    self.escribir(&format!("return {v};\n"));
                }
            }
            "break" | "continue" | "discard" => {
                let f = self.sacar()?;
                self.exigir(";")?;
                self.escribir(&format!("{f};\n"));
            }
            _ => {
                let texto = self.declaracion_o_expresion()?;
                self.exigir(";")?;
                self.escribir(&format!("{texto};\n"));
            }
        }
        Some(())
    }

    fn declaracion_o_expresion(&mut self) -> Option<String> {
        let mut constante = false;
        loop {
            if self.comer("const") {
                constante = true;
            } else if CALIFICADORES.contains(&self.ver()) {
                self.pos += 1;
            } else {
                break;
            }
        }
        let es_tipo = self.tipo_de(self.ver()).is_some();
        if es_tipo && es_nombre(self.mirar(1)) {
            self.declaracion(constante, false)
        } else {
            self.expresiones()
        }
    }

    /// `T a = x, b[3];` sin el punto y coma.
    fn declaracion(&mut self, constante: bool, global: bool) -> Option<String> {
        let tipo = self.sacar()?;
        let base = self.tipo_de(&tipo)?;
        let mut partes = Vec::new();
        loop {
            let nombre = self.sacar().filter(|n| es_nombre(n))?;
            let mut t = base.clone();
            let mut array = String::new();
            if self.comer("[") {
                array = format!("[{}]", self.hasta("]")?);
                t = Array(Box::new(t));
            }
            let mut texto = format!("{nombre}{array}");
            if self.comer("=") {
                let valor = if self.comer("{") {
                    let mut lista = Vec::new();
                    while !self.comer("}") {
                        let e = self.asignacion()?;
                        lista.push(convertir(&e, &base));
                        self.comer(",");
                    }
                    format!("{tipo}[]({})", lista.join(", "))
                } else {
                    let e = self.asignacion()?;
                    convertir(&e, &t)
                };
                if global && !constante {
                    let _ = writeln!(self.iniciales, "{nombre} = {valor};");
                } else {
                    texto.push_str(" = ");
                    texto.push_str(&valor);
                }
            }
            self.declarar(&nombre, t);
            partes.push(texto);
            if !self.comer(",") {
                break;
            }
        }
        let calificador = if constante { "const " } else { "" };
        Some(format!("{calificador}{tipo} {}", partes.join(", ")))
    }

    /// Expresiones separadas por comas (fuera de una llamada).
    fn expresiones(&mut self) -> Option<String> {
        let mut texto = self.asignacion()?.texto;
        while self.comer(",") {
            texto.push_str(", ");
            texto.push_str(&self.asignacion()?.texto);
        }
        Some(texto)
    }

    fn expresion(&mut self) -> Option<Expr> {
        self.asignacion()
    }

    fn asignacion(&mut self) -> Option<Expr> {
        let a = self.ternaria()?;
        let op = self.ver().to_owned();
        match op.as_str() {
            "=" => {
                self.pos += 1;
                let b = self.asignacion()?;
                let valor = convertir(&b, &a.tipo);
                Some(expr(format!("{} = {valor}", a.texto), a.tipo))
            }
            "+=" | "-=" | "*=" | "/=" | "%=" => {
                self.pos += 1;
                let b = self.asignacion()?;
                let r = operar(&op[..1], &a, &b);
                if a.tipo.tam().is_none() || b.tipo.tam().is_none() || r.tipo == Otro {
                    return Some(expr(format!("{} {op} {}", a.texto, b.texto), a.tipo));
                }
                let valor = convertir(&r, &a.tipo);
                Some(expr(format!("{} = {valor}", a.texto), a.tipo))
            }
            "&=" | "|=" | "^=" | "<<=" | ">>=" => {
                self.pos += 1;
                let b = self.asignacion()?;
                Some(expr(format!("{} {op} {}", a.texto, b.texto), a.tipo))
            }
            _ => Some(a),
        }
    }

    fn ternaria(&mut self) -> Option<Expr> {
        let c = self.binaria(0)?;
        if !self.comer("?") {
            return Some(c);
        }
        let a = self.asignacion()?;
        self.exigir(":")?;
        let b = self.asignacion()?;
        let (a, b, tipo) = igualar(&a, &b);
        // Con una condición por componentes cada uno elige por su lado.
        if let Bool(n) = c.tipo
            && n > 1
        {
            let t = Real(n);
            let (a, b) = (expr(a, tipo.clone()), expr(b, tipo));
            return Some(expr(
                format!(
                    "mix({}, {}, {})",
                    convertir(&b, &t),
                    convertir(&a, &t),
                    convertir(&c, &t)
                ),
                t,
            ));
        }
        let c = convertir(&c, &Bool(1));
        Some(expr(format!("({c} ? {a} : {b})"), tipo))
    }

    fn binaria(&mut self, minima: u8) -> Option<Expr> {
        let mut a = self.unaria()?;
        while let Some(p) = precedencia(self.ver()).filter(|p| *p > minima) {
            let op = self.sacar()?;
            let b = self.binaria(p)?;
            a = operar(&op, &a, &b);
        }
        Some(a)
    }

    fn unaria(&mut self) -> Option<Expr> {
        match self.ver() {
            "+" => {
                self.pos += 1;
                self.unaria()
            }
            "-" | "~" => {
                let op = self.sacar()?;
                let e = self.unaria()?;
                Some(expr(format!("({op}{})", e.texto), e.tipo))
            }
            "!" => {
                self.pos += 1;
                let e = self.unaria()?;
                Some(expr(format!("(!{})", convertir(&e, &Bool(1))), Bool(1)))
            }
            "++" | "--" => {
                let op = self.sacar()?;
                let e = self.unaria()?;
                Some(expr(format!("{op}{}", e.texto), e.tipo))
            }
            _ => self.sufija(),
        }
    }

    fn sufija(&mut self) -> Option<Expr> {
        let mut e = self.primaria()?;
        loop {
            if self.comer("[") {
                let i = self.asignacion()?;
                self.exigir("]")?;
                let i = if i.tipo.rango() == 3 && i.tipo.tam().is_some() {
                    convertir(&i, &Entero(1))
                } else {
                    i.texto
                };
                // `lista[a][b]` de números sueltos: el segundo índice sobra.
                if e.tipo.tam() == Some(1) {
                    continue;
                }
                let t = match &e.tipo {
                    Array(t) => (**t).clone(),
                    Matriz(n) => Real(*n),
                    otro => otro.con_tam(1),
                };
                e = expr(format!("{}[{i}]", e.texto), t);
            } else if self.comer(".") {
                let campo = self.sacar()?;
                e = self.miembro(&e, &campo);
            } else if matches!(self.ver(), "++" | "--") {
                let op = self.sacar()?;
                e = expr(format!("{}{op}", e.texto), e.tipo);
            } else {
                return Some(e);
            }
        }
    }

    fn miembro(&mut self, e: &Expr, campo: &str) -> Expr {
        if let Estructura(nombre) = &e.tipo {
            let t = self
                .estructuras
                .get(nombre)
                .and_then(|c| c.get(campo))
                .cloned()
                .unwrap_or(Otro);
            return expr(format!("{}.{campo}", e.texto), t);
        }
        let Some(n) = e.tipo.tam() else {
            return expr(format!("{}.{campo}", e.texto), Otro);
        };
        let indice = |c: char| ["xyzw", "rgba", "stpq"].iter().find_map(|s| s.find(c));
        let mayor = campo.chars().filter_map(indice).max().unwrap_or(0);
        let t = e.tipo.con_tam(campo.len());
        // `x.xxx` de un escalar, o componentes que no tiene.
        if n == 1 && campo.chars().all(|c| indice(c) == Some(0)) {
            return if campo.len() == 1 {
                expr(e.texto.clone(), t)
            } else {
                expr(convertir(e, &t), t)
            };
        }
        if mayor >= n {
            let ancho = convertir(e, &e.tipo.con_tam(mayor + 1));
            return expr(format!("{ancho}.{campo}"), t);
        }
        expr(format!("{}.{campo}", e.texto), t)
    }

    fn primaria(&mut self) -> Option<Expr> {
        let f = self.sacar()?;
        if f == "(" {
            let mut e = self.asignacion()?;
            while self.comer(",") {
                e = self.asignacion()?;
            }
            self.exigir(")")?;
            // `(float)x`, conversión al estilo C.
            return Some(expr(format!("({})", e.texto), e.tipo));
        }
        if f.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return Some(numero(&f));
        }
        if matches!(f.as_str(), "true" | "false") {
            return Some(expr(f, Bool(1)));
        }
        if !f.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            return None;
        }
        if self.ver() == "[" && Tipo::desde(&f).is_some() {
            // Constructor de array: `float[3](…)`.
            self.pos += 1;
            let dentro = self.hasta("]")?;
            self.exigir("(")?;
            let t = Tipo::desde(&f)?;
            let args = self.argumentos()?;
            let textos: Vec<String> = args.iter().map(|a| convertir(a, &t)).collect();
            return Some(expr(
                format!("{f}[{dentro}]({})", textos.join(", ")),
                Array(Box::new(t)),
            ));
        }
        // `float` a secas entre paréntesis es una conversión al estilo C: no se entiende.
        if self.comer("(") {
            let args = self.argumentos()?;
            return Some(self.llamada(&f, &args));
        }
        let t = self.variable(&f);
        Some(expr(f, t))
    }

    /// Argumentos de una llamada, ya dentro del paréntesis.
    fn argumentos(&mut self) -> Option<Vec<Expr>> {
        let mut lista = Vec::new();
        while !self.comer(")") {
            if self.ver() == "void" {
                self.pos += 1;
                continue;
            }
            lista.push(self.asignacion()?);
            if !self.comer(",") {
                self.exigir(")")?;
                break;
            }
        }
        Some(lista)
    }

    fn llamada(&self, nombre: &str, args: &[Expr]) -> Expr {
        let tal_cual = |t: Tipo| {
            let textos: Vec<&str> = args.iter().map(|a| a.texto.as_str()).collect();
            expr(format!("{nombre}({})", textos.join(", ")), t)
        };
        if let Some(t) = self.tipo_de(nombre) {
            if let (Some(pide), [a]) = (t.tam(), args)
                && a.tipo.tam().is_some_and(|n| n > 1 && n < pide)
            {
                return expr(convertir(a, &t), t);
            }
            // Una matriz pequeña a partir de una grande, o números sueltos: GLSL ya sabe.
            return tal_cual(t);
        }
        if let Some(candidatas) = self.funciones.get(nombre) {
            let iguales = |f: &&Funcion| {
                f.parametros.len() == args.len()
                    && f.parametros
                        .iter()
                        .zip(args)
                        .all(|((t, _), a)| *t == a.tipo)
            };
            let Some(f) = candidatas
                .iter()
                .find(iguales)
                .or_else(|| candidatas.iter().find(|f| f.parametros.len() == args.len()))
            else {
                return tal_cual(Otro);
            };
            let textos: Vec<String> = f
                .parametros
                .iter()
                .zip(args)
                .map(|((t, sale), a)| {
                    if *sale {
                        a.texto.clone()
                    } else {
                        convertir(a, t)
                    }
                })
                .collect();
            return expr(
                format!("{nombre}({})", textos.join(", ")),
                f.devuelve.clone(),
            );
        }
        incorporada(nombre, args).unwrap_or_else(|| tal_cual(Otro))
    }
}

fn numero(f: &str) -> Expr {
    if let Some(hex) = f.strip_prefix("0x").or_else(|| f.strip_prefix("0X")) {
        let t = if hex.ends_with(['u', 'U']) {
            Natural(1)
        } else {
            Entero(1)
        };
        return expr(f, t);
    }
    if f.ends_with(['u', 'U']) {
        return expr(f, Natural(1));
    }
    let sin_sufijo = f.trim_end_matches(['f', 'F', 'h', 'H', 'l', 'L']);
    let real = sin_sufijo.len() != f.len() || sin_sufijo.contains(['.', 'e', 'E']);
    if !real {
        return expr(f, Entero(1));
    }
    let texto = if sin_sufijo.contains(['.', 'e', 'E']) {
        sin_sufijo.to_owned()
    } else {
        format!("{sin_sufijo}.0")
    };
    expr(texto, Real(1))
}

/// Lleva los dos a un tipo común: el que más rango tenga y el tamaño menor (un escalar se
/// extiende al del otro).
fn igualar(a: &Expr, b: &Expr) -> (String, String, Tipo) {
    let (Some(na), Some(nb)) = (a.tipo.tam(), b.tipo.tam()) else {
        let t = if a.tipo == b.tipo {
            a.tipo.clone()
        } else {
            Otro
        };
        return (a.texto.clone(), b.texto.clone(), t);
    };
    let n = if na == 1 || nb == 1 {
        na.max(nb)
    } else {
        na.min(nb)
    };
    let base = if a.tipo.rango() >= b.tipo.rango() {
        &a.tipo
    } else {
        &b.tipo
    };
    let t = base.con_tam(n);
    (convertir(a, &t), convertir(b, &t), t)
}

#[allow(clippy::many_single_char_names)] // a op b, como en cualquier expresión
fn operar(op: &str, a: &Expr, b: &Expr) -> Expr {
    let simple = |t: Tipo| expr(format!("({} {op} {})", a.texto, b.texto), t);
    match op {
        "&&" | "||" | "^^" => {
            let (a, b) = (convertir(a, &Bool(1)), convertir(b, &Bool(1)));
            return expr(format!("({a} {op} {b})"), Bool(1));
        }
        "&" | "|" | "^" | "<<" | ">>" => return simple(a.tipo.clone()),
        _ => {}
    }
    let (Some(na), Some(nb)) = (a.tipo.tam(), b.tipo.tam()) else {
        // Con matrices: los vectores se ajustan a su tamaño y los enteros pasan a reales.
        return match (&a.tipo, &b.tipo) {
            (Matriz(n), Matriz(_)) => simple(Matriz(*n)),
            (Matriz(n), t) if t.tam().is_some() => {
                let t = if t.tam() == Some(1) {
                    Real(1)
                } else {
                    Real(*n)
                };
                let r = if t == Real(1) { Matriz(*n) } else { t.clone() };
                expr(format!("({} {op} {})", a.texto, convertir(b, &t)), r)
            }
            (t, Matriz(n)) if t.tam().is_some() => {
                let t = if t.tam() == Some(1) {
                    Real(1)
                } else {
                    Real(*n)
                };
                let r = if t == Real(1) { Matriz(*n) } else { t.clone() };
                expr(format!("({} {op} {})", convertir(a, &t), b.texto), r)
            }
            _ => simple(Otro),
        };
    };
    let (ta, tb, mut t) = igualar(a, b);
    let (mut ta, mut tb) = (ta, tb);
    if matches!(t, Bool(_)) && !matches!(op, "==" | "!=") {
        // Operar con booleanos los cuenta como 0 y 1.
        let entero = Entero(t.tam().unwrap_or(1));
        ta = convertir(&expr(ta, t.clone()), &entero);
        tb = convertir(&expr(tb, t), &entero);
        t = entero;
    }
    match op {
        "==" | "!=" => expr(format!("({ta} {op} {tb})"), Bool(1)),
        "<" | ">" | "<=" | ">=" => {
            let n = t.tam().unwrap_or(1);
            if n == 1 {
                return expr(format!("({ta} {op} {tb})"), Bool(1));
            }
            let f = match op {
                "<" => "lessThan",
                ">" => "greaterThan",
                "<=" => "lessThanEqual",
                _ => "greaterThanEqual",
            };
            expr(format!("{f}({ta}, {tb})"), Bool(n))
        }
        "%" if t.rango() == 3 => expr(format!("({ta} - {tb} * trunc({ta} / {tb}))"), t),
        _ => {
            // Un escalar con un vector no hace falta extenderlo, solo que sea del mismo tipo.
            let uno = t.con_tam(1);
            if na == 1 && nb > 1 {
                ta = convertir(a, &uno);
            } else if nb == 1 && na > 1 {
                tb = convertir(b, &uno);
            }
            expr(format!("({ta} {op} {tb})"), t)
        }
    }
}

/// Funciones de GLSL. `None` si no se conoce.
fn incorporada(nombre: &str, args: &[Expr]) -> Option<Expr> {
    if !args.iter().all(|a| a.tipo.tam().is_some()) && !nombre.starts_with("texture") {
        return None;
    }
    // Tamaño común: el menor de los vectores.
    let n = args
        .iter()
        .filter_map(|a| a.tipo.tam())
        .filter(|n| *n > 1)
        .min()
        .unwrap_or(1);
    let todos = |t: &Tipo| -> String {
        let textos: Vec<String> = args.iter().map(|a| convertir(a, t)).collect();
        format!("{nombre}({})", textos.join(", "))
    };
    Some(match nombre {
        "max" | "min" | "clamp" | "abs" | "sign"
            if args.iter().all(|a| matches!(a.tipo, Entero(_))) =>
        {
            expr(todos(&Entero(n)), Entero(n))
        }
        "max" | "min" | "clamp" | "abs" if args.iter().all(|a| matches!(a.tipo, Natural(_))) => {
            expr(todos(&Natural(n)), Natural(n))
        }
        "max" | "min" | "pow" | "mod" | "step" | "atan" | "clamp" | "smoothstep" | "reflect"
        | "sin" | "cos" | "tan" | "asin" | "acos" | "sinh" | "cosh" | "tanh" | "exp" | "log"
        | "exp2" | "log2" | "sqrt" | "inversesqrt" | "abs" | "sign" | "floor" | "trunc"
        | "round" | "roundEven" | "ceil" | "fract" | "normalize" | "dFdx" | "dFdy" | "fwidth"
        | "radians" | "degrees" | "fma" | "faceforward" => expr(todos(&Real(n)), Real(n)),
        "mix" => {
            if args.len() == 3 && matches!(args[2].tipo, Bool(_)) {
                return None;
            }
            // El tamaño lo mandan los dos primeros; el tercero puede ser un número suelto.
            let n = args[..2.min(args.len())]
                .iter()
                .filter_map(|a| a.tipo.tam())
                .filter(|n| *n > 1)
                .min()
                .unwrap_or(n);
            let t = Real(n);
            let textos: Vec<String> = args
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    if i == 2 && a.tipo.tam() == Some(1) {
                        convertir(a, &Real(1))
                    } else {
                        convertir(a, &t)
                    }
                })
                .collect();
            expr(format!("mix({})", textos.join(", ")), t)
        }
        "dot" | "distance" | "length" => expr(todos(&Real(n)), Real(1)),
        "cross" => expr(todos(&Real(3)), Real(3)),
        "refract" if args.len() == 3 => expr(
            format!(
                "refract({}, {}, {})",
                convertir(&args[0], &Real(n)),
                convertir(&args[1], &Real(n)),
                convertir(&args[2], &Real(1))
            ),
            Real(n),
        ),
        "any" | "all" => expr(todos(&Bool(n)), Bool(1)),
        "not" => expr(todos(&Bool(n)), Bool(n)),
        "lessThan" | "greaterThan" | "lessThanEqual" | "greaterThanEqual" | "equal"
        | "notEqual" | "isnan" | "isinf" => expr(todos(&Real(n)), Bool(n)),
        "floatBitsToInt" => expr(todos(&Real(n)), Entero(n)),
        "floatBitsToUint" => expr(todos(&Real(n)), Natural(n)),
        "intBitsToFloat" | "uintBitsToFloat" => {
            let textos: Vec<&str> = args.iter().map(|a| a.texto.as_str()).collect();
            expr(format!("{nombre}({})", textos.join(", ")), Real(n))
        }
        "texture" | "textureLod" => {
            let textos: Vec<String> = args
                .iter()
                .enumerate()
                .map(|(i, a)| match i {
                    0 => a.texto.clone(),
                    1 => convertir(a, &Real(2)),
                    _ => convertir(a, &Real(1)),
                })
                .collect();
            expr(format!("{nombre}({})", textos.join(", ")), Real(4))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El fragmento del `main` del shader, sin espacios.
    fn cuerpo(codigo: &str) -> String {
        let t = tipar(codigo, "", "").expect("no se entiende");
        t.split_whitespace().collect()
    }

    #[test]
    fn convierte_como_hlsl() {
        let t = cuerpo(
            "#define frac fract\n#define SUMA(a, b) ((a) + (b))\n\
             vec2 f(vec2 p) { return p; }\n\
             void main() { vec4 v = vec4(1); vec2 a = v; float x = 1; vec3 c = max(0, v.rgb);\n\
             a *= v; a = f(v); vec2 n = frac(SUMA(x, 2)); int i = x * 2; if (x) { i++; } }",
        );
        for trozo in [
            "vec2a=v.xy;",
            "floatx=1.0;",
            "max(vec3(0.0),v.rgb)",
            "a=(a*v.xy);",
            "a=f(v.xy);",
            "vec2n=vec2(fract((((x)+float((2))))));",
            "inti=int((x*2.0));",
            "if(bool(x))",
        ] {
            assert!(t.contains(trozo), "falta {trozo} en {t}");
        }
    }

    #[test]
    fn el_main_del_shader_queda_dentro_de_otro() {
        let t = tipar(
            "float x = g();\nvoid main(void) { }",
            "float antes;\n",
            "float despues;\n",
        );
        let t = t.unwrap();
        let t: String = t.split_whitespace().collect();
        assert!(t.contains("voidwallux_main(){}"), "{t}");
        assert!(
            t.contains("voidmain(){floatantes;x=g();wallux_main();floatdespues;}"),
            "{t}"
        );
    }

    #[test]
    fn componentes_que_no_existen_y_escalares() {
        let t = cuerpo(
            "void main() { vec2 a; float b; vec2 c = a.zw; vec3 d = b.xxx; float e = b.x; }",
        );
        assert!(t.contains("vec2c=vec4(a,0.0,0.0).zw;"), "{t}");
        assert!(t.contains("vec3d=vec3(b);"), "{t}");
        assert!(t.contains("floate=b;"), "{t}");
    }
}
