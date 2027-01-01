//! Herramienta de desarrollo: dibuja la interfaz real de flexDive fuera de pantalla (sin abrir ninguna
//! ventana ni tocar el ratón) en cada estado, sobre un fondo mitad claro y mitad oscuro, y la guarda en PNG.
//! Uso: cargo run -p flexdive --example vitrina -- <carpeta> [idioma: es, en, ja…] [escala: 1.25]
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use image::{Rgba, RgbaImage};
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize};

slint::include_modules!();

thread_local! {
    static RELOJ: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    /// Una ventana fuera de pantalla por cada ventana de la interfaz, en el orden en que se crean.
    static VENTANAS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(Vec::new()) };
}

struct Plataforma(f32);

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let v = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        v.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: self.0 });
        VENTANAS.with(|l| l.borrow_mut().push(v.clone()));
        Ok(v)
    }
    fn duration_since_start(&self) -> Duration {
        RELOJ.with(|r| r.get())
    }
}

fn avanzar(ms: u64) {
    RELOJ.with(|r| r.set(r.get() + Duration::from_millis(ms)));
    slint::platform::update_timers_and_animations();
}

/// Fondo de prueba: a la izquierda una ventana clara con renglones, a la derecha un escritorio oscuro.
/// Con `VITRINA_LISO`, un azul de noche parejo: para las fotos de la documentación.
fn fondo(ancho: u32, alto: u32) -> RgbaImage {
    if std::env::var_os("VITRINA_LISO").is_some() {
        return RgbaImage::from_pixel(ancho, alto, Rgba([14, 26, 48, 255]));
    }
    RgbaImage::from_fn(ancho, alto, |x, y| {
        if x < ancho / 2 {
            let renglon = (y / 14) % 3 == 1 && x > 30 && x < ancho / 2 - 30 - (y * 7 % 90);
            if renglon { Rgba([214, 218, 224, 255]) } else { Rgba([246, 247, 249, 255]) }
        } else {
            let t = y as f32 / alto as f32;
            Rgba([(24.0 + 20.0 * t) as u8, (30.0 + 18.0 * t) as u8, (44.0 + 30.0 * t) as u8, 255])
        }
    })
}

struct Vitrina {
    /// La de la cápsula.
    ventana: Rc<MinimalSoftwareWindow>,
    /// La de los ajustes y la bienvenida.
    va: Rc<MinimalSoftwareWindow>,
    ui: Principal,
    escala: f32,
    carpeta: PathBuf,
}

/// Tamaño de la ventana de ajustes (el mismo que `ventana::AJUSTES` de la aplicación).
const AJUSTES: (f32, f32) = (800.0, 620.0);

impl Vitrina {
    fn retratar(&self, nombre: &str, ancho: f32, alto: f32) {
        self.retratar_en(&self.ventana, nombre, ancho, alto);
    }

    fn retratar_ajustes(&self, nombre: &str) {
        self.retratar_en(&self.va, nombre, AJUSTES.0, AJUSTES.1);
    }

    fn retratar_en(&self, ventana: &MinimalSoftwareWindow, nombre: &str, ancho: f32, alto: f32) {
        let (w, h) = ((ancho * self.escala).round() as u32, (alto * self.escala).round() as u32);
        ventana.set_size(PhysicalSize::new(w, h));
        for _ in 0..12 {
            avanzar(120);
        }
        ventana.request_redraw();
        let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
        ventana.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
        let mut img = fondo(w, h);
        for (i, p) in buf.iter().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let f = img.get_pixel(x, y).0;
            let a = p.alpha as f32 / 255.0;
            let mezcla = |c: u8, b: u8| (c as f32 + b as f32 * (1.0 - a)).round().min(255.0) as u8;
            img.put_pixel(x, y, Rgba([mezcla(p.red, f[0]), mezcla(p.green, f[1]), mezcla(p.blue, f[2]), 255]));
        }
        let ruta = self.carpeta.join(format!("{nombre}.png"));
        img.save(&ruta).expect("no se pudo guardar el PNG");
        println!("{}", ruta.display());
    }

    fn mover(&self, x: f32, y: f32) {
        self.ventana.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
    }

    fn salir_raton(&self) {
        self.ventana.dispatch_event(WindowEvent::PointerExited);
        self.va.dispatch_event(WindowEvent::PointerExited);
    }
}

/// Una fila de la lista de modelos.
#[allow(clippy::too_many_arguments)]
fn fila(id: &str, nombre: &str, imagenes: i32, costo: i32, razona: bool, beta: bool, tiempo: &str, recomendado: bool, apto: bool) -> ModeloIA {
    ModeloIA {
        id: id.into(),
        nombre: nombre.into(),
        imagenes,
        costo,
        razona,
        beta,
        tiempo: tiempo.into(),
        recomendado,
        apto,
        en_uso: false,
    }
}

fn lista(filas: Vec<ModeloIA>) -> slint::ModelRc<ModeloIA> {
    std::rc::Rc::new(slint::VecModel::from(filas)).into()
}

/// La pestaña IA: la tarjeta del modelo en uso y el selector (OpenCode real del 21-12), con la rueda y la barra
/// arrastrada sobre la lista; elegido a mano; un servicio con tu clave (buscando) y Claude.
fn ajustes_ia(v: &Vitrina, p: &Preferencias) {
    let opencode = vec![
        fila("opencode/deepseek-v4.1-flash-free", "DeepSeek V4.1 Flash 1214 Free", 1, 1, true, false, "1,0 s", true, true),
        fila("opencode/mimo-v2.6-flash-free", "MiMo V2.6 Flash Free", 1, 1, false, false, "1,6 s", false, true),
        fila("opencode/hy4-flash-free", "HY4 Flash Free", 1, 1, true, false, "2,9 s", false, true),
        fila("opencode/muse-ember-1.1-free", "Muse Ember 1.1 Free", 1, 1, true, false, "", false, true),
        fila("opencode/nemotron-3.5-super-vl-free", "Nemotron 3.5 Super VL Free", 1, 1, true, false, "", false, true),
        fila("opencode/subq-savant-1.4-free", "SubQ Savant 1.4 Free", 1, 1, true, true, "", false, true),
        fila("opencode/nemotron-3.5-lightning-free", "Nemotron 3.5 Lightning Free", 2, 1, false, false, "", false, true),
        fila("opencode/flint-v1.1-free", "Flint V1.1 Free", 2, 1, false, false, "", false, true),
        fila("opencode/iceman-free", "Iceman Free", 2, 1, false, false, "", false, true),
        fila("opencode/big-pickle", "Big Pickle", 2, 1, false, false, "2,6 s", false, true),
    ];
    let servicios: Vec<slint::SharedString> = nucleo::ajustes::SERVICIOS.iter().map(|s| s.nombre.into()).collect();
    p.set_servicios_1(lista_textos(&servicios[..4]));
    p.set_servicios_2(lista_textos(&servicios[4..8]));
    p.set_servicios_3(lista_textos(&servicios[8..]));
    p.set_pestana(4);
    p.set_cerebro(1);
    p.set_automatico_ia(true);
    p.set_recomendado_ia("DeepSeek V4.1 Flash 1214 Free".into());
    p.set_modelo_ia("opencode/deepseek-v4.1-flash-free".into());
    p.set_modelo_en_uso_ia(opencode[0].clone());
    p.set_total_ia(10);
    p.set_catalogo_ia(lista(opencode.clone()));
    p.set_otros_ia(lista(vec![]));
    p.set_estado_ia(2);
    p.set_detalle_ia("1,0".into());
    p.set_recetas(3);
    v.retratar_ajustes("18-ajustes-ia");
    // Sin su programa: el botón que lo instala, y mientras se baja.
    p.set_estado_opencode(1);
    v.retratar_ajustes("18a-ajustes-ia-opencode-instalar");
    p.set_estado_opencode(2);
    p.set_detalle_opencode("48 / 126 MB".into());
    v.retratar_ajustes("18a2-ajustes-ia-opencode-instalando");
    p.set_estado_opencode(0);
    p.set_estado_ia(0);

    // El selector abierto; luego la rueda y la barra arrastrada (tienen que mover la lista).
    p.set_eligiendo_modelo_ia(true);
    v.retratar_ajustes("19-ajustes-ia-selector");
    v.va.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(500.0, 420.0) });
    v.va.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 420.0), delta_x: 0.0, delta_y: -120.0 });
    v.retratar_ajustes("19b-ajustes-ia-rueda");
    v.va.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(500.0, 420.0), delta_x: 0.0, delta_y: 600.0 });
    let barra = LogicalPosition::new(765.0, 250.0);
    v.va.dispatch_event(WindowEvent::PointerMoved { position: barra });
    v.va.dispatch_event(WindowEvent::PointerPressed { position: barra, button: slint::platform::PointerEventButton::Left });
    for y in [300.0, 400.0, 480.0, 560.0] {
        v.va.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(765.0, y) });
    }
    v.va.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(765.0, 560.0), button: slint::platform::PointerEventButton::Left });
    v.salir_raton();
    v.retratar_ajustes("19c-ajustes-ia-barra");
    p.set_eligiendo_modelo_ia(false);

    // Elegido a mano: la tarjeta lo muestra con sus datos.
    let mut a_mano = opencode.clone();
    let mut pickle = a_mano.pop().unwrap();
    pickle.en_uso = true;
    a_mano.insert(0, pickle.clone());
    p.set_automatico_ia(false);
    p.set_modelo_ia("opencode/big-pickle".into());
    p.set_modelo_en_uso_ia(pickle);
    p.set_catalogo_ia(lista(a_mano));
    v.retratar_ajustes("20-ajustes-ia-a-mano");
    p.set_eligiendo_modelo_ia(true);
    v.retratar_ajustes("20b-ajustes-ia-a-mano-selector");
    p.set_eligiendo_modelo_ia(false);

    // Con tu clave (OpenRouter): cientos de modelos; los que no sirven, aparte.
    p.set_cerebro(2);
    p.set_servicio(3);
    p.set_tiene_clave_ia(true);
    p.set_automatico_ia(true);
    let gemini = fila("google/gemini-3-flash", "Google: Gemini 3 Flash", 1, 2, true, false, "", true, true);
    p.set_recomendado_ia("Google: Gemini 3 Flash".into());
    p.set_modelo_en_uso_ia(gemini.clone());
    p.set_total_ia(312);
    p.set_catalogo_ia(lista(vec![
        gemini,
        fila("openai/gpt-5-mini", "OpenAI: GPT-5 Mini", 1, 2, true, false, "", false, true),
        fila("anthropic/claude-haiku-5-5", "Anthropic: Claude Haiku 5.5", 1, 2, true, false, "", false, true),
        fila("anthropic/claude-sonnet-5-5", "Anthropic: Claude Sonnet 5.5", 1, 3, true, false, "", false, true),
        fila("meta-llama/llama-4-scout:free", "Meta: Llama 4 Scout (free)", 1, 1, false, false, "", false, true),
        fila("anthropic/claude-opus-5-5", "Anthropic: Claude Opus 5.5", 1, 4, true, false, "", false, true),
    ]));
    p.set_otros_ia(lista(vec![fila("openai/text-embedding-3-small", "OpenAI: Text Embedding 3 Small", 0, 2, false, false, "", false, false)]));
    v.retratar_ajustes("21-ajustes-ia-con-clave");
    p.set_eligiendo_modelo_ia(true);
    v.retratar_ajustes("21b-ajustes-ia-con-clave-selector");
    p.set_buscar_ia("haiku".into());
    p.set_usar_ia("haiku".into());
    p.set_catalogo_ia(lista(vec![
        fila("anthropic/claude-haiku-5-5", "Anthropic: Claude Haiku 5.5", 1, 2, true, false, "", false, true),
        fila("anthropic/claude-haiku-4-5", "Anthropic: Claude Haiku 4.5", 1, 2, true, false, "", false, true),
    ]));
    p.set_otros_ia(lista(vec![]));
    v.retratar_ajustes("22-ajustes-ia-buscando");
    p.set_buscar_ia("".into());
    p.set_usar_ia("".into());
    p.set_eligiendo_modelo_ia(false);

    // Claude: sus tres modelos, en tu suscripción.
    p.set_cerebro(0);
    let sonnet = fila("claude-sonnet-5-5", "Claude Sonnet 5.5", 1, 5, true, false, "1,8 s", true, true);
    p.set_recomendado_ia("Claude Sonnet 5.5".into());
    p.set_modelo_en_uso_ia(sonnet.clone());
    p.set_total_ia(3);
    p.set_catalogo_ia(lista(vec![
        sonnet,
        fila("claude-haiku-5-5", "Claude Haiku 5.5", 1, 5, true, false, "", false, true),
        fila("claude-opus-5-5", "Claude Opus 5.5", 1, 5, true, false, "", false, true),
    ]));
    // «Tu suscripción»: Claude listo, ChatGPT por instalar, Gemini instalándose, Copilot sin sesión, un fallo.
    let nombres: Vec<slint::SharedString> = nucleo::agentes::AGENTES.iter().map(|a| nucleo::agentes::etiqueta(a).into()).collect();
    p.set_suscripciones_1(lista_textos(&nombres[..4]));
    p.set_suscripciones_2(lista_textos(&nombres[4..]));
    p.set_suscripcion(0);
    p.set_empresa_agente("Anthropic".into());
    p.set_herramienta_agente("Claude Code".into());
    p.set_planes_agente("Pro, Max".into());
    p.set_estado_agente(2);
    v.retratar_ajustes("23-ajustes-ia-claude");
    let agente = |i: i32, empresa: &str, herramienta: &str, planes: &str, estado: i32, detalle: &str| {
        p.set_suscripcion(i);
        p.set_empresa_agente(empresa.into());
        p.set_herramienta_agente(herramienta.into());
        p.set_planes_agente(planes.into());
        p.set_estado_agente(estado);
        p.set_detalle_agente(detalle.into());
    };
    agente(1, "OpenAI", "Codex", "Plus, Pro, Business", 3, "");
    v.retratar_ajustes("23b-ajustes-ia-chatgpt-instalar");
    agente(2, "Google", "Antigravity", "Google AI Pro, Ultra", 4, "38 / 112 MB");
    v.retratar_ajustes("23c-ajustes-ia-gemini-instalando");
    agente(3, "GitHub", "Copilot CLI", "Copilot Free, Pro, Pro+", 5, "");
    v.retratar_ajustes("23d-ajustes-ia-copilot-entrar");
    agente(3, "GitHub", "Copilot CLI", "Copilot Free, Pro, Pro+", 6, "");
    v.retratar_ajustes("23e-ajustes-ia-copilot-entrando");
    agente(2, "Google", "Antigravity", "Google AI Pro, Ultra", 2, "");
    p.set_recomendado_ia("Gemini 3.5 Flash".into());
    p.set_modelo_en_uso_ia(fila("gemini-3.5-flash", "Gemini 3.5 Flash", 0, 0, false, false, "", true, true));
    v.retratar_ajustes("23f-ajustes-ia-gemini-listo");
    agente(2, "Google", "Antigravity", "Google AI Pro, Ultra", 9, "");
    p.set_enlace_agente("https://accounts.google.com/o/oauth2/auth?...".into());
    v.retratar_ajustes("23h-ajustes-ia-gemini-codigo");
    p.set_enlace_copiado(true);
    p.set_codigo_agente("4/0AVGzR1A…".into());
    v.retratar_ajustes("23i-ajustes-ia-gemini-codigo-pegado");
    p.set_enlace_copiado(false);
    p.set_codigo_agente("".into());
    agente(2, "Google", "Antigravity", "Google AI Pro, Ultra", 10, "");
    v.retratar_ajustes("23j-ajustes-ia-gemini-codigo-malo");
    agente(7, "Moonshot AI", "Kimi Code", "Kimi", 7, "la descarga no coincide con la publicada");
    v.retratar_ajustes("23g-ajustes-ia-fallo");
    agente(0, "Anthropic", "Claude Code", "Pro, Max", 2, "");
    p.set_recetas(0);
    p.set_pestana(0);
}

fn lista_textos(v: &[slint::SharedString]) -> slint::ModelRc<slint::SharedString> {
    std::rc::Rc::new(slint::VecModel::from(v.to_vec())).into()
}

/// Escribe una orden larga tecla a tecla: la píldora crece, después se desplaza, y la rueda sube y baja.
fn escribir_largo(v: &Vitrina, ui: &Principal) {
    use slint::platform::Key;
    let tecla = |t: slint::SharedString| {
        v.ventana.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
        v.ventana.dispatch_event(WindowEvent::KeyReleased { text: t });
        avanzar(16);
    };
    let teclear = |t: &str| t.chars().for_each(|c| tecla(c.into()));
    let retratar = |nombre: &str| v.retratar(nombre, 680.0, ui.get_alto_entrada() + 40.0);
    let enviada = Rc::new(RefCell::new(String::new()));
    ui.on_enviar({
        let enviada = enviada.clone();
        move |t| *enviada.borrow_mut() = t.to_string()
    });
    ui.set_orden("".into());
    v.ventana.dispatch_event(WindowEvent::WindowActiveChanged(true));
    avanzar(16);
    teclear("uno dos tres cuatro cinco seis siete ocho nueve diez");
    retratar("04f-escribiendo-dos-lineas");
    let dos = ui.get_alto_entrada();
    assert!(dos > 52.0 && dos < 90.0, "dos líneas: {dos}");
    tecla(Key::Shift.into());
    v.ventana.dispatch_event(WindowEvent::KeyPressed { text: Key::Shift.into() });
    tecla(Key::Return.into());
    v.ventana.dispatch_event(WindowEvent::KeyReleased { text: Key::Shift.into() });
    assert!(ui.get_orden().ends_with('\n') && enviada.borrow().is_empty(), "Mayús+Enter baja de línea");
    for i in 1..=12 {
        teclear(&format!("renglón número {i} de una orden larga, "));
    }
    teclear("FIN");
    retratar("04g-escribiendo-largo");
    assert_eq!(ui.get_alto_entrada(), 124.0, "no crece más");
    for _ in 0..40 {
        v.ventana.dispatch_event(WindowEvent::PointerScrolled { position: LogicalPosition::new(200.0, 60.0), delta_x: 0.0, delta_y: 60.0 });
    }
    retratar("04h-escribiendo-rueda-arriba");
    teclear(".");
    retratar("04i-escribiendo-vuelve-al-cursor");
    tecla(Key::Return.into());
    assert!(enviada.borrow().ends_with("FIN."), "Enter envía");
    ui.set_orden("".into());
    avanzar(16);
    assert_eq!(ui.get_alto_entrada(), 52.0, "vacía vuelve a su alto");
    v.salir_raton();
}

/// Se agarra por donde no hay botones en sus tres formas, y cada pulsación termina soltándola.
fn agarrarla(v: &Vitrina, ui: &Principal) {
    let cuenta: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    let anotar = |que: &'static str| {
        let c = cuenta.clone();
        move || c.borrow_mut().push(que)
    };
    let agarrada = anotar("agarrar");
    ui.on_agarrar(move |x, y| {
        assert!((8.0..60.0).contains(&y) && x > 90.0 || y < 16.0, "dónde, en la ventana: {x}, {y}");
        agarrada()
    });
    ui.on_soltar(anotar("soltar"));
    ui.on_abrir(anotar("abrir"));
    ui.on_expandir(anotar("expandir"));
    ui.on_encoger(anotar("encoger"));
    let pulsar = |x: f32, y: f32| {
        cuenta.borrow_mut().clear();
        let (position, button) = (LogicalPosition::new(x, y), slint::platform::PointerEventButton::Left);
        v.mover(x, y);
        v.ventana.dispatch_event(WindowEvent::PointerPressed { position, button });
        avanzar(40);
        v.ventana.dispatch_event(WindowEvent::PointerReleased { position, button });
        avanzar(40);
        let mut c = cuenta.borrow().clone();
        c.sort();
        c
    };
    ui.set_orden("".into());
    ui.set_escuchando(false);
    ui.set_fase(0);
    ui.set_modo(1);
    v.retratar("05b-entrada-encoger", 680.0, 92.0);
    assert_eq!(pulsar(95.0, 34.0), ["agarrar", "soltar"], "por el visor");
    assert_eq!(pulsar(250.0, 34.0), ["agarrar", "soltar"], "por el campo vacío");
    v.mover(95.0, 34.0);
    v.retratar("05c-entrada-se-mueve", 680.0, 92.0);
    // El penúltimo botón, antes de «Cerrar flexDive»: a la derecha quedan 10 de borde, 34 del último y 6 de aire.
    assert_eq!(pulsar(610.0 - 10.0 - 34.0 - 6.0 - 17.0, 34.0), ["encoger"]);
    ui.set_orden("hola".into());
    avanzar(300);
    assert!(pulsar(250.0, 34.0).is_empty(), "con algo escrito, ahí se selecciona texto");
    ui.set_orden("".into());
    ui.set_modo(2);
    ui.set_texto("Listo, ya está.".into());
    avanzar(600);
    let izquierda = 340.0 - ui.get_ancho_capsula() / 2.0;
    assert_eq!(pulsar(izquierda + 20.0, 30.0), ["agarrar", "expandir", "soltar"]);
    ui.set_modo(0);
    v.salir_raton();
    for fase in [3, 5] {
        ui.set_fase(fase);
        v.retratar(&format!("01c-punto-fase-{fase}"), 300.0, 64.0);
    }
    assert_eq!(pulsar(150.0, 6.0), ["abrir", "agarrar", "soltar"]);
    v.salir_raton();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let carpeta = PathBuf::from(args.get(1).map(String::as_str).unwrap_or("resultados/vitrina"));
    let idioma = args.get(2).cloned().unwrap_or_else(|| "es".into());
    let escala: f32 = args.get(3).and_then(|e| e.parse().ok()).unwrap_or(1.25);
    std::fs::create_dir_all(&carpeta).expect("no se pudo crear la carpeta");

    slint::platform::set_platform(Box::new(Plataforma(escala))).expect("plataforma");
    let ui = Principal::new().expect("interfaz");
    let ajustes = VentanaAjustes::new().expect("ventana de ajustes");
    let (ventana, va) = VENTANAS.with(|l| (l.borrow()[0].clone(), l.borrow()[1].clone()));
    let _ = slint::select_bundled_translation(if idioma == "es" { "" } else { &idioma });
    let indice = nucleo::Idioma::desde_codigo(&idioma).unwrap_or_default().indice();
    ui.set_idioma(indice as i32);
    ui.set_rtl(idioma == "ar");
    ui.set_nombre("Luna".into());
    ajustes.set_idioma(indice as i32);
    ajustes.set_nombre("Luna".into());
    ui.show().expect("mostrar");
    ajustes.show().expect("mostrar los ajustes");
    let v = Vitrina { ventana, va, ui, escala, carpeta };
    let ui = &v.ui;
    let p = ajustes.global::<Preferencias>();

    // 0 · el punto, quieto y con el ratón encima.
    ui.set_modo(0);
    ui.set_animar(false);
    v.retratar("01-punto", 300.0, 64.0);
    ui.set_sordo(true);
    v.retratar("01-punto-sordo", 300.0, 64.0);
    ui.set_sordo(false);
    v.mover(150.0, 6.0);
    v.retratar("02-punto-encima", 300.0, 64.0);
    v.salir_raton();

    // 1 · la cápsula abierta, escuchando.
    ui.set_animar(true);
    ui.set_modo(1);
    ui.set_fase(1);
    ui.set_escuchando(true);
    ui.set_nivel(0.55);
    ui.set_oyendo(true);
    v.retratar("03-entrada-escuchando", 680.0, 92.0);
    ui.set_escuchando(false);
    ui.set_fase(0);
    ui.set_nivel(0.0);
    v.retratar("04-entrada-quieta", 680.0, 92.0);

    // 2 · la línea de estado.
    ui.set_modo(2);
    ui.set_fase(1);
    ui.set_escuchando(true);
    ui.set_nivel(0.3);
    ui.set_quien(0);
    ui.set_texto("Te escucho…".into());
    v.retratar("05-estado-escuchando", 680.0, 8.0 + ui.get_alto_estado() + 32.0);
    let w = ui.get_ancho_capsula();
    v.mover(340.0 - w / 2.0 + 60.0, 30.0);
    v.retratar("06-estado-encima", 680.0, 8.0 + ui.get_alto_estado() + 32.0);
    v.salir_raton();
    ui.set_fase(3);
    ui.set_quien(3);
    ui.set_viendo(true);
    ui.set_texto("Abriendo Paint · dibujando un sol amarillo".into());
    v.retratar("07-estado-actuando", 680.0, 8.0 + ui.get_alto_estado() + 32.0);
    ui.set_fase(4);
    ui.set_viendo(false);
    ui.set_pregunta(true);
    ui.set_texto("¿Envío el correo a Juan con el informe adjunto?".into());
    v.retratar("08-estado-permiso", 680.0, 8.0 + ui.get_alto_estado() + 32.0);
    ui.set_pregunta(false);
    ui.set_fase(0);
    ui.set_quien(2);
    ui.set_escuchando(false);
    ui.set_texto("Listo.".into());
    v.retratar("09-estado-respuesta", 680.0, 8.0 + ui.get_alto_estado() + 32.0);

    // Una versión nueva: el aviso con sus botones, bajando, sin poder, y la señal que queda en la rayita y en la pastilla.
    ui.set_version_nueva("0.1.8".into());
    ui.set_megas_version(20);
    ui.set_avance_version(42);
    ui.set_aviso_version(true);
    for (estado, nombre) in [(3, "09b-version"), (4, "09c-version-bajando"), (6, "09d-version-fallo")] {
        ui.set_estado_version(estado);
        v.retratar(nombre, 680.0, 8.0 + ui.get_alto_estado() + 32.0);
    }
    ui.set_aviso_version(false);
    ui.set_estado_version(3);
    ui.set_modo(0);
    v.retratar("01b-punto-version", 300.0, 64.0);
    v.mover(150.0, 6.0);
    v.retratar("02b-punto-encima-version", 300.0, 64.0);
    v.salir_raton();
    ui.set_modo(1);
    ui.set_rapido_abierto(true);
    v.retratar("04e-rapidos-version", 680.0, 8.0 + 52.0 + 10.0 + ui.get_alto_rapidos() + 34.0);
    ui.set_rapido_abierto(false);
    ui.set_estado_version(0);

    // 1 · escribiendo: la píldora crece lo justo para el campo.
    ui.set_modo(1);
    ui.set_orden("abre Paint y dibuja un sol amarillo".into());
    v.retratar("04b-entrada-escribiendo", 680.0, 92.0);
    escribir_largo(&v, ui);
    ui.set_orden("".into());

    // 1 · la tarjeta de ajustes rápidos bajo la píldora; con el ratón sobre «Modelo» y luego con lo elegido a mano.
    ui.set_atento_al_nombre(true);
    ui.set_rapidez(1);
    ui.set_modelo_automatico(true);
    ui.set_modelo_rapido("DeepSeek V4.1 Flash 1214 Free".into());
    ui.set_voz_rapida(2);
    ui.set_rapido_abierto(true);
    let alto_rapidos = 8.0 + 52.0 + 10.0 + ui.get_alto_rapidos() + 34.0;
    v.retratar("04c-rapidos", 680.0, alto_rapidos);
    ui.set_modelo_automatico(false);
    ui.set_modelo_rapido("Big Pickle".into());
    ui.set_voz_rapida(-1);
    ui.set_atento_al_nombre(false);
    ui.set_voz_activa(false);
    ui.set_rapidez(2);
    ui.set_sin_preguntar(true);
    v.retratar("04d-rapidos-cambiados", 680.0, alto_rapidos);
    ui.set_voz_activa(true);
    ui.set_rapido_abierto(false);

    // Ajustes, cada sección (en su ventana).
    p.set_nombre("Luna".into());
    p.set_voz(2);
    // Dos salidas de sonido, como en el PC del usuario: la tele por HDMI (la de Windows) y los altavoces.
    p.set_salida_windows("TV".into());
    p.set_salidas(std::rc::Rc::new(slint::VecModel::from(vec![slint::SharedString::from("TV"), "Altavoces".into()])).into());
    p.set_salida(0);
    p.set_sonando(-1);
    p.set_forma(0);
    p.set_personalidad("Cercano y cálido, breve y con humor suave. Tutea.".into());
    p.set_puede_conocer_voces(true);
    p.set_voz_aprendida(2);
    p.set_abierto(true);
    for (i, n) in ["10-ajustes-voz", "11-ajustes-asistente", "12-ajustes-idioma", "13-ajustes-general"].iter().enumerate() {
        p.set_pestana(i as i32);
        v.retratar_ajustes(n);
    }
    // Un texto más largo que su campo, en una línea y en varias: se ve el final, donde está el cursor.
    p.set_pestana(1);
    v.retratar_ajustes("11b-ajustes-texto-largo");
    v.va.dispatch_event(WindowEvent::WindowActiveChanged(true));
    for y in [114.0, 365.0] {
        let position = LogicalPosition::new(480.0, y);
        let button = slint::platform::PointerEventButton::Left;
        v.va.dispatch_event(WindowEvent::PointerPressed { position, button });
        v.va.dispatch_event(WindowEvent::PointerReleased { position, button });
        v.va.dispatch_event(WindowEvent::KeyPressed { text: slint::platform::Key::End.into() });
        for c in (1..=14).flat_map(|i| format!(" palabra larga {i}").chars().collect::<Vec<_>>()).chain("FIN".chars()) {
            v.va.dispatch_event(WindowEvent::KeyPressed { text: c.into() });
            avanzar(16);
        }
        assert!([p.get_nombre(), p.get_personalidad()].iter().any(|t| t.ends_with("FIN")), "se escribió en el campo");
    }
    v.retratar_ajustes("11b-ajustes-texto-largo");
    p.set_nombre("Luna".into());
    p.set_version("0.1.2".into());
    p.set_version_nueva("0.1.4".into());
    p.set_megas_version(18);
    p.set_estado_version(3);
    p.set_pestana(5);
    v.retratar_ajustes("13c-ajustes-version");
    p.set_pestana(3);
    p.set_voces_conocidas(1);
    v.retratar_ajustes("13b-ajustes-general-conocida");
    // La voz sonando y una voz de hombre elegida.
    p.set_voz(6);
    p.set_sonando(6);
    p.set_pestana(0);
    v.retratar_ajustes("10b-ajustes-voz-hombre");
    p.set_sonando(-1);
    p.set_voz(2);
    p.set_motor(1);
    v.retratar_ajustes("14-ajustes-fish");
    p.set_motor(0);
    ajustes_ia(&v, &p);
    p.set_abierto(false);

    // La bienvenida, paso a paso.
    p.set_bienvenida(true);
    p.set_nombre("".into());
    for (i, n) in ["15-bienvenida-idioma", "16-bienvenida-nombre", "17-bienvenida-voz"].iter().enumerate() {
        p.set_paso(i as i32);
        if i == 2 {
            p.set_nombre("Luna".into());
            p.set_sonando(2);
        }
        v.retratar_ajustes(n);
    }
    // La versión ligera, sin internet: el aviso más largo, en la bienvenida y en los ajustes.
    let sin_internet = nucleo::textos::t(nucleo::Idioma::desde_codigo(&idioma).unwrap_or_default(), nucleo::textos::Clave::OidoSinInternet);
    p.set_aviso_oido(sin_internet.into());
    v.retratar_ajustes("18-bienvenida-sin-oido");
    p.set_paso(1);
    v.retratar_ajustes("18b-bienvenida-sin-oido-nombre");
    p.set_bienvenida(false);
    p.set_abierto(true);
    p.set_pestana(0);
    v.retratar_ajustes("19-ajustes-sin-oido");
    let _ = Path::new(".");
    agarrarla(&v, &ui);
}
