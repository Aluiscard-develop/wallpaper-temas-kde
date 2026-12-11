// Transiciones entre fondos del fondo de Plasma «Wallux» (main.qml). Un solo shader con todos los
// efectos: el efecto es un uniforme, así que la rama es la misma para todos los píxeles y no cuesta.
// Solo corre mientras dura la transición; después el ShaderEffect se oculta y no se pinta nada.
//
// Se compila con qsb (qt6-shadertools) a ../wallux-fondo/contents/shaders/transicion.frag.qsb:
//   qsb --qt6 -o ../wallux-fondo/contents/shaders/transicion.frag.qsb transicion.frag
// El .qsb compilado va en el repositorio (instalar.sh no necesita qt6-shadertools); recompílalo
// tras cambiar este archivo. Prueba fuera de Plasma: doc/08-transiciones.md.
#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 colorSalida;

layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    // 0 → solo el fondo viejo; 1 → solo el nuevo.
    float progreso;
    // ancho / alto de la pantalla, para que las formas no se estiren.
    float aspecto;
    // Cambia en cada transición: el mismo efecto no se ve dos veces igual.
    float semilla;
    float efecto;
    // Tamaño de un píxel en coordenadas de textura.
    vec2 paso;
};

layout(binding = 1) uniform sampler2D desde;
layout(binding = 2) uniform sampler2D hacia;

const float PI = 3.14159265;

float azar(vec2 p) {
    p = fract(p * vec2(123.34, 456.21) + semilla * 0.137);
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

float ruido(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(azar(i), azar(i + vec2(1.0, 0.0)), u.x),
               mix(azar(i + vec2(0.0, 1.0)), azar(i + vec2(1.0, 1.0)), u.x), u.y);
}

float fbm(vec2 p) {
    float v = 0.0;
    float a = 0.5;
    for (int i = 0; i < 4; i++) {
        v += a * ruido(p);
        p *= 2.03;
        a *= 0.5;
    }
    return v;
}

vec4 viejo(vec2 uv) { return texture(desde, clamp(uv, 0.0, 1.0)); }
vec4 nuevo(vec2 uv) { return texture(hacia, clamp(uv, 0.0, 1.0)); }

// Escala alrededor del centro (s > 1 acerca).
vec2 escalar(vec2 uv, float s) { return (uv - 0.5) / s + 0.5; }

float luma(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

// 0. Fundido con un leve acercamiento.
vec4 fundido(vec2 uv, float t) {
    float e = smoothstep(0.0, 1.0, t);
    return mix(viejo(escalar(uv, 1.0 + 0.05 * e)), nuevo(escalar(uv, 1.05 - 0.05 * e)), e);
}

// 1. Prisma: abanico de esquirlas que sale del borde derecho; cada esquirla gira y deja ver el
// fondo nuevo, con un filo de luz.
vec4 prisma(vec2 uv, float t) {
    vec2 p = vec2(uv.x * aspecto, uv.y);
    vec2 c = vec2(aspecto + 0.06, 0.5 + 0.08 * (azar(vec2(3.0)) - 0.5));
    vec2 d = c - p;
    float ang = atan(d.y, d.x);                     // -π/2..π/2 hacia la izquierda
    float n = 13.0;
    float a = (ang / PI + 0.5) * n;
    float i = floor(a + 0.35 * (ruido(vec2(length(d) * 2.0, 1.0)) - 0.5));
    float f = fract(a);
    float inicio = azar(vec2(i, 7.0)) * 0.5;
    float local = clamp((t - inicio) / 0.5, 0.0, 1.0);
    local = local * local * (3.0 - 2.0 * local);
    // La hoja barre la esquirla de un lado al otro, alternando sentido.
    float lado = mod(i, 2.0) < 1.0 ? f : 1.0 - f;
    float dentro = step(lado, local);
    // Mientras gira, el trozo nuevo llega algo corrido y se asienta.
    float giro = (1.0 - local) * 0.12 * (mod(i, 2.0) < 1.0 ? 1.0 : -1.0);
    vec2 q = c + mat2(cos(giro), -sin(giro), sin(giro), cos(giro)) * (p - c);
    vec4 col = mix(viejo(uv) * (1.0 - 0.25 * smoothstep(0.0, 0.3, t) * (1.0 - t)),
                   nuevo(vec2(q.x / aspecto, q.y)), dentro);
    // Filo de luz en la hoja y líneas finas entre esquirlas.
    float filo = (1.0 - smoothstep(0.0, 0.025, abs(lado - local))) * local * (1.0 - local) * 4.0;
    float borde = (1.0 - smoothstep(0.0, 0.03, min(f, 1.0 - f))) * sin(t * PI) * 0.5;
    col.rgb += vec3(0.55, 0.95, 0.9) * (filo + borde) * 0.6;
    return col;
}

// 2. Polvo: el fondo viejo se deshace en granos que se lleva el viento, de izquierda a derecha.
float cuandoSeDeshace(vec2 uv) {
    return uv.x * 0.75 + 0.18 * fbm(uv * vec2(5.0, 9.0)) + 0.05 * (1.0 - uv.y);
}

vec4 polvo(vec2 uv, float t) {
    float frente = t * 1.25 - 0.02;
    float td = cuandoSeDeshace(uv);
    float ido = smoothstep(td - 0.01, td + 0.01, frente);
    vec4 col = mix(viejo(uv), nuevo(uv) * (0.75 + 0.25 * t), ido);
    // Granos en vuelo: se busca de qué punto del fondo viejo pudo salir el grano que pasa por aquí.
    vec2 viento = vec2(0.42, -0.22);
    float rejilla = 260.0;
    for (int k = 1; k <= 8; k++) {
        float edad = float(k) * 0.05;
        vec2 o = uv - viento * edad - vec2(0.0, 0.05 * sin(uv.x * 12.0 + edad * 9.0)) * edad;
        vec2 celda = floor(o * rejilla);
        o = (celda + 0.5) / rejilla;
        if (azar(celda) < 0.55) continue;
        float salida = cuandoSeDeshace(o);
        if (abs(frente - edad - salida) < 0.025) {
            float vida = 1.0 - edad / 0.45;
            col.rgb = mix(col.rgb, viejo(o).rgb * 1.15, 0.85 * vida);
        }
    }
    return col;
}

// Bordes del fondo nuevo (Sobel), para el boceto.
float bordes(vec2 uv) {
    float tl = luma(nuevo(uv + paso * vec2(-1, -1)).rgb);
    float tc = luma(nuevo(uv + paso * vec2(0, -1)).rgb);
    float tr = luma(nuevo(uv + paso * vec2(1, -1)).rgb);
    float ml = luma(nuevo(uv + paso * vec2(-1, 0)).rgb);
    float mr = luma(nuevo(uv + paso * vec2(1, 0)).rgb);
    float bl = luma(nuevo(uv + paso * vec2(-1, 1)).rgb);
    float bc = luma(nuevo(uv + paso * vec2(0, 1)).rgb);
    float br = luma(nuevo(uv + paso * vec2(1, 1)).rgb);
    float gx = -tl - 2.0 * ml - bl + tr + 2.0 * mr + br;
    float gy = -tl - 2.0 * tc - tr + bl + 2.0 * bc + br;
    return clamp(length(vec2(gx, gy)) * 2.2, 0.0, 1.0);
}

// 3. Boceto: una franja diagonal dibuja el fondo nuevo a lápiz sobre papel y detrás se colorea.
vec4 boceto(vec2 uv, float t) {
    float d = (uv.x * aspecto + (1.0 - uv.y) * 0.45) / (aspecto + 0.45);
    d += 0.03 * (fbm(uv * 14.0) - 0.5);
    float frente = t * 1.6 - 0.15;
    float ancho = 0.3;
    vec3 papel = vec3(0.95, 0.96, 0.98);
    vec3 lapiz = mix(vec3(0.25, 0.45, 0.85), vec3(0.1, 0.12, 0.2), 0.4);
    vec3 dibujo = mix(papel, lapiz, bordes(uv));
    vec4 col;
    if (d > frente) {
        col = viejo(uv);
    } else if (d > frente - ancho) {
        float k = (frente - d) / ancho;          // 0 en el filo, 1 al final de la franja
        col = vec4(mix(dibujo, nuevo(uv).rgb, smoothstep(0.35, 1.0, k)), 1.0);
    } else {
        col = nuevo(uv);
    }
    col.rgb += vec3(1.0) * (1.0 - smoothstep(0.0, 0.006, abs(d - frente))) * 0.8;
    return col;
}

// 4. Grieta: un rayo parte la pantalla de arriba abajo y la grieta se abre hacia los lados.
vec4 grieta(vec2 uv, float t) {
    float y = uv.y;
    float x0 = 0.5 + 0.18 * (fbm(vec2(y * 3.0, 2.0)) - 0.5) + 0.05 * (ruido(vec2(y * 25.0, 5.0)) - 0.5);
    float dx = (uv.x - x0) * aspecto;
    float crece = smoothstep(0.0, 0.25, t);                   // el rayo baja
    float abre = smoothstep(0.2, 1.0, t);
    float hueco = abre * (aspecto * 0.8 + 0.1) * (1.0 + 0.25 * (fbm(vec2(y * 6.0, 9.0)) - 0.5));
    float dentro = step(abs(dx), hueco) * step(y, crece * 1.05);
    vec4 col = mix(viejo(uv), nuevo(uv), dentro);
    float rayo = (1.0 - smoothstep(0.0, 0.006 + 0.01 * abre, abs(abs(dx) - hueco)));
    rayo *= step(y, crece * 1.05) * (1.0 - abre * abre);
    float parpadeo = 0.7 + 0.3 * sin(t * 80.0 + semilla);
    // Ramas finas que salen del rayo al principio.
    float rama = 1.0 - smoothstep(0.0, 0.004, abs(fbm(uv * vec2(8.0, 3.0) + 4.0) - 0.5));
    rama *= (1.0 - smoothstep(0.0, 0.18, abs(dx))) * smoothstep(0.05, 0.2, t) * (1.0 - smoothstep(0.25, 0.5, t));
    col.rgb += vec3(0.75, 0.88, 1.0) * (rayo + rama * 0.7) * parpadeo * 1.4;
    return col;
}

// 5. Barrido: filas que se estiran como pintura corrida hasta destapar el fondo nuevo.
vec4 barrido(vec2 uv, float t) {
    float fila = floor(uv.y * 90.0);
    float r = 0.65 * azar(vec2(fila, 3.0)) + 0.35 * ruido(vec2(uv.y * 8.0, 1.0));
    float frente = t * 1.7 - r * 0.6;
    if (uv.x > frente) {
        return viejo(uv);
    }
    float lejos = frente - uv.x;
    vec4 corrido = viejo(vec2(frente, uv.y));
    return mix(corrido, nuevo(uv), smoothstep(0.0, 0.35, lejos));
}

// 6. Carta: el fondo nuevo nace como una carta en el centro y crece hasta llenar la pantalla.
vec4 carta(vec2 uv, float t) {
    float e = 1.0 - pow(1.0 - clamp(t, 0.0, 1.0), 3.0);
    vec2 p = vec2((uv.x - 0.5) * aspecto, uv.y - 0.5);
    vec2 medio = mix(vec2(0.22 * aspecto, 0.13), vec2(0.5 * aspecto + 0.02, 0.52), e);
    float radio = mix(0.03, 0.0, e);
    vec2 q = abs(p) - medio + radio;
    float sd = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radio;
    vec4 col = viejo(escalar(uv, 1.0 + 0.04 * e)) * (1.0 - 0.45 * sin(e * PI * 0.5));
    float dentro = 1.0 - smoothstep(-0.002, 0.002, sd);
    // Dentro de la carta, el fondo nuevo recortado a su forma (como la miniatura del selector).
    col = mix(col, nuevo(escalar(uv, 0.9 + 0.1 * e)), dentro);
    float marco = (1.0 - smoothstep(0.0, 0.004, abs(sd))) * (1.0 - e);
    float sombra = (1.0 - smoothstep(0.0, 0.06, sd)) * (1.0 - dentro) * 0.35 * (1.0 - e);
    col.rgb = col.rgb * (1.0 - sombra) + vec3(1.0, 0.85, 0.6) * marco;
    return col;
}

float estrella(vec2 p, float r) {
    // Distancia aproximada a una estrella de 5 puntas de radio r.
    float a = atan(p.x, -p.y);
    float seg = 2.0 * PI / 5.0;
    float m = abs(mod(a + seg * 0.5, seg) - seg * 0.5);
    float onda = mix(0.45, 1.0, pow(1.0 - m / (seg * 0.5), 2.0));
    return length(p) - r * onda;
}

// 7. Estrellas: estrellas que crecen y giran desde el centro y destapan el fondo nuevo.
vec4 estrellas(vec2 uv, float t) {
    vec2 p = vec2((uv.x - 0.5) * aspecto, uv.y - 0.5);
    float lado = 0.16;
    float dentro = 0.0;
    float brillo = 0.0;
    vec2 base = floor(p / lado);
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            vec2 celda = base + vec2(i, j);
            vec2 centro = (celda + 0.5 + 0.3 * (vec2(azar(celda), azar(celda + 9.0)) - 0.5)) * lado;
            float retraso = length(centro) / (0.5 * length(vec2(aspecto, 1.0))) * 0.4 + 0.08 * azar(celda + 3.0);
            float l = clamp((t - retraso) / 0.5, 0.0, 1.0);
            float r = l * l * lado * 1.9;
            float giro = (1.0 - l) * 2.5 * (azar(celda + 5.0) - 0.5);
            vec2 q = mat2(cos(giro), -sin(giro), sin(giro), cos(giro)) * (p - centro);
            float sd = estrella(q, r);
            dentro = max(dentro, 1.0 - smoothstep(-0.002, 0.002, sd));
            brillo = max(brillo, (1.0 - smoothstep(0.0, 0.006, abs(sd))) * step(0.001, l) * (1.0 - l));
        }
    }
    // Al final se cierran los huecos que dejan las puntas.
    dentro = max(dentro, smoothstep(0.75, 0.95, t));
    vec4 col = mix(viejo(uv), nuevo(uv), dentro);
    col.rgb += vec3(1.0, 0.78, 0.3) * brillo;
    return col;
}

// 8. Onda: un anillo sale del centro, dobla el fondo viejo como agua y deja el nuevo detrás.
vec4 onda(vec2 uv, float t) {
    vec2 p = vec2((uv.x - 0.5) * aspecto, uv.y - 0.5);
    float d = length(p);
    float r = t * (0.5 * length(vec2(aspecto, 1.0)) + 0.2);
    float x = d - r;
    float anillo = exp(-x * x * 300.0);
    vec2 dir = d > 0.0001 ? p / d : vec2(0.0);
    vec2 corr = dir * anillo * 0.035 * (1.0 - t);
    corr.x /= aspecto;
    float dentro = 1.0 - smoothstep(-0.01, 0.01, x);
    vec4 col = mix(viejo(uv - corr), nuevo(uv + corr * 0.5), dentro);
    col.rgb += vec3(0.9, 0.95, 1.0) * anillo * 0.25 * (1.0 - t);
    return col;
}

void main() {
    vec2 uv = qt_TexCoord0;
    float t = clamp(progreso, 0.0, 1.0);
    int e = int(efecto + 0.5);
    vec4 col;
    if (e == 1) col = prisma(uv, t);
    else if (e == 2) col = polvo(uv, t);
    else if (e == 3) col = boceto(uv, t);
    else if (e == 4) col = grieta(uv, t);
    else if (e == 5) col = barrido(uv, t);
    else if (e == 6) col = carta(uv, t);
    else if (e == 7) col = estrellas(uv, t);
    else if (e == 8) col = onda(uv, t);
    else col = fundido(uv, t);
    // Los extremos exactos, sin restos de ningún efecto.
    if (t <= 0.0) col = viejo(uv);
    if (t >= 1.0) col = nuevo(uv);
    colorSalida = vec4(col.rgb, 1.0) * qt_Opacity;
}
