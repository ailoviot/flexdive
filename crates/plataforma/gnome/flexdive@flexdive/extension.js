// Lo que Wayland no deja hacer desde fuera del escritorio: ver y traer ventanas, usar el ratón y el teclado, mirar la
// pantalla y tomar un atajo. Solo contesta a los programas de las carpetas que dice el archivo `permitidos`, y con la
// sesión bloqueada GNOME la apaga.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const NOMBRE = 'org.flexdive.Escritorio';
const RUTA = '/org/flexdive/Escritorio';
// La misma que `VERSION` en gnome.rs.
const VERSION = 1;

// Una ventana: id, título, clase, programa (.desktop), proceso, marco, interior y estados.
const INTERFAZ = `<node><interface name="${NOMBRE}">
  <method name="Version"><arg type="u" direction="out"/></method>
  <method name="Ventanas"><arg type="a(tsssu(iiii)(iiii)u)" direction="out"/></method>
  <method name="Traer"><arg type="t" direction="in"/><arg type="b" direction="out"/></method>
  <method name="Cerrar"><arg type="t" direction="in"/><arg type="b" direction="out"/></method>
  <method name="Puntero"><arg type="(ii)" direction="out"/></method>
  <method name="Mover"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Boton"><arg type="u" direction="in"/><arg type="b" direction="in"/></method>
  <method name="Rueda"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
  <method name="Tecla"><arg type="u" direction="in"/><arg type="b" direction="in"/></method>
  <method name="Escribir"><arg type="s" direction="in"/></method>
  <method name="Pantalla"><arg type="(iiii)" direction="out"/><arg type="ay" direction="out"/></method>
  <method name="Marco"><arg type="(iiii)" direction="out"/></method>
  <method name="Atajo"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
  <method name="Zona"><arg type="(iiii)" direction="in"/></method>
  <signal name="AtajoPulsado"/>
  <signal name="EnZona"><arg type="b"/></signal>
  <signal name="EscPulsado"/>
</interface></node>`;

const ACTIVA = 1, MINIMIZADA = 2, DE_USUARIO = 4, PANTALLA_COMPLETA = 8, COLGADA = 16;
const ESC = 0xff1b, CTRL = 0xffe3, SUPER = 0xffeb, V = 0x76;
const CODIGO_ESC = 9;
// Cuánto se sigue atento a tu Esc tras la última acción de las manos.
const ATENTO_A_ESC_MS = 10000;
// Lo que dura una pulsación tuya, y lo que tarda en pasar una nuestra.
const PULSACION_MS = 120, REGRESO_MS = 40;

const {PRESSED, RELEASED} = Clutter.KeyState;
const ahora = () => GLib.get_monotonic_time();
const caja = r => [r.x, r.y, r.x + r.width, r.y + r.height];

class Escritorio {
    constructor(carpeta) {
        this._permitidos = carpeta.get_child('permitidos');
        // Quién llama (su nombre en D-Bus): si está permitido, su atajo y su zona.
        this._clientes = new Map();
        this._esperas = new Set();
        this._abajo = new Set();
        this._esc = 0;
        this._movio = 0;
        this._dejado = null;
        const asiento = Clutter.get_default_backend().get_default_seat();
        this._raton = asiento.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        this._teclado = asiento.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        this._puntero = global.backend.get_cursor_tracker?.() ?? Meta.CursorTracker.get_for_display(global.display);
        this._mueve = this._puntero.connect('position-invalidated', () => this._mirarZonas());
        this._pulsado = global.display.connect('accelerator-activated', (_d, accion) => this._acelerador(accion));

        // Lo que se abre se tiene que ver: GNOME empieza la sesión con «Actividades» encima. Si las abrieron las manos, no se toca.
        this._actividadesNuestras = false;
        this._abierta = global.display.connect('window-created', (_d, w) => {
            if (w.get_window_type() === Meta.WindowType.NORMAL && !w.is_skip_taskbar() && !this._actividadesNuestras)
                Main.overview.hide();
        });
        this._ocultas = Main.overview.connect('hidden', () => {
            this._actividadesNuestras = false;
        });

        this._info = Gio.DBusNodeInfo.new_for_xml(INTERFAZ).interfaces[0];
        this._objeto = Gio.DBusExportedObject.wrapJSObject(this._info, this._puerta());
        this._objeto.export(Gio.DBus.session, RUTA);
        this._nombre = Gio.bus_own_name_on_connection(Gio.DBus.session, NOMBRE, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    destruir() {
        Gio.bus_unown_name(this._nombre);
        this._objeto.unexport();
        for (const quien of [...this._clientes.keys()])
            this._olvidar(quien);
        for (const e of this._esperas)
            GLib.source_remove(e);
        this._esperas.clear();
        this._soltarEsc();
        for (const k of this._abajo)
            this._teclado.notify_keyval(ahora(), k, RELEASED);
        this._puntero.disconnect(this._mueve);
        global.display.disconnect(this._pulsado);
        global.display.disconnect(this._abierta);
        Main.overview.disconnect(this._ocultas);
        this._raton = this._teclado = null;
    }

    // Toda llamada pasa por aquí: primero, quién es.
    _puerta() {
        const puerta = {};
        for (const {name, out_args} of this._info.methods) {
            const tipo = `(${out_args.map(a => a.signature).join('')})`;
            puerta[`${name}Async`] = async (argumentos, llamada) => {
                try {
                    const cliente = await this._cliente(llamada.get_sender());
                    if (!cliente) {
                        llamada.return_dbus_error(`${NOMBRE}.NoPermitido`, 'Solo para flexDive');
                        return;
                    }
                    const r = await this[name](...argumentos, cliente);
                    llamada.return_value(r instanceof GLib.Variant ? r : out_args.length ? new GLib.Variant(tipo, [r]) : null);
                } catch (e) {
                    llamada.return_dbus_error(`${NOMBRE}.Fallo`, `${e}`);
                }
            };
        }
        return puerta;
    }

    async _cliente(quien) {
        const ya = this._clientes.get(quien);
        if (ya)
            return ya;
        const pid = await new Promise((si, no) => {
            Gio.DBus.session.call('org.freedesktop.DBus', '/', 'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
                new GLib.Variant('(s)', [quien]), null, Gio.DBusCallFlags.NONE, 1000, null, (c, r) => {
                    try {
                        si(c.call_finish(r).deepUnpack()[0]);
                    } catch (e) {
                        no(e);
                    }
                });
        });
        const programa = GLib.file_read_link(`/proc/${pid}/exe`);
        const [, bytes] = this._permitidos.load_contents(null);
        const carpetas = new TextDecoder().decode(bytes).split('\n').filter(c => c.startsWith('/'));
        if (!carpetas.some(c => programa.startsWith(`${c}/`)))
            return null;
        const otra = this._clientes.get(quien);
        if (otra)
            return otra;
        const c = {quien, atajo: 0, zona: null, dentro: false};
        // Si se cierra de golpe, su atajo queda libre.
        c.vigia = Gio.bus_watch_name_on_connection(Gio.DBus.session, quien, Gio.BusNameWatcherFlags.NONE, null, () => this._olvidar(quien));
        this._clientes.set(quien, c);
        return c;
    }

    _olvidar(quien) {
        const c = this._clientes.get(quien);
        if (!c)
            return;
        this._clientes.delete(quien);
        Gio.bus_unwatch_name(c.vigia);
        this._soltarAtajo(c);
        this.Zona([0, 0, 0, 0], c);
    }

    _avisar(quien, senal, datos = null) {
        Gio.DBus.session.emit_signal(quien, RUTA, NOMBRE, senal, datos);
    }

    _tras(ms, f) {
        const e = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
            this._esperas.delete(e);
            f();
            return GLib.SOURCE_REMOVE;
        });
        this._esperas.add(e);
        return e;
    }

    _pausa(ms) {
        return new Promise(si => this._tras(ms, si));
    }

    Version() {
        return VERSION;
    }

    // ── ventanas ──

    _ventana(id) {
        return global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() === id);
    }

    // De delante a atrás.
    Ventanas() {
        const programas = Shell.WindowTracker.get_default();
        const activa = global.display.focus_window;
        const {NORMAL, DIALOG, MODAL_DIALOG, UTILITY} = Meta.WindowType;
        const tipos = [NORMAL, DIALOG, MODAL_DIALOG, UTILITY];
        const todas = global.get_window_actors().map(a => a.meta_window).filter(w => tipos.includes(w.get_window_type())).reverse();
        return todas.map(w => {
            const deUsuario = !w.is_skip_taskbar() && !w.get_transient_for() && !!w.get_title()?.trim();
            const estados = [[w === activa, ACTIVA], [w.minimized, MINIMIZADA], [deUsuario, DE_USUARIO],
                [w.is_fullscreen(), PANTALLA_COMPLETA], [w.is_alive === false, COLGADA]];
            return [w.get_id(), w.get_title() ?? '', w.get_wm_class() ?? '', programas.get_window_app(w)?.get_id() ?? '',
                Math.max(w.get_pid(), 0), caja(w.get_frame_rect()), caja(w.get_buffer_rect()),
                estados.reduce((e, [si, bit]) => si ? e | bit : e, 0)];
        });
    }

    Traer(id) {
        const w = this._ventana(id);
        if (w)
            Main.activateWindow(w);
        return !!w;
    }

    Cerrar(id) {
        const w = this._ventana(id);
        w?.delete(global.get_current_time());
        return !!w;
    }

    // ── ratón y teclado ──

    Puntero() {
        const [x, y] = global.get_pointer();
        return [Math.round(x), Math.round(y)];
    }

    Mover(x, y) {
        this._atentoAEsc();
        this._movio = ahora();
        this._dejado = [x, y];
        for (const c of this._clientes.values())
            this._enZona(c, false);
        this._raton.notify_absolute_motion(ahora(), x, y);
    }

    Boton(cual, abajo) {
        this._raton.notify_button(ahora(), cual, abajo ? Clutter.ButtonState.PRESSED : Clutter.ButtonState.RELEASED);
    }

    Rueda(dx, dy) {
        const {LEFT, RIGHT, UP, DOWN} = Clutter.ScrollDirection;
        const girar = (pasos, mas, menos) => {
            for (let i = 0; i < Math.min(Math.abs(pasos), 100); i++)
                this._raton.notify_discrete_scroll(ahora(), pasos > 0 ? mas : menos, Clutter.ScrollSource.WHEEL);
        };
        girar(dy, DOWN, UP);
        girar(dx, RIGHT, LEFT);
    }

    Tecla(simbolo, abajo) {
        this._atentoAEsc();
        // El nuestro no es el tuyo: que pase de largo.
        if (simbolo === ESC)
            this._soltarEsc();
        if (simbolo === SUPER && !Main.overview.visible)
            this._actividadesNuestras = true;
        this._teclado.notify_keyval(ahora(), simbolo, abajo ? PRESSED : RELEASED);
        abajo ? this._abajo.add(simbolo) : this._abajo.delete(simbolo);
        if (simbolo === ESC && !abajo)
            this._tras(REGRESO_MS, () => this._atentoAEsc());
    }

    // Tal cual, en cualquier idioma: como lo haría un método de entrada. Donde no se deja (programas de X11), pegando.
    async Escribir(texto) {
        this._atentoAEsc();
        if (Main.inputMethod.currentFocus) {
            Main.inputMethod.commit(texto);
            return;
        }
        const papeles = St.Clipboard.get_default(), cual = St.ClipboardType.CLIPBOARD;
        const hay = papeles.get_mimetypes(cual);
        const tipo = ['text/plain;charset=utf-8', 'UTF8_STRING', 'image/png'].find(t => hay.includes(t)) ?? hay[0];
        // Se copia dentro del aviso: al salir de él, GNOME libera esos datos, y usarlos después lo deja colgado.
        const copia = b => b?.get_size() ? new GLib.Bytes(b.toArray()) : null;
        const antes = tipo ? await new Promise(si => papeles.get_content(cual, tipo, (_p, b) => si(copia(b)))) : null;
        papeles.set_text(cual, texto);
        for (const [k, e] of [[CTRL, PRESSED], [V, PRESSED], [V, RELEASED], [CTRL, RELEASED]])
            this._teclado.notify_keyval(ahora(), k, e);
        await this._pausa(250);
        if (antes)
            papeles.set_content(cual, tipo, antes);
    }

    // ── tu Esc: solo se toma mientras las manos trabajan, y llega igual al programa ──

    _atentoAEsc() {
        if (!this._esc) {
            const accion = global.display.grab_accelerator('Escape', Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
            if (accion === Meta.KeyBindingAction.NONE)
                return;
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(accion), Shell.ActionMode.ALL);
            this._esc = accion;
        }
        this._quitarEspera('_finEsc');
        this._finEsc = this._tras(ATENTO_A_ESC_MS, () => {
            this._finEsc = 0;
            this._soltarEsc();
        });
    }

    _quitarEspera(cual) {
        if (this[cual] && this._esperas.delete(this[cual]))
            GLib.source_remove(this[cual]);
        this[cual] = 0;
    }

    _soltarEsc() {
        if (this._esc)
            global.display.ungrab_accelerator(this._esc);
        this._esc = 0;
    }

    // Con tu tecla aún abajo, otra pulsación de un teclado se perdería. En un campo de texto va enseguida, como la de un
    // método de entrada; en lo demás (un menú), cuando ya la soltaste. Entretanto se sigue atento al segundo.
    _devolverEsc() {
        const otraVez = () => this._tras(REGRESO_MS, () => this._atentoAEsc());
        if (Main.inputMethod.currentFocus) {
            this._soltarEsc();
            for (const abajo of [true, false])
                Main.inputMethod.forward_key(ESC, CODIGO_ESC, 0, ahora() / 1000, abajo);
            otraVez();
            return;
        }
        this._quitarEspera('_escPendiente');
        this._escPendiente = this._tras(PULSACION_MS, () => {
            this._escPendiente = 0;
            this._soltarEsc();
            this._teclado.notify_keyval(ahora(), ESC, PRESSED);
            this._teclado.notify_keyval(ahora(), ESC, RELEASED);
            otraVez();
        });
    }

    _acelerador(accion) {
        if (accion === this._esc && accion) {
            for (const c of this._clientes.values())
                this._avisar(c.quien, 'EscPulsado');
            this._devolverEsc();
            return;
        }
        for (const c of this._clientes.values()) {
            if (!c.atajo || c.atajo !== accion)
                continue;
            // «Actividades» se queda con el teclado: así comienza la sesión.
            Main.overview.hide();
            this._avisar(c.quien, 'AtajoPulsado');
        }
    }

    // ── pantalla principal ──

    Marco() {
        const {x, y, width, height} = Main.layoutManager.primaryMonitor;
        return [x, y, width, height];
    }

    async Pantalla() {
        const marco = this.Marco();
        const png = Gio.MemoryOutputStream.new_resizable();
        await new Promise((si, no) => {
            new Shell.Screenshot().screenshot_area(...marco, png, (s, r) => {
                try {
                    si(s.screenshot_area_finish(r));
                } catch (e) {
                    no(e);
                }
            });
        });
        png.close(null);
        const bytes = GLib.Variant.new_from_bytes(new GLib.VariantType('ay'), png.steal_as_bytes(), true);
        return GLib.Variant.new_tuple([new GLib.Variant('(iiii)', marco), bytes]);
    }

    // ── lo de la cápsula: su atajo y tu ratón encima ──

    _soltarAtajo(c) {
        if (c.atajo)
            global.display.ungrab_accelerator(c.atajo);
        c.atajo = 0;
    }

    // Vacío: solo suelta el que tenía.
    Atajo(cual, c) {
        this._soltarAtajo(c);
        if (!cual)
            return true;
        const accion = global.display.grab_accelerator(cual, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
        if (accion === Meta.KeyBindingAction.NONE)
            return false;
        Main.wm.allowKeybinding(Meta.external_binding_name_for_action(accion), Shell.ActionMode.ALL);
        c.atajo = accion;
        return true;
    }

    // Avisa cuando tu ratón entra o sale de ese sitio. Vacía: deja de mirar.
    Zona(zona, c) {
        const [x0, y0, x1, y1] = zona;
        const antes = !!c.zona;
        c.zona = x1 > x0 && y1 > y0 ? zona : null;
        if (!c.zona)
            c.dentro = false;
        if (antes !== !!c.zona)
            c.zona ? this._puntero.track_position() : this._puntero.untrack_position();
        this._mirarZonas();
    }

    _mirarZonas() {
        // Lo están moviendo las manos, o sigue donde ellas lo dejaron: no eres tú.
        const [x, y] = this.Puntero();
        if (ahora() - this._movio < 150000 || this._dejado && x === this._dejado[0] && y === this._dejado[1])
            return;
        this._dejado = null;
        for (const c of this._clientes.values()) {
            if (c.zona)
                this._enZona(c, x >= c.zona[0] && y >= c.zona[1] && x < c.zona[2] && y < c.zona[3]);
        }
    }

    _enZona(c, si) {
        if (c.dentro === si)
            return;
        c.dentro = si;
        this._avisar(c.quien, 'EnZona', new GLib.Variant('(b)', [si]));
    }
}

export default class flexDive extends Extension {
    enable() {
        this._escritorio = new Escritorio(this.dir);
    }

    disable() {
        this._escritorio.destruir();
        this._escritorio = null;
    }
}
