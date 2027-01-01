//! El panel de ajustes: lo que eliges ahí se guarda solo y se aplica al momento, sin tocar archivos.
//! - Voz: al tocar una voz o una velocidad se oye una muestra con ella.
//! - Fish Audio: la clave se pega con un botón, se guarda en tu usuario de Windows (nunca en la configuración)
//!   y se prueba en voz alta; si falla, el panel dice por qué.
//! - Asistente y general: el cerebro toma los cambios en cuanto está libre (si está trabajando, al terminar).

use std::time::Duration;

use nucleo::ajustes::{self, RAPIDEZ, VELOCIDADES, VOCES};
use nucleo::textos::{Clave, con};
use plataforma::portapapeles;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, TimerMode};

use super::{Controlador, Quien, con_control, enviar};
use crate::ventana::{self, Modo};
use crate::Preferencias;

/// Cómo está la clave de Fish Audio, tal como lo explica el panel (los fallos van de 3 a 6).
mod estado {
    pub const NADA: i32 = 0;
    pub const PROBANDO: i32 = 1;
    pub const FUNCIONA: i32 = 2;
    pub const OTRO_FALLO: i32 = 6;
    pub const GUARDADA: i32 = 7;
    pub const SIN_CLAVE_COPIADA: i32 = 8;
}

/// Dónde se pide la clave de Fish Audio.
const PAGINA_DE_CLAVES: &str = "https://fish.audio/app/api-keys/";

impl Controlador {
    pub(super) fn conectar_preferencias(&self) {
        let p = self.ajustes_ui.global::<Preferencias>();
        p.on_elegir_motor(|i| con_control(move |c| c.elegir_motor(i)));
        p.on_elegir_voz(|i| con_control(move |c| c.elegir_voz_natural(i)));
        p.on_elegir_velocidad(|i| con_control(move |c| c.elegir_velocidad(i)));
        p.on_elegir_salida(|i| con_control(move |c| c.elegir_salida(i)));
        p.on_guardar_clave(|t| {
            let t = t.to_string();
            con_control(move |c| c.guardar_clave(t))
        });
        p.on_pegar_clave(|| con_control(|c| c.pegar_clave()));
        p.on_quitar_clave(|| con_control(|c| c.quitar_clave()));
        p.on_probar(|| con_control(|c| c.probar_voz()));
        p.on_cambiar_texto(|campo, _| con_control(move |c| c.texto_cambiado(campo)));
        p.on_elegir_forma(|i| con_control(move |c| c.elegir_forma(i)));
        p.on_elegir_rapidez(|i| con_control(move |c| c.elegir_rapidez(i)));
        p.on_alternar_atento(|| con_control(|c| c.alternar_atento()));
        p.on_alternar_sin_preguntar(|| con_control(|c| c.alternar_sin_preguntar()));
        p.on_alternar_solo_conocidas(|| con_control(|c| c.alternar_solo_conocidas()));
        p.on_olvidar_voces(|| con_control(|c| c.olvidar_voces()));
        p.on_alternar_sin_nombre(|| con_control(|c| c.alternar_sin_nombre()));
        p.on_pagina_fish(|| con_control(|c| c.pagina_fish()));
        p.on_cerrar(|| con_control(|c| c.cerrar_ajustes()));
        p.on_siguiente(|| con_control(|c| c.bienvenida_siguiente()));
        p.on_empezar(|| con_control(|c| c.terminar_bienvenida()));
        p.on_cerrar_bienvenida(|| con_control(|c| c.cerrar_bienvenida()));
        // Si Fish Audio no puede hablar (clave, saldo, conexión), el panel lo explica.
        self.boca.al_fallar_fish(|e| enviar(move |c| c.fallo_fish(e)));
    }

    pub(super) fn preferencias(&self) -> Preferencias<'_> {
        self.ajustes_ui.global::<Preferencias>()
    }

    /// Muestra la ventana de ajustes (o de la bienvenida) centrada y al frente.
    fn mostrar_ventana_ajustes(&self) {
        let v = &self.ajustes_ui;
        ventana::centrar(v.window(), &self.ui, ventana::AJUSTES.0, ventana::AJUSTES.1);
        let _ = v.show();
        // La primera vez, la ventana de Windows aparece un instante después.
        let debil = v.as_weak();
        let _ = slint::spawn_local(async move {
            let Some(v) = debil.upgrade() else { return };
            let _ = v.window().winit_window().await;
            ventana::al_frente(v.window());
        });
    }

    /// ¿Suena (o acaba de sonar) una muestra de voz de los ajustes? Lo que se oye entonces no es una llamada.
    pub(super) fn sonando_muestra(&self) -> bool {
        if !self.ajustes_abiertos() {
            return false;
        }
        let p = self.preferencias();
        p.get_sonando() >= 0
            || p.get_estado_clave() == estado::PROBANDO
            || self.muestra_en.is_some_and(|t| t.elapsed() < Duration::from_secs(8))
    }

    /// La llamaste por su nombre con los ajustes abiertos: se guarda lo escrito y se cierran.
    pub(super) fn cerrar_ajustes_al_llamarla(&mut self) {
        self.plegar_ajustes();
        let _ = self.ajustes_ui.hide();
        manos::sistema::anotar("AJUSTES", "cerrados: me llamaste");
    }

    /// Alt+F4 o cerrar desde la barra de tareas.
    pub(super) fn cerrar_ventana_ajustes(&mut self) {
        if self.bienvenida_abierta() {
            self.cerrar_bienvenida();
        } else {
            self.cerrar_ajustes();
        }
    }

    /// Lo que muestra la tarjeta de ajustes rápidos.
    pub(super) fn llenar_rapidos(&self) {
        let ui = &self.ui;
        let c = &self.config;
        ui.set_atento_al_nombre(c.voz.atento_al_nombre);
        ui.set_sin_preguntar(c.sin_preguntar);
        ui.set_rapidez(ajustes::indice_de_rapidez(&c.cerebro.esfuerzo) as i32);
        ui.set_modelo_automatico(ajustes::es_automatico(&c.cerebro));
        ui.set_modelo_rapido(self.nombre_del_modelo().into());
        let fish = c.voz.motor.trim().eq_ignore_ascii_case("fish");
        ui.set_voz_rapida(if fish { -1 } else { ajustes::indice_de_voz(&c.voz.natural) as i32 });
    }

    pub(super) fn ajustes_abiertos(&self) -> bool {
        self.preferencias().get_abierto()
    }

    pub(super) fn bienvenida_abierta(&self) -> bool {
        self.preferencias().get_bienvenida()
    }

    // ───────────── la bienvenida: idioma, nombre y voz ─────────────

    /// La primera vez (y hasta que le pongas nombre): la bienvenida en su ventana, centrada. No escucha
    /// mientras tanto: las muestras de voz no se toman como órdenes.
    pub(super) fn abrir_bienvenida(&mut self) {
        // Ya abierta (el atajo otra vez): al frente, sin volver al primer paso.
        if self.bienvenida_abierta() {
            self.mostrar_ventana_ajustes();
            return;
        }
        self.plegar.stop();
        if self.conversando {
            self.terminar_conversacion(false);
        }
        self.dejar_atento();
        self.ui.set_orden("".into());
        self.llenar_preferencias();
        self.llenar_salidas();
        let p = self.preferencias();
        p.set_paso(0);
        p.set_abierto(false);
        p.set_bienvenida(true);
        // La cápsula, mientras tanto, es el punto de siempre.
        self.poner_modo(Modo::Punto);
        self.pintar();
        self.mostrar_ventana_ajustes();
        manos::sistema::anotar("BIENVENIDA", "abierta");
    }

    /// «Siguiente»: del idioma al nombre, y del nombre (si hay) a la voz, que ya se oye diciendo su nombre.
    fn bienvenida_siguiente(&mut self) {
        let p = self.preferencias();
        match p.get_paso() {
            0 => {
                p.set_paso(1);
                // El oído de ese idioma se va bajando mientras eliges lo demás.
                self.revisar_oidos();
            }
            1 => {
                if p.get_nombre().trim().is_empty() {
                    return;
                }
                self.aplicar_textos();
                self.preferencias().set_paso(2);
                self.oir_muestra();
            }
            _ => self.terminar_bienvenida(),
        }
    }

    /// «Empezar»: queda su nombre y se presenta con su voz.
    fn terminar_bienvenida(&mut self) {
        self.aplicar_textos();
        if self.config.asistente.trim().is_empty() {
            self.preferencias().set_paso(1);
            return;
        }
        self.config.nombre_elegido = true;
        self.guardar_config();
        self.poner_nombre_en_ui();
        self.boca.callar();
        self.preferencias().set_bienvenida(false);
        let _ = self.ajustes_ui.hide();
        manos::sistema::anotar("BIENVENIDA", &format!("nombre elegido: «{}»", self.config.asistente));
        // Decir «llámame» cuando todavía no oye sería mentira.
        let oye = self.hay_oido();
        let mut saludo = if oye { self.saludo() } else { self.por_que_no_oye() };
        // Lo que se avisó al arrancar (volver a entrar en la sesión, en GNOME) no se pierde por el saludo.
        if !matches!(self.nota, Some((Quien::Aviso, _))) {
            self.nota = Some((Quien::Asistente, saludo.clone()));
            self.oidos.en_la_nota = !oye;
        }
        // Sin una IA todavía: lo dice y abre donde se elige.
        let falta_ia = self.cerebro.as_ref().err().cloned();
        if let Some(e) = &falta_ia {
            saludo = format!("{saludo} {e}");
        }
        self.poner_modo(Modo::Estado);
        self.pintar();
        self.decir(&saludo);
        if falta_ia.is_some() {
            self.abrir_ajustes_en(super::PESTANA_IA);
            return;
        }
        // Desde ya, atenta a su nombre: el saludo lo explica.
        self.revisar_atento();
    }

    /// La X o Esc: por ahora no (vuelve a salir en el próximo arranque).
    pub(super) fn cerrar_bienvenida(&mut self) {
        self.aplicar_textos();
        self.bienvenida_cerrada = true;
        if self.preferencias().get_sonando() >= 0 {
            self.boca.callar();
        }
        self.preferencias().set_bienvenida(false);
        let _ = self.ajustes_ui.hide();
        self.cerrar(false);
    }

    // ───────────── abrir y cerrar ─────────────

    /// «Abre los ajustes» (dicho o escrito): todos, en su ventana.
    pub(super) fn abrir_ajustes(&mut self) {
        self.abrir_ajustes_en(-1);
    }

    /// Todos los ajustes (-1) o una sección (0 voz, 4 IA), en su propia ventana centrada. Mientras eliges no
    /// escucha (las muestras de voz no son órdenes) y la cápsula vuelve a su sitio.
    pub(super) fn abrir_ajustes_en(&mut self, pestana: i32) {
        if self.conversando {
            self.terminar_conversacion(false);
        }
        // Ya abierta: no se rellena (se perdería lo que estés escribiendo), solo se cambia de sección.
        if !self.ajustes_abiertos() {
            self.llenar_preferencias();
            self.llenar_salidas();
        }
        let p = self.preferencias();
        let pestana = self.seccion_por_version(pestana);
        if pestana >= 0 {
            p.set_pestana(pestana);
        }
        p.set_bienvenida(false);
        p.set_abierto(true);
        if self.modo == Modo::Entrada {
            self.ui.set_orden("".into());
            self.cerrar(false);
        }
        self.mostrar_ventana_ajustes();
        manos::sistema::anotar("AJUSTES", "abiertos");
    }

    /// El botón de ajustes de la píldora: abre o cierra debajo la tarjeta de ajustes rápidos.
    pub(super) fn alternar_ajustes(&mut self) {
        if self.modo == Modo::Entrada && self.ui.get_rapido_abierto() {
            self.ui.set_rapido_abierto(false);
            self.ajustar_tamano();
            return;
        }
        if self.modo != Modo::Entrada {
            if let Some(p) = ventana::ventana_al_frente(&self.ui) {
                self.previa = Some(p);
            }
            self.plegar.stop();
            self.poner_modo(Modo::Entrada);
            ventana::enfocar(&self.ui);
        }
        self.llenar_rapidos();
        self.ui.set_rapido_abierto(true);
        self.ajustar_tamano();
        self.pintar();
    }

    /// «Listo», la X o Esc: guarda lo escrito y cierra la ventana; vuelve a quedar atenta a su nombre.
    pub(super) fn cerrar_ajustes(&mut self) {
        self.plegar_ajustes();
        let _ = self.ajustes_ui.hide();
        manos::sistema::anotar("AJUSTES", "cerrados");
        self.revisar_atento();
        self.pintar();
    }

    pub(super) fn plegar_ajustes(&mut self) {
        self.aplicar_textos();
        if self.preferencias().get_sonando() >= 0 || self.preferencias().get_estado_clave() == estado::PROBANDO {
            self.boca.callar();
        }
        self.preferencias().set_abierto(false);
    }

    fn llenar_preferencias(&self) {
        let p = self.preferencias();
        let v = &self.config.voz;
        p.set_motor(i32::from(v.motor.trim().eq_ignore_ascii_case("fish")));
        p.set_voz(ajustes::indice_de_voz(&v.natural) as i32);
        p.set_velocidad(ajustes::indice_de_velocidad(v.velocidad) as i32);
        p.set_tiene_clave(voz::fish::clave_guardada().is_some());
        p.set_estado_clave(estado::NADA);
        p.set_clave("".into());
        p.set_fish_voz(v.fish_voz.as_str().into());
        p.set_sonando(-1);
        // Sin nombre elegido, el campo sale vacío: el nombre lo pones tú.
        p.set_nombre(if self.config.nombre_elegido { self.config.asistente.as_str() } else { "" }.into());
        p.set_persona(self.config.persona.as_str().into());
        p.set_personalidad(self.config.personalidad.as_str().into());
        p.set_forma(ajustes::indice_de_personalidad(&self.config.personalidad).map_or(-1, |i| i as i32));
        p.set_rapidez(ajustes::indice_de_rapidez(&self.config.cerebro.esfuerzo) as i32);
        p.set_atento_al_nombre(self.config.voz.atento_al_nombre);
        p.set_sin_preguntar(self.config.sin_preguntar);
        p.set_sin_nombre(self.config.voz.sin_nombre);
        self.mostrar_voces();
        self.mostrar_version();
        self.llenar_ia();
    }

    // ───────────── la voz ─────────────

    fn elegir_motor(&mut self, i: i32) {
        let motor = if i == 1 { "fish" } else { "natural" };
        self.preferencias().set_motor(i);
        self.preferencias().set_estado_clave(estado::NADA);
        if self.config.voz.motor != motor {
            self.config.voz.motor = motor.to_string();
            self.guardar_voz();
        }
        // Se oye cómo queda (con Fish Audio, solo si ya hay clave).
        if i == 0 || voz::fish::clave_guardada().is_some() {
            self.oir_muestra();
        }
    }

    fn elegir_voz_natural(&mut self, i: i32) {
        let Some(voz) = VOCES.get(i as usize) else { return };
        self.preferencias().set_voz(i);
        if self.config.voz.natural != *voz || self.config.voz.motor != "natural" {
            self.config.voz.natural = voz.to_string();
            self.config.voz.motor = "natural".to_string();
            self.guardar_voz();
        }
        self.oir_muestra();
    }

    fn elegir_velocidad(&mut self, i: i32) {
        let Some(v) = VELOCIDADES.get(i as usize).copied() else { return };
        self.preferencias().set_velocidad(i);
        if self.config.voz.velocidad != v {
            self.config.voz.velocidad = v;
            self.guardar_voz();
        }
        self.oir_muestra();
    }

    /// Las salidas conectadas ahora (altavoces, auriculares, la tele…) y cuál está elegida.
    fn llenar_salidas(&mut self) {
        let lista = voz::salidas::lista();
        let cortos = voz::salidas::cortos(&lista);
        let p = self.preferencias();
        let windows = lista.iter().position(|s| s.predeterminada).map(|i| cortos[i].clone()).unwrap_or_default();
        p.set_salida_windows(windows.into());
        let modelo: Vec<slint::SharedString> = cortos.iter().map(|c| c.as_str().into()).collect();
        p.set_salidas(std::rc::Rc::new(slint::VecModel::from(modelo)).into());
        let elegida = self.config.voz.salida.trim();
        p.set_salida(lista.iter().position(|s| !elegida.is_empty() && s.nombre == elegida).map_or(0, |i| i as i32 + 1));
        self.salidas = lista;
    }

    /// 0 = como Windows; 1… = esa salida. Se oye enseguida por donde quedó.
    fn elegir_salida(&mut self, i: i32) {
        let nombre = if i <= 0 {
            String::new()
        } else {
            let Some(s) = self.salidas.get(i as usize - 1) else { return };
            s.nombre.clone()
        };
        self.preferencias().set_salida(i.max(0));
        manos::sistema::anotar("AJUSTES", &format!("sueno por: {}", if nombre.is_empty() { "la salida de Windows" } else { &nombre }));
        if self.config.voz.salida != nombre {
            self.config.voz.salida = nombre;
            self.guardar_voz();
        }
        self.oir_muestra();
    }

    fn guardar_voz(&mut self) {
        self.guardar_config();
        self.ajustar_boca();
    }

    /// Dice una frase de muestra con la voz elegida (aunque las respuestas en voz alta estén apagadas: la pediste).
    fn oir_muestra(&mut self) {
        let con_fish = self.config.voz.motor == "fish" && voz::fish::clave_guardada().is_some();
        self.muestra += 1;
        self.muestra_en = Some(std::time::Instant::now());
        let id = self.muestra;
        let p = self.preferencias();
        if con_fish {
            p.set_sonando(-1);
            p.set_estado_clave(estado::PROBANDO);
        } else {
            p.set_sonando(ajustes::indice_de_voz(&self.config.voz.natural) as i32);
        }
        let idioma = self.sesion.idioma();
        let texto = con(idioma, Clave::MuestraDeVoz, &self.config.asistente);
        manos::sistema::anotar("AJUSTES", &format!("muestra de voz ({})", if con_fish { "Fish Audio" } else { &self.config.voz.natural }));
        self.boca.hablar(&texto, idioma, &self.config.voz.preferida, move || enviar(move |c| c.termino_muestra(id)));
    }

    fn termino_muestra(&mut self, id: u64) {
        if id != self.muestra {
            return;
        }
        let p = self.preferencias();
        p.set_sonando(-1);
        // Si Fish Audio falló ya lo dijo (fallo_fish): «funciona» solo si sigue probando.
        if p.get_estado_clave() == estado::PROBANDO {
            p.set_estado_clave(estado::FUNCIONA);
        }
    }

    fn fallo_fish(&mut self, error: String) {
        manos::sistema::anotar("AJUSTES", &format!("Fish Audio no habló: {error}"));
        self.preferencias().set_estado_clave(2 + i32::from(voz::fish::tipo_de_fallo(&error)));
    }

    // ───────────── la clave de Fish Audio ─────────────

    fn guardar_clave(&mut self, texto: String) {
        let clave = texto.trim();
        if clave.is_empty() {
            return;
        }
        let p = self.preferencias();
        if let Err(e) = voz::fish::guardar_clave(clave) {
            manos::sistema::anotar("AJUSTES", &format!("no pude guardar la clave de Fish Audio: {e}"));
            p.set_estado_clave(estado::OTRO_FALLO);
            return;
        }
        manos::sistema::anotar("AJUSTES", "clave de Fish Audio guardada en tu usuario de Windows");
        p.set_clave("".into());
        p.set_tiene_clave(true);
        p.set_estado_clave(estado::GUARDADA);
        p.set_motor(1);
        self.config.voz.motor = "fish".to_string();
        self.guardar_voz();
        // Se prueba en voz alta: así se sabe si funciona.
        self.oir_muestra();
    }

    /// «Pegar»: toma la clave copiada (sin atajos de teclado).
    fn pegar_clave(&mut self) {
        let copiada = portapapeles::texto().map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !t.contains(char::is_whitespace));
        match copiada {
            Some(clave) => self.guardar_clave(clave),
            None => self.preferencias().set_estado_clave(estado::SIN_CLAVE_COPIADA),
        }
    }

    /// «Probar»: guarda lo escrito (si hay) y lo dice en voz alta.
    fn probar_voz(&mut self) {
        let escrita = self.preferencias().get_clave().trim().to_string();
        if !escrita.is_empty() {
            self.guardar_clave(escrita);
        } else if voz::fish::clave_guardada().is_some() {
            self.oir_muestra();
        } else {
            self.pegar_clave();
        }
    }

    fn quitar_clave(&mut self) {
        let p = self.preferencias();
        if let Err(e) = voz::fish::borrar_clave() {
            manos::sistema::anotar("AJUSTES", &format!("no pude quitar la clave de Fish Audio: {e}"));
            p.set_estado_clave(estado::OTRO_FALLO);
            return;
        }
        // SAFETY: la variable del proceso solo la leen la voz y este hilo, y nadie la está leyendo ahora.
        unsafe { std::env::remove_var(voz::fish::VARIABLE_CLAVE) };
        manos::sistema::anotar("AJUSTES", "clave de Fish Audio quitada");
        p.set_tiene_clave(false);
        p.set_estado_clave(estado::NADA);
        self.ajustar_boca();
    }

    fn pagina_fish(&mut self) {
        manos::sistema::abrir_pagina(PAGINA_DE_CLAVES);
    }

    // ───────────── el asistente ─────────────

    /// Lo que escribes se aplica cuando dejas de escribir un momento (o al cerrar el panel).
    fn texto_cambiado(&mut self, campo: i32) {
        if campo == 2 {
            let forma = ajustes::indice_de_personalidad(&self.preferencias().get_personalidad());
            self.preferencias().set_forma(forma.map_or(-1, |i| i as i32));
        }
        self.textos.start(TimerMode::SingleShot, Duration::from_millis(800), || con_control(|c| c.aplicar_textos()));
    }

    pub(super) fn aplicar_textos(&mut self) {
        self.textos.stop();
        let p = self.preferencias();
        let nombre = p.get_nombre().trim().to_string();
        let persona = p.get_persona().trim().to_string();
        let personalidad = p.get_personalidad().trim().to_string();
        let fish_voz = ajustes::id_de_voz_fish(&p.get_fish_voz());
        let mut cambia_cerebro = false;
        // Nunca sin nombre: con un vídeo sonando hace falta para llamarlo. Escrito en los ajustes, queda elegido
        // (en la bienvenida, al pulsar «Empezar»).
        if !nombre.is_empty() && (nombre != self.config.asistente || !self.config.nombre_elegido) {
            if nombre != self.config.asistente {
                self.config.asistente = nombre;
                cambia_cerebro = true;
            }
            if !self.bienvenida_abierta() && !self.config.nombre_elegido {
                self.config.nombre_elegido = true;
                cambia_cerebro = true;
            }
        }
        if persona != self.config.persona {
            self.config.persona = persona;
            cambia_cerebro = true;
        }
        if !personalidad.is_empty() && personalidad != self.config.personalidad {
            self.config.personalidad = personalidad;
            cambia_cerebro = true;
        }
        let cambia_voz = fish_voz != self.config.voz.fish_voz;
        if cambia_voz {
            self.config.voz.fish_voz = fish_voz;
        }
        if self.aplicar_textos_ia() {
            cambia_cerebro = true;
        }
        if !cambia_cerebro && !cambia_voz {
            return;
        }
        manos::sistema::anotar("AJUSTES", "guardados los cambios del asistente");
        self.guardar_config();
        self.poner_nombre_en_ui();
        if cambia_voz {
            self.ajustar_boca();
        }
        if cambia_cerebro {
            self.cambiar_cerebro();
        }
    }

    fn elegir_forma(&mut self, i: i32) {
        let Some(texto) = ajustes::personalidades(self.config.idioma).get(i as usize).copied() else { return };
        let p = self.preferencias();
        p.set_forma(i);
        p.set_personalidad(texto.into());
        if self.config.personalidad != texto {
            self.config.personalidad = texto.to_string();
            self.guardar_config();
            self.cambiar_cerebro();
        }
    }

    /// General: atenta a su nombre desde el arranque (se aplica al cerrar los ajustes, que mientras tanto no escucha).
    pub(super) fn alternar_atento(&mut self) {
        self.config.voz.atento_al_nombre = !self.config.voz.atento_al_nombre;
        manos::sistema::anotar("AJUSTES", &format!("atenta a su nombre: {}", if self.config.voz.atento_al_nombre { "sí" } else { "no" }));
        self.preferencias().set_atento_al_nombre(self.config.voz.atento_al_nombre);
        self.ui.set_atento_al_nombre(self.config.voz.atento_al_nombre);
        self.guardar_config();
        // Desde la tarjeta rápida se aplica al momento (con la ventana de ajustes abierta, al cerrarla).
        self.revisar_atento();
    }

    /// Cumplir órdenes sin que la nombren (escucha abierta). Vale al momento, también si se había pasado a pedir el nombre.
    pub(super) fn alternar_sin_nombre(&mut self) {
        self.config.voz.sin_nombre = !self.config.voz.sin_nombre;
        manos::sistema::anotar("AJUSTES", &format!("órdenes sin su nombre: {}", if self.config.voz.sin_nombre { "sí" } else { "no" }));
        self.preferencias().set_sin_nombre(self.config.voz.sin_nombre);
        self.guardar_config();
        self.con_nombre_hasta = None;
        self.sesion.aguantar_ruidos(if self.config.voz.sin_nombre { 4 } else { 2 });
        self.ajustar_modo_nombre();
    }

    /// «Hacer sin preguntar». Mientras trabaja solo se puede quitar: así, lo que lea en una página no puede llevarla a
    /// pulsar ella misma el interruptor para saltarse la pregunta que le tocaba hacer.
    pub(super) fn alternar_sin_preguntar(&mut self) {
        if !self.config.sin_preguntar && self.sesion.ocupada() {
            return;
        }
        let si = !self.config.sin_preguntar;
        self.config.sin_preguntar = si;
        manos::sistema::anotar("AJUSTES", &format!("hacer sin preguntar: {}", if si { "sí" } else { "no" }));
        self.preferencias().set_sin_preguntar(si);
        self.ui.set_sin_preguntar(si);
        self.sesion.sin_preguntar(si);
        self.guardar_config();
        self.cambiar_cerebro();
    }

    pub(super) fn elegir_rapidez(&mut self, i: i32) {
        let Some(esfuerzo) = RAPIDEZ.get(i as usize).copied() else { return };
        self.preferencias().set_rapidez(i);
        self.ui.set_rapidez(i);
        if self.config.cerebro.esfuerzo != esfuerzo {
            self.config.cerebro.esfuerzo = esfuerzo.to_string();
            manos::sistema::anotar("AJUSTES", &format!("rapidez: esfuerzo «{}»", if esfuerzo.is_empty() { "low (lo más rápido)" } else { esfuerzo }));
            self.guardar_config();
            self.cambiar_cerebro();
        }
    }

    /// Al cambiar de idioma, una forma de ser de las listas pasa al idioma nuevo.
    pub(super) fn traducir_forma(&mut self, antes: nucleo::Idioma) {
        let Some(i) = ajustes::personalidades(antes).iter().position(|p| *p == self.config.personalidad.trim()) else { return };
        self.config.personalidad = ajustes::personalidades(self.config.idioma)[i].to_string();
        if self.ajustes_abiertos() {
            self.preferencias().set_personalidad(self.config.personalidad.as_str().into());
        }
    }

    /// El cerebro con la configuración nueva: ya mismo si está libre; si está trabajando, en cuanto termine
    /// (no se corta lo que está haciendo).
    pub(super) fn cambiar_cerebro(&mut self) {
        if self.sesion.ocupada() {
            self.cerebro_viejo = true;
            return;
        }
        self.cerebro_viejo = false;
        self.renovar_sesion();
        self.poner_cerebro();
    }

    /// Lo mira el vigía cada 2 s.
    pub(super) fn cerebro_al_dia(&mut self) {
        // Abriste tu llavero de claves después que a flexDive: ya se pueden usar.
        if plataforma::secretos::cambiaron() {
            self.cerebro_viejo = true;
            self.ajustar_boca();
        }
        if self.cerebro_viejo && !self.sesion.ocupada() {
            self.cambiar_cerebro();
        }
    }
}
