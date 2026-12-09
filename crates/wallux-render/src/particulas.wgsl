// Partículas: un cuadrado por instancia, colocado en el espacio del objeto y luego en la escena.

struct Vista {
    centro: vec2<f32>,
    medio: vec2<f32>,
    origen: vec2<f32>,
    escala: vec2<f32>,
    // seno y coseno del giro del objeto, y la parte de la textura que ocupa la imagen.
    giro: vec2<f32>,
    uv: vec2<f32>,
};

@group(0) @binding(0) var<uniform> vista: Vista;
@group(0) @binding(1) var textura: texture_2d<f32>;
@group(0) @binding(2) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

fn girar(p: vec2<f32>, s: f32, c: f32) -> vec2<f32> {
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

@vertex
fn vertice(
    @builtin(vertex_index) i: u32,
    @location(0) pos_tam: vec4<f32>,
    @location(1) color: vec4<f32>,
) -> Salida {
    var esquinas = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, 0.5), vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5),
    );
    let e = esquinas[i];
    let local = girar(e * pos_tam.z, sin(pos_tam.w), cos(pos_tam.w)) + pos_tam.xy;
    let escena = girar(local * vista.escala, vista.giro.x, vista.giro.y) + vista.origen;
    var s: Salida;
    s.posicion = vec4<f32>((escena - vista.centro) / vista.medio, 0.0, 1.0);
    s.uv = vec2<f32>(e.x + 0.5, 0.5 - e.y) * vista.uv;
    s.color = color;
    return s;
}

@fragment
fn fragmento(entrada: Salida) -> @location(0) vec4<f32> {
    return textureSample(textura, muestreo, entrada.uv) * entrada.color;
}
