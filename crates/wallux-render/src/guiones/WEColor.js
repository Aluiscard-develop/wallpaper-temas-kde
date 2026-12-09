// Módulo «WEColor» de SceneScript (reimplementado para Wallux). Colores de 0 a 1.
export function rgb2hsv(c) {
  const max = Math.max(c.x, c.y, c.z), min = Math.min(c.x, c.y, c.z), d = max - min;
  let h = 0;
  if (d > 0) {
    if (max === c.x) h = ((c.y - c.z) / d) % 6;
    else if (max === c.y) h = (c.z - c.x) / d + 2;
    else h = (c.x - c.y) / d + 4;
    h /= 6;
    if (h < 0) h += 1;
  }
  return new Vec3(h, max === 0 ? 0 : d / max, max);
}
export function hsv2rgb(c) {
  const h = (c.x % 1) * 6, s = c.y, v = c.z;
  const i = Math.floor(h), f = h - i;
  const p = v * (1 - s), q = v * (1 - s * f), t = v * (1 - s * (1 - f));
  const r = [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][i % 6];
  return new Vec3(r[0], r[1], r[2]);
}
export function normalizeColor(c) { return new Vec3(c.x / 255, c.y / 255, c.z / 255); }
export function expandColor(c) { return new Vec3(c.x * 255, c.y * 255, c.z * 255); }
