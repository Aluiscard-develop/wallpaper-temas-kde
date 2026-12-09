// Módulo «WEMath» de SceneScript (reimplementado para Wallux).
export const PI = Math.PI;
export const deg2rad = Math.PI / 180;
export const rad2deg = 180 / Math.PI;
export function clamp(v, a, b) { return Math.min(Math.max(v, a), b); }
export function mix(a, b, t) { return a + (b - a) * t; }
export function smoothStep(a, b, v) {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
}
export function fract(v) { return v - Math.floor(v); }
