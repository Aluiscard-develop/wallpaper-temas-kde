// `colorBlendMode` de Wallpaper Engine: mezcla la capa con una copia de lo que ya hay pintado.

struct Capa {
    esquinas: array<vec4<f32>, 4>,
    color: vec4<f32>,
    // x = modo.
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> capa: Capa;
@group(0) @binding(1) var textura: texture_2d<f32>;
@group(0) @binding(2) var muestreo: sampler;
@group(1) @binding(0) var debajo: texture_2d<f32>;

fn superponer(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, a < vec3(0.5));
}

fn quemar(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(max(1.0 - (1.0 - a) / max(b, vec3(1e-5)), vec3(0.0)), b, b <= vec3(0.0));
}

fn esquivar(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(min(a / max(1.0 - b, vec3(1e-5)), vec3(1.0)), b, b >= vec3(1.0));
}

fn viva(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(esquivar(a, 2.0 * (b - 0.5)), quemar(a, 2.0 * b), b < vec3(0.5));
}

fn reflejar(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    return select(min(a * a / max(1.0 - b, vec3(1e-5)), vec3(1.0)), b, b >= vec3(1.0));
}

fn a_hsl(c: vec3<f32>) -> vec3<f32> {
    let mayor = max(max(c.r, c.g), c.b);
    let menor = min(min(c.r, c.g), c.b);
    let d = mayor - menor;
    let l = (mayor + menor) * 0.5;
    if d <= 0.0 {
        return vec3(0.0, 0.0, l);
    }
    let s = d / max(1.0 - abs(2.0 * l - 1.0), 1e-5);
    var h: f32;
    if mayor == c.r {
        h = (c.g - c.b) / d;
    } else if mayor == c.g {
        h = (c.b - c.r) / d + 2.0;
    } else {
        h = (c.r - c.g) / d + 4.0;
    }
    return vec3(fract(h / 6.0), s, l);
}

fn de_hsl(c: vec3<f32>) -> vec3<f32> {
    let rgb = clamp(abs(fract(c.x + vec3(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3(0.0), vec3(1.0));
    return c.z + c.y * (rgb - 0.5) * (1.0 - abs(2.0 * c.z - 1.0));
}

// Número de modo de WE (`BLENDMODE` de sus shaders): a = debajo, b = capa.
fn mezclar(modo: i32, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    switch modo {
        case 1, 5: { return min(a, b); }
        case 2: { return a * b; }
        case 3: { return quemar(a, b); }
        case 4, 20: { return max(a + b - 1.0, vec3(0.0)); }
        case 6, 10: { return max(a, b); }
        case 7: { return 1.0 - (1.0 - a) * (1.0 - b); }
        case 8: { return esquivar(a, b); }
        case 11: { return superponer(a, b); }
        case 12: {
            return select(
                sqrt(a) * (2.0 * b - 1.0) + 2.0 * a * (1.0 - b),
                2.0 * a * b + a * a * (1.0 - 2.0 * b),
                b < vec3(0.5),
            );
        }
        case 13: { return superponer(b, a); }
        case 14: { return viva(a, b); }
        case 15: { return clamp(a + 2.0 * b - 1.0, vec3(0.0), vec3(1.0)); }
        case 16: { return select(max(a, 2.0 * (b - 0.5)), min(a, 2.0 * b), b < vec3(0.5)); }
        case 17: { return select(vec3(1.0), vec3(0.0), viva(a, b) < vec3(0.5)); }
        case 18: { return abs(a - b); }
        case 19: { return a + b - 2.0 * a * b; }
        case 21: { return reflejar(a, b); }
        case 22: { return reflejar(b, a); }
        case 23: { return min(a, b) - max(a, b) + 1.0; }
        case 24: { return (a + b) * 0.5; }
        case 25: { return 1.0 - abs(1.0 - a - b); }
        case 26: { let x = a_hsl(a); return de_hsl(vec3(a_hsl(b).x, x.y, x.z)); }
        case 27: { let x = a_hsl(a); return de_hsl(vec3(x.x, a_hsl(b).y, x.z)); }
        case 28: { let x = a_hsl(b); return de_hsl(vec3(x.x, x.y, a_hsl(a).z)); }
        case 29: { let x = a_hsl(a); return de_hsl(vec3(x.x, x.y, a_hsl(b).z)); }
        case 30: { return max(max(a.r, a.g), a.b) * b; }
        case 32: { return a + a * b; }
        default: { return b; }
    }
}

@fragment
fn fragmento(@builtin(position) posicion: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let b = textureSample(textura, muestreo, uv) * capa.color;
    let a = textureLoad(debajo, vec2<i32>(posicion.xy), 0);
    return vec4(mix(a.rgb, mezclar(i32(capa.extra.x), a.rgb, b.rgb), clamp(b.a, 0.0, 1.0)), a.a);
}
