// Partículas: un cuadrado por instancia, colocado en el espacio del objeto y luego en la escena.

struct Vista {
    centro: vec2<f32>,
    medio: vec2<f32>,
    origen: vec2<f32>,
    escala: vec2<f32>,
    // seno y coseno del giro del objeto.
    giro: vec2<f32>,
    // x = 1 si la textura solo trae el alfa (formato R8); y = brillo.
    textura: vec2<f32>,
};

@group(0) @binding(0) var<uniform> vista: Vista;
@group(0) @binding(1) var textura: texture_2d<f32>;
@group(0) @binding(2) var muestreo: sampler;

struct Salida {
    @builtin(position) posicion: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    // 1 = multiplicar el color por el alfa, para la mezcla que tiñe lo de detrás.
    @location(2) tinte: f32,
};

fn girar(p: vec2<f32>, s: f32, c: f32) -> vec2<f32> {
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

@vertex
fn vertice(
    @builtin(vertex_index) i: u32,
    // Centro y vector a lo ancho; vector a lo alto; rectángulo de textura; color.
    @location(0) sitio: vec4<f32>,
    @location(1) alto: vec4<f32>,
    @location(2) uv: vec4<f32>,
    @location(3) color: vec4<f32>,
) -> Salida {
    var esquinas = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, 0.5), vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5),
    );
    let e = esquinas[i];
    let local = sitio.xy + sitio.zw * e.x + alto.xy * e.y;
    let escena = girar(local * vista.escala, vista.giro.x, vista.giro.y) + vista.origen;
    var s: Salida;
    s.posicion = vec4<f32>((escena - vista.centro) / vista.medio, 0.0, 1.0);
    s.uv = mix(uv.xy, uv.zw, vec2<f32>(e.x + 0.5, 0.5 - e.y));
    s.color = color;
    s.tinte = alto.z;
    return s;
}

@fragment
fn fragmento(entrada: Salida) -> @location(0) vec4<f32> {
    let t = textureSample(textura, muestreo, entrada.uv);
    let c = mix(t, vec4<f32>(1.0, 1.0, 1.0, t.r), vista.textura.x) * entrada.color;
    return vec4<f32>(c.rgb * vista.textura.y * mix(1.0, c.a, entrada.tinte), c.a);
}
