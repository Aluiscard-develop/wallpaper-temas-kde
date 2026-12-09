// Módulo «WEVector» de SceneScript (reimplementado para Wallux). Ángulos en grados.
export function angleVector2(grados) {
  const r = grados * Math.PI / 180;
  return new Vec2(Math.cos(r), Math.sin(r));
}
export function vectorAngle2(v) { return Math.atan2(v.y, v.x) * 180 / Math.PI; }
