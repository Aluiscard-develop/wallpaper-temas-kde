// Resplandor de la escena: umbral, desenfoque gaussiano separable y suma sobre la escena.

struct Ajustes {
    paso: vec2<f32>,
    umbral: f32,
    fuerza: f32,
}

@group(0) @binding(0) var<uniform> ajustes: Ajustes;
@group(0) @binding(1) var textura0: texture_2d<f32>;
@group(0) @binding(2) var textura1: texture_2d<f32>;
@group(0) @binding(3) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// Un triángulo que cubre la pantalla.
@vertex
fn vertice(@builtin(vertex_index) i: u32) -> Salida {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var s: Salida;
    s.posicion = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    s.uv = uv;
    return s;
}

@fragment
fn umbral(s: Salida) -> @location(0) vec4<f32> {
    let c = textureSample(textura0, muestreo, s.uv).rgb;
    let brillo = max(max(c.r, c.g), c.b);
    let k = max(brillo - ajustes.umbral, 0.0) / max(brillo, 0.0001);
    return vec4<f32>(c * k, 1.0);
}

@fragment
fn desenfoque(s: Salida) -> @location(0) vec4<f32> {
    let pesos = array<f32, 5>(0.227027, 0.1945946, 0.1216216, 0.054054, 0.016216);
    var c = textureSample(textura0, muestreo, s.uv).rgb * pesos[0];
    for (var i = 1; i < 5; i++) {
        let d = ajustes.paso * f32(i);
        c += textureSample(textura0, muestreo, s.uv + d).rgb * pesos[i];
        c += textureSample(textura0, muestreo, s.uv - d).rgb * pesos[i];
    }
    return vec4<f32>(c, 1.0);
}

@fragment
fn componer(s: Salida) -> @location(0) vec4<f32> {
    let escena = textureSample(textura0, muestreo, s.uv);
    let resplandor = textureSample(textura1, muestreo, s.uv).rgb;
    return vec4<f32>(escena.rgb + resplandor * ajustes.fuerza, escena.a);
}
