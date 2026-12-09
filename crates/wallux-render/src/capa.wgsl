// Una capa de imagen: un cuadrilátero con sus cuatro esquinas ya en espacio de recorte.

struct Capa {
    // xy = posición de recorte, zw = UV; orden: arriba-izq, arriba-der, abajo-izq, abajo-der.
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
fn vertice(@builtin(vertex_index) i: u32) -> Salida {
    var indices = array<u32, 6>(0u, 2u, 1u, 1u, 2u, 3u);
    let e = capa.esquinas[indices[i]];
    var s: Salida;
    s.posicion = vec4<f32>(e.xy, 0.0, 1.0);
    s.uv = e.zw;
    return s;
}

@fragment
fn fragmento(entrada: Salida) -> @location(0) vec4<f32> {
    return textureSample(textura, muestreo, entrada.uv) * capa.color;
}
