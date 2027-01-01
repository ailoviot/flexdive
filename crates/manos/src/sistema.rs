//! El escritorio: ver, enfocar, abrir, cerrar, hacer clic y escribir. Las reglas están en `dominio.rs` y lo que cambia de un
//! sistema operativo a otro, en `windows/` y `otros/`.
//!
//! Todo trabaja en píxeles reales de la pantalla principal (el proceso es consciente del DPI);
//! la conversión al marco de la captura la hace `dominio::Marco`.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use enigo::{Axis, Button, Coordinate, Direction, Key, Keyboard, Mouse};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use plataforma::procesos::ejecutable;

use crate::dominio::{
    DetectorEsc, Elemento, Huella, Marco, Programa, Tecla, atajo_en_mac, direccion_web, elegir_programa, es_boton_no_guardar,
    grosor_de_raya, grosor_mediano, pincel_demasiado_fino, punto_de_rueda, rayas_con_pincel, rayas_de_relleno, recortar, simplificar,
};
use crate::so::escritorio::CUADRO_US;
use crate::so::{controles, entrada, escritorio, pantalla, programas as inicio};

// ───────────────────────────── arranque y registro ─────────────────────────────

fn reloj() -> &'static Instant {
    static INICIO: OnceLock<Instant> = OnceLock::new();
    INICIO.get_or_init(Instant::now)
}

/// Píxeles reales en todas las llamadas (una pantalla al 125 % mentiría sin esto).
pub fn activar_dpi() {
    reloj();
    escritorio::pixeles_reales();
}

/// ¿Está puesto «Hacer sin preguntar»? Se lee al momento de la configuración, que está junto al registro: vale en cuanto
/// la persona pulsa el interruptor. Si no se puede leer, no.
pub fn sin_preguntar() -> bool {
    std::env::var_os("MANOS_REGISTRO")
        .and_then(|r| std::fs::read_to_string(std::path::Path::new(&r).with_file_name("flexdive.toml")).ok())
        .and_then(|t| nucleo::Config::desde_toml(&t).ok())
        .is_some_and(|c| c.sin_preguntar)
}

/// Deja constancia de cada acción en el archivo de `MANOS_REGISTRO` (si está definido).
pub fn anotar(accion: &str, detalle: &str) {
    let Some(ruta) = std::env::var_os("MANOS_REGISTRO") else { return };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(ruta) {
        // Hora del reloj (no tiempo desde el arranque): la app y las manos son procesos distintos y así sus
        // líneas se comparan directamente (de tu frase a la primera acción).
        let (h, m, s, ms) = escritorio::hora_local();
        // Un registro, una línea: una orden escrita puede traer varias.
        let detalle = detalle.replace(['\r', '\n'], " ");
        let _ = writeln!(f, "{h:02}:{m:02}:{s:02}.{ms:03}  {accion:<14} {detalle}");
    }
}

// ───────────────────────────── freno: Esc dos veces ─────────────────────────────

static FRENADO: AtomicBool = AtomicBool::new(false);
static DETECTOR: Mutex<DetectorEsc> = Mutex::new(DetectorEsc::nuevo());
static AL_FRENAR: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

pub fn frenado() -> bool {
    FRENADO.load(Ordering::SeqCst)
}

/// Frena lo que se esté haciendo en este proceso, como Esc dos veces (la app lo usa al decir «para» durante una receta).
pub fn frenar() {
    if !FRENADO.swap(true, Ordering::SeqCst) {
        anotar("FRENO", "lo pidió flexDive");
    }
}

/// Vuelve a permitir acciones tras un freno (la app lo hace cuando llega una orden nueva).
pub fn rearmar() {
    FRENADO.store(false, Ordering::SeqCst);
}

/// La persona pulsó Esc (lo dice quien vigila el teclado; las que envían las manos no cuentan).
pub(crate) fn esc_pulsado() {
    let ahora = reloj().elapsed().as_millis() as u64;
    let Ok(mut d) = DETECTOR.lock() else { return };
    if d.pulsacion(ahora) && !FRENADO.swap(true, Ordering::SeqCst) {
        anotar("FRENO", "la persona pulsó Esc dos veces");
        if let Some(avisar) = AL_FRENAR.get() {
            avisar();
        }
    }
}

/// Igual que `vigilar_esc`, pero además avisa a quien lo pida (la app detiene al cerebro y la voz).
pub fn vigilar_esc_con(avisar: impl Fn() + Send + Sync + 'static) {
    let _ = AL_FRENAR.set(Box::new(avisar));
    vigilar_esc();
}

/// Escucha el teclado desde otro hilo.
pub fn vigilar_esc() {
    escritorio::vigilar_esc();
}

fn exigir_permiso() -> Result<()> {
    if frenado() {
        bail!("La persona me frenó con Esc dos veces. No hago nada más; avísale y espera una nueva orden.");
    }
    Ok(())
}

// ───────────────────────────── pantalla ─────────────────────────────

/// Marco de la pantalla principal reducida a `lado_max`.
pub fn marco_principal(lado_max: u32) -> Result<Marco> {
    let m = pantalla::principal()?;
    Ok(Marco::para(m.x()?, m.y()?, m.width()?, m.height()?, lado_max))
}

pub(crate) fn monitor_principal() -> Result<xcap::Monitor> {
    let todos = xcap::Monitor::all().context("no pude listar las pantallas")?;
    let mut principal = None;
    for m in todos {
        if m.is_primary().unwrap_or(false) || principal.is_none() {
            let es = m.is_primary().unwrap_or(false);
            principal = Some(m);
            if es {
                break;
            }
        }
    }
    principal.ok_or_else(|| anyhow!("no hay pantallas"))
}

/// Cuándo fue el último clic, tecla, texto o trazo de las manos.
static ULTIMA_ACCION: Mutex<Option<Instant>> = Mutex::new(None);

fn marcar_accion() {
    if let Ok(mut u) = ULTIMA_ACCION.lock() {
        *u = Some(Instant::now());
    }
}

/// La ventana de delante (id y título) justo antes del último `abrir`, y cuándo fue: así `esperar_lo_abierto`
/// sabe cuándo ya se ve lo que se abrió.
static ULTIMA_APERTURA: Mutex<Option<(Instant, Option<(isize, String)>)>> = Mutex::new(None);

/// La ventana de delante: su id y su título (cambia el título cuando el navegador carga otra página).
pub fn delante() -> Option<(isize, String)> {
    ventana_activa().map(|v| (v.id, v.titulo))
}

/// Espera, como mucho `max_ms`, a que la pantalla se quede quieta (dos capturas seguidas iguales).
pub fn esperar_quieta(max_ms: u64) -> Result<()> {
    let fin = Instant::now() + Duration::from_millis(max_ms);
    let m = pantalla::principal()?;
    let mut img = m.capture_image().context("no pude capturar la pantalla")?;
    let mut quietas = 0;
    while Instant::now() < fin {
        exigir_permiso()?;
        thread::sleep(Duration::from_millis(130));
        let otra = m.capture_image().context("no pude capturar la pantalla")?;
        if parecidas(&img, &otra) {
            quietas += 1;
            if quietas >= 2 {
                break;
            }
        } else {
            quietas = 0;
        }
        img = otra;
    }
    Ok(())
}

/// Espera hasta `ms`, pero si hace poco se abrió algo (un programa, una web) vuelve en cuanto su ventana está
/// delante y la pantalla quieta: una espera fija de 3 s tras abrir suele sobrar 2. Devuelve lo que esperó.
pub fn esperar_lo_abierto(ms: u64) -> Result<u64> {
    esperar_lo_abierto_hasta(ms, ms)
}

/// Como `esperar_lo_abierto`, pero si en `sin_cambio_ms` la ventana de delante no cambia (se abrió una página dentro
/// de la misma, como ms-settings:sound con Configuración ya abierta) no espera más a que cambie: solo a que se quede quieta.
pub fn esperar_lo_abierto_hasta(ms: u64, sin_cambio_ms: u64) -> Result<u64> {
    let inicio = Instant::now();
    let apertura = ULTIMA_APERTURA
        .lock()
        .ok()
        .and_then(|mut a| a.take())
        .filter(|(cuando, _)| cuando.elapsed() < Duration::from_secs(4));
    let Some((_, antes)) = apertura else {
        esperar(ms)?;
        return Ok(ms);
    };
    let fin = inicio + Duration::from_millis(ms);
    // Primero, que delante esté otra ventana (o la misma con otro título: la página nueva).
    loop {
        exigir_permiso()?;
        if Instant::now() >= fin {
            return Ok(ms);
        }
        if delante() != antes || inicio.elapsed() >= Duration::from_millis(sin_cambio_ms) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    // Luego, que termine de dibujarse.
    esperar_quieta(fin.saturating_duration_since(Instant::now()).as_millis() as u64)?;
    Ok((inicio.elapsed().as_millis() as u64).min(ms))
}

/// Tras una acción, la pantalla tarda en mostrar su efecto (un diálogo que se abre, un menú, una página).
const MINIMO_TRAS_ACCION_MS: u64 = 450;
/// Y, si sigue cambiando (una animación, algo que carga), se espera a que se quede quieta, como mucho esto.
const MAXIMO_TRAS_ACCION_MS: u64 = 1_000;

/// La pantalla principal tal cual, sin reducir ni codificar: para ver si algo se mueve.
pub fn captura_cruda() -> Result<image::RgbaImage> {
    pantalla::principal()?.capture_image().context("no pude capturar la pantalla")
}

/// ¿El sistema muestra que algo está cargando? El cursor de espera o el de «abriendo un programa», o una ventana
/// activa que no responde.
pub fn ocupado() -> bool {
    escritorio::ocupado()
}

/// Cuánto se espera, como mucho, a que un programa ocupado atienda antes de un clic.
const ATENCION_MS: u64 = 3_000;

/// Espera a que el programa de delante atienda antes de darle más ratón o teclas, como mucho `ms`.
pub fn esperar_atencion(ms: u64) {
    let id = escritorio::activa();
    if id != 0 {
        escritorio::esperar_atencion(id, Duration::from_millis(ms));
    }
}

/// ¿Dos capturas iguales? (salvo detalles: un cursor que parpadea, un reloj). Mira una de cada 8×8 posiciones.
pub fn parecidas(a: &image::RgbaImage, b: &image::RgbaImage) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let (w, h) = a.dimensions();
    let (mut vistas, mut distintas) = (0u32, 0u32);
    for y in (0..h).step_by(8) {
        for x in (0..w).step_by(8) {
            vistas += 1;
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            if (0..3).any(|i| p[i].abs_diff(q[i]) > 24) {
                distintas += 1;
            }
        }
    }
    distintas * 500 <= vistas // ≤ 0,2 %
}

/// Lo que ve la IA justo después de actuar: espera a que la pantalla muestre el efecto y deje de moverse
/// (sin eso, tras «alt+f4» miraba antes de que saliera «¿Quieres guardar?» y tenía que volver a mirar).
/// Sin una acción reciente, captura al instante.
pub fn capturar_en_calma(lado_max: u32) -> Result<(Vec<u8>, Marco)> {
    let m = pantalla::principal()?;
    let hace = ULTIMA_ACCION.lock().ok().and_then(|u| *u).map(|t| t.elapsed());
    let minimo = Duration::from_millis(MINIMO_TRAS_ACCION_MS);
    if let Some(h) = hace.filter(|h| *h < minimo) {
        thread::sleep(minimo - h);
    }
    let mut img = m.capture_image().context("no pude capturar la pantalla")?;
    if hace.is_some_and(|h| h < Duration::from_secs(2)) {
        let limite = Instant::now() + Duration::from_millis(MAXIMO_TRAS_ACCION_MS - MINIMO_TRAS_ACCION_MS);
        loop {
            thread::sleep(Duration::from_millis(130));
            let otra = m.capture_image().context("no pude capturar la pantalla")?;
            let quieta = parecidas(&img, &otra);
            img = otra;
            if quieta || Instant::now() >= limite {
                break;
            }
        }
    }
    codificar(&m, img, lado_max)
}

/// Captura la pantalla principal y la devuelve en JPEG, al tamaño del marco.
pub fn capturar(lado_max: u32) -> Result<(Vec<u8>, Marco)> {
    let m = pantalla::principal()?;
    let img = m.capture_image().context("no pude capturar la pantalla")?;
    codificar(&m, img, lado_max)
}

fn codificar(m: &pantalla::Pantalla, img: image::RgbaImage, lado_max: u32) -> Result<(Vec<u8>, Marco)> {
    let marco = Marco::para(m.x()?, m.y()?, img.width(), img.height(), lado_max);
    let pequena = image::imageops::resize(&img, marco.ancho, marco.alto, FilterType::Triangle);
    let rgb = image::DynamicImage::ImageRgba8(pequena).to_rgb8();
    let mut jpg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpg, 72).encode_image(&rgb)?;
    Ok((jpg, marco))
}

// ───────────────────────────── ventanas ─────────────────────────────

#[derive(Clone, Debug)]
pub struct Ventana {
    pub id: isize,
    pub titulo: String,
    pub programa: String,
    pub minimizada: bool,
    pub activa: bool,
}

/// La ventana de un programa ya abierto: por su identificador, por su ejecutable si ninguno más lo usa, o porque su
/// título acaba en su nombre («Sin título - Paint»). Una pestaña que lo menciona no cuenta.
fn ventana_del_programa(p: &Programa) -> Option<Ventana> {
    let exe = |id: &str| id.rsplit('\\').next().map(str::to_lowercase).filter(|e| e.ends_with(".exe"));
    let mio = exe(&p.id).filter(|e| programas().iter().filter(|o| exe(&o.id).as_ref() == Some(e)).count() == 1);
    let lista = ventanas();
    lista
        .iter()
        .find(|v| escritorio::app_de(v.id).eq_ignore_ascii_case(&p.id) || mio.as_deref().is_some_and(|e| v.programa.eq_ignore_ascii_case(e)))
        .or_else(|| lista.iter().find(|v| titulo_del_programa(&v.titulo, &p.nombre)))
        .cloned()
}

/// La ventana abierta de un programa, por su nombre en el menú Inicio.
pub fn ventana_de(nombre: &str) -> Option<Ventana> {
    let lista = programas();
    ventana_del_programa(elegir_programa(&lista, nombre)?)
}

/// Ancho y alto de una ventana, en píxeles.
pub fn tamano_de(id: isize) -> Option<(i32, i32)> {
    escritorio::bordes(id).map(|(x0, y0, x1, y1)| (x1 - x0, y1 - y0))
}

/// ¿El título es el de una ventana de ese programa? Windows lo pone al final: «documento - Word».
fn titulo_del_programa(titulo: &str, nombre: &str) -> bool {
    let (t, n) = (plano(titulo), plano(nombre));
    !n.is_empty() && (t == n || t.ends_with(&n) && separado(titulo, nombre))
}

/// Delante del nombre hay un guion: «carta - Word» sí, «cómo usar Word» no.
fn separado(titulo: &str, nombre: &str) -> bool {
    let antes: String = titulo.chars().take(titulo.chars().count().saturating_sub(nombre.chars().count())).collect();
    antes.trim_end().ends_with(['-', '–', '—', '|', ':'])
}

/// Lo que se espera a la ventana de algo recién abierto antes de responder que aún se está abriendo.
const ABRIENDOSE: Duration = Duration::from_secs(12);

/// Abre un programa del menú Inicio una sola vez: si ya está abierto lo trae al frente y, si se está abriendo, espera a
/// su ventana. Con `nueva` abre otra pase lo que pase. `None` si Windows no pudo.
fn abrir_uno(p: &Programa, nueva: bool) -> Option<String> {
    let turno = crate::aperturas::turno();
    if !nueva {
        let ya = |v: Ventana| {
            let _ = enfocar(v.id);
            anotar("YA ABIERTO", &format!("{}: lo traigo al frente", p.nombre));
            Some(format!("{} ya estaba abierto: lo puse al frente («{}»)", p.nombre, v.titulo))
        };
        if let Some(v) = ventana_del_programa(p) {
            return ya(v);
        }
        if crate::aperturas::reciente(&p.id, ABRIENDOSE) {
            drop(turno); // Solo falta su ventana: que los demás no esperen por esto.
            let fin = Instant::now() + Duration::from_secs(5);
            while Instant::now() < fin && !frenado() {
                if let Some(v) = ventana_del_programa(p) {
                    return ya(v);
                }
                thread::sleep(Duration::from_millis(100));
            }
            anotar("YA ABIERTO", &format!("{}: aún se está abriendo", p.nombre));
            return Some(format!("{} se está abriendo", p.nombre));
        }
    }
    if !inicio::abrir_del_inicio(&p.id) {
        // Windows a veces lo niega un instante (ocupado con otro programa): un segundo intento antes de buscarlo a mano.
        thread::sleep(Duration::from_millis(300));
        if !inicio::abrir_del_inicio(&p.id) {
            return None;
        }
    }
    crate::aperturas::apuntar(&p.id);
    anotar("ABRIR", &format!("{} ({})", p.nombre, p.id));
    Some(format!("Abierto: {}", p.nombre))
}

/// Las ventanas que una persona reconocería, de delante a atrás.
pub fn ventanas() -> Vec<Ventana> {
    // flexDive no es una de «tus» ventanas: el cerebro no la cuenta ni la toca. La hoja de dibujo sí.
    let suya = ejecutable("flexdive");
    escritorio::ventanas().into_iter().filter(|v| !v.programa.eq_ignore_ascii_case(&suya) || es_la_hoja(v.id)).collect()
}

/// ¿Es la ventana de dibujo de flexDive? (En Windows se dibuja en Paint.)
#[cfg(windows)]
pub fn es_la_hoja(_id: isize) -> bool {
    false
}

#[cfg(not(windows))]
pub fn es_la_hoja(id: isize) -> bool {
    crate::hoja::proceso().is_some_and(|p| escritorio::proceso_de(id) == p)
}

pub fn ventana_activa() -> Option<Ventana> {
    let id = escritorio::activa();
    (id != 0).then(|| escritorio::describir(id))
}

/// Trae una ventana al frente.
pub fn enfocar(id: isize) -> Result<Ventana> {
    exigir_permiso()?;
    escritorio::traer(id);
    thread::sleep(Duration::from_millis(200));
    if escritorio::activa() != id {
        let mut e = teclado()?;
        e.key(Key::Alt, Direction::Press).map_err(|e| anyhow!("{e}"))?;
        escritorio::traer_con_alt_pulsada(id);
        e.key(Key::Alt, Direction::Release).map_err(|e| anyhow!("{e}"))?;
        thread::sleep(Duration::from_millis(200));
    }
    let v = ventana_activa().ok_or_else(|| anyhow!("no hay ventana activa"))?;
    if v.id != id {
        bail!("el sistema no dejó traer la ventana al frente (sigue activa «{}»)", v.titulo);
    }
    anotar("ENFOCAR", &v.titulo);
    Ok(v)
}

/// Una ventana que encaja con un nombre dicho («WhatsApp», «Paint»). `pestana`: solo encaja el título de un
/// navegador, o sea la pestaña que tiene delante (cerrarla es Ctrl+W, no cerrar todo el navegador).
#[derive(Clone, Debug)]
pub struct Coincidencia {
    pub ventana: Ventana,
    pub pestana: bool,
}

const NAVEGADORES: &[&str] = &[
    "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc", "iexplore",
    // Como se llaman en Linux.
    "chromium", "chromium browser", "firefox bin", "firefox esr", "vivaldi bin", "librewolf", "epiphany",
    // Y en Mac.
    "safari", "google chrome", "microsoft edge", "brave browser", "zen", "orion", "duckduckgo",
];

/// ¿Es la ventana de un navegador?
pub fn es_navegador(v: &Ventana) -> bool {
    NAVEGADORES.contains(&plano(v.programa.trim_end_matches(".exe").trim_end_matches(".EXE")).as_str())
}

/// Minúsculas, sin tildes ni signos: para comparar lo dicho con títulos y programas.
pub(crate) fn plano(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        // Acentos sueltos (Chrome escribe «Única» como «U» + «´»; Windows, en sus medios, como «Ú»): fuera.
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Las ventanas de `lista` que se llaman `nombre`: primero por el programa, luego por el título.
pub fn que_encajan(lista: &[Ventana], nombre: &str) -> Vec<Coincidencia> {
    let n = plano(nombre);
    // Un carácter chino, japonés o coreano dice tanto como dos letras («微信», «電卓» valen).
    let cjk = n.chars().any(es_cjk);
    let peso: usize = n.chars().filter(|c| !c.is_whitespace()).map(|c| if es_cjk(c) { 2 } else { 1 }).sum();
    if peso < 3 {
        return Vec::new();
    }
    let junto = n.replace(' ', "");
    let mut programas = Vec::new();
    let mut pestanas = Vec::new();
    for v in lista {
        let exe = plano(v.programa.trim_end_matches(".exe").trim_end_matches(".EXE"));
        let navegador = NAVEGADORES.contains(&exe.as_str());
        if exe.replace(' ', "").contains(&junto) {
            programas.push(Coincidencia { ventana: v.clone(), pestana: false });
        } else if encaja_titulo(&plano(&v.titulo), &n, &junto, cjk) {
            let c = Coincidencia { ventana: v.clone(), pestana: navegador };
            if navegador { pestanas.push(c) } else { programas.push(c) }
        }
    }
    if programas.is_empty() { pestanas } else { programas }
}

/// Chino, japonés o coreano: escritos sin espacios entre palabras.
fn es_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // hiragana y katakana
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF // ideogramas
        | 0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF) // hangul
}

/// El título lo nombra: palabra entera, salvo en chino, japonés o coreano, que no separan palabras.
fn encaja_titulo(titulo: &str, n: &str, junto: &str, cjk: bool) -> bool {
    if cjk {
        titulo.replace(' ', "").contains(junto)
    } else {
        format!(" {titulo} ").contains(&format!(" {n} "))
    }
}

/// Las ventanas abiertas que se llaman así.
pub fn buscar_ventanas(nombre: &str) -> Vec<Coincidencia> {
    que_encajan(&ventanas(), nombre)
}

/// La ventana de navegador cuya pestaña de delante muestra lo que suena (su título lleva el del vídeo o la
/// canción, como da Windows en sus controles de medios). Una pestaña de atrás no se ve: `None`.
pub fn pestana_que_suena(titulo_medio: &str, lista: &[Ventana]) -> Option<Ventana> {
    let t = plano(titulo_medio);
    if t.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return None;
    }
    lista
        .iter()
        .find(|v| {
            let exe = plano(v.programa.trim_end_matches(".exe").trim_end_matches(".EXE"));
            NAVEGADORES.contains(&exe.as_str()) && plano(&v.titulo).contains(&t)
        })
        .cloned()
}

/// La ventana que tienes delante (nunca la de flexDive).
pub fn ventana_de_delante() -> Option<Coincidencia> {
    ventanas().into_iter().find(|v| v.activa).map(|v| {
        let exe = plano(v.programa.trim_end_matches(".exe").trim_end_matches(".EXE"));
        Coincidencia { pestana: NAVEGADORES.contains(&exe.as_str()), ventana: v }
    })
}

/// Le pide a una ventana que se cierre, como la X (si hay algo sin guardar, el programa lo pregunta).
/// Nunca el escritorio ni la barra de tareas: a esas, cerrar es apagar el PC.
pub fn cerrar(id: isize) -> Result<()> {
    exigir_permiso()?;
    if escritorio::es_del_escritorio(id) {
        bail!("esa ventana es el escritorio");
    }
    let titulo = escritorio::describir(id).titulo;
    // «Ciérralo» y al momento «ábrelo otra vez»: sin esto respondía que aún se estaba abriendo.
    let lista = programas();
    crate::aperturas::olvidar(|que| {
        lista.iter().find(|p| p.id.eq_ignore_ascii_case(que)).and_then(ventana_del_programa).is_some_and(|v| v.id == id)
    });
    escritorio::pedir_cierre(id)?;
    anotar("CERRAR", &titulo);
    Ok(())
}

/// Cierra una ventana y, si pregunta por los cambios, pulsa «No guardar» (o «Don't save», «Nicht speichern»…),
/// sin la IA y sin mirar la pantalla: busca el botón en la ventana y en las de su programa.
/// `Ok(false)`: la ventana sigue ahí y no apareció ningún botón conocido (lo resuelve el cerebro).
/// Debe llamarse desde un hilo sin COM de un solo hilo (por ejemplo uno recién creado).
pub fn cerrar_sin_guardar(id: isize) -> Result<bool> {
    let proceso = escritorio::proceso_de(id);
    cerrar(id)?;
    let botones = controles::Botones::nuevo()?;
    let inicio = Instant::now();
    while inicio.elapsed() < Duration::from_millis(4000) {
        thread::sleep(Duration::from_millis(120));
        if !escritorio::existe(id) {
            return Ok(true);
        }
        // El aviso puede estar dentro de la ventana (Paint, Bloc de notas nuevo) o aparte (Word, programas clásicos).
        let aparte = escritorio::del_proceso(proceso).into_iter().filter(|otra| *otra != id);
        let Some(boton) = std::iter::once(id).chain(aparte).find_map(|v| botones.buscar(v, es_boton_no_guardar)) else { continue };
        exigir_permiso()?;
        let nombre = boton.nombre();
        if !boton.pulsar() {
            let (x, y) = boton.centro()?;
            clic(x, y, Boton::Izquierdo, false)?;
        }
        anotar("NO GUARDAR", &nombre);
        marcar_accion();
        let espera = Instant::now();
        while escritorio::existe(id) && espera.elapsed() < Duration::from_millis(2000) {
            thread::sleep(Duration::from_millis(80));
        }
        return Ok(true);
    }
    // Sin aviso: si ya no se ve (se fue a la bandeja), quedó cerrada.
    Ok(!escritorio::existe(id) || !escritorio::se_ve(id))
}

// ───────────────────────────── abrir ─────────────────────────────

/// Abre un programa, un archivo o una web. Si Windows no lo encuentra por nombre,
/// lo busca en el menú Inicio como lo haría una persona.
/// Abre el programa del menú Inicio que se llame así, sin teclear nada (al instante). `None` si no hay ninguno.
pub fn abrir_programa(nombre: &str) -> Result<Option<String>> {
    exigir_permiso()?;
    let lista = programas();
    let Some(p) = elegir_programa(&lista, nombre) else { return Ok(None) };
    if abrir_uno(p, false).is_none() {
        return Ok(None);
    }
    marcar_accion();
    Ok(Some(p.nombre.clone()))
}

/// El navegador de las pruebas y grabaciones (`FLEXDIVE_NAVEGADOR_PRUEBA`: programa y argumentos separados por «|»): así no
/// se tocan ni se ven las pestañas de quien prueba.
fn navegador_de_prueba() -> Option<String> {
    std::env::var("FLEXDIVE_NAVEGADOR_PRUEBA").ok().filter(|s| !s.is_empty())
}

fn lanzar(archivo: &str, argumentos: Option<&str>) -> bool {
    let pagina = ["http://", "https://"].iter().any(|p| archivo.starts_with(p)) || archivo.ends_with(".html");
    match navegador_de_prueba().filter(|_| pagina) {
        Some(n) => {
            let mut partes = n.split('|');
            std::process::Command::new(partes.next().unwrap_or_default()).args(partes).arg(archivo).spawn().is_ok()
        }
        None => inicio::abrir(archivo, argumentos),
    }
}

pub fn abrir(objetivo: &str, argumentos: Option<&str>) -> Result<String> {
    abrir_nueva(objetivo, argumentos, false)
}

/// Como `abrir`; con `nueva`, otra ventana aunque ya haya una.
pub fn abrir_nueva(objetivo: &str, argumentos: Option<&str>, nueva: bool) -> Result<String> {
    exigir_permiso()?;
    if let Ok(mut a) = ULTIMA_APERTURA.lock() {
        *a = Some((Instant::now(), delante()));
    }
    let web = direccion_web(objetivo);
    // Un programa instalado se abre como desde el menú Inicio: vale igual para las apps de la Tienda
    // (Paint, Fotos, Clipchamp), Office o cualquier programa clásico, en cualquier idioma de Windows.
    let es_ruta = objetivo.contains('\\') || objetivo.contains('/') || objetivo.contains(':');
    if web.is_none() && !es_ruta && argumentos.is_none() {
        let lista = programas();
        if let Some(p) = elegir_programa(&lista, objetivo) {
            if let Some(dicho) = abrir_uno(p, nueva) {
                return Ok(dicho);
            }
        }
    }
    let es_web = web.is_some();
    let archivo = web.unwrap_or_else(|| objetivo.trim().to_string());
    let _turno = es_web.then(crate::aperturas::turno);
    // El sitio ya está abierto: se va a la página en su misma pestaña. Otra, solo si la piden.
    if es_web && !nueva && navegador_de_prueba().is_none() {
        match crate::navegador::ir(&archivo, false) {
            Ok(Some(dicho)) => {
                crate::aperturas::apuntar(&archivo);
                marcar_accion();
                return Ok(dicho);
            }
            Ok(None) => {}
            Err(e) => {
                exigir_permiso()?;
                anotar("PESTAÑA", &format!("no pude usar la que hay: {e}"));
            }
        }
    }
    // La misma página, abierta hace un momento por la propia orden: no otra pestaña igual.
    if es_web && !nueva && crate::aperturas::reciente(&archivo, Duration::from_secs(15)) {
        anotar("YA ABIERTO", &archivo);
        return Ok(format!("Ya se acaba de abrir: {archivo}"));
    }
    if lanzar(&archivo, argumentos) {
        if es_web {
            crate::aperturas::apuntar(&archivo);
        }
        anotar("ABRIR", &archivo);
        return Ok(format!("Abierto: {archivo}"));
    }
    if archivo.starts_with("https://") || archivo.starts_with("http://") {
        bail!("el sistema no pudo abrir la dirección {archivo}");
    }
    buscar_en_inicio(objetivo)?;
    anotar("ABRIR-INICIO", objetivo);
    Ok(format!("El sistema no lo encontró por nombre; lo busqué en el menú de programas y pulsé Enter: «{objetivo}»"))
}

/// La página de un botón («Descargarlo», «Conseguir una clave»), en el navegador de siempre. Vuelve al momento: quien llama es
/// el hilo de la ventana, que no puede esperar al navegador. No mira las pestañas ni depende del freno: la pidió la persona.
pub fn abrir_pagina(url: &str) {
    let url = url.to_string();
    plataforma::abrir::ceder_el_frente();
    thread::spawn(move || {
        // Sin lo que va tras «?»: el enlace para entrar en una cuenta lleva datos que no se guardan.
        let sitio = url.split(['?', '#']).next().unwrap_or_default().to_string();
        // Dos toques seguidos al mismo botón son uno.
        if crate::aperturas::reciente(&sitio, Duration::from_secs(2)) {
            return;
        }
        crate::aperturas::apuntar(&sitio);
        anotar("PÁGINA", &if lanzar(&url, None) { sitio } else { format!("el sistema no pudo abrir {sitio}") });
    });
}

/// Los programas del menú Inicio (se leen una vez cada pocos minutos: instalar algo nuevo se nota enseguida).
pub fn programas() -> Vec<Programa> {
    static CACHE: Mutex<Option<(Instant, Vec<Programa>)>> = Mutex::new(None);
    if let Ok(c) = CACHE.lock() {
        if let Some((cuando, lista)) = c.as_ref() {
            if cuando.elapsed() < Duration::from_secs(180) {
                return lista.clone();
            }
        }
    }
    // En un hilo propio: Windows lo pide.
    let lista = thread::spawn(|| inicio::leer().unwrap_or_default()).join().unwrap_or_default();
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), lista.clone()));
    }
    lista
}

fn buscar_en_inicio(nombre: &str) -> Result<()> {
    pulsar(&[Tecla::Win], 1)?;
    let mut e = teclado()?;
    thread::sleep(Duration::from_millis(800));
    exigir_permiso()?;
    e.text(nombre).map_err(|e| anyhow!("{e}"))?;
    thread::sleep(Duration::from_millis(1300));
    exigir_permiso()?;
    e.key(Key::Return, Direction::Click).map_err(|e| anyhow!("{e}"))?;
    Ok(())
}

// ───────────────────────────── leer la interfaz ─────────────────────────────

/// Un control de una ventana, con su centro en píxeles de la pantalla.
pub struct Control {
    pub tipo: String,
    pub nombre: String,
    pub valor: String,
    pub centro: (i32, i32),
}

pub struct Lectura {
    pub titulo: String,
    pub elementos: Vec<Elemento>,
    pub recortados: usize,
    /// La huella de todos sus controles (sin filtro ni tope): si no cambia, la ventana no está cargando.
    pub huella: u64,
}

/// Lee los controles de la ventana activa.
/// Debe llamarse desde un hilo sin COM de un solo hilo (por ejemplo `spawn_blocking`).
pub fn leer_interfaz(marco: &Marco, filtro: Option<&str>, max: usize) -> Result<Lectura> {
    let l = leer_controles(marco, filtro, max, true)?;
    anotar("LEER", &format!("«{}»: {} controles (+{})", l.titulo, l.elementos.len(), l.recortados));
    Ok(l)
}

/// Una lectura rápida para esperar a que aparezca un control: sin la pausa que despierta a Chrome (quien sondea
/// vuelve a leer enseguida, y eso ya lo despierta) y sin anotar cada vuelta. Mismo hilo que `leer_interfaz`.
pub fn sondear_interfaz(marco: &Marco, filtro: Option<&str>, max: usize) -> Result<Lectura> {
    leer_controles(marco, filtro, max, false)
}

fn leer_controles(marco: &Marco, filtro: Option<&str>, max: usize, despertar: bool) -> Result<Lectura> {
    exigir_permiso()?;
    let activa = ventana_activa().ok_or_else(|| anyhow!("no hay ventana activa"))?;
    // Una ventana que no responde (colgada o muy ocupada) deja colgada también la lectura, un minuto o más (Paint,
    // 21-12): se dice ya, para que la IA no espere a ciegas.
    if escritorio::colgada(activa.id) {
        bail!(
            "«{}» no responde (está colgado o muy ocupado): no se puede leer ni usar ahora. Espera unos segundos; si \
             sigue igual, dile a la persona que ese programa no responde",
            activa.titulo
        );
    }
    let todos = controles::leer(activa.id, despertar)?;
    let filtro = filtro.map(|f| f.to_lowercase()).filter(|f| !f.trim().is_empty());
    let mut elementos: Vec<Elemento> = Vec::new();
    let mut recortados = 0usize;
    let mut huella = Huella::nueva(activa.id, &activa.titulo);
    for Control { tipo, nombre, valor, centro } in todos {
        let Some(centro) = marco.a_marco(centro.0, centro.1) else { continue };
        let editable = matches!(tipo.as_str(), "Edit" | "ComboBox" | "Document");
        if nombre.is_empty() && valor.is_empty() && !editable {
            continue;
        }
        huella.sumar(&tipo, &nombre);
        if let Some(f) = &filtro {
            if !nombre.to_lowercase().contains(f) && !valor.to_lowercase().contains(f) {
                continue;
            }
        }
        // Los navegadores repiten el mismo control en varias capas: uno basta.
        if elementos.iter().any(|e| e.nombre == nombre && e.tipo == tipo && e.centro == centro) {
            continue;
        }
        if elementos.len() >= max {
            recortados += 1;
            continue;
        }
        elementos.push(Elemento { numero: elementos.len() as u32 + 1, tipo, nombre, valor, centro });
    }
    Ok(Lectura { titulo: activa.titulo, elementos, recortados, huella: huella.valor() })
}

// ───────────────────────────── ratón y teclado ─────────────────────────────

fn teclado() -> Result<entrada::Entrada> {
    entrada::tomar()
}

#[derive(Clone, Copy, Debug)]
pub enum Boton {
    Izquierdo,
    Derecho,
    Medio,
}

pub fn clic(x: i32, y: i32, boton: Boton, doble: bool) -> Result<()> {
    exigir_permiso()?;
    let mut e = teclado()?;
    e.move_mouse(x, y, Coordinate::Abs).map_err(|e| anyhow!("{e}"))?;
    thread::sleep(Duration::from_millis(70));
    // Aquí y no antes de mover: el programa ya tuvo tiempo de empezar lo que pidió el clic anterior.
    esperar_atencion(ATENCION_MS);
    let b = match boton {
        Boton::Izquierdo => Button::Left,
        Boton::Derecho => Button::Right,
        Boton::Medio => Button::Middle,
    };
    for _ in 0..if doble { 2 } else { 1 } {
        e.button(b, Direction::Click).map_err(|e| anyhow!("{e}"))?;
        thread::sleep(Duration::from_millis(40));
    }
    anotar("CLIC", &format!("{boton:?} en ({x}, {y}){}", if doble { " doble" } else { "" }));
    marcar_accion();
    Ok(())
}

pub fn escribir(texto: &str) -> Result<()> {
    exigir_permiso()?;
    let mut e = teclado()?;
    // Por tramos, para poder frenar a mitad de un texto largo.
    let letras: Vec<char> = texto.chars().collect();
    for tramo in letras.chunks(entrada::TRAMO) {
        exigir_permiso()?;
        entrada::escribir(&mut e, &tramo.iter().collect::<String>()).map_err(|e| anyhow!("{e}"))?;
    }
    anotar("ESCRIBIR", &recortar(texto, 80));
    marcar_accion();
    Ok(())
}

fn tecla_real(t: Tecla) -> Key {
    match t {
        Tecla::Ctrl => Key::Control,
        Tecla::Alt => Key::Alt,
        Tecla::Mayus => Key::Shift,
        Tecla::Win => Key::Meta,
        Tecla::Enter => Key::Return,
        Tecla::Esc => Key::Escape,
        Tecla::Tab => Key::Tab,
        Tecla::Espacio => Key::Space,
        Tecla::Retroceso => Key::Backspace,
        Tecla::Suprimir => Key::Delete,
        Tecla::Arriba => Key::UpArrow,
        Tecla::Abajo => Key::DownArrow,
        Tecla::Izquierda => Key::LeftArrow,
        Tecla::Derecha => Key::RightArrow,
        Tecla::Inicio => Key::Home,
        Tecla::Fin => Key::End,
        Tecla::RePag => Key::PageUp,
        Tecla::AvPag => Key::PageDown,
        Tecla::PlayPausa => Key::MediaPlayPause,
        Tecla::Caracter(c) => Key::Unicode(c),
        Tecla::F(n) => match n {
            1 => Key::F1,
            2 => Key::F2,
            3 => Key::F3,
            4 => Key::F4,
            5 => Key::F5,
            6 => Key::F6,
            7 => Key::F7,
            8 => Key::F8,
            9 => Key::F9,
            10 => Key::F10,
            11 => Key::F11,
            _ => Key::F12,
        },
    }
}

/// Pulsa una combinación: mantiene los modificadores, toca la última tecla y suelta en orden inverso.
pub fn pulsar(combinacion: &[Tecla], veces: u32) -> Result<()> {
    exigir_permiso()?;
    let aqui = if cfg!(target_os = "macos") { atajo_en_mac(combinacion) } else { combinacion.to_vec() };
    let Some((ultima, modificadores)) = aqui.split_last() else { bail!("combinación vacía") };
    let mut e = teclado()?;
    for _ in 0..veces.max(1) {
        exigir_permiso()?;
        for m in modificadores {
            e.key(tecla_real(*m), Direction::Press).map_err(|e| anyhow!("{e}"))?;
        }
        let r = e.key(tecla_real(*ultima), Direction::Click);
        for m in modificadores.iter().rev() {
            let _ = e.key(tecla_real(*m), Direction::Release);
        }
        r.map_err(|e| anyhow!("{e}"))?;
        thread::sleep(Duration::from_millis(60));
    }
    anotar("TECLAS", &format!("{combinacion:?} ×{}", veces.max(1)));
    marcar_accion();
    Ok(())
}

/// Espera corta y exacta: un `sleep` de Windows puede durar 15 ms aunque se pidan 2.
fn pausa_fina(micros: u64) {
    let fin = Instant::now() + Duration::from_micros(micros);
    if micros > 4_000 {
        thread::sleep(Duration::from_micros(micros - 3_000));
    }
    while Instant::now() < fin {
        std::hint::spin_loop();
    }
}

/// Píxeles por paso dentro de un tramo recto (los programas de dibujo unen cada punto con el anterior en línea recta,
/// así que pasos largos dan la misma raya en menos tiempo: una fila de 1500 px de un relleno, ≈ 50 ms).
const PASO_PX: f64 = 48.0;
/// Entre paso y paso de un tramo recto.
const PAUSA_PASO_US: u64 = 1_500;
/// En cada esquina (donde el trazo gira más de ~25°): que el programa la vea antes de seguir, o la cortaría.
/// En las curvas suaves (círculos, trazos a mano) no hace falta: allí cada punto lleva la pausa de un paso.
const PAUSA_VERTICE_US: u64 = 12_000;

/// ¿Gira el trazo en `b` (viniendo de `a` y yendo a `c`) lo bastante para que se note una esquina cortada?
fn es_esquina(a: (i32, i32), b: (i32, i32), c: Option<&(i32, i32)>) -> bool {
    let Some(&c) = c else { return true };
    let (ux, uy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
    let (vx, vy) = ((c.0 - b.0) as f64, (c.1 - b.1) as f64);
    let largo = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
    largo == 0.0 || (ux * vx + uy * vy) / largo < 0.9
}

/// Arrastra con un botón pulsado por una serie de puntos de pantalla (dibujar, mover, seleccionar).
/// `mantener`: teclas sostenidas durante el trazo (Mayús para círculos y cuadrados perfectos).
pub fn arrastrar(puntos: &[(i32, i32)], boton: Boton, mantener: &[Tecla]) -> Result<()> {
    arrastrar_con(puntos, boton, mantener, true)
}

/// Varios trazos seguidos (dibujos con detalle, rellenos): el primero con calma, los demás sin esperas de más.
pub fn arrastrar_varios(trazos: &[Vec<(i32, i32)>], boton: Boton, mantener: &[Tecla]) -> Result<()> {
    for (i, t) in trazos.iter().enumerate() {
        arrastrar_con(t, boton, mantener, i == 0)?;
    }
    Ok(())
}

/// Cómo quedó un relleno: el grosor con que se rayó (medido en pantalla si se pudo) y cuántas rayas hizo.
/// `fino`: no se rellenó porque el pincel medido es fino y la zona grande (solo se pintó la raya de prueba).
/// `sin_efecto`: la raya de prueba no cambió nada en pantalla (no hay un pincel elegido, por ejemplo tras «ctrl+a» en
/// Paint queda la selección): no se rellenó.
pub struct Relleno {
    pub grosor: u32,
    pub medido: bool,
    pub filas: usize,
    pub fino: bool,
    pub sin_efecto: bool,
}

/// Pinta figuras macizas (en píxeles de pantalla) con el pincel y el color ya elegidos. Primero pinta una raya por
/// el medio de la primera figura y mide en la pantalla su grosor real: así las rayas quedan pegadas aunque nadie
/// sepa qué tamaño tiene el pincel (sin eso, un pincel fino dejaba la bandera a rayas y había que repetirla).
/// `grosor_dicho` (si se sabe) solo se usa cuando no se puede medir (por ejemplo, blanco sobre blanco).
pub fn rellenar(figuras: &[Vec<(f64, f64)>], grosor_dicho: Option<f64>) -> Result<Relleno> {
    let primera = figuras.first().ok_or_else(|| anyhow!("no hay figuras"))?;
    let alto = primera.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max)
        - primera.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    // La raya de prueba, corta y en el centro de la figura: aunque el pincel sea grueso, no se sale.
    let prueba = rayas_de_relleno(primera, alto.max(1.0)).into_iter().next().map(|r| {
        let ((x0, y), (x1, _)) = (r[0], r[r.len() - 1]);
        let (c, medio) = ((x0 + x1) / 2, ((x1 - x0).abs() / 5).max(1));
        vec![(c - medio, y), (c + medio, y)]
    });
    let mut medido = None;
    if let Some(raya) = &prueba {
        // Lo que cambió entre antes y después de la raya es la raya (lo pintado debajo no engaña la medida).
        let m = pantalla::principal()?;
        let (ox, oy) = (m.x()?, m.y()?);
        let antes = m.capture_image().context("no pude capturar la pantalla")?;
        arrastrar_con(raya, Boton::Izquierdo, &[], true)?;
        let ((x0, y), (x1, _)) = (raya[0], raya[raya.len() - 1]);
        let xs: Vec<i32> = [1, 2, 3].iter().map(|k| x0 + (x1 - x0) * k / 4).collect();
        // Paint tarda en mostrar un pincel grueso: se mira hasta ver la raya (como mucho medio segundo).
        let limite = Instant::now() + Duration::from_millis(500);
        loop {
            thread::sleep(Duration::from_millis(50));
            let despues = m.capture_image().context("no pude capturar la pantalla")?;
            let cambio = |x: i32, y: i32| {
                let (px, py) = (x - ox, y - oy);
                let dentro = px >= 0 && py >= 0 && (px as u32) < despues.width() && (py as u32) < despues.height();
                (dentro && antes.dimensions() == despues.dimensions()).then(|| {
                    let (a, d) = (antes.get_pixel(px as u32, py as u32).0, despues.get_pixel(px as u32, py as u32).0);
                    if (0..3).any(|i| a[i].abs_diff(d[i]) > 40) { [255, 255, 255] } else { [0, 0, 0] }
                })
            };
            let pintados: Vec<i32> = xs.iter().copied().filter(|x| cambio(*x, y) == Some([255, 255, 255])).collect();
            if pintados.len() >= 2 || Instant::now() >= limite {
                if pintados.is_empty() {
                    anotar("RELLENAR", "no: la raya de prueba no pintó nada");
                    return Ok(Relleno { grosor: 0, medido: false, filas: 0, fino: false, sin_efecto: true });
                }
                let medidas: Vec<Option<u32>> = xs
                    .iter()
                    .map(|x| pintados.contains(x).then(|| grosor_de_raya(&cambio, *x, y, 400)).flatten())
                    .collect();
                medido = grosor_mediano(&medidas).filter(|g| *g >= 1);
                break;
            }
        }
    }
    let grosor = medido.map(f64::from).or(grosor_dicho).unwrap_or(8.0).clamp(1.0, 400.0);
    // Con el grosor medido, las rayas van medio pincel hacia dentro (no se sale de la figura); sin medida, de borde a
    // borde con rayas algo más juntas que el pincel supuesto.
    let trazos: Vec<Vec<(i32, i32)>> = if medido.is_some() {
        figuras.iter().flat_map(|f| rayas_con_pincel(f, grosor)).collect()
    } else {
        figuras.iter().flat_map(|f| rayas_de_relleno(f, (grosor * 0.8).max(1.0))).collect()
    };
    let filas = trazos.iter().map(|t| t.len() / 2).sum();
    if medido.is_some() && pincel_demasiado_fino(grosor, filas) {
        anotar("RELLENAR", &format!("no: pincel de {grosor:.0} px para {filas} rayas"));
        return Ok(Relleno { grosor: grosor.round() as u32, medido: true, filas, fino: true, sin_efecto: false });
    }
    arrastrar_varios(&trazos, Boton::Izquierdo, &[])?;
    anotar("RELLENAR", &format!("{} figuras, {filas} rayas, pincel de {grosor:.0} px{}", figuras.len(),
        if medido.is_some() { " (medido)" } else { "" }));
    Ok(Relleno { grosor: grosor.round() as u32, medido: medido.is_some(), filas, fino: false, sin_efecto: false })
}

fn arrastrar_con(puntos: &[(i32, i32)], boton: Boton, mantener: &[Tecla], primero_de_serie: bool) -> Result<()> {
    // Donde los programas miran el ratón una vez por cuadro, se le enseña cada punto un cuadro entero, y solo los que dan forma.
    let por_cuadros = (CUADRO_US > 0).then(|| simplificar(puntos, 1.0));
    let puntos = por_cuadros.as_deref().unwrap_or(puntos);
    exigir_permiso()?;
    let (Some(&primero), true) = (puntos.first(), puntos.len() >= 2) else { bail!("hacen falta al menos dos puntos") };
    let b = match boton {
        Boton::Izquierdo => Button::Left,
        Boton::Derecho => Button::Right,
        Boton::Medio => Button::Middle,
    };
    let mut e = teclado()?;
    e.move_mouse(primero.0, primero.1, Coordinate::Abs).map_err(|e| anyhow!("{e}"))?;
    pausa_fina(if primero_de_serie { 60_000 } else { 12_000 });
    for t in mantener {
        e.key(tecla_real(*t), Direction::Press).map_err(|e| anyhow!("{e}"))?;
    }
    e.button(b, Direction::Press).map_err(|e| anyhow!("{e}"))?;
    pausa_fina(if primero_de_serie { 30_000 } else { 14_000 });
    // Pasos largos en cada tramo recto, y una pausa en cada esquina para que no se corte.
    let mut r = Ok(());
    let mut previo = primero;
    'trazo: for (k, &(x, y)) in puntos[1..].iter().enumerate() {
        let esquina = es_esquina(previo, (x, y), puntos.get(k + 2));
        let (dx, dy) = (x - previo.0, y - previo.1);
        let pasos = (((dx * dx + dy * dy) as f64).sqrt() / PASO_PX).ceil().max(1.0) as i32;
        for i in 1..=pasos {
            if frenado() {
                r = Err(anyhow!("La persona me frenó con Esc dos veces. No hago nada más; avísale y espera una nueva orden."));
                break 'trazo;
            }
            let (px, py) = (previo.0 + dx * i / pasos, previo.1 + dy * i / pasos);
            if let Err(err) = e.move_mouse(px, py, Coordinate::Abs) {
                r = Err(anyhow!("{err}"));
                break 'trazo;
            }
            pausa_fina(match i == pasos {
                // Un cuadro perdido en una curva no se nota; en una esquina deja un hueco: ahí se le dan dos.
                true if CUADRO_US > 0 => CUADRO_US * if esquina { 2 } else { 1 },
                true if esquina => PAUSA_VERTICE_US,
                _ => PAUSA_PASO_US,
            });
        }
        previo = (x, y);
    }
    pausa_fina(14_000);
    let _ = e.button(b, Direction::Release);
    for t in mantener.iter().rev() {
        let _ = e.key(tecla_real(*t), Direction::Release);
    }
    marcar_accion();
    r?;
    anotar("ARRASTRAR", &format!("{boton:?} por {} puntos de ({}, {}) a ({}, {})", puntos.len(), primero.0, primero.1, previo.0, previo.1));
    Ok(())
}

/// Dónde girar la rueda en una ventana: donde ya está el ratón, si está sobre su contenido, o en su centro.
pub fn punto_en(id: isize) -> Option<(i32, i32)> {
    Some(punto_de_rueda(escritorio::bordes(id)?, escritorio::puntero()))
}

/// Rueda del ratón sobre un punto: positivo baja, negativo sube.
pub fn desplazar(x: i32, y: i32, pasos: i32) -> Result<()> {
    exigir_permiso()?;
    let mut e = teclado()?;
    e.move_mouse(x, y, Coordinate::Abs).map_err(|e| anyhow!("{e}"))?;
    thread::sleep(Duration::from_millis(50));
    e.scroll(pasos, Axis::Vertical).map_err(|e| anyhow!("{e}"))?;
    anotar("DESPLAZAR", &format!("{pasos} en ({x}, {y})"));
    marcar_accion();
    Ok(())
}

pub fn esperar(ms: u64) -> Result<()> {
    let fin = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < fin {
        exigir_permiso()?;
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod pruebas_de_ventanas {
    use super::*;

    fn v(id: isize, titulo: &str, programa: &str) -> Ventana {
        Ventana { id, titulo: titulo.into(), programa: programa.into(), minimizada: false, activa: false }
    }

    #[test]
    fn la_pestana_que_suena_es_la_del_titulo_del_video() {
        let lista = [
            v(1, "Sin título: Paint", "mspaint.exe"),
            v(2, "(2) Bad Bunny - Tití Me Preguntó (Video Oficial) - YouTube - Google Chrome", "chrome.exe"),
            v(3, "Tití me preguntó - notas.txt: Bloc de notas", "Notepad.exe"),
        ];
        let id = |t: &str| pestana_que_suena(t, &lista).map(|v| v.id);
        assert_eq!(id("Bad Bunny - Tití Me Preguntó (Video Oficial)"), Some(2));
        // Como pasó el 21-12: Chrome con el acento suelto («U» + U+0301), Windows con «Ú».
        let ozuna = [v(7, "(112) Ozuna - U\u{301}nica (Video Oficial) 🐻 A U R A - YouTube - Google Chrome", "chrome.exe")];
        assert_eq!(pestana_que_suena("Ozuna - Única (Video Oficial) 🐻 A U R A", &ozuna).map(|v| v.id), Some(7));
        // El Bloc de notas también lo nombra, pero no es un navegador: no se le cierra nada.
        assert_eq!(id("Tití me preguntó"), Some(2));
        assert_eq!(id("Otra canción que está en una pestaña de atrás"), None);
        // Sin título (o casi) no se adivina: mejor pausar que cerrar lo que no es.
        assert_eq!(id(""), None);
        assert_eq!(id("- -"), None);
    }

    #[test]
    fn encuentra_por_programa_o_por_titulo() {
        let lista = [
            v(1, "Sin título: Paint", "mspaint.exe"),
            v(2, "(3) WhatsApp - Google Chrome", "chrome.exe"),
            v(3, "Recibidos - Gmail - Google Chrome", "chrome.exe"),
            v(4, "Documento1 - Word", "WINWORD.EXE"),
            v(5, "Sin título: Bloc de notas", "Notepad.exe"),
        ];
        let ids = |n: &str| que_encajan(&lista, n).iter().map(|c| (c.ventana.id, c.pestana)).collect::<Vec<_>>();
        assert_eq!(ids("Paint"), vec![(1, false)]);
        assert_eq!(ids("WhatsApp"), vec![(2, true)]);
        assert_eq!(ids("Gmail"), vec![(3, true)]);
        assert_eq!(ids("Word"), vec![(4, false)]);
        assert_eq!(ids("Bloc de notas"), vec![(5, false)]);
        assert_eq!(ids("Chrome"), vec![(2, false), (3, false)]);
        assert!(ids("Excel").is_empty());
        assert!(ids("x").is_empty());
    }

    #[test]
    fn nombres_cortos_en_chino_japones_o_coreano() {
        let lista = [
            v(1, "微信", "Weixin.exe"),
            v(2, "電卓", "CalculatorApp.exe"),
            v(3, "제목 없음 - 메모장", "Notepad.exe"),
            v(4, "YouTube - Google Chrome", "chrome.exe"),
        ];
        let ids = |n: &str| que_encajan(&lista, n).iter().map(|c| c.ventana.id).collect::<Vec<_>>();
        assert_eq!(ids("微信"), vec![1]);
        assert_eq!(ids("電卓"), vec![2]);
        assert_eq!(ids("메모장"), vec![3]);
        assert!(ids("微").is_empty());
        assert!(ids("Yo").is_empty());
    }
}

#[cfg(test)]
mod titulos {
    use super::titulo_del_programa;

    #[test]
    fn el_titulo_dice_de_que_programa_es() {
        assert!(titulo_del_programa("Sin título - Paint", "Paint"));
        assert!(titulo_del_programa("Calculadora", "Calculadora"));
        assert!(titulo_del_programa("Documento1 - Word", "Word"));
        assert!(!titulo_del_programa("Cómo usar Word", "Word"));
        assert!(!titulo_del_programa("Paint tutorial - Google Chrome", "Paint"));
    }

}
