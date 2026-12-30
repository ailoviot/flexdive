// flexDive: le hablas o le escribes y lo hace en tu PC.
// Composición: interfaz Slint (por software, la opción medida en la Fase 0) + núcleo + cerebro + voz + manos.
#![windows_subsystem = "windows"]

mod actualizador;
mod agentes;
mod atajo;
mod control;
mod descargas;
#[cfg(not(windows))]
mod dibujo;
mod oidos;
mod raton;
mod rutas;
mod ventana;

// Lo propio de cada sistema operativo, con la misma cara.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
#[path = "otros/mod.rs"]
mod so;
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod so;
#[cfg(target_os = "macos")]
#[path = "mac/mod.rs"]
mod so;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod so;

slint::include_modules!();

use anyhow::Result;
use plataforma::instancia::{self, Instancia};
use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some(actualizador::PREGUNTA) {
        println!("{}", actualizador::VERSION);
        return Ok(());
    }
    #[cfg(not(windows))]
    if std::env::args().nth(1).as_deref() == Some(manos::hoja::ARGUMENTO) {
        let idioma = rutas::Rutas::junto_al_programa()?.cargar_config().config.idioma;
        let pantalla = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
        #[cfg(target_os = "linux")]
        let pantalla = so::ventana::por_x11(pantalla);
        pantalla.select()?;
        return dibujo::abrir(idioma);
    }
    // Una sola copia: si ya está abierta, la despierta y termina.
    if let Instancia::YaAbierta = instancia::asegurar_unica(|| control::enviar(|c| c.llamar(false))) {
        return Ok(());
    }
    let rutas = rutas::Rutas::junto_al_programa()?;
    // Las acciones locales (pausa, volumen) también quedan en el registro.
    // SAFETY: todavía no hay otros hilos que lean el entorno.
    unsafe { std::env::set_var("MANOS_REGISTRO", &rutas.registro) };

    let pantalla = slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(so::ventana::sin_boton_en_la_barra);
    #[cfg(target_os = "linux")]
    let pantalla = so::ventana::por_x11(pantalla);
    #[cfg(target_os = "macos")]
    let pantalla = so::ventana::sin_icono_en_el_dock(pantalla);
    pantalla.select()?;

    let ui = Principal::new()?;
    // Los ajustes y la bienvenida van en su propia ventana (se crea escondida).
    let ajustes = VentanaAjustes::new()?;
    let sufijo = instancia::sufijo();
    if !sufijo.is_empty() {
        ui.set_titulo_ventana(format!("flexDive{sufijo}").into());
    }
    control::iniciar(ui.clone_strong(), ajustes.clone_strong(), rutas);
    ui.show()?;
    // En cuanto exista la ventana de Windows (ya con su escala real), se coloca y se saluda.
    let ventana = ui.clone_strong();
    slint::spawn_local(async move {
        let _ = ventana.window().winit_window().await;
        control::con_control(|c| c.arrancar());
    })?;
    // Esc dos veces, en cualquier programa, frena lo que esté haciendo.
    manos::sistema::vigilar_esc_con(|| control::enviar(|c| c.frenar()));
    slint::run_event_loop_until_quit()?;
    Ok(())
}
