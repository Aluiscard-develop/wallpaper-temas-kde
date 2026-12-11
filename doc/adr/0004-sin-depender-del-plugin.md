# ADR 0004 — Wallux no depende del plugin de Wallpaper Engine para KDE

- **Estado:** aceptada (matiza el [ADR 0003](0003-renderizador-propio.md))
- **Fecha:** 2026-12-10

## Contexto

El ADR 0003 añadió el renderizador propio «sin quitar la opción del plugin», y poner un fondo seguía
exigiendo que la pantalla usara ya uno de los dos. Luis pidió después usar el renderizador propio si
estaba a la altura y quitar la dependencia.

Comparado en su PC (RTX 2060 Super) con sus 51 escenas, el renderizador las pinta todas; a 6 les
falta algún detalle (ver `wallux-render informe`). El plugin no llegó a mostrar dos de las que se
probaron (Abyss Gaming y Miyabi), con un núcleo y medio o más de CPU gastado.

## Decisión

1. **Poner un fondo basta.** Una pantalla con otro tipo de fondo (una foto, un color…) pasa sola al
   fondo «Wallux», y se deja en marcha `wallux-render`. Sin indicar pantalla solo se tocan las que ya
   son nuestras, para no quitar la foto de otra; si no hay ninguna, se usan todas.
2. **`wallux restaurar` vuelve a lo que hubiera**, también si no era nuestro: Plasma conserva la
   configuración de cada tipo de fondo, así que basta con volver a elegirlo.
3. El instalador no busca ni recomienda el plugin y activa `wallux-render`.
4. **El plugin queda como opción** para quien ya lo tenga: `wallux motor plugin`. No se desinstala
   solo, porque el respaldo puede apuntar a él.

## Consecuencias

- Sin una gráfica con Vulkan no hay escenas; vídeo y web siguen funcionando.
- Si se desinstala el plugin con un respaldo que lo usaba, `restaurar` deja esa pantalla sin fondo:
  hay que elegir uno en Plasma.
