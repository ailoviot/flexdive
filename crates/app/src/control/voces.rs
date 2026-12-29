//! Las voces que conoce Aura (o como la llames): se guardan en `datos/voces.json`, solo como números y sin audio. Las
//! reglas están en `nucleo::quien`; aquí se decide cuándo aprender, qué hacer con cada voz y las opciones.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nucleo::escucha::{Juicio, juzgar, saluda};
use nucleo::AccionLocal;
use nucleo::locales::{Intencion, intencion};
use nucleo::oido_corregido::{ENTRE_PROGRAMAS, el_que_suena};
use nucleo::textos::{Clave, con};
use nucleo::quien::{Huella, PARA_CONOCERLA, Quien, Voces};

use super::Controlador;

fn archivo(config: &Path) -> PathBuf {
    config.with_file_name("voces.json")
}

/// Las voces guardadas (si el archivo falta o está roto, se empieza de cero).
pub(super) fn cargar(config: &Path) -> Voces {
    std::fs::read_to_string(archivo(config)).ok().and_then(|t| Voces::desde_json(&t)).unwrap_or_default()
}

/// ¿Hay una ventana abierta o, si se quiere, un programa instalado que se llame o suene así?
fn existe(nombre: &str, instalado: bool) -> bool {
    use manos::sistema;
    if !sistema::buscar_ventanas(nombre).is_empty() || !super::ventanas_que_suenan(nombre).is_empty() {
        return true;
    }
    let programas = if instalado { sistema::programas() } else { Vec::new() };
    manos::dominio::elegir_programa(&programas, nombre).is_some()
        || el_que_suena(nombre, programas.iter().map(|p| p.nombre.as_str()), ENTRE_PROGRAMAS).is_some()
}

fn se_cumple_aqui(orden: &str, asistente: &str) -> bool {
    fn segura(a: &AccionLocal) -> bool {
        match a {
            AccionLocal::AbrirPrograma { nombre } => existe(nombre, true),
            AccionLocal::Mostrar { nombre, abrir } => existe(nombre, false) || abrir.as_deref().is_some_and(segura),
            AccionLocal::Cerrar { nombre } | AccionLocal::CerrarSinGuardar { nombre } => !nombre.is_empty() && existe(nombre, false),
            AccionLocal::Serie(lista) => lista.iter().all(segura),
            _ => true,
        }
    }
    matches!(intencion(orden, asistente), Some(Intencion::Local(a)) if segura(&a))
}

impl Controlador {
    /// ¿Hace falta saber quién habla? Solo con la escucha abierta, la opción puesta y su modelo instalado.
    pub(super) fn mira_quien_habla(&self) -> bool {
        self.config.voz.sin_nombre && self.config.voz.solo_conocidas && self.rutas.modelo_huella.is_file()
    }

    /// `entre_voces`: lo dijo encima de otra voz (la tele).
    pub(super) fn quien_habla(&self, huella: Option<&Huella>, segundos: f32, entre_voces: bool) -> Quien {
        match (self.mira_quien_habla(), entre_voces) {
            (false, _) => Quien::Nadie,
            (true, true) => self.voces.quien_entre_voces(huella, segundos),
            (true, false) => self.voces.quien(huella, segundos),
        }
    }

    /// En reposo y sin que la nombren, ¿atiende esta orden? Si no se sabe de quién es, solo la que se cumple aquí mismo
    /// («pausa», «abre Paint») o la que llega recién terminada una conversación. Sin conocer aún ninguna voz, solo lo
    /// primero: «Quiero ver el expediente del caso», de una película, la tuvo 12 minutos moviendo el ratón (22-12).
    pub(super) fn vale_sin_nombre(&self, quien: Quien, huella: Option<&Huella>, orden: &str) -> bool {
        match quien {
            _ if !self.mira_quien_habla() => true,
            Quien::Conocida => true,
            Quien::Otra if self.voces.conocidas() > 0 => false,
            // Con alguna voz a medio aprender, otra distinta puede ser la de su dueño.
            Quien::Nadie | Quien::Otra => self.se_cumple_aqui(orden),
            Quien::Dudosa => {
                self.ultima_actividad.elapsed() < Duration::from_secs(60)
                    || self.se_cumple_aqui(orden)
                    || self.voces.se_le_acerca(huella)
            }
        }
    }

    /// ¿Se cumple sin la IA, y con seguridad? «Quiero ver el expediente del caso» parece pedir una ventana; si no hay ninguna
    /// ni un programa que se llame así, acabaría en la IA. «Ciérralo», sin decir qué, tampoco: cerraría la de delante.
    pub(super) fn se_cumple_aqui(&self, orden: &str) -> bool {
        se_cumple_aqui(orden, &self.config.asistente)
    }

    /// En una conversación, lo que solo quizá era para ella va a la IA si lo dijo una voz conocida: las frases sueltas de
    /// una película se le metían a mitad de la tarea (17 en una sola, 22-12).
    /// Con una voz dudosa, vale si se le acerca o si repite lo que acaba de atenderle: «siguiente presentación» se cumplía
    /// una vez sí y otra no (27-12).
    pub(super) fn vale_la_duda(&self, quien: Quien, huella: Option<&Huella>, texto: &str) -> bool {
        let repite = || {
            self.atendida.as_ref().is_some_and(|(t, cuando)| cuando.elapsed() < Duration::from_secs(120) && nucleo::escucha::repite(t, texto))
        };
        !self.mira_quien_habla() || quien == Quien::Conocida || quien == Quien::Dudosa && (self.voces.se_le_acerca(huella) || repite())
    }

    /// ¿Repite lo que acaba de descartar? Entonces era para ella.
    pub(super) fn insiste(&mut self, texto: &str) -> bool {
        let antes = self.descarto.replace((texto.to_string(), Instant::now()));
        let si = antes.is_some_and(|(t, cuando)| cuando.elapsed() < Duration::from_secs(60) && nucleo::escucha::repite(&t, texto));
        if si {
            self.descarto = None;
            manos::sistema::anotar("INSISTE", "me repiten la misma petición: la atiendo");
        }
        si
    }

    /// Descartó una petición porque no conoce la voz: enseña, sin hablar, que digan su nombre. En reposo, solo si no conoce
    /// a nadie y como mucho cada 10 minutos; conversando, siempre (si no, parece que se colgó).
    pub(super) fn pedir_el_nombre(&mut self, quien: Quien) {
        let hace_poco = self.pedido_el_nombre.is_some_and(|t| t.elapsed() < Duration::from_secs(600));
        // Si pudo ser su dueño, callar sin más parece que no oye.
        if !self.conversando && (hace_poco || self.voces.conocidas() > 0 && quien == Quien::Otra) {
            return;
        }
        self.pedido_el_nombre = Some(Instant::now());
        let aviso = con(self.sesion.idioma(), Clave::Atento, &self.config.asistente);
        self.avisar(nucleo::Quien::Aviso, aviso);
    }

    /// Cuánto se parece a las voces que tiene, para poder ajustar los límites con voces reales.
    pub(super) fn parecido(&self, huella: Option<&Huella>) -> String {
        huella.map_or("sin huella".into(), |h| format!("parecido {:.2}", self.voces.parecido(h)))
    }

    /// Aprende la voz de quien le habla. Con algo sonando no: podría ser eso. Cuenta quien la llama por su nombre y quien
    /// le pide algo que se cumple aquí mismo («abre Paint») o insiste (`para_ella`): hay quien nunca dice el nombre.
    pub(super) fn aprender_voz(&mut self, huella: Option<&Huella>, segundos: f32, texto: &str, para_ella: bool) {
        let Some(h) = huella.filter(|_| !self.suena_ahora() && !self.es_su_eco(texto)) else { return };
        let nombre = &self.config.asistente;
        let la_llamo = para_ella
            || nucleo::conversacion::empieza_con_nombre(texto, nombre)
                && (saluda(texto, nombre) || !matches!(juzgar(texto, nombre, self.sesion.idioma(), false, false), Juicio::Charla));
        let antes = self.voces.conocidas();
        if !self.voces.aprender(h, segundos, la_llamo) {
            return;
        }
        if self.voces.conocidas() > antes {
            manos::sistema::anotar("VOZ", "ya reconozco esta voz: sin mi nombre, solo atiendo a las que conozco");
        }
        self.guardar_voces();
        self.mostrar_voces();
    }

    fn guardar_voces(&self) {
        if let Err(e) = std::fs::write(archivo(&self.rutas.config), self.voces.a_json()) {
            manos::sistema::anotar("VOZ", &format!("no pude guardar las voces: {e}"));
        }
    }

    pub(super) fn mostrar_voces(&self) {
        let p = self.preferencias();
        p.set_puede_conocer_voces(self.rutas.modelo_huella.is_file());
        p.set_solo_conocidas(self.config.voz.solo_conocidas);
        p.set_voces_conocidas(self.voces.conocidas() as i32);
        p.set_voz_aprendida(self.voces.aprendidas() as i32);
        p.set_para_conocerla(PARA_CONOCERLA as i32);
    }

    pub(super) fn alternar_solo_conocidas(&mut self) {
        self.config.voz.solo_conocidas = !self.config.voz.solo_conocidas;
        manos::sistema::anotar("AJUSTES", &format!("solo voces conocidas: {}", if self.config.voz.solo_conocidas { "sí" } else { "no" }));
        self.guardar_config();
        self.mostrar_voces();
        // El oído se abre con o sin la huella: en reposo, se vuelve a abrir ya.
        if !self.conversando && self.atento {
            self.dejar_atento();
            self.revisar_atento();
        }
    }

    pub(super) fn olvidar_voces(&mut self) {
        self.voces = Voces::default();
        if let Err(e) = std::fs::remove_file(archivo(&self.rutas.config)) {
            manos::sistema::anotar("VOZ", &format!("no pude borrar las voces: {e}"));
        }
        manos::sistema::anotar("VOZ", "olvidé las voces que conocía");
        self.mostrar_voces();
    }
}

#[cfg(test)]
mod pruebas {
    use super::se_cumple_aqui;

    /// Frases de una película oídas el 22-12: ninguna puede llegar a la IA si no conoce la voz.
    #[test]
    fn una_pelicula_no_empieza_tareas() {
        for f in [
            "Quiero ver el expediente del caso.",
            "Vamos a ofrecer hoy.",
            "Tienes que verlo.",
            "Después quiero que traos cuatro botellas de ronda a la sacristea.",
            "Me gustaría pedirles un favor.",
            "Búscame un vídeo sobre podcast paranormal.",
            "Ciérralo.",
        ] {
            assert!(!se_cumple_aqui(f, "Aura"), "{f}");
        }
        assert!(se_cumple_aqui("Sube el volumen.", "Aura"));
        assert!(se_cumple_aqui("Necesito que habra YouTube", "Aura"));
    }
}
