// Cuadro de vídeo NV12 (brillo y color por separado) a RGBA.

// 1 = BT.709 (alta definición); 0 = BT.601.
override HD: f32 = 1.0;

@group(0) @binding(0) var brillo: texture_2d<f32>;
@group(0) @binding(1) var color: texture_2d<f32>;
@group(0) @binding(2) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertice(@builtin(vertex_index) i: u32) -> Salida {
    let uv = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    return Salida(vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

@fragment
fn fragmento(e: Salida) -> @location(0) vec4<f32> {
    let y = (textureSampleLevel(brillo, muestreo, e.uv, 0.0).r - 16.0 / 255.0) * 255.0 / 219.0;
    let c = (textureSampleLevel(color, muestreo, e.uv, 0.0).rg - 128.0 / 255.0) * 255.0 / 224.0;
    // Coeficientes de rojo y azul de cada norma.
    let k = mix(vec2(0.299, 0.114), vec2(0.2126, 0.0722), HD);
    let r = y + 2.0 * (1.0 - k.x) * c.y;
    let b = y + 2.0 * (1.0 - k.y) * c.x;
    let g = (y - k.x * r - k.y * b) / (1.0 - k.x - k.y);
    return vec4(clamp(vec3(r, g, b), vec3(0.0), vec3(1.0)), 1.0);
}
