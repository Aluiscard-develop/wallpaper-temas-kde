// Se carga en la página de un fondo web (lo inyecta Web.qml): las funciones de Wallpaper Engine
// para oír el audio del equipo y saber qué música suena.
//  - Audio: wallux-render manda el espectro por un servidor local (crates/wallux-render/src/oyentes.rs);
//    dónde está se lee de wallux-audio.json, en la carpeta que Web.qml deja en __walluxRuntime.
//  - Música: Web.qml la saca de MPRIS (lo que muestra Plasma) y la pasa con __walluxMedio.
//  - Propiedades: al cargar, la página recibe en wallpaperPropertyListener.applyUserProperties los
//    valores de su project.json (los que trae por defecto), y applyGeneralProperties con los FPS.
//    Pausa: setPaused, desde Web.qml con __walluxPausa.
(function () {
    "use strict";
    if (window !== window.top || window.__walluxMedio)
        return;

    // ----- Audio -----
    const oyentes = [];
    let fuente = null;

    function conectar() {
        if (fuente || !oyentes.length || !window.__walluxRuntime)
            return;
        const xhr = new XMLHttpRequest();
        xhr.open("GET", window.__walluxRuntime + "/wallux-audio.json");
        xhr.onload = () => {
            let d = null;
            try { d = JSON.parse(xhr.responseText); } catch (_) { /* aún no está */ }
            if (!d)
                return reintentar();
            fuente = new EventSource("http://127.0.0.1:" + d.puerto + "/espectro?clave=" + d.clave);
            fuente.onmessage = m => {
                const v = JSON.parse(m.data);
                for (const f of oyentes) {
                    try { f(v); } catch (e) { console.error(e); }
                }
            };
            // wallux-render reiniciado: otro puerto y otra clave.
            fuente.onerror = () => {
                fuente.close();
                fuente = null;
                reintentar();
            };
        };
        xhr.onerror = reintentar;
        xhr.send();
    }

    function reintentar() {
        setTimeout(conectar, 5000);
    }

    window.wallpaperRegisterAudioListener = function (f) {
        if (typeof f === "function") {
            oyentes.push(f);
            conectar();
        }
    };

    // ----- Música -----
    window.wallpaperMediaIntegration = window.wallpaperMediaIntegration || {
        PLAYBACK_STOPPED: 0, PLAYBACK_PLAYING: 1, PLAYBACK_PAUSED: 2
    };
    const medio = { status: [], properties: [], playback: [], thumbnail: [], timeline: [] };
    const ultimo = {};

    function avisar(tipo, datos) {
        ultimo[tipo] = datos;
        for (const f of medio[tipo]) {
            try { f(datos); } catch (e) { console.error(e); }
        }
    }

    const registrar = tipo => function (f) {
        if (typeof f !== "function")
            return;
        medio[tipo].push(f);
        if (tipo in ultimo)
            f(ultimo[tipo]);
    };
    window.wallpaperRegisterMediaStatusListener = registrar("status");
    window.wallpaperRegisterMediaPropertiesListener = registrar("properties");
    window.wallpaperRegisterMediaPlaybackListener = registrar("playback");
    window.wallpaperRegisterMediaThumbnailListener = registrar("thumbnail");
    window.wallpaperRegisterMediaTimelineListener = registrar("timeline");

    const hex = c => "#" + c.map(v => Math.round(Math.max(0, Math.min(255, v)))
        .toString(16).padStart(2, "0")).join("");

    // La carátula como imagen y sus colores, como los da Wallpaper Engine.
    function caratula(url) {
        if (!url) {
            avisar("thumbnail", { thumbnail: "", primaryColor: "#000000", secondaryColor: "#000000",
                tertiaryColor: "#000000", textColor: "#ffffff", highContrastColor: "#ffffff" });
            return;
        }
        const img = new Image();
        img.crossOrigin = "anonymous";
        img.onload = () => {
            let datos = url, color = [40, 40, 40];
            try {
                const c = document.createElement("canvas");
                c.width = c.height = 256;
                const g = c.getContext("2d");
                g.drawImage(img, 0, 0, 256, 256);
                datos = c.toDataURL("image/png");
                const p = g.getImageData(0, 0, 256, 256).data;
                const suma = [0, 0, 0];
                for (let i = 0; i < p.length; i += 16)
                    for (let k = 0; k < 3; k++)
                        suma[k] += p[i + k];
                color = suma.map(v => v / (p.length / 16));
            } catch (_) { /* carátula de otro sitio: se pasa la dirección tal cual */ }
            const luz = (0.299 * color[0] + 0.587 * color[1] + 0.114 * color[2]) / 255;
            avisar("thumbnail", {
                thumbnail: datos,
                primaryColor: hex(color),
                secondaryColor: hex(color.map(v => v * 0.6)),
                tertiaryColor: hex(color.map(v => v + (255 - v) * 0.4)),
                textColor: luz > 0.6 ? "#000000" : "#ffffff",
                highContrastColor: luz > 0.5 ? "#000000" : "#ffffff"
            });
        };
        img.onerror = () => caratula("");
        img.src = url;
    }

    // ----- Propiedades y pausa -----
    function oyente(nombre, datos) {
        const l = window.wallpaperPropertyListener;
        if (l && typeof l[nombre] === "function") {
            try { l[nombre](datos); } catch (e) { console.error(e); }
        }
    }

    // Como Wallpaper Engine: { clave: { type, value } }; los colores, «r g b» de 0 a 1.
    function propias(proyecto) {
        const fuera = {};
        const lista = (proyecto.general && proyecto.general.properties) || {};
        for (const clave in lista) {
            const p = lista[clave];
            if (p && "value" in p)
                fuera[clave] = { type: p.type, value: p.value };
        }
        return fuera;
    }

    let general = { fps: 30 };
    window.addEventListener("load", () => {
        const xhr = new XMLHttpRequest();
        xhr.open("GET", new URL("project.json", location.href).href);
        xhr.onload = () => {
            let proyecto = null;
            try { proyecto = JSON.parse(xhr.responseText); } catch (_) { /* sin project.json */ }
            if (proyecto)
                oyente("applyUserProperties", propias(proyecto));
            oyente("applyGeneralProperties", general);
        };
        xhr.onerror = () => oyente("applyGeneralProperties", general);
        xhr.send();
    });

    Object.defineProperty(window, "__walluxGeneral", {
        value: function (datos) {
            general = Object.assign(general, datos);
            if (document.readyState === "complete")
                oyente("applyGeneralProperties", general);
        }
    });
    Object.defineProperty(window, "__walluxPausa", {
        value: function (si) { oyente("setPaused", !!si); }
    });

    Object.defineProperty(window, "__walluxMedio", {
        value: function (tipo, datos) {
            if (tipo === "caratula")
                caratula(datos);
            else if (tipo in medio)
                avisar(tipo, datos);
        }
    });
})();
