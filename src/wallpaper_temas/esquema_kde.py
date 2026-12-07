"""Genera archivos de color de KDE (`.colors`) y de Konsole (`.colorscheme`) desde una Paleta. Puro.

El `.colors` parte de BreezeDark/BreezeLight y solo sustituye las claves de fondo, texto y
decoración: así se conservan los colores semánticos (positivo, negativo, enlaces…) de Breeze.
"""

from __future__ import annotations

from wallpaper_temas.color import Oklch, a_oklch, desde_oklch
from wallpaper_temas.paleta import Paleta
from wallpaper_temas.we import Rgb


def _mezclar(a: Rgb, b: Rgb, t: float) -> Rgb:
    return Rgb(
        *(round(x + (y - x) * t) for x, y in zip((a.r, a.g, a.b), (b.r, b.g, b.b), strict=True))
    )


def _oscurecer(c: Rgb, delta: float) -> Rgb:
    o = a_oklch(c)
    return desde_oklch(Oklch(max(o.l - delta, 0.0), o.c, o.h))


def claves_kde(p: Paleta) -> dict[str, dict[str, Rgb]]:
    comunes = {
        "ForegroundNormal": p.texto,
        "ForegroundInactive": p.texto_inactivo,
        "ForegroundActive": p.acento,
        "DecorationFocus": p.acento,
        "DecorationHover": p.acento,
    }
    cabecera = {"BackgroundNormal": p.fondo_alt, "BackgroundAlternate": p.fondo, **comunes}
    return {
        "Colors:Window": {
            "BackgroundNormal": p.fondo,
            "BackgroundAlternate": p.fondo_alt,
            **comunes,
        },
        "Colors:View": {
            "BackgroundNormal": p.superficie,
            "BackgroundAlternate": p.fondo,
            **comunes,
        },
        "Colors:Button": {
            "BackgroundNormal": p.boton,
            "BackgroundAlternate": p.fondo_alt,
            **comunes,
        },
        "Colors:Header": cabecera,
        "Colors:Header][Inactive": cabecera,
        "Colors:Tooltip": {
            "BackgroundNormal": p.fondo,
            "BackgroundAlternate": p.fondo_alt,
            **comunes,
        },
        "Colors:Complementary": {"DecorationFocus": p.acento, "DecorationHover": p.acento},
        "Colors:Selection": {
            "BackgroundNormal": p.acento,
            "BackgroundAlternate": _oscurecer(p.acento, 0.08),
            "ForegroundNormal": p.texto_acento,
            "ForegroundActive": p.texto_acento,
            "ForegroundInactive": _mezclar(p.texto_acento, p.acento, 0.35),
            "DecorationFocus": p.acento,
            "DecorationHover": p.acento,
        },
        "WM": {
            "activeBackground": p.fondo_alt,
            "activeForeground": p.texto,
            "inactiveBackground": p.fondo,
            "inactiveForeground": p.texto_inactivo,
            "activeBlend": p.texto,
            "inactiveBlend": p.texto_inactivo,
        },
    }


def generar_colors(base: str, paleta: Paleta, nombre: str) -> str:
    """Reescribe `base` (texto de un .colors) con los colores de la paleta y el nombre dado."""
    cambios = claves_kde(paleta)
    salida: list[str] = []
    grupo = ""
    pendientes: dict[str, dict[str, Rgb]] = {g: dict(c) for g, c in cambios.items()}

    def volcar(g: str) -> None:
        for clave, color in pendientes.get(g, {}).items():
            salida.append(f"{clave}={color.kde}")
        pendientes.pop(g, None)

    for linea in base.splitlines():
        limpia = linea.strip()
        if limpia.startswith("[") and limpia.endswith("]"):
            volcar(grupo)
            grupo = limpia[1:-1]
            salida.append(linea)
            continue
        clave, igual, _ = limpia.partition("=")
        if igual and grupo in pendientes and clave in pendientes[grupo]:
            salida.append(f"{clave}={pendientes[grupo].pop(clave).kde}")
        elif igual and grupo == "General" and clave in ("Name", "ColorScheme"):
            salida.append(f"{clave}={nombre}")
        else:
            salida.append(linea)
    volcar(grupo)
    for g in list(pendientes):
        salida.append(f"[{g}]")
        volcar(g)
    return "\n".join(salida) + "\n"


def generar_konsole(paleta: Paleta, nombre: str) -> str:
    p = paleta
    # Colores ANSI: se toman los de Breeze y se tiñen un poco con el acento.
    ansi = [
        Rgb(35, 38, 39),
        Rgb(237, 21, 21),
        Rgb(17, 209, 22),
        Rgb(246, 116, 0),
        Rgb(29, 153, 243),
        Rgb(155, 89, 182),
        Rgb(26, 188, 156),
        Rgb(252, 252, 252),
    ]
    lineas = [
        "[General]",
        f"Description={nombre}",
        "Opacity=1",
        "Wallpaper=",
        "",
        f"[Background]\nColor={p.superficie.kde}",
        f"[BackgroundIntense]\nColor={p.fondo_alt.kde}",
        f"[Foreground]\nColor={p.texto.kde}",
        f"[ForegroundIntense]\nColor={p.texto.kde}",
    ]
    for i, color in enumerate(ansi):
        tenido = _mezclar(color, p.acento, 0.12)
        lineas.append(f"[Color{i}]\nColor={tenido.kde}")
        lineas.append(f"[Color{i}Intense]\nColor={_mezclar(tenido, Rgb(255, 255, 255), 0.2).kde}")
        lineas.append(f"[Color{i}Faint]\nColor={_mezclar(tenido, p.superficie, 0.4).kde}")
    return "\n".join(lineas) + "\n"
