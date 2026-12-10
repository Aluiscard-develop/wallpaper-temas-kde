//! Preprocesador mínimo para los shaders de Wallpaper Engine: resuelve `#if` y compañía con los
//! combos ya conocidos y quita las ramas que no tocan. Así las declaraciones que quedan son las
//! que de verdad se usan (muchos shaders declaran la misma variable distinta en cada rama).
//!
//! Los `#define` se dejan en el texto (los expande naga); aquí solo se apuntan los que valen un
//! número, para las condiciones.

use std::collections::{BTreeMap, BTreeSet};

/// Marcas que deja `shader::expandir_includes` alrededor de cada archivo incluido.
pub const INICIO_INCLUDE: &str = "#wallux_incluye ";
pub const FIN_INCLUDE: &str = "#wallux_fin ";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Estado {
    /// Se emite.
    Activa,
    /// Aún no ha tocado ninguna rama de este `#if`.
    Pendiente,
    /// Ya se emitió una rama, o está dentro de otra que no toca.
    Cerrada,
}

/// Deja en `fuente` solo lo que se compila. Conserva el número de líneas.
pub fn resolver(fuente: &str, valores: &BTreeMap<String, i64>) -> String {
    let mut macros: BTreeMap<String, i64> = valores.clone();
    let mut pila: Vec<Estado> = Vec::new();
    let mut incluidos: BTreeSet<&str> = BTreeSet::new();
    // Nombre del include repetido que se está saltando.
    let mut saltando: Option<&str> = None;
    let mut salida = String::with_capacity(fuente.len());
    for linea in fuente.lines() {
        let recortada = linea.trim_start();
        let activa = saltando.is_none() && pila.iter().all(|e| *e == Estado::Activa);
        if let Some(nombre) = saltando {
            if recortada.strip_prefix(FIN_INCLUDE) == Some(nombre) {
                saltando = None;
            }
        } else if let Some(nombre) = recortada.strip_prefix(INICIO_INCLUDE) {
            if activa && !incluidos.insert(nombre) {
                saltando = Some(nombre);
            }
        } else if recortada.starts_with(FIN_INCLUDE) {
            // Solo era una marca.
        } else if let Some(directiva) = recortada.strip_prefix('#') {
            let directiva = directiva.trim_start();
            let fin = directiva
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(directiva.len());
            let (orden, resto) = directiva.split_at(fin);
            let resto = resto.split("//").next().unwrap_or("").trim();
            let abrir = |cierto: bool| match (activa, cierto) {
                (false, _) => Estado::Cerrada,
                (true, true) => Estado::Activa,
                (true, false) => Estado::Pendiente,
            };
            match orden {
                "if" => pila.push(abrir(activa && evaluar(resto, &macros) != 0)),
                "ifdef" => pila.push(abrir(macros.contains_key(resto))),
                "ifndef" => pila.push(abrir(!macros.contains_key(resto))),
                "elif" | "else" => {
                    if let Some(e) = pila.last_mut() {
                        *e = match *e {
                            Estado::Pendiente
                                if orden == "else" || evaluar(resto, &macros) != 0 =>
                            {
                                Estado::Activa
                            }
                            Estado::Pendiente => Estado::Pendiente,
                            _ => Estado::Cerrada,
                        };
                    }
                }
                "endif" => {
                    pila.pop();
                }
                _ if activa => {
                    definir(orden, resto, &mut macros);
                    salida.push_str(linea);
                }
                _ => {}
            }
        } else if activa {
            salida.push_str(linea);
        }
        salida.push('\n');
    }
    salida
}

fn definir(orden: &str, resto: &str, macros: &mut BTreeMap<String, i64>) {
    let fin = resto
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(resto.len());
    let (nombre, valor) = resto.split_at(fin);
    if nombre.is_empty() {
        return;
    }
    match orden {
        "define" => {
            let valor = if valor.starts_with('(') {
                0 // macro con argumentos: solo cuenta que existe
            } else {
                evaluar(valor, macros)
            };
            macros.insert(nombre.to_owned(), valor);
        }
        "undef" => {
            macros.remove(nombre);
        }
        _ => {}
    }
}

/// Valor de una condición entera; lo que no se entiende vale 0.
fn evaluar(texto: &str, macros: &BTreeMap<String, i64>) -> i64 {
    let mut e = Expresion {
        fichas: fichas(texto),
        pos: 0,
        macros,
    };
    e.binaria(0)
}

fn fichas(texto: &str) -> Vec<String> {
    let letras: Vec<char> = texto.chars().collect();
    let mut lista = Vec::new();
    let mut i = 0;
    while i < letras.len() {
        let c = letras[i];
        let inicio = i;
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '_' {
            while i < letras.len()
                && (letras[i].is_ascii_alphanumeric() || letras[i] == '_' || letras[i] == '.')
            {
                i += 1;
            }
        } else {
            let doble: String = letras[i..].iter().take(2).collect();
            i += if matches!(doble.as_str(), "&&" | "||" | "==" | "!=" | "<=" | ">=") {
                2
            } else {
                1
            };
        }
        lista.push(letras[inicio..i].iter().collect());
    }
    lista
}

struct Expresion<'a> {
    fichas: Vec<String>,
    pos: usize,
    macros: &'a BTreeMap<String, i64>,
}

fn precedencia(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" | "%" => 6,
        _ => return None,
    })
}

impl Expresion<'_> {
    fn ver(&self) -> &str {
        self.fichas.get(self.pos).map_or("", String::as_str)
    }

    fn binaria(&mut self, minima: u8) -> i64 {
        let mut a = self.unaria();
        while let Some(p) = precedencia(self.ver()).filter(|p| *p > minima) {
            let op = self.ver().to_owned();
            self.pos += 1;
            let b = self.binaria(p);
            a = match op.as_str() {
                "||" => i64::from(a != 0 || b != 0),
                "&&" => i64::from(a != 0 && b != 0),
                "==" => i64::from(a == b),
                "!=" => i64::from(a != b),
                "<" => i64::from(a < b),
                ">" => i64::from(a > b),
                "<=" => i64::from(a <= b),
                ">=" => i64::from(a >= b),
                "+" => a.saturating_add(b),
                "-" => a.saturating_sub(b),
                "*" => a.saturating_mul(b),
                "/" => a.checked_div(b).unwrap_or(0),
                _ => a.checked_rem(b).unwrap_or(0),
            };
        }
        a
    }

    fn unaria(&mut self) -> i64 {
        let ficha = self.ver().to_owned();
        self.pos += 1;
        match ficha.as_str() {
            "" => 0,
            "!" => i64::from(self.unaria() == 0),
            "-" => self.unaria().saturating_neg(),
            "+" => self.unaria(),
            "(" => {
                let v = self.binaria(0);
                if self.ver() == ")" {
                    self.pos += 1;
                }
                v
            }
            "defined" => {
                let parentesis = self.ver() == "(";
                self.pos += usize::from(parentesis);
                let nombre = self.ver().to_owned();
                self.pos += 1 + usize::from(parentesis);
                i64::from(self.macros.contains_key(&nombre))
            }
            #[allow(clippy::cast_possible_truncation)] // opciones pequeñas
            n if n.starts_with(|c: char| c.is_ascii_digit()) => {
                n.parse::<f64>().map_or(0, |f| f as i64)
            }
            nombre => self.macros.get(nombre).copied().unwrap_or(0),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn lineas(fuente: &str, valores: &[(&str, i64)]) -> Vec<String> {
        let valores = valores.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
        resolver(fuente, &valores)
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn deja_solo_la_rama_que_toca() {
        let fuente = "#if A == 1 && !B\nuno\n#elif A > 1 // nota\ndos\n#else\ntres\n#endif\nfin";
        assert_eq!(lineas(fuente, &[("A", 1)]), ["uno", "fin"]);
        assert_eq!(lineas(fuente, &[("A", 2)]), ["dos", "fin"]);
        assert_eq!(lineas(fuente, &[("A", 1), ("B", 1)]), ["tres", "fin"]);
    }

    #[test]
    fn anida_y_sigue_los_define() {
        let fuente = "#define X 3\n#ifdef X\n#if X * 2 == 6 || NADA\na\n#else\nb\n#endif\n#ifndef X\nc\n#if 1\nd\n#endif\n#endif\n#endif";
        assert_eq!(lineas(fuente, &[]), ["#define X 3", "a"]);
        assert_eq!(
            lineas(
                "#undef Y\n#if defined(Y)\nsi\n#else\nno\n#endif",
                &[("Y", 1)]
            ),
            ["#undef Y", "no"]
        );
    }

    #[test]
    fn un_include_en_una_rama_muerta_no_cuenta() {
        let i = "#wallux_incluye a.h\nfuncion\n#wallux_fin a.h\n";
        let fuente = format!("#if 0\n{i}#endif\n{i}{i}");
        assert_eq!(lineas(&fuente, &[]), ["funcion"]);
    }
}
