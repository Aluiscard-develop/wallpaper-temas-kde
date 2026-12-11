// Se carga en la página de un fondo web (lo inyecta Web.qml): convierte lo que le cuenta el fondo
// sobre el ratón en los eventos que la página espera.
(function () {
    "use strict";
    if (window !== window.top || window.__walluxRaton)
        return;

    let encima = null;      // elemento bajo el ratón
    let apretado = null;    // elemento donde se apretó
    let captura = null;     // el que pidió quedarse con el ratón (setPointerCapture)
    let antes = [0, 0];
    let ultimoClic = { t: 0, en: null };

    // Con un ratón que el navegador no conoce estas funciones fallan: aquí se atienden a mano.
    const P = Element.prototype;
    P.setPointerCapture = function () { captura = this; };
    P.releasePointerCapture = function () { if (captura === this) captura = null; };
    P.hasPointerCapture = function () { return captura === this; };

    // El elemento más interno en ese punto, entrando en marcos propios y en shadow DOM.
    function buscar(x, y) {
        let doc = document;
        let el = doc.elementFromPoint(x, y);
        for (;;) {
            let dentro = null;
            if (el && el.tagName === "IFRAME") {
                let otro = null;
                try { otro = el.contentDocument; } catch (_) { /* de otro sitio */ }
                if (!otro)
                    break;
                const r = el.getBoundingClientRect();
                x -= r.left + el.clientLeft;
                y -= r.top + el.clientTop;
                dentro = otro.elementFromPoint(x, y);
            } else if (el && el.shadowRoot) {
                dentro = el.shadowRoot.elementFromPoint(x, y);
            }
            if (!dentro || dentro === el)
                break;
            el = dentro;
        }
        return { el: el || document.documentElement, x: x, y: y };
    }

    function emitir(el, tipo, p, extra) {
        const win = el.ownerDocument.defaultView || window;
        const puntero = tipo.startsWith("pointer");
        const clase = tipo === "wheel" ? win.WheelEvent
            : puntero || tipo === "click" ? win.PointerEvent : win.MouseEvent;
        const borde = /(enter|leave)$/.test(tipo);
        return el.dispatchEvent(new clase(tipo, Object.assign({
            bubbles: !borde, cancelable: !borde, composed: true, view: win, detail: 0,
            clientX: p.x, clientY: p.y, screenX: antes[0], screenY: antes[1],
            movementX: p.mx || 0, movementY: p.my || 0,
            button: puntero && /move|over|out|enter|leave/.test(tipo) ? -1 : 0,
            buttons: apretado ? 1 : 0,
            pointerId: 1, pointerType: "mouse", isPrimary: true, width: 1, height: 1,
            pressure: apretado ? 0.5 : 0
        }, extra || {})));
    }

    function doble(el, tipo, p, extra) {
        emitir(el, "pointer" + tipo, p, extra);
        emitir(el, "mouse" + tipo, p, extra);
    }

    function cambiar(nuevo, p) {
        if (nuevo === encima)
            return;
        const viejo = encima;
        encima = nuevo;
        if (viejo && viejo.isConnected) {
            doble(viejo, "out", p, { relatedTarget: nuevo });
            for (let e = viejo; e && !(nuevo && e.contains(nuevo)); e = e.parentElement)
                doble(e, "leave", p, { relatedTarget: nuevo });
        }
        if (nuevo) {
            doble(nuevo, "over", p, { relatedTarget: viejo });
            const entran = [];
            for (let e = nuevo; e && !(viejo && e.contains(viejo)); e = e.parentElement)
                entran.unshift(e);
            entran.forEach(e => doble(e, "enter", p, { relatedTarget: viejo }));
        }
    }

    // Las barras deslizantes no se mueven con eventos: se les pone el valor.
    function deslizar(el, p, fin) {
        if (!el || el.tagName !== "INPUT" || el.type !== "range" || el.disabled)
            return;
        const r = el.getBoundingClientRect();
        const min = Number(el.min || 0), max = Number(el.max || 100);
        const parte = Math.min(1, Math.max(0, (p.x - r.left) / (r.width || 1)));
        const proto = el.ownerDocument.defaultView.HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value").set.call(el, min + parte * (max - min));
        el.dispatchEvent(new Event(fin ? "change" : "input", { bubbles: true }));
    }

    // Donde lee la rueda una página que se desplaza sin escucharla.
    function desplazar(el, dx, dy) {
        for (let e = el; e; e = e.parentElement) {
            const s = getComputedStyle(e);
            const vertical = dy && e.scrollHeight > e.clientHeight && /auto|scroll/.test(s.overflowY);
            const horizontal = dx && e.scrollWidth > e.clientWidth && /auto|scroll/.test(s.overflowX);
            if (vertical || horizontal) {
                e.scrollBy(dx, dy);
                return;
            }
        }
        window.scrollBy(dx, dy);
    }

    function raton(tipo, x, y, dx, dy) {
        const p = buscar(x, y);
        const bajo = p.el;
        p.mx = x - antes[0];
        p.my = y - antes[1];
        antes = [x, y];
        const el = captura && captura.isConnected ? captura : bajo;
        switch (tipo) {
        case "mover":
            cambiar(el, p);
            doble(el, "move", p);
            deslizar(apretado, p, false);
            break;
        case "salir":
            cambiar(null, p);
            break;
        case "apretar":
            cambiar(el, p);
            apretado = el;
            doble(el, "down", p, { detail: 1 });
            if (el.focus && el.matches("input,textarea,button,a,[tabindex]"))
                el.focus({ preventScroll: true });
            deslizar(apretado, p, false);
            break;
        case "soltar": {
            const origen = apretado;
            apretado = null;
            doble(el, "up", p, { detail: 1 });
            captura = null;
            deslizar(origen, p, true);
            // El clic es del elemento que contiene tanto donde se apretó como donde se soltó.
            let comun = origen;
            while (comun && !comun.contains(bajo))
                comun = comun.parentElement;
            if (!comun)
                break;
            emitir(comun, "click", p, { detail: 1 });
            const ahora = Date.now();
            if (ultimoClic.en === comun && ahora - ultimoClic.t < 400) {
                emitir(comun, "dblclick", p, { detail: 2 });
                ultimoClic = { t: 0, en: null };
            } else {
                ultimoClic = { t: ahora, en: comun };
            }
            break;
        }
        case "rueda":
            if (emitir(el, "wheel", p, { deltaX: dx, deltaY: dy, deltaMode: 0 }))
                desplazar(el, dx, dy);
            break;
        }
    }

    Object.defineProperty(window, "__walluxRaton", { value: raton });
})();
