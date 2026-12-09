// Reduce un nivel de mipmap al siguiente (filtro bilineal: promedio de 2×2).

@group(0) @binding(0) var origen: texture_2d<f32>;
@group(0) @binding(1) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertice(@builtin(vertex_index) i: u32) -> Salida {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var s: Salida;
    s.posicion = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    s.uv = uv;
    return s;
}

@fragment
fn fragmento(s: Salida) -> @location(0) vec4<f32> {
    return textureSample(origen, muestreo, s.uv);
}
