// Entorno de SceneScript para los guiones de Wallpaper Engine: clases de vectores, `engine`,
// `thisLayer`, `thisScene`, `input`, `shared` y el registro de guiones que usa Wallux.
'use strict';

function comoNumeros(v) {
  if (typeof v === 'number') return [v];
  if (typeof v === 'string') return v.split(/[\s,]+/).filter((t) => t.length).map(Number);
  if (Array.isArray(v)) return v.map(Number);
  if (v && typeof v === 'object') return [v.x, v.y, v.z].filter((n) => n !== undefined);
  return [];
}

class Vec2 {
  constructor(x, y) {
    if (typeof x === 'object' || typeof x === 'string') [x, y] = comoNumeros(x);
    this.x = x === undefined ? 0 : Number(x);
    this.y = y === undefined ? this.x : Number(y);
  }
  static otro(o) { return typeof o === 'number' ? new Vec2(o, o) : new Vec2(o); }
  copy() { return new Vec2(this.x, this.y); }
  add(o) { o = Vec2.otro(o); return new Vec2(this.x + o.x, this.y + o.y); }
  subtract(o) { o = Vec2.otro(o); return new Vec2(this.x - o.x, this.y - o.y); }
  multiply(o) { o = Vec2.otro(o); return new Vec2(this.x * o.x, this.y * o.y); }
  divide(o) { o = Vec2.otro(o); return new Vec2(this.x / o.x, this.y / o.y); }
  length() { return Math.hypot(this.x, this.y); }
  lengthSqr() { return this.x * this.x + this.y * this.y; }
  normalize() { const l = this.length() || 1; return new Vec2(this.x / l, this.y / l); }
  dot(o) { return this.x * o.x + this.y * o.y; }
  mix(o, t) { return new Vec2(this.x + (o.x - this.x) * t, this.y + (o.y - this.y) * t); }
  equals(o) { return this.x === o.x && this.y === o.y; }
  toString() { return `${this.x} ${this.y}`; }
}

class Vec3 {
  constructor(x, y, z) {
    if (typeof x === 'object' || typeof x === 'string') [x, y, z] = comoNumeros(x);
    this.x = x === undefined ? 0 : Number(x);
    this.y = y === undefined ? this.x : Number(y);
    this.z = z === undefined ? (y === undefined ? this.x : 0) : Number(z);
  }
  static otro(o) { return typeof o === 'number' ? new Vec3(o, o, o) : new Vec3(o); }
  copy() { return new Vec3(this.x, this.y, this.z); }
  add(o) { o = Vec3.otro(o); return new Vec3(this.x + o.x, this.y + o.y, this.z + o.z); }
  subtract(o) { o = Vec3.otro(o); return new Vec3(this.x - o.x, this.y - o.y, this.z - o.z); }
  multiply(o) { o = Vec3.otro(o); return new Vec3(this.x * o.x, this.y * o.y, this.z * o.z); }
  divide(o) { o = Vec3.otro(o); return new Vec3(this.x / o.x, this.y / o.y, this.z / o.z); }
  length() { return Math.hypot(this.x, this.y, this.z); }
  lengthSqr() { return this.x * this.x + this.y * this.y + this.z * this.z; }
  normalize() { const l = this.length() || 1; return new Vec3(this.x / l, this.y / l, this.z / l); }
  dot(o) { return this.x * o.x + this.y * o.y + this.z * o.z; }
  cross(o) {
    return new Vec3(this.y * o.z - this.z * o.y, this.z * o.x - this.x * o.z,
      this.x * o.y - this.y * o.x);
  }
  mix(o, t) {
    return new Vec3(this.x + (o.x - this.x) * t, this.y + (o.y - this.y) * t,
      this.z + (o.z - this.z) * t);
  }
  equals(o) { return this.x === o.x && this.y === o.y && this.z === o.z; }
  toString() { return `${this.x} ${this.y} ${this.z}`; }
}
globalThis.Vec2 = Vec2;
globalThis.Vec3 = Vec3;

// Propiedades de guion: cada `add…` guarda el valor por defecto; `finish` da el objeto final.
globalThis.createScriptProperties = function () {
  const valores = {};
  const constructor = {
    finish() { return valores; },
  };
  for (const tipo of ['Checkbox', 'Slider', 'Combo', 'TextInput', 'Color', 'File',
    'Directory', 'Text']) {
    constructor['add' + tipo] = (o) => { if (o && o.name) valores[o.name] = o.value; return constructor; };
  }
  return constructor;
};

const temporizadores = [];
const bufAudio = [];
// Llena un búfer de `n` bandas con el promedio de las 64 de Wallux.
function llenar(destino, origen) {
  const n = destino.length, grupo = Math.max(1, Math.floor(origen.length / n));
  for (let i = 0; i < n; i++) {
    let s = 0;
    for (let j = 0; j < grupo; j++) s += origen[i * grupo + j] || 0;
    destino[i] = s / grupo;
  }
}
globalThis.engine = {
  runtime: 0,
  frametime: 0,
  timeOfDay: 0,
  screenResolution: new Vec2(1920, 1080),
  canvasSize: new Vec2(1920, 1080),
  userProperties: {},
  isDesktopDevice: () => true,
  isMobileDevice: () => false,
  isWallpaper: () => true,
  isScreensaver: () => false,
  isRunningInEditor: () => false,
  registerAudioBuffers(n) {
    n = Math.max(1, Math.min(64, n | 0));
    const b = { left: new Float32Array(n), right: new Float32Array(n), average: new Float32Array(n) };
    bufAudio.push(b);
    globalThis.__wallux.usaAudio = true;
    return b;
  },
  setTimeout(f, ms) { temporizadores.push({ f, cuando: engine.runtime + (ms || 0) / 1000, cada: 0 }); },
  setInterval(f, ms) {
    const s = Math.max((ms || 0) / 1000, 0.001);
    temporizadores.push({ f, cuando: engine.runtime + s, cada: s });
  },
};
globalThis.input = {
  cursorWorldPosition: new Vec3(0, 0, 0),
  cursorScreenPosition: new Vec2(0, 0),
  cursorLeftDown: false,
};
globalThis.shared = {};
globalThis.console = { log() {}, info() {}, warn() {}, error() {} };

// Capas que ven los guiones (por nombre). Wallux escribe sus valores antes de cada cuadro.
const capas = new Map();
function capa(nombre) {
  if (!capas.has(nombre)) {
    capas.set(nombre, {
      name: nombre, origin: new Vec3(0, 0, 0), scale: new Vec3(1, 1, 1),
      angles: new Vec3(0, 0, 0), alpha: 1, color: new Vec3(1, 1, 1), visible: true, text: '',
      getAnimation: () => null, getEffect: () => null, getTextureAnimation: () => null,
      play() {}, stop() {}, pause() {}, isPlaying: () => false,
    });
  }
  return capas.get(nombre);
}
globalThis.thisScene = {
  getLayer: (n) => (capas.has(n) ? capas.get(n) : null),
  enumerateLayers: () => [...capas.values()],
  getLayerCount: () => capas.size,
  bloomStrength: 0, bloomThreshold: 0, clearColor: new Vec3(0, 0, 0),
};

const guiones = [];
// Convierte el valor de Wallux al tipo que espera el guion.
function aGuion(tipo, v) {
  switch (tipo) {
    case 'text': return String(v);
    case 'alpha': return Number(v);
    case 'visible': return Boolean(v);
    default: return new Vec3(v);
  }
}

globalThis.__wallux = {
  usaAudio: false,
  registrar(ns, tipo, nombreCapa, inicial, ajustes) {
    if (ns.scriptProperties && ajustes && typeof ajustes === 'object') {
      for (const k of Object.keys(ajustes)) {
        const v = ajustes[k];
        ns.scriptProperties[k] = v && typeof v === 'object' && 'value' in v ? v.value : v;
      }
    }
    const c = capa(nombreCapa);
    let valor = aGuion(tipo, inicial);
    c[tipo] = valor;
    const g = { ns, tipo, c, valor, vivo: typeof ns.update === 'function' };
    guiones.push(g);
    globalThis.thisLayer = c;
    if (typeof ns.init === 'function') {
      const r = ns.init(valor);
      if (r !== undefined) g.valor = r;
    }
    return guiones.length - 1;
  },
  // Avanza un cuadro: temporizadores y `update` de cada guion. Devuelve los valores nuevos
  // (texto, número, booleano o [x, y, z]); `null` si el guion falló o no tiene `update`.
  cuadro(tiempo, medidas, izquierda, derecha) {
    const [segundos, dt, dia] = tiempo;
    const [ancho, alto, anchoEscena, altoEscena, px, py] = medidas;
    input.cursorScreenPosition = new Vec2(px * ancho, py * alto);
    input.cursorWorldPosition = new Vec3(px * anchoEscena, (1 - py) * altoEscena, 0);
    if (izquierda.length) {
      for (const b of bufAudio) {
        llenar(b.left, izquierda);
        llenar(b.right, derecha);
        for (let i = 0; i < b.average.length; i++) b.average[i] = (b.left[i] + b.right[i]) / 2;
      }
    }
    engine.runtime = segundos;
    engine.frametime = dt;
    engine.timeOfDay = dia;
    engine.screenResolution = new Vec2(ancho, alto);
    for (let i = 0; i < temporizadores.length; i++) {
      const t = temporizadores[i];
      if (segundos >= t.cuando) {
        try { t.f(); } catch (e) { /* un temporizador roto no para la escena */ }
        if (t.cada > 0) t.cuando = segundos + t.cada;
        else { temporizadores.splice(i, 1); i--; }
      }
    }
    return guiones.map((g) => {
      if (!g.vivo) return null;
      globalThis.thisLayer = g.c;
      try {
        const r = g.ns.update(g.valor);
        if (r !== undefined) g.valor = r;
      } catch (e) {
        g.vivo = false;
        return { error: String(e) + (e && e.stack ? ' ' + e.stack : '') };
      }
      g.c[g.tipo] = g.valor;
      const v = g.valor;
      if (g.tipo === 'text') return String(v);
      if (g.tipo === 'alpha') return Number(v);
      if (g.tipo === 'visible') return Boolean(v);
      const n = comoNumeros(v);
      return [n[0] || 0, n[1] === undefined ? n[0] || 0 : n[1], n[2] || 0];
    });
  },
};
