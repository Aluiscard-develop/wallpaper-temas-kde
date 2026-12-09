// Marioneta: malla de triángulos con los vértices ya deformados por los huesos y en espacio de
// recorte (se calculan en la CPU en cada cuadro). Misma textura y color que una capa.

struct Capa {
    esquinas: array<vec4<f32>, 4>,
    color: vec4<f32>,
};

@group(0) @binding(0) var<uniform> capa: Capa;
@group(0) @binding(1) var textura: texture_2d<f32>;
@group(0) @binding(2) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertice(@location(0) posicion: vec2<f32>, @location(1) uv: vec2<f32>) -> Salida {
    var s: Salida;
    s.posicion = vec4<f32>(posicion, 0.0, 1.0);
    s.uv = uv;
    return s;
}

@fragment
fn fragmento(entrada: Salida) -> @location(0) vec4<f32> {
    return textureSample(textura, muestreo, entrada.uv) * capa.color;
}
