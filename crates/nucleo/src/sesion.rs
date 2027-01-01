//! La sesión: qué está haciendo el asistente y qué se ve. Recibe entradas y devuelve efectos;
//! quien la usa (la app) ejecuta los efectos con los adaptadores (cerebro, voz, manos).

use serde_json::Value;

use crate::eventos::EventoCerebro;
use crate::idioma::Idioma;
use crate::gestos::Gesto;
use crate::locales::{self, AccionLocal, Intencion};
use crate::pasos;
use crate::recetas::{Instancia, Recetario};
use crate::textos::{Clave, con, t};
use crate::voz_texto::para_hablar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fase {
    Reposo,
    Escuchando,
    Pensando,
    Actuando,
    Permiso,
    Hablando,
}

/// Quién habla en el subtítulo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quien {
    Nadie,
    Persona,
    Asistente,
    Paso,
    Aviso,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vista {
    pub fase: Fase,
    pub quien: Quien,
    pub texto: String,
    /// Hay una pregunta de permiso esperando Sí o No.
    pub pregunta: bool,
    /// El cerebro está viendo la pantalla ahora mismo.
    pub viendo: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entrada {
    Orden { texto: String, ahora_ms: u64 },
    /// Con la escucha abierta, algo que quizá no era para ella: se le pregunta al cerebro sin que se note. Si contesta
    /// «[ruido]», no pasó nada; si actúa o contesta, sigue como una orden.
    Duda { texto: String, ahora_ms: u64 },
    /// Su dueño sigue hablando justo después de que lo atendiera, sin forma clara de orden: se atiende como una orden que
    /// continúa lo anterior, a la vista y con la pantalla. Si no era para ella, contesta «[ruido]».
    Sigue { texto: String, ahora_ms: u64 },
    /// La saludó o la llamó sin pedirle nada («hola», «¿me escuchas?»): contesta en el acto que escucha.
    Saludo,
    /// El modelo `de` se quedó sin cupo y `a` sigue con la misma orden: se ve un momento, sin interrumpir.
    Relevo { de: String, a: String, sin_cupo: bool },
    Cerebro(EventoCerebro),
    Respuesta { si: bool, ahora_ms: u64 },
    Freno,
    EmpezoAEscuchar,
    /// Se dejó de escuchar sin frase (la persona se puso a escribir o lo apagó).
    DejoDeEscuchar,
    Oido { resultado: Result<String, String>, ahora_ms: u64 },
    TerminoDeHablar,
    Local { accion: AccionLocal, resultado: Result<bool, String> },
    /// Acabó una receta (`Efecto::HacerReceta` con este `id`): `Ok` si salió entera; `Err` con el informe de las
    /// manos si falló un paso o el adelanto no abrió nada (vacío: no se pudo ni empezar). Si la persona la frenó,
    /// basta con `Freno` (lo que llegue después no cuenta).
    Receta { id: u64, resultado: Result<(), String>, ahora_ms: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Efecto {
    /// Lanzar el cerebro. `continuar`: hay conversación fresca (`None`: empieza de cero); trae lo último que
    /// hablaron (vacío si no hay nada que contar), para ponerlo delante de la orden: la conversación del cerebro se
    /// renueva tras cada orden (`Efecto::Renovar`), así que es su memoria.
    /// `mirar`: mandarle la pantalla de este momento (no, si un adelanto la está cambiando).
    PedirAlCerebro { orden: String, continuar: Option<String>, mirar: bool },
    /// Acabó una orden: preparar ya una conversación limpia para la siguiente (sin las capturas de esta, que harían
    /// cada vuelta más lenta). Lo que importa de lo hablado viaja en `continuar`.
    Renovar,
    DetenerCerebro,
    /// Lo que dices mientras trabaja: sigue o corrige la orden en curso. Se le pasa sin frenarlo.
    AgregarAlCerebro { texto: String },
    Hablar(String),
    Callar,
    DejarDeEscuchar,
    /// Se oyen voces que no son para él (otra conversación, la tele): desde ahora solo cuentan las frases que
    /// empiezan con su nombre (como con música de fondo), hasta que termine la conversación.
    SoloConNombre,
    /// La persona le pidió que se cierre ella misma.
    Cerrarse,
    /// La persona le pidió que descanse: termina la conversación y queda atenta a su nombre.
    Dormirse,
    Local(AccionLocal),
    /// El plan del cerebro salió entero: se dice (si `hablar`) y se anota ya lo que dejó dicho para ese caso.
    Anticipar { texto: String, hablar: bool },
    /// Repetir sin la IA lo que ya salió bien (una receta, `patron` es para el registro): primero `adelanto` si lo
    /// hay (como un `Local`, igual que la vez que se aprendió), luego `plan` con las manos (`{"pasos": [...]}`, el
    /// formato de `hacer_pasos`, sin captura al final). Al acabar, la app manda `Entrada::Receta` con este `id`; lo
    /// que se dice al final lo pone la sesión.
    HacerReceta { id: u64, adelanto: Option<AccionLocal>, plan: Value, patron: String },
    /// Se aprendió una receta (`patron`, p. ej. «busca {1} en wikipedia», de `orden`): anotarla y guardar las recetas.
    AprenderReceta { orden: String, patron: String },
    /// Las recetas cambiaron (se usó o se olvidó una): guardar `Sesion::recetas()`.
    GuardarRecetas,
}

/// Lo que va delante de una `Duda` (ver las instrucciones del cerebro).
pub const QUIZA: &str = "[Quizá no te hablan a ti]";
/// Lo que va delante de un `Sigue`.
pub const SIGUE: &str = "[Sigue hablándote]";

/// Una orden que atiende el cerebro, para aprenderla como receta si sale entera a la primera.
#[derive(Clone, Debug)]
struct Turno {
    /// Lo que dijo la persona, entero (con lo que adelantó la acción local).
    orden: String,
    /// Lo que se abrió sin la IA antes de pedirle el resto («abre Word y…»).
    adelanto: Option<AccionLocal>,
    /// ¿Lo abrió? (`None`: aún no se sabe).
    adelanto_abrio: Option<bool>,
    /// Herramientas que usó el cerebro (nombre corto), en orden.
    usadas: Vec<String>,
    /// La entrada de su `hacer_pasos`, si fue lo primero que usó.
    plan: Option<Value>,
    /// Lo que abrió con `abrir`, si fue lo primero que usó.
    abierto: Option<Abierto>,
    /// Su plan salió entero y ya se dijo lo que dejó dicho.
    hecho: bool,
    /// Lo que se dijo al acabar su acción (`al_terminar`), sin esperar su respuesta final.
    dicho: Option<String>,
    /// No se aprende: se le agregó algo a mitad, es la respuesta a un permiso o sigue una receta que falló.
    descartado: bool,
}

/// Lo que el cerebro abrió con la herramienta `abrir` (sin argumentos: el plan de las manos abre sin ellos).
#[derive(Clone, Debug)]
struct Abierto {
    objetivo: String,
    /// ¿Lo abrió Windows? Las manos responden «Abierto: …»; si lo buscó en el menú Inicio, no se sabe qué abrió.
    bien: Option<bool>,
    /// Lo que esperó después con `esperar`, en segundos.
    espera: Option<f64>,
}

impl Turno {
    fn nuevo(orden: String, adelanto: Option<AccionLocal>, descartado: bool) -> Turno {
        Turno {
            orden,
            adelanto,
            adelanto_abrio: None,
            usadas: Vec::new(),
            plan: None,
            abierto: None,
            hecho: false,
            dicho: None,
            descartado,
        }
    }

    /// El cerebro usa una herramienta.
    fn uso(&mut self, herramienta: &str, entrada: &Value) {
        self.usadas.push(herramienta.to_string());
        match (self.usadas.len(), herramienta) {
            (1, "hacer_pasos") => self.plan = Some(entrada.clone()),
            (1, "abrir") => {
                let objetivo = entrada.get("objetivo").and_then(Value::as_str).map_or("", str::trim);
                let argumentos = entrada
                    .get("argumentos")
                    .is_some_and(|a| !a.is_null() && a.as_str().is_none_or(|s| !s.trim().is_empty()));
                // Con `ver`, miró lo abierto para contestar: lo que dijo depende de la pantalla, no se aprende.
                let ver = entrada.get("ver").and_then(Value::as_bool) == Some(true);
                if !objetivo.is_empty() && !argumentos && !ver {
                    self.abierto = Some(Abierto { objetivo: objetivo.to_string(), bien: None, espera: None });
                }
            }
            (_, "esperar") => {
                if let Some(a) = self.abierto.as_mut() {
                    let s = entrada.get("segundos").and_then(Value::as_f64).unwrap_or(0.0);
                    a.espera = Some(a.espera.unwrap_or(0.0).max(s));
                }
            }
            _ => {}
        }
    }

    /// Lo que devolvió la herramienta en curso.
    fn resultado(&mut self, error: bool, texto: &str) {
        if self.usadas.len() == 1 {
            if let Some(a) = self.abierto.as_mut().filter(|a| a.bien.is_none()) {
                a.bien = Some(!error && texto.trim_start().starts_with("Abierto"));
            }
        }
    }

    /// Solo abrió una cosa con `abrir` y salió bien (como mucho, después esperó a que cargara).
    fn solo_abrio(&self) -> Option<&Abierto> {
        let a = self.abierto.as_ref().filter(|a| a.bien == Some(true))?;
        (self.usadas.len() <= 3 && self.usadas[1..].iter().all(|h| h == "esperar")).then_some(a)
    }
}

/// La receta que están haciendo las manos.
#[derive(Clone, Debug)]
struct EnCurso {
    id: u64,
    orden: String,
    al_terminar: String,
}

/// ¿Es el resultado de un plan (`hacer_pasos`) que salió entero? Las manos lo empiezan con «Hecho».
fn plan_hecho(herramienta: &str, resultado: &str) -> bool {
    pasos::nombre_corto(herramienta) == "hacer_pasos" && resultado.trim_start().starts_with("Hecho")
}

/// La marca con la que el cerebro dice «eso no era para mí» (ver las instrucciones): no se dice en voz alta.
pub fn es_ruido(respuesta: &str) -> bool {
    let r = respuesta.to_lowercase();
    r.contains("[ruido]") || r.contains("[noise]") || pide_cierre(&r).is_some()
}

/// Las otras marcas del cerebro: la persona le pidió que se cierre («[cerrar]») o que descanse («[dormir]») con unas
/// palabras que aquí no se conocían. Las cumple la app: el cerebro no ve la cápsula en sus capturas.
fn pide_cierre(respuesta: &str) -> Option<Efecto> {
    let r = respuesta.to_lowercase();
    if r.contains("[cerrar]") {
        Some(Efecto::Cerrarse)
    } else if r.contains("[dormir]") {
        Some(Efecto::Dormirse)
    } else {
        None
    }
}

pub struct Sesion {
    idioma: Idioma,
    asistente: String,
    hablar: bool,
    memoria_ms: u64,
    vista: Vista,
    conversacion: Option<String>,
    ultima_orden_ms: Option<u64>,
    herramienta_en_curso: Option<String>,
    /// El cerebro está trabajando (también mientras una acción local adelanta el primer paso).
    cerebro_activo: bool,
    /// Una orden que se intentó cumplir al instante y, si no se pudo (no hay programa con ese nombre), va al
    /// cerebro tal cual. El `bool`: es una orden propia de la persona (no la respuesta a un permiso).
    local_pendiente: Option<(String, u64, bool)>,
    /// Respuestas seguidas del cerebro con «[ruido]» (lo oído no era para él).
    ruidos_seguidos: u32,
    /// Cuántos seguidos hacen falta para pasar a «solo con mi nombre».
    ruidos_max: u32,
    /// El cerebro está mirando si lo oído era para ella (`Entrada::Duda`): en pantalla no se nota.
    en_duda: Option<String>,
    /// Lo que el cerebro pidió decir si su plan (`hacer_pasos`) sale entero.
    al_terminar: Option<String>,
    /// Ya se dijo la respuesta anticipada de este turno: la final del cerebro no se repite.
    anticipada: bool,
    /// Lo que ya salió bien una vez y se repite sin la IA.
    recetario: Recetario,
    /// Se aprenden y se usan recetas.
    con_recetas: bool,
    /// La orden que atiende el cerebro, por si sale entera y se aprende.
    turno: Option<Turno>,
    /// La receta que están haciendo las manos.
    receta: Option<EnCurso>,
    /// Lo que dijiste mientras se hacía una receta (tarda un momento): va al acabar.
    tras_receta: Vec<String>,
    /// Lo último que hablaron (orden, lo que dijo el asistente), lo más reciente al final.
    recuerdo: Vec<(String, String)>,
    /// La orden que atiende el cerebro, para recordarla al acabar.
    orden_en_curso: Option<String>,
    /// Lo que ya se dijo en este turno antes de su respuesta final (lo anticipado o una pregunta de permiso).
    dicho_en_el_turno: Option<String>,
    sin_preguntar: bool,
}

/// Cuántos intercambios se le recuerdan al cerebro.
const RECUERDO_MAX: usize = 3;

/// ¿Se puede decir ya lo que el cerebro dejó dicho (`al_terminar`) al acabar esta herramienta, sin esperar otra
/// vuelta suya? Solo si salió bien de verdad: el plan entero («Hecho…»), lo abierto por Windows («Abierto…», no lo
/// buscado en el menú Inicio) o una acción de un paso que no avisa de nada a medias.
pub fn cierra_la_orden(herramienta: &str, error: bool, resultado: &str) -> bool {
    if error {
        return false;
    }
    let r = resultado.trim_start();
    match pasos::nombre_corto(herramienta) {
        "hacer_pasos" => r.starts_with("Hecho"),
        // «Paint ya estaba abierto» también la cierra; que hubiera que buscarlo en Inicio, no.
        "abrir" => r.starts_with("Abierto") || r.contains("ya estaba abierto") || r.starts_with("Ya se acaba de abrir"),
        "dibujar" => r.starts_with("Dibujadas"),
        "crear" => r.starts_with("Creado"),
        "cambiar_creacion" => r.starts_with("Cambiado"),
        "poner_video" | "teclas" | "pulsar_control" | "escribir" | "cerrar_pestana" => !r.to_lowercase().contains("no pude"),
        _ => false,
    }
}

impl Sesion {
    pub fn nueva(idioma: Idioma, asistente: &str, hablar: bool, minutos_de_memoria: u32) -> Sesion {
        Sesion {
            idioma,
            asistente: asistente.to_string(),
            hablar,
            memoria_ms: minutos_de_memoria as u64 * 60_000,
            vista: Vista { fase: Fase::Reposo, quien: Quien::Nadie, texto: String::new(), pregunta: false, viendo: false },
            conversacion: None,
            ultima_orden_ms: None,
            herramienta_en_curso: None,
            cerebro_activo: false,
            local_pendiente: None,
            ruidos_seguidos: 0,
            ruidos_max: 2,
            en_duda: None,
            al_terminar: None,
            anticipada: false,
            recetario: Recetario::default(),
            con_recetas: true,
            turno: None,
            receta: None,
            tras_receta: Vec::new(),
            recuerdo: Vec::new(),
            orden_en_curso: None,
            dicho_en_el_turno: None,
            sin_preguntar: false,
        }
    }

    /// Las recetas aprendidas (para guardarlas en `datos/recetas.json` o contarlas).
    pub fn recetas(&self) -> &Recetario {
        &self.recetario
    }

    /// Las recetas guardadas, al arrancar.
    pub fn poner_recetas(&mut self, recetario: Recetario) {
        self.recetario = recetario;
    }

    pub fn olvidar_recetas(&mut self) {
        self.recetario.olvidar_todo();
    }

    /// Aprender y usar recetas (sí por defecto). Apagado, todo lo que no es local va a la IA, como antes.
    pub fn cambiar_recetas(&mut self, activas: bool) {
        self.con_recetas = activas;
    }

    /// Con la escucha abierta se le cuela más charla sin que sea la tele: aguanta más antes de pedir su nombre.
    pub fn aguantar_ruidos(&mut self, cuantos: u32) {
        self.ruidos_max = cuantos.max(1);
    }

    /// Cuántas veces seguidas lo oído no era para ella.
    pub fn ruidos_seguidos(&self) -> u32 {
        self.ruidos_seguidos
    }

    pub fn vista(&self) -> &Vista {
        &self.vista
    }

    pub fn ocupada(&self) -> bool {
        matches!(self.vista.fase, Fase::Pensando | Fase::Actuando)
    }

    /// ¿Ya se dijo la respuesta de la orden en curso? (el plan salió entero; solo falta el cierre del cerebro).
    pub fn ya_respondio(&self) -> bool {
        self.anticipada
    }

    pub fn idioma(&self) -> Idioma {
        self.idioma
    }

    pub fn cambiar_idioma(&mut self, idioma: Idioma) {
        self.idioma = idioma;
    }

    /// «Hacer sin preguntar»: lo que la persona pidió no espera su Sí.
    pub fn sin_preguntar(&mut self, si: bool) {
        self.sin_preguntar = si;
    }

    pub fn cambiar_voz(&mut self, hablar: bool) {
        self.hablar = hablar;
    }

    fn mostrar(&mut self, fase: Fase, quien: Quien, texto: impl Into<String>) {
        self.vista = Vista { fase, quien, texto: texto.into(), pregunta: false, viendo: false };
    }

    pub fn aplicar(&mut self, entrada: Entrada) -> Vec<Efecto> {
        // ¿Abrió lo que se adelantó a la IA? Si no, ese turno no se aprende.
        if let Entrada::Local { accion, resultado } = &entrada {
            if let Some(turno) = self.turno.as_mut().filter(|t| t.adelanto.as_ref() == Some(accion)) {
                turno.adelanto_abrio = Some(*resultado == Ok(true));
            }
        }
        // Te dirigiste a ella: las dudas de antes (la tele) ya no cuentan.
        if matches!(entrada, Entrada::Saludo | Entrada::EmpezoAEscuchar) {
            self.ruidos_seguidos = 0;
        }
        match entrada {
            Entrada::Orden { texto, ahora_ms } => self.orden(texto, ahora_ms),
            Entrada::Duda { texto, ahora_ms } => self.duda(texto, ahora_ms),
            Entrada::Sigue { texto, ahora_ms } => self.sigue(texto, ahora_ms),
            Entrada::Saludo => self.saludo(),
            Entrada::Relevo { de, a, sin_cupo } => {
                // Una duda no se nota; y si ya no hay orden en marcha, no hay nada que contar.
                if self.en_duda.is_none() && self.ocupada() {
                    let aviso = if sin_cupo { con(self.idioma, Clave::SigoCon, &a).replace("{y}", &de) } else { format!("{de} → {a}") };
                    self.mostrar(Fase::Pensando, Quien::Aviso, aviso);
                }
                vec![]
            }
            Entrada::Oido { resultado: Ok(texto), ahora_ms } if !texto.trim().is_empty() => self.orden(texto, ahora_ms),
            Entrada::Oido { resultado, .. } => {
                let aviso = resultado.err().unwrap_or_else(|| t(self.idioma, Clave::NoOi).to_string());
                self.mostrar(Fase::Reposo, Quien::Aviso, aviso);
                vec![]
            }
            Entrada::EmpezoAEscuchar => {
                self.mostrar(Fase::Escuchando, Quien::Asistente, t(self.idioma, Clave::Escuchando));
                vec![Efecto::Callar]
            }
            Entrada::DejoDeEscuchar => {
                if self.vista.fase == Fase::Escuchando {
                    self.mostrar(Fase::Reposo, Quien::Nadie, "");
                }
                vec![]
            }
            Entrada::Cerebro(e) => self.evento(e),
            Entrada::Respuesta { si, ahora_ms } => {
                if self.vista.fase != Fase::Permiso {
                    return vec![];
                }
                let clave = if si { Clave::Confirmo } else { Clave::Cancelado };
                self.orden_de(t(self.idioma, clave).to_string(), ahora_ms, false)
            }
            Entrada::Freno => {
                self.en_duda = None;
                self.herramienta_en_curso = None;
                self.cerebro_activo = false;
                self.turno = None;
                self.receta = None;
                self.tras_receta.clear();
                self.mostrar(Fase::Reposo, Quien::Aviso, t(self.idioma, Clave::Detenido));
                vec![Efecto::DetenerCerebro, Efecto::Callar, Efecto::DejarDeEscuchar]
            }
            Entrada::TerminoDeHablar => {
                if self.vista.fase == Fase::Hablando {
                    self.vista.fase = Fase::Reposo;
                }
                vec![]
            }
            Entrada::Local {
                accion:
                    AccionLocal::AbrirPrograma { .. }
                    | AccionLocal::ReproducirYouTube { .. }
                    | AccionLocal::Mostrar { .. }
                    | AccionLocal::Cerrar { .. }
                    | AccionLocal::CerrarSinGuardar { .. }
                    | AccionLocal::Pantalla(_)
                    | AccionLocal::Serie(_),
                resultado: Ok(false),
            } => {
                // No hay programa con ese nombre (o YouTube no respondió): lo resuelve el cerebro con la orden completa.
                let pendiente = self.local_pendiente.take();
                match pendiente {
                    Some((orden, ahora_ms, propia)) if !self.cerebro_activo && self.vista.fase == Fase::Actuando => {
                        // Si ya salió bien con la IA otra vez, se repite sin ella.
                        if let Some(e) = self.receta_para(&orden, propia) {
                            return vec![e];
                        }
                        self.vista.fase = Fase::Pensando;
                        let pedido = self.pedir(orden.clone(), true, ahora_ms);
                        self.turno = Some(Turno::nuevo(orden, None, !propia));
                        vec![pedido]
                    }
                    _ => vec![],
                }
            }
            Entrada::Local { accion, resultado } => {
                self.local_pendiente = None;
                let texto = match resultado {
                    Ok(true) => texto_hecho(self.idioma, &accion),
                    Ok(false) => match &accion {
                        a if a.es_de_medios() => t(self.idioma, Clave::NadaSonando).to_string(),
                        AccionLocal::Mostrar { nombre, .. }
                        | AccionLocal::Cerrar { nombre }
                        | AccionLocal::CerrarSinGuardar { nombre }
                            if !nombre.is_empty() =>
                        {
                            con(self.idioma, Clave::NoEncontre, nombre)
                        }
                        AccionLocal::Cerrar { .. } | AccionLocal::CerrarSinGuardar { .. } => {
                            con(self.idioma, Clave::NoEncontre, t(self.idioma, Clave::LaVentana))
                        }
                        _ => texto_hecho(self.idioma, &accion),
                    },
                    Err(e) => con(self.idioma, Clave::Fallo, &e),
                };
                if self.cerebro_activo {
                    // Fue el adelanto: el cerebro sigue, solo se cuenta el paso.
                    if self.ocupada() {
                        self.mostrar(Fase::Actuando, Quien::Paso, texto);
                    }
                } else if self.vista.fase == Fase::Actuando {
                    self.mostrar(Fase::Reposo, Quien::Asistente, texto);
                }
                vec![]
            }
            Entrada::Receta { id, resultado, ahora_ms } => self.receta_hecha(id, resultado, ahora_ms),
        }
    }

    fn saludo(&mut self) -> Vec<Efecto> {
        // Trabajando o esperando un sí, la cápsula ya muestra en qué está.
        if self.ocupada() || self.vista.fase == Fase::Permiso {
            return vec![];
        }
        let mut efectos = vec![Efecto::Callar];
        if self.en_duda.take().is_some() {
            self.cerebro_activo = false;
            efectos.push(Efecto::DetenerCerebro);
        }
        let texto = t(self.idioma, Clave::Escuchando);
        self.mostrar(if self.hablar { Fase::Hablando } else { Fase::Escuchando }, Quien::Asistente, texto);
        if self.hablar {
            efectos.push(Efecto::Hablar(format!("{}.", texto.trim_end_matches(['…', '.']))));
        }
        efectos
    }

    fn duda(&mut self, texto: String, ahora_ms: u64) -> Vec<Efecto> {
        let texto = texto.trim().to_string();
        if texto.is_empty() || self.vista.fase == Fase::Permiso {
            return vec![];
        }
        // Trabajando, puede ser una corrección («en azul», «la otra»): el cerebro decide si le sirve.
        if self.ocupada() {
            if self.cerebro_activo {
                if let Some(turno) = self.turno.as_mut() {
                    turno.descartado = true;
                }
                return vec![Efecto::AgregarAlCerebro { texto: format!("{QUIZA} {texto}") }];
            }
            return vec![];
        }
        let mut efectos: Vec<Efecto> = self.cerrar_turno(None, false).into_iter().collect();
        if self.cerebro_activo {
            efectos.push(Efecto::DetenerCerebro);
        }
        self.turno = None;
        self.en_duda = Some(texto.clone());
        // Sin captura: si no era para ella, la pantalla no tiene por qué salir del PC.
        let pedido = self.pedir(format!("{QUIZA} {texto}"), false, ahora_ms);
        self.orden_en_curso = Some(pasos::recortar(&texto, 300));
        efectos.push(pedido);
        efectos
    }

    fn sigue(&mut self, texto: String, ahora_ms: u64) -> Vec<Efecto> {
        if self.ocupada() || self.vista.fase == Fase::Permiso {
            return self.duda(texto, ahora_ms);
        }
        let mut efectos = self.orden_de(texto, ahora_ms, false);
        for e in &mut efectos {
            if let Efecto::PedirAlCerebro { orden, .. } = e {
                *orden = format!("{SIGUE} {orden}");
            }
        }
        efectos
    }

    fn orden(&mut self, texto: String, ahora_ms: u64) -> Vec<Efecto> {
        self.orden_de(texto, ahora_ms, true)
    }

    /// `propia`: la dijo la persona como orden (no es el «Sí, hazlo» de un permiso, que depende de lo de antes):
    /// puede hacerse con una receta y aprenderse.
    fn orden_de(&mut self, texto: String, ahora_ms: u64, propia: bool) -> Vec<Efecto> {
        let texto = texto.trim().to_string();
        if texto.is_empty() {
            return vec![];
        }
        let mut efectos = vec![Efecto::Callar];
        // Estaba mirando si lo de antes era para ella: ya da igual, va esto.
        if self.en_duda.take().is_some() {
            self.cerebro_activo = false;
            efectos.push(Efecto::DetenerCerebro);
        }
        if self.cerebro_activo && self.ocupada() {
            let fase = self.vista.fase;
            self.mostrar(fase, Quien::Persona, texto.clone());
            match locales::intencion(&texto, &self.asistente) {
                // Algo inmediato (pausa, volumen): se hace ya y el cerebro sigue con lo suyo.
                Some(Intencion::Local(accion)) if accion.es_de_medios() => efectos.push(Efecto::Local(accion)),
                // Lo demás sigue o corrige lo que estaba haciendo: se le pasa sin frenarlo (no te corta).
                _ => {
                    if let Some(turno) = self.turno.as_mut() {
                        turno.descartado = true;
                    }
                    efectos.push(Efecto::AgregarAlCerebro { texto });
                }
            }
            return efectos;
        }
        if self.receta.is_some() && self.ocupada() {
            let fase = self.vista.fase;
            self.mostrar(fase, Quien::Persona, texto.clone());
            match locales::intencion(&texto, &self.asistente) {
                Some(Intencion::Local(accion)) if accion.es_de_medios() => efectos.push(Efecto::Local(accion)),
                // La receta tarda un momento: lo demás va en cuanto acabe.
                _ => self.tras_receta.push(texto),
            }
            return efectos;
        }
        // Lo anterior ya se dijo (su plan salió entero) y la persona pasó a otra cosa: se aprende ya.
        efectos.extend(self.cerrar_turno(None, false));
        let detener = self.ocupada();
        let cerebro_seguia = self.cerebro_activo;
        if detener {
            efectos.push(Efecto::DetenerCerebro);
        }
        self.mostrar(Fase::Pensando, Quien::Persona, texto.clone());
        self.cerebro_activo = false;
        self.local_pendiente = None;
        self.receta = None;
        self.tras_receta.clear();
        let (orden, mirar, adelanto) = match locales::intencion(&texto, &self.asistente) {
            Some(Intencion::Local(accion)) => {
                self.vista.fase = Fase::Actuando;
                self.local_pendiente = Some((texto, ahora_ms, propia));
                efectos.push(Efecto::Local(accion));
                return efectos;
            }
            Some(Intencion::Adelanto { accion, resto }) => {
                if let Some(e) = self.receta_para(&texto, propia) {
                    // El cerebro aún cerraba su turno anterior: que no se cruce con la receta.
                    if cerebro_seguia && !detener {
                        efectos.push(Efecto::DetenerCerebro);
                    }
                    efectos.push(e);
                    return efectos;
                }
                self.vista.fase = Fase::Actuando;
                efectos.push(Efecto::Local(accion.clone()));
                (resto, false, Some(accion))
            }
            None => {
                if let Some(e) = self.receta_para(&texto, propia) {
                    if cerebro_seguia && !detener {
                        efectos.push(Efecto::DetenerCerebro);
                    }
                    efectos.push(e);
                    return efectos;
                }
                (texto.clone(), true, None)
            }
        };
        efectos.push(self.pedir(orden, mirar, ahora_ms));
        self.turno = Some(Turno::nuevo(texto, adelanto, !propia));
        efectos
    }

    /// Si ya hay receta para esta orden, se hace con ella, sin la IA.
    fn receta_para(&mut self, texto: &str, propia: bool) -> Option<Efecto> {
        if !propia || !self.con_recetas {
            return None;
        }
        let Instancia { id, adelanto, plan, al_terminar, patron } = self.recetario.buscar(texto, &self.asistente)?;
        self.vista.fase = Fase::Actuando;
        self.receta = Some(EnCurso { id, orden: texto.to_string(), al_terminar });
        Some(Efecto::HacerReceta { id, adelanto, plan, patron })
    }

    /// Acabó la receta que hacían las manos.
    fn receta_hecha(&mut self, id: u64, resultado: Result<(), String>, ahora_ms: u64) -> Vec<Efecto> {
        // Si se frenó o llegó otra orden por medio, ya no cuenta.
        if self.receta.as_ref().is_none_or(|r| r.id != id) {
            return vec![];
        }
        let Some(hecha) = self.receta.take() else { return vec![] };
        let pendiente = std::mem::take(&mut self.tras_receta);
        match resultado {
            Ok(()) => {
                self.recetario.usada(id);
                let mut efectos = vec![Efecto::GuardarRecetas];
                if !pendiente.is_empty() {
                    // Mientras tanto dijiste otra cosa: va ya (y no se te habla encima).
                    self.vista.fase = Fase::Reposo;
                    efectos.extend(self.orden(pendiente.join(" "), ahora_ms));
                    return efectos;
                }
                let dicho = pasos::recortar(&hecha.al_terminar, 160);
                let hablar = self.hablar && !dicho.is_empty();
                self.mostrar(if hablar { Fase::Hablando } else { Fase::Reposo }, Quien::Asistente, dicho.clone());
                if hablar {
                    efectos.push(Efecto::Hablar(para_hablar(&dicho)));
                }
                efectos
            }
            Err(informe) => {
                // Ya no sirve (cambió el programa o la pantalla): se olvida y sigue el cerebro desde donde quedó.
                self.recetario.fallo(id);
                let informe = informe.trim();
                let orden = if informe.is_empty() {
                    hecha.orden.clone()
                } else {
                    format!(
                        "{}\n\n(Ya intenté hacerlo sin ti, repitiendo el plan que salió bien la otra vez, y no salió \
entero. Lo que pasó:\n{informe})",
                        hecha.orden
                    )
                };
                self.mostrar(Fase::Pensando, Quien::Persona, hecha.orden.clone());
                let mut efectos = vec![Efecto::GuardarRecetas, self.pedir(orden, true, ahora_ms)];
                // Si siguió desde la mitad, su plan no es la receta entera: no se aprende.
                self.turno = Some(Turno::nuevo(hecha.orden, None, !informe.is_empty()));
                if !pendiente.is_empty() {
                    efectos.push(Efecto::AgregarAlCerebro { texto: pendiente.join(" ") });
                }
                efectos
            }
        }
    }

    /// Acabó la orden que atendía el cerebro: si salió entera a la primera con un solo plan (`hacer_pasos`, sin
    /// mirar ni leer la pantalla), o abriendo una sola cosa (`abrir`, quizá con `esperar` después), se aprende como
    /// receta. `respuesta`: la final del cerebro (`None` si la persona ya pasó a otra cosa antes de que llegara).
    fn cerrar_turno(&mut self, respuesta: Option<&str>, error: bool) -> Option<Efecto> {
        let turno = self.turno.take()?;
        let abrio = turno.adelanto.is_none() || turno.adelanto_abrio == Some(true);
        // En los idiomas que viven en su archivo aún no se sabe qué palabras señalan la pantalla («ese», «ahí»): no se
        // aprende, para no repetir algo que solo valía entonces.
        if !self.con_recetas || crate::paquetes::paquete(self.idioma).is_some() || turno.descartado || error || !abrio {
            return None;
        }
        let adelanto = turno.adelanto.as_ref();
        let aprendida = if let Some(plan) = turno.plan.as_ref().filter(|_| turno.usadas.len() == 1 && turno.hecho) {
            // Una respuesta final con algo más que un «Listo» es una sorpresa (algo pidió permiso, salió distinto).
            if respuesta.is_some_and(|r| es_ruido(r) || r.split_whitespace().count() > 4) {
                return None;
            }
            self.recetario.aprender(&turno.orden, &self.asistente, plan, adelanto)
        } else if let (Some(a), Some(dicho)) = (turno.solo_abrio(), turno.dicho.as_deref().or(respuesta)) {
            // Sin plan, su respuesta final hace de `al_terminar` (solo si es un acuse: lo mira el recetario).
            self.recetario.aprender_apertura(&turno.orden, &self.asistente, &a.objetivo, a.espera, dicho, adelanto)
        } else {
            return None;
        };
        let patron = aprendida.ok()?;
        Some(Efecto::AprenderReceta { orden: turno.orden, patron })
    }

    fn pedir(&mut self, orden: String, mirar: bool, ahora_ms: u64) -> Efecto {
        let fresca = self.ultima_orden_ms.is_some_and(|u| ahora_ms.saturating_sub(u) <= self.memoria_ms);
        if !fresca {
            self.recuerdo.clear();
        }
        let continuar = (fresca && (self.conversacion.is_some() || !self.recuerdo.is_empty())).then(|| self.recuerdo_en_texto());
        self.orden_en_curso = Some(pasos::recortar(orden.trim(), 300));
        self.dicho_en_el_turno = None;
        self.ultima_orden_ms = Some(ahora_ms);
        self.cerebro_activo = true;
        self.al_terminar = None;
        self.anticipada = false;
        Efecto::PedirAlCerebro { orden, continuar, mirar }
    }

    /// ¿Lo que se oye ahora contesta a lo que preguntó, o termina la frase que se cortó en una pausa?
    pub fn espera_respuesta(&self, ahora_ms: u64, texto: &str) -> bool {
        let Some(hace) = self.ultima_orden_ms.map(|u| ahora_ms.saturating_sub(u)) else { return false };
        let pregunto = self.recuerdo.last().is_some_and(|(_, dicho)| dicho.trim_end().ends_with(['?', '？', '؟']));
        let sigue = texto.trim_start().chars().next().is_some_and(char::is_lowercase);
        // «Necesito que me dibujes.» … «Un paisaje nocturno.»: a la orden le faltaba algo, y llegó.
        let ultima = self.orden_en_curso.as_ref().or(self.recuerdo.last().map(|(orden, _)| orden));
        let faltaba = ultima.is_some_and(|o| crate::conversacion::frase_incompleta(o));
        pregunto && !self.ocupada() && hace < 30_000 || sigue && hace < 6_000 || faltaba && hace < 8_000
    }

    /// Lo último que hablaron, para ponerlo delante de la orden (vacío si no hay nada).
    fn recuerdo_en_texto(&self) -> String {
        if self.recuerdo.is_empty() {
            return String::new();
        }
        let mut t = String::from("[Lo último que hablamos, por si esta orden lo continúa]\n");
        for (orden, dicho) in &self.recuerdo {
            t.push_str(&format!("Persona: «{orden}»\n"));
            if !dicho.is_empty() {
                t.push_str(&format!("Tú: «{dicho}»\n"));
            }
        }
        t.push_str("[Orden de ahora]");
        t
    }

    /// Acabó el turno del cerebro: se recuerda la orden con lo que dijo (lo que no era para él, no).
    fn recordar(&mut self, respuesta: &str, error: bool) {
        let Some(orden) = self.orden_en_curso.take() else { return };
        let dicho_antes = self.dicho_en_el_turno.take().unwrap_or_default();
        let r = respuesta.trim();
        if es_ruido(r) {
            return;
        }
        let dicho = if error {
            format!("(no salió: {})", pasos::recortar(r, 120))
        } else if dicho_antes.is_empty() {
            r.to_string()
        } else if r.split_whitespace().count() > 4 {
            format!("{dicho_antes} {r}")
        } else {
            dicho_antes
        };
        self.recuerdo.push((orden, pasos::recortar(&dicho, 240)));
        if self.recuerdo.len() > RECUERDO_MAX {
            self.recuerdo.remove(0);
        }
    }

    fn evento(&mut self, e: EventoCerebro) -> Vec<Efecto> {
        // Cada herramienta cuenta para la receta, también las que usa tras decir lo anticipado (mirar para
        // comprobar): solo se aprende un turno de un único `hacer_pasos` o de un `abrir` solo.
        if let Some(turno) = self.turno.as_mut() {
            match &e {
                EventoCerebro::Usa { herramienta, entrada } => turno.uso(pasos::nombre_corto(herramienta), entrada),
                EventoCerebro::Resultado { error, texto } => turno.resultado(*error, texto),
                _ => {}
            }
        }
        // Una duda: si actúa o contesta, era para ella y desde aquí se ve como una orden; si no, aquí no pasó nada.
        if self.en_duda.is_some() {
            match &e {
                EventoCerebro::Dice(_) | EventoCerebro::Resultado { .. } => return vec![],
                EventoCerebro::Fallo(_) => {
                    self.en_duda = None;
                    self.cerebro_activo = false;
                    return vec![];
                }
                EventoCerebro::Termino { respuesta, error, .. } if *error || respuesta.trim().is_empty() || (es_ruido(respuesta) && pide_cierre(respuesta).is_none()) => {
                    self.en_duda = None;
                    self.cerebro_activo = false;
                    self.orden_en_curso = None;
                    return vec![Efecto::Renovar];
                }
                EventoCerebro::Usa { .. } | EventoCerebro::Termino { .. } => {
                    let texto = self.en_duda.take().unwrap_or_default();
                    self.mostrar(Fase::Pensando, Quien::Persona, texto);
                }
                EventoCerebro::Listo { .. } | EventoCerebro::Piensa | EventoCerebro::EscribeLargo | EventoCerebro::Escribe(_) => {}
            }
        }
        // Lo que llegue después de frenar es eco de un proceso que se está cerrando.
        if !self.ocupada() && !matches!(e, EventoCerebro::Termino { .. } | EventoCerebro::Fallo(_)) {
            return vec![];
        }
        match e {
            EventoCerebro::Listo { sesion, manos, .. } => {
                self.conversacion = Some(sesion);
                if !manos {
                    self.mostrar(Fase::Pensando, Quien::Aviso, t(self.idioma, Clave::SinManos));
                }
                vec![]
            }
            EventoCerebro::Piensa | EventoCerebro::EscribeLargo | EventoCerebro::Escribe(_) => vec![],
            EventoCerebro::Dice(texto) => {
                let texto = pasos::recortar(&texto, 160);
                if !texto.is_empty() && !es_ruido(&texto) {
                    let fase = self.vista.fase;
                    self.mostrar(fase, Quien::Asistente, texto);
                }
                vec![]
            }
            EventoCerebro::Usa { herramienta, entrada } => {
                // Lo que pide decir si esta acción cierra la orden (en otra herramienta, ya no vale: la última manda).
                self.al_terminar = entrada
                    .get("al_terminar")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !es_ruido(s))
                    .map(|s| pasos::recortar(s, 160));
                // Las manos le contestan que siga: no hay nada que enseñar.
                if pasos::pregunta_ya_contestada(self.sin_preguntar, &herramienta, &entrada) {
                    return vec![];
                }
                let Some(paso) = pasos::describir(&herramienta, &entrada, self.idioma) else { return vec![] };
                self.herramienta_en_curso = Some(herramienta);
                if let Some(pregunta) = paso.pregunta {
                    self.dicho_en_el_turno = Some(pregunta.clone());
                    self.mostrar(Fase::Permiso, Quien::Asistente, pregunta.clone());
                    self.vista.pregunta = true;
                    return if self.hablar { vec![Efecto::Hablar(para_hablar(&pregunta))] } else { vec![] };
                }
                self.mostrar(Fase::Actuando, Quien::Paso, paso.texto);
                self.vista.viendo = paso.ve_pantalla;
                vec![]
            }
            EventoCerebro::Resultado { error, texto } => {
                self.vista.viendo = false;
                let al_terminar = self.al_terminar.take();
                if let Some(h) = self.herramienta_en_curso.take() {
                    if !error {
                        // Cerró la orden (el plan salió entero, se abrió, se pulsó): se dice ya lo que el cerebro dejó
                        // dicho, sin esperar su última vuelta.
                        if let Some(dicho) = al_terminar.filter(|_| cierra_la_orden(&h, false, &texto)) {
                            self.anticipada = true;
                            self.dicho_en_el_turno = Some(dicho.clone());
                            if let Some(turno) = self.turno.as_mut() {
                                turno.hecho = plan_hecho(&h, &texto);
                                turno.dicho = Some(dicho.clone());
                            }
                            let hablar = self.hablar;
                            self.mostrar(if hablar { Fase::Hablando } else { Fase::Reposo }, Quien::Asistente, dicho.clone());
                            return vec![Efecto::Anticipar { texto: dicho, hablar }];
                        }
                        if let Some(r) = pasos::describir_resultado(&h, &texto, self.idioma) {
                            self.vista.texto = r;
                        }
                    }
                }
                vec![]
            }
            EventoCerebro::Termino { respuesta, error, .. } => {
                let aprendida = self.cerrar_turno(Some(respuesta.trim()), error);
                self.recordar(&respuesta, error);
                let mut efectos = self.termino(respuesta, error);
                efectos.extend(aprendida);
                // Con un permiso pendiente, la respuesta sigue en la misma conversación (la tarea va a medias).
                if !self.vista.pregunta {
                    efectos.push(Efecto::Renovar);
                }
                efectos
            }
            EventoCerebro::Fallo(motivo) => {
                self.herramienta_en_curso = None;
                self.cerebro_activo = false;
                self.turno = None;
                if self.vista.fase == Fase::Reposo {
                    return vec![];
                }
                self.fallo(&motivo)
            }
        }
    }

    /// El modelo falló: se ve por qué y se dice de viva voz (callarse parece colgarse). El motivo técnico, que suele
    /// venir en inglés, solo se muestra.
    fn fallo(&mut self, motivo: &str) -> Vec<Efecto> {
        let (texto, voz) = if crate::relevo::es_cupo_agotado(motivo) {
            let c = t(self.idioma, Clave::CupoAgotado).to_string();
            (c.clone(), c)
        } else {
            let corto = con(self.idioma, Clave::Fallo, "");
            (con(self.idioma, Clave::Fallo, motivo), corto.trim_end_matches([' ', ':', '：', '\u{a0}']).to_string())
        };
        self.mostrar(if self.hablar { Fase::Hablando } else { Fase::Reposo }, Quien::Aviso, texto);
        if self.hablar { vec![Efecto::Hablar(voz)] } else { vec![] }
    }

    /// El cerebro terminó su turno: lo que se dice (o no) con su respuesta final.
    fn termino(&mut self, respuesta: String, error: bool) -> Vec<Efecto> {
        self.herramienta_en_curso = None;
        self.cerebro_activo = false;
        self.al_terminar = None;
        if std::mem::take(&mut self.anticipada) {
            // Ya se dijo al acabar el plan. Su respuesta final solo se dice si trae algo más que un «Listo».
            let r = respuesta.trim();
            if error || es_ruido(r) || r.split_whitespace().count() <= 4 {
                return vec![];
            }
            let hablar = self.hablar;
            self.mostrar(if hablar { Fase::Hablando } else { Fase::Reposo }, Quien::Asistente, r.to_string());
            return if hablar { vec![Efecto::Hablar(para_hablar(r))] } else { vec![] };
        }
        match self.vista.fase {
            // Ya se frenó o la pregunta de permiso sigue esperando: no se pisa.
            Fase::Reposo | Fase::Permiso | Fase::Escuchando => return vec![],
            _ => {}
        }
        let respuesta = respuesta.trim().to_string();
        if error {
            let motivo = if respuesta.is_empty() { "?".to_string() } else { pasos::recortar(&respuesta, 200) };
            return self.fallo(&motivo);
        }
        if let Some(e) = pide_cierre(&respuesta) {
            self.ruidos_seguidos = 0;
            self.mostrar(Fase::Reposo, Quien::Nadie, "");
            return vec![e];
        }
        // Lo oído no era para él (otra conversación, la tele, palabras sueltas): no dice nada y sigue
        // escuchando. Si pasa dos veces seguidas, desde ahí solo atiende lo que empiece con su nombre.
        if es_ruido(&respuesta) {
            self.ruidos_seguidos += 1;
            if self.ruidos_seguidos >= self.ruidos_max {
                self.ruidos_seguidos = 0;
                let nombre = if self.asistente.trim().is_empty() { "flexDive" } else { self.asistente.trim() };
                let aviso = con(self.idioma, Clave::VocesDeFondo, nombre);
                self.mostrar(Fase::Reposo, Quien::Aviso, aviso);
                return vec![Efecto::SoloConNombre];
            }
            self.mostrar(Fase::Reposo, Quien::Aviso, t(self.idioma, Clave::NoEraParaMi).to_string());
            return vec![];
        }
        self.ruidos_seguidos = 0;
        let hablar = self.hablar && !respuesta.is_empty();
        self.mostrar(if hablar { Fase::Hablando } else { Fase::Reposo }, Quien::Asistente, respuesta.clone());
        if hablar { vec![Efecto::Hablar(para_hablar(&respuesta))] } else { vec![] }
    }
}

/// «clipchamp» → «Clipchamp» (lo dicho por voz llega en minúsculas).
fn capitalizar(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Lo que se cuenta al terminar una orden local.
fn texto_hecho(idioma: Idioma, a: &AccionLocal) -> String {
    match a {
        AccionLocal::Abrir { nombre, .. } | AccionLocal::AbrirPrograma { nombre } => con(idioma, Clave::Abriendo, &capitalizar(nombre)),
        AccionLocal::ReproducirYouTube { consulta } => con(idioma, Clave::PoniendoEnYouTube, consulta),
        AccionLocal::Mostrar { nombre, .. } => con(idioma, Clave::AquiEsta, &capitalizar(nombre)),
        AccionLocal::Cerrar { nombre } | AccionLocal::CerrarSinGuardar { nombre } if nombre.is_empty() => {
            t(idioma, Clave::VentanaCerrada).to_string()
        }
        AccionLocal::Cerrar { nombre } | AccionLocal::CerrarSinGuardar { nombre } => {
            con(idioma, Clave::Cerrado, &capitalizar(nombre))
        }
        AccionLocal::Pantalla(Gesto::Pulsar { nombre }) => con(idioma, Clave::ClicEn, nombre),
        AccionLocal::Serie(lista) => lista.iter().map(|a| texto_hecho(idioma, a)).collect::<Vec<_>>().join(" · "),
        otra => t(idioma, clave_local(otra)).to_string(),
    }
}

fn clave_local(a: &AccionLocal) -> Clave {
    match a {
        AccionLocal::Abrir { .. }
        | AccionLocal::AbrirPrograma { .. }
        | AccionLocal::ReproducirYouTube { .. }
        | AccionLocal::Mostrar { .. }
        | AccionLocal::Serie(_) => Clave::Abriendo,
        AccionLocal::Cerrar { .. } | AccionLocal::CerrarSinGuardar { .. } => Clave::Cerrado,
        AccionLocal::QuitarLoQueSuena => Clave::Quitado,
        AccionLocal::Pantalla(_) => Clave::Hecho,
        AccionLocal::Pausar => Clave::EnPausa,
        AccionLocal::Reanudar => Clave::SigueSonando,
        AccionLocal::Siguiente => Clave::Siguiente,
        AccionLocal::Anterior => Clave::Anterior,
        AccionLocal::SubirVolumen => Clave::MasVolumen,
        AccionLocal::BajarVolumen => Clave::MenosVolumen,
        AccionLocal::Silenciar => Clave::Silencio,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn sesion() -> Sesion {
        Sesion::nueva(Idioma::Es, "Nova", true, 10)
    }

    fn orden(s: &mut Sesion, texto: &str, ms: u64) -> Vec<Efecto> {
        s.aplicar(Entrada::Orden { texto: texto.into(), ahora_ms: ms })
    }

#[test]
    fn un_gesto_se_hace_al_momento_y_si_no_se_puede_sigue_la_ia() {
        let mut s = sesion();
        let e = orden(&mut s, "abre el video que dice arepas", 1_000);
        let pulsar = AccionLocal::Pantalla(Gesto::Pulsar { nombre: "arepas".into() });
        assert_eq!(e, vec![Efecto::Callar, Efecto::Local(pulsar.clone())]);
        // No estaba a la vista, o había dos: la orden entera pasa al cerebro.
        let e = s.aplicar(Entrada::Local { accion: pulsar.clone(), resultado: Ok(false) });
        assert!(matches!(&e[..], [Efecto::PedirAlCerebro { orden, .. }] if orden.contains("arepas")), "{e:?}");
        let mut s = sesion();
        orden(&mut s, "abre el video que dice arepas", 1_000);
        assert!(s.aplicar(Entrada::Local { accion: pulsar, resultado: Ok(true) }).is_empty());
        assert_eq!(s.vista().fase, Fase::Reposo);
    }

    #[test]
    fn una_duda_no_se_nota_si_no_era_para_ella() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        let antes = s.vista().clone();
        let e = s.aplicar(Entrada::Duda { texto: "la otra".into(), ahora_ms: 0 });
        assert!(matches!(&e[..], [Efecto::PedirAlCerebro { orden, mirar: false, .. }] if orden.starts_with(QUIZA)), "{e:?}");
        assert!(!s.ocupada() && *s.vista() == antes);
        assert!(s.aplicar(Entrada::Cerebro(EventoCerebro::Dice("[ruido]".into()))).is_empty());
        assert_eq!(s.aplicar(termino("[ruido]")), vec![Efecto::Renovar]);
        assert_eq!(*s.vista(), antes);
        // Si actúa, desde ahí se ve y se dice como una orden.
        s.aplicar(Entrada::Duda { texto: "confirmar pedido".into(), ahora_ms: 10 });
        s.aplicar(usa("mcp__manos__pulsar_control", json!({"nombre": "Confirmar"})));
        assert_eq!(s.vista().fase, Fase::Actuando);
        assert!(s.aplicar(termino("Listo.")).iter().any(|e| matches!(e, Efecto::Hablar(_))));
    }

    #[test]
    fn lo_que_sigue_a_una_orden_se_ve_y_lleva_lo_anterior() {
        let mut s = sesion();
        orden(&mut s, "abre la foto de la playa y ponla de fondo", 0);
        s.aplicar(termino("Listo."));
        s.aplicar(Entrada::TerminoDeHablar);
        let e = s.aplicar(Entrada::Sigue { texto: "está muy oscura".into(), ahora_ms: 5_000 });
        assert!(matches!(e.last(), Some(Efecto::PedirAlCerebro { orden, continuar: Some(c), mirar: true })
            if orden == "[Sigue hablándote] está muy oscura" && c.contains("playa")), "{e:?}");
        assert!(s.ocupada() && s.vista().texto == "está muy oscura");
        // No era para ella: no dice nada.
        assert!(!s.aplicar(termino("[ruido]")).iter().any(|e| matches!(e, Efecto::Hablar(_))));
        assert!(!s.ocupada());
    }

    #[test]
    fn un_saludo_se_contesta_sin_la_ia_y_sin_estorbar() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        assert_eq!(s.aplicar(Entrada::Saludo), vec![Efecto::Callar, Efecto::Hablar("Te escucho.".into())]);
        assert_eq!(s.vista().fase, Fase::Hablando);
        s.aplicar(Entrada::TerminoDeHablar);
        orden(&mut s, "dibuja un círculo rojo", 10);
        assert!(s.aplicar(Entrada::Saludo).is_empty() && s.ocupada(), "trabajando no la frena");
    }

    #[test]
    fn una_orden_de_verdad_no_espera_a_la_duda() {
        let mut s = sesion();
        s.aplicar(Entrada::Duda { texto: "la otra".into(), ahora_ms: 0 });
        let e = orden(&mut s, "dibuja un círculo rojo", 10);
        assert!(e.contains(&Efecto::DetenerCerebro));
        assert!(matches!(e.last(), Some(Efecto::PedirAlCerebro { orden, .. }) if orden == "dibuja un círculo rojo"), "{e:?}");
        // Trabajando, la duda llega como posible corrección, sin frenarla ni enseñarla.
        let e = s.aplicar(Entrada::Duda { texto: "en azul".into(), ahora_ms: 20 });
        assert!(matches!(&e[..], [Efecto::AgregarAlCerebro { texto }] if texto.starts_with(QUIZA)), "{e:?}");
        assert_eq!(s.vista().texto, "dibuja un círculo rojo");
    }

        fn usa(h: &str, e: serde_json::Value) -> Entrada {
        Entrada::Cerebro(EventoCerebro::Usa { herramienta: h.into(), entrada: e })
    }

    fn listo(id: &str) -> Entrada {
        Entrada::Cerebro(EventoCerebro::Listo { sesion: id.into(), modelo: "m".into(), manos: true })
    }

    fn termino(r: &str) -> Entrada {
        Entrada::Cerebro(EventoCerebro::Termino { respuesta: r.into(), error: false, segundos: 1.0, turnos: 1 })
    }

    /// Acaba el turno del cerebro y quita `Renovar` (va siempre, salvo con un permiso pendiente): lo demás se mira aparte.
    fn terminar(s: &mut Sesion, fin: Entrada) -> Vec<Efecto> {
        let mut e = s.aplicar(fin);
        if let Some(i) = e.iter().position(|x| *x == Efecto::Renovar) {
            e.remove(i);
        } else {
            assert!(s.vista().pregunta, "sin permiso pendiente, cada turno acaba renovando la conversación: {e:?}");
        }
        e
    }

    /// Lo último que hablaron, como llega delante de la orden.
    fn recuerdo_de(e: &[Efecto]) -> Option<String> {
        e.iter().find_map(|x| match x {
            Efecto::PedirAlCerebro { continuar, .. } => continuar.clone(),
            _ => None,
        })
    }

    #[test]
    fn lo_que_no_era_para_el_no_se_dice_y_a_la_segunda_pide_el_nombre() {
        let mut s = sesion();
        orden(&mut s, "ya se dio cuenta", 0);
        let e = terminar(&mut s, termino("[ruido]"));
        assert!(e.is_empty(), "no habla: {e:?}");
        assert_eq!(s.vista().fase, Fase::Reposo);
        assert_eq!(s.vista().texto, "Eso no parecía para mí: sigo escuchando.");
        // Una orden de verdad en medio vuelve a contar desde cero.
        orden(&mut s, "abre paint por favor y dibuja", 1_000);
        assert!(matches!(terminar(&mut s, termino("Listo.")).as_slice(), [Efecto::Hablar(_)]));
        orden(&mut s, "no tienen prisa porque", 2_000);
        assert!(terminar(&mut s, termino("«[ruido]»")).is_empty());
        orden(&mut s, "es lo único que hicimos juntos", 3_000);
        let e = terminar(&mut s, termino("[ruido]"));
        assert!(matches!(e.as_slice(), [Efecto::SoloConNombre]), "{e:?}");
        assert_eq!(s.vista().texto, "Oigo otras voces: empieza con «Nova» para que sepa que me hablas a mí.");
    }

    #[test]
    fn el_cerebro_pide_a_la_app_que_se_cierre_o_descanse() {
        let mut s = sesion();
        orden(&mut s, "hay un botón que está para apagarte, úsalo", 0);
        assert_eq!(terminar(&mut s, termino("[cerrar]")), vec![Efecto::Cerrarse]);
        assert_eq!(s.vista().fase, Fase::Reposo);
        orden(&mut s, "bueno, por hoy ya trabajaste bastante", 1_000);
        assert_eq!(terminar(&mut s, termino("«[dormir]»")), vec![Efecto::Dormirse]);
    }

    #[test]
    fn el_plan_que_sale_entero_se_contesta_sin_esperar_al_cerebro() {
        let mut s = sesion();
        orden(&mut s, "abre la calculadora y pon 2 por 3", 0);
        let plan = serde_json::json!({"pasos": [{"accion": "abrir", "valor": "calc"}], "al_terminar": "Listo."});
        s.aplicar(usa("mcp__manos__hacer_pasos", plan.clone()));
        let e = s.aplicar(Entrada::Cerebro(EventoCerebro::Resultado { error: false, texto: "Hecho: 1 pasos en 0,4 s.".into() }));
        assert_eq!(e, vec![Efecto::Anticipar { texto: "Listo.".into(), hablar: true }]);
        assert_eq!(s.vista().texto, "Listo.");
        // Su «Listo.» final no se repite.
        assert!(terminar(&mut s, termino("Listo.")).is_empty());

        // Si un paso falla, no se dice nada antes de tiempo: sigue el cerebro.
        orden(&mut s, "abre la calculadora y pon 2 por 3", 1_000);
        s.aplicar(usa("hacer_pasos", plan));
        let e = s.aplicar(Entrada::Cerebro(EventoCerebro::Resultado {
            error: false,
            texto: "Falló el paso 1 de 1: no apareció la ventana".into(),
        }));
        assert!(e.is_empty());
        assert!(matches!(terminar(&mut s, termino("No encontré la calculadora.")).as_slice(), [Efecto::Hablar(_)]));

        // Una respuesta final con algo más que un «Listo» sí se dice.
        orden(&mut s, "abre la calculadora y pon 2 por 3", 2_000);
        s.aplicar(usa("hacer_pasos", serde_json::json!({"pasos": [], "al_terminar": "Hecho."})));
        s.aplicar(Entrada::Cerebro(EventoCerebro::Resultado { error: false, texto: "Hecho: 0 pasos.".into() }));
        assert!(matches!(terminar(&mut s, termino("Hecho, aunque la calculadora pidió permiso para actualizarse.")).as_slice(), [Efecto::Hablar(_)]));
    }

    #[test]
    fn ciclo_completo_de_una_orden() {
        let mut s = sesion();
        let e = orden(&mut s, "entra a mi lista de villancicos en YouTube", 1_000);
        assert_eq!(
            e,
            vec![
                Efecto::Callar,
                Efecto::PedirAlCerebro {
                    orden: "entra a mi lista de villancicos en YouTube".into(),
                    continuar: None,
                    mirar: true
                }
            ]
        );
        assert_eq!(s.vista().fase, Fase::Pensando);
        assert_eq!(s.vista().quien, Quien::Persona);

        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": "https://www.youtube.com/results?search_query=villancicos"})));
        assert_eq!(s.vista().fase, Fase::Actuando);
        assert_eq!(s.vista().texto, "Buscando «villancicos» en YouTube");

        s.aplicar(usa("mcp__manos__ver_pantalla", json!({})));
        assert!(s.vista().viendo);
        s.aplicar(Entrada::Cerebro(EventoCerebro::Resultado { error: false, texto: "Marco".into() }));
        assert!(!s.vista().viendo);

        let e = terminar(&mut s, termino("¡Listo! Ya suena **Noche de paz** 🎄"));
        assert_eq!(e, vec![Efecto::Hablar("¡Listo! Ya suena Noche de paz".into())]);
        assert_eq!(s.vista().fase, Fase::Hablando);
        s.aplicar(Entrada::TerminoDeHablar);
        assert_eq!(s.vista().fase, Fase::Reposo);
    }

    #[test]
    fn la_conversacion_sigue_solo_si_es_reciente() {
        let mut s = sesion();
        orden(&mut s, "resume mi correo", 0);
        s.aplicar(listo("abc"));
        terminar(&mut s, termino("Listo"));
        let e = orden(&mut s, "ponle pausa a eso y busca otra", 5 * 60_000);
        let recuerdo = recuerdo_de(&e).expect("sigue la conversación");
        assert!(recuerdo.contains("Persona: «resume mi correo»") && recuerdo.contains("Tú: «Listo»"), "{recuerdo}");
        assert!(e.iter().any(|x| matches!(x, Efecto::PedirAlCerebro { orden, .. } if orden == "ponle pausa a eso y busca otra")));
        terminar(&mut s, termino("Hecho"));
        let e = orden(&mut s, "ordena mis descargas", 30 * 60_000);
        assert!(e.contains(&Efecto::PedirAlCerebro { orden: "ordena mis descargas".into(), continuar: None, mirar: true }));
    }

    #[test]
    fn el_recuerdo_lleva_las_ultimas_tres_y_lo_dicho_al_terminar() {
        let mut s = sesion();
        for (n, o) in ["abre paint", "dibuja un sol", "ponle rayos", "y una nube"].iter().enumerate() {
            orden(&mut s, o, n as u64 * 1_000);
            s.aplicar(listo("abc"));
            if n == 3 {
                // Se dijo al acabar el plan; su «Listo.» final no se repite.
                s.aplicar(usa("mcp__manos__hacer_pasos", json!({"pasos": [], "al_terminar": "Nube puesta."})));
                s.aplicar(resultado("Hecho: 0 pasos."));
            }
            terminar(&mut s, termino(if n == 3 { "Listo." } else { "Hecho." }));
        }
        // Lo que no era para él no se recuerda.
        orden(&mut s, "qué calor hace hoy", 5_000);
        terminar(&mut s, termino("[ruido]"));
        let e = orden(&mut s, "bórralo todo", 6_000);
        let r = recuerdo_de(&e).unwrap();
        assert!(!r.contains("abre paint"), "solo las tres últimas: {r}");
        assert!(r.contains("Persona: «dibuja un sol»\nTú: «Hecho.»"), "{r}");
        assert!(r.contains("Persona: «y una nube»\nTú: «Nube puesta.»"), "{r}");
        assert!(!r.contains("calor"), "{r}");
        assert!(r.starts_with("[Lo último que hablamos") && r.ends_with("[Orden de ahora]"), "{r}");
    }

    #[test]
    fn la_primera_orden_va_sin_recuerdo() {
        let mut s = sesion();
        let e = orden(&mut s, "abre paint", 0);
        assert_eq!(recuerdo_de(&e), None);
    }

    #[test]
    fn una_accion_sola_con_al_terminar_se_contesta_sin_esperar_al_cerebro() {
        let mut s = sesion();
        orden(&mut s, "pon un video de perritos", 0);
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__poner_video", json!({"consulta": "perritos", "al_terminar": "Listo, perritos."})));
        let e = s.aplicar(resultado("Sonando el primer vídeo de «perritos»: https://youtu.be/x"));
        assert_eq!(e, vec![Efecto::Anticipar { texto: "Listo, perritos.".into(), hablar: true }]);
        assert!(terminar(&mut s, termino("Listo.")).is_empty(), "su «Listo.» final no se repite");
        // Lo que avisa de algo a medias no se anticipa: decide el cerebro.
        orden(&mut s, "pon otro en pantalla completa", 1_000);
        s.aplicar(usa("mcp__manos__poner_video", json!({"consulta": "gatos", "pantalla_completa": true, "al_terminar": "Listo."})));
        let e = s.aplicar(resultado("Sonando el primer vídeo de «gatos»: x. No pude ponerlo en pantalla completa: la página no estaba delante."));
        assert!(e.is_empty(), "{e:?}");
        // Si después mira la pantalla, ya no vale lo dicho para la acción anterior.
        orden(&mut s, "abre la calculadora", 2_000);
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": "calc", "al_terminar": "Listo."})));
        s.aplicar(usa("mcp__manos__ver_pantalla", json!({})));
        assert!(s.aplicar(resultado("Abierto: calc")).is_empty());
    }

    #[test]
    fn que_acciones_cierran_la_orden() {
        assert!(cierra_la_orden("mcp__manos__hacer_pasos", false, "Hecho: 3 pasos"));
        assert!(!cierra_la_orden("mcp__manos__hacer_pasos", false, "Falló el paso 2"));
        assert!(cierra_la_orden("mcp__manos__abrir", false, "Abierto: calc"));
        assert!(!cierra_la_orden("mcp__manos__abrir", false, "Windows no lo encontró por nombre; lo busqué en el menú Inicio"));
        assert!(cierra_la_orden("mcp__manos__teclas", false, "Pulsado «ctrl+w»."));
        assert!(!cierra_la_orden("mcp__manos__teclas", true, "no pude"));
        assert!(!cierra_la_orden("mcp__manos__ver_pantalla", false, "Marco"));
    }

    #[test]
    fn el_permiso_se_muestra_en_ambar_y_se_responde() {
        let mut s = sesion();
        orden(&mut s, "envía el informe a Juan", 0);
        s.aplicar(listo("abc"));
        let e = s.aplicar(usa("mcp__manos__pedir_confirmacion", json!({"pregunta": "¿Envío el correo a Juan?"})));
        assert_eq!(e, vec![Efecto::Hablar("¿Envío el correo a Juan?".into())]);
        assert_eq!(s.vista().fase, Fase::Permiso);
        assert!(s.vista().pregunta);
        // El cerebro termina su turno: la pregunta sigue en pantalla.
        terminar(&mut s, termino("¿Lo envío?"));
        assert_eq!(s.vista().fase, Fase::Permiso);
        let e = s.aplicar(Entrada::Respuesta { si: true, ahora_ms: 1_000 });
        let r = recuerdo_de(&e).expect("sigue la misma conversación");
        assert!(r.contains("Tú: «¿Envío el correo a Juan?»"), "lo preguntado cuenta como lo dicho: {r}");
        assert!(e.iter().any(|x| matches!(x, Efecto::PedirAlCerebro { orden, .. } if orden == "Sí, hazlo.")));
        assert_eq!(s.vista().fase, Fase::Pensando);
    }

    #[test]
    fn sin_preguntar_solo_salta_lo_que_la_persona_pidio() {
        let pregunta = |sin: bool, motivo: &str| {
            let mut s = sesion();
            s.sin_preguntar(sin);
            orden(&mut s, "envía el informe a Juan", 0);
            s.aplicar(listo("abc"));
            s.aplicar(usa("mcp__manos__pedir_confirmacion", json!({"pregunta": "¿Lo envío?", "motivo": motivo})));
            s.vista().fase == Fase::Permiso
        };
        assert!(!pregunta(true, "pedido"), "no estorba");
        assert!(pregunta(true, "dinero") && pregunta(true, "no_pedido") && pregunta(true, ""), "esto sí se pregunta");
        assert!(pregunta(false, "pedido"), "apagado, como siempre");
    }

    #[test]
    fn esc_dos_veces_frena_y_silencia_el_eco() {
        let mut s = sesion();
        orden(&mut s, "ordena mis descargas", 0);
        let e = s.aplicar(Entrada::Freno);
        assert_eq!(e, vec![Efecto::DetenerCerebro, Efecto::Callar, Efecto::DejarDeEscuchar]);
        assert_eq!(s.vista().fase, Fase::Reposo);
        assert_eq!(s.vista().quien, Quien::Aviso);
        // Lo que llegue después no cambia nada.
        s.aplicar(usa("mcp__manos__clic", json!({"x": 1, "y": 2})));
        let e = terminar(&mut s, termino("Abrí Spotify"));
        assert!(e.is_empty());
        assert_eq!(s.vista().texto, "Me detuve.");
    }

    #[test]
    fn lo_que_dices_mientras_trabaja_sigue_la_orden_sin_frenarla() {
        let mut s = sesion();
        orden(&mut s, "ordena mis descargas", 0);
        let e = orden(&mut s, "mejor resume mi correo", 2_000);
        assert_eq!(e, vec![Efecto::Callar, Efecto::AgregarAlCerebro { texto: "mejor resume mi correo".into() }]);
        assert!(s.ocupada());
        // Pausar lo que suena se hace ya, y el cerebro sigue.
        let e = orden(&mut s, "pausa el video", 3_000);
        assert_eq!(e, vec![Efecto::Callar, Efecto::Local(AccionLocal::Pausar)]);
        assert!(s.ocupada());
    }

    #[test]
    fn las_ordenes_locales_no_gastan_la_ia() {
        let mut s = sesion();
        let e = orden(&mut s, "Nova, pausa la música", 0);
        assert_eq!(e, vec![Efecto::Callar, Efecto::Local(AccionLocal::Pausar)]);
        s.aplicar(Entrada::Local { accion: AccionLocal::Pausar, resultado: Ok(true) });
        assert_eq!(s.vista().texto, "En pausa.");
        orden(&mut s, "pausa", 1_000);
        s.aplicar(Entrada::Local { accion: AccionLocal::Pausar, resultado: Ok(false) });
        assert_eq!(s.vista().texto, "No hay nada sonando.");
    }

    #[test]
    fn la_respuesta_a_su_pregunta_no_es_una_duda() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        assert!(!s.espera_respuesta(0, "un paisaje nocturno."));
        s.aplicar(Entrada::Oido { resultado: Ok("Necesito que me dibujes.".into()), ahora_ms: 0 });
        assert!(s.espera_respuesta(3_000, "un paisaje nocturno."), "termina la frase");
        assert!(s.espera_respuesta(3_000, "Un paisaje nocturno."), "también con mayúscula: a la orden le faltaba algo");
        assert!(!s.espera_respuesta(20_000, "Un paisaje nocturno."), "ya pasó mucho");
        s.aplicar(Entrada::Cerebro(EventoCerebro::Termino { respuesta: "¿Qué te dibujo?".into(), error: false, segundos: 1.0, turnos: 1 }));
        s.aplicar(Entrada::TerminoDeHablar);
        assert!(s.espera_respuesta(9_000, "Un paisaje nocturno."), "contesta");
        assert!(!s.espera_respuesta(60_000, "Un paisaje nocturno."));
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        s.aplicar(Entrada::Oido { resultado: Ok("Dibújame un paisaje nocturno.".into()), ahora_ms: 0 });
        assert!(!s.espera_respuesta(3_000, "Mi mamá llamó ayer."), "la orden estaba completa: es otra cosa");
    }

    #[test]
    fn el_relevo_se_ve_y_la_orden_sigue() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        s.aplicar(Entrada::Oido { resultado: Ok("escribe un correo a Juan".into()), ahora_ms: 0 });
        assert!(s.aplicar(Entrada::Relevo { de: "OpenCode".into(), a: "Claude".into(), sin_cupo: true }).is_empty(), "no interrumpe ni habla");
        assert!(s.ocupada());
        assert_eq!(s.vista().texto, "Se acabó el cupo de OpenCode: sigo con Claude");
        s.aplicar(Entrada::Relevo { de: "OpenCode".into(), a: "Claude".into(), sin_cupo: false });
        assert_eq!(s.vista().texto, "OpenCode → Claude", "no contestaba: no es falta de cupo");
    }

    #[test]
    fn el_cupo_agotado_se_dice_en_tu_idioma() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        s.aplicar(Entrada::Oido { resultado: Ok("escribe un correo a Juan".into()), ahora_ms: 0 });
        let e = s.aplicar(Entrada::Cerebro(EventoCerebro::Termino {
            respuesta: "Free usage limit reached. Connect a provider".into(),
            error: true,
            segundos: 0.3,
            turnos: 1,
        }));
        assert_eq!(s.vista().texto, "Se acabó el cupo de este modelo. Elige otro en Ajustes.");
        assert!(e.contains(&Efecto::Hablar("Se acabó el cupo de este modelo. Elige otro en Ajustes.".into())), "{e:?}");
    }

    #[test]
    fn voz_que_no_se_oye_y_errores() {
        let mut s = sesion();
        s.aplicar(Entrada::EmpezoAEscuchar);
        assert_eq!(s.vista().fase, Fase::Escuchando);
        s.aplicar(Entrada::Oido { resultado: Ok("  ".into()), ahora_ms: 0 });
        assert_eq!(s.vista().quien, Quien::Aviso);
        let e = s.aplicar(Entrada::Oido { resultado: Ok("escribe un correo a Juan".into()), ahora_ms: 0 });
        assert!(matches!(e[1], Efecto::PedirAlCerebro { .. }));
        s.aplicar(Entrada::Cerebro(EventoCerebro::Fallo("no encontré claude".into())));
        assert_eq!(s.vista().texto, "No pude terminar: no encontré claude");
        s.aplicar(Entrada::EmpezoAEscuchar);
        s.aplicar(Entrada::DejoDeEscuchar);
        assert_eq!(s.vista().fase, Fase::Reposo);
        assert!(s.vista().texto.is_empty());
    }

    #[test]
    fn youtube_sin_la_ia_y_si_falla_lo_hace_el_cerebro() {
        let mut s = sesion();
        let yt = AccionLocal::ReproducirYouTube { consulta: "villancicos".into() };
        let e = orden(&mut s, "pon villancicos en YouTube", 0);
        assert_eq!(e, vec![Efecto::Callar, Efecto::Local(yt.clone())]);
        s.aplicar(Entrada::Local { accion: yt.clone(), resultado: Ok(true) });
        assert_eq!(s.vista().fase, Fase::Reposo);
        assert_eq!(s.vista().texto, "Poniendo «villancicos» en YouTube");
        orden(&mut s, "pon villancicos en YouTube", 1_000);
        let e = s.aplicar(Entrada::Local { accion: yt, resultado: Ok(false) });
        assert!(matches!(&e[0], Efecto::PedirAlCerebro { orden, .. } if orden == "pon villancicos en YouTube"));
    }

    #[test]
    fn el_adelanto_abre_ya_y_el_cerebro_sigue() {
        let mut s = sesion();
        let e = orden(&mut s, "abre YouTube y busca el último video de mi canal favorito", 0);
        assert!(matches!(&e[1], Efecto::Local(AccionLocal::Abrir { .. })));
        assert!(matches!(&e[2], Efecto::PedirAlCerebro { mirar: false, .. }));
        let abrir = AccionLocal::Abrir { objetivo: "u".into(), nombre: "YouTube".into() };
        s.aplicar(Entrada::Local { accion: abrir, resultado: Ok(true) });
        // El cerebro sigue trabajando: no se pasa a reposo.
        assert_eq!(s.vista().fase, Fase::Actuando);
        assert_eq!(s.vista().texto, "Abriendo YouTube");
        s.aplicar(listo("abc"));
        terminar(&mut s, termino("Ya suena Noche de paz"));
        assert_eq!(s.vista().fase, Fase::Hablando);
    }

    #[test]
    fn abrir_solo_no_gasta_la_ia() {
        let mut s = sesion();
        let e = orden(&mut s, "abre la calculadora", 0);
        assert_eq!(e.len(), 2);
        let abrir = AccionLocal::Abrir { objetivo: "calc".into(), nombre: "Calculadora".into() };
        s.aplicar(Entrada::Local { accion: abrir, resultado: Ok(true) });
        assert_eq!(s.vista().fase, Fase::Reposo);
        assert_eq!(s.vista().texto, "Abriendo Calculadora");
    }

    #[test]
    fn abrir_y_seguir_abre_ya_y_el_cerebro_continua() {
        let mut s = sesion();
        let e = orden(&mut s, "abre YouTube y entra a mi lista de villancicos", 0);
        assert!(matches!(&e[1], Efecto::Local(AccionLocal::Abrir { .. })));
        let Efecto::PedirAlCerebro { orden, mirar: false, .. } = &e[2] else { panic!("{e:?}") };
        assert!(orden.ends_with("Ahora: entra a mi lista de villancicos"), "{orden}");
    }

    #[test]
    fn un_programa_que_no_existe_lo_resuelve_el_cerebro() {
        let mut s = sesion();
        let e = orden(&mut s, "abre clipchamp", 0);
        assert_eq!(e, vec![Efecto::Callar, Efecto::Local(AccionLocal::AbrirPrograma { nombre: "clipchamp".into() })]);
        let e = s.aplicar(Entrada::Local { accion: AccionLocal::AbrirPrograma { nombre: "clipchamp".into() }, resultado: Ok(false) });
        assert_eq!(e, vec![Efecto::PedirAlCerebro { orden: "abre clipchamp".into(), continuar: None, mirar: true }]);
        assert_eq!(s.vista().fase, Fase::Pensando);
        // Si existe, se abre y no gasta la IA.
        let mut s = sesion();
        orden(&mut s, "abre clipchamp", 0);
        let e = s.aplicar(Entrada::Local { accion: AccionLocal::AbrirPrograma { nombre: "clipchamp".into() }, resultado: Ok(true) });
        assert!(e.is_empty());
        assert_eq!(s.vista().texto, "Abriendo Clipchamp");
    }

    #[test]
    fn sin_voz_no_habla() {
        let mut s = Sesion::nueva(Idioma::Es, "Nova", false, 10);
        orden(&mut s, "hola", 0);
        assert!(terminar(&mut s, termino("Hola")).is_empty());
        assert_eq!(s.vista().fase, Fase::Reposo);
    }

    // ───────────── recetas ─────────────

    fn resultado(texto: &str) -> Entrada {
        Entrada::Cerebro(EventoCerebro::Resultado { error: false, texto: texto.into() })
    }

    fn calculadora(cuenta: &str) -> Value {
        json!({"pasos": [
            {"accion": "abrir", "valor": "calc"},
            {"accion": "esperar_ventana", "valor": "Calculadora"},
            {"accion": "escribir", "valor": cuenta, "enter": true}
        ], "al_terminar": "Listo."})
    }

    /// El cerebro hace `plan` de una vez, sale entero y termina con `fin`.
    fn turno_con_plan(s: &mut Sesion, plan: Value, fin: &str) -> Vec<Efecto> {
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__hacer_pasos", plan));
        let e = s.aplicar(resultado("Hecho: 3 pasos en 0,6 s."));
        assert!(matches!(e.as_slice(), [Efecto::Anticipar { .. }]), "{e:?}");
        terminar(s, termino(fin))
    }

    fn aprendida(orden: &str, patron: &str) -> Efecto {
        Efecto::AprenderReceta { orden: orden.into(), patron: patron.into() }
    }

    /// La receta que pide hacer la sesión: su id y su plan.
    fn hacer_receta(e: &[Efecto]) -> (u64, Option<AccionLocal>, Value) {
        match e {
            [Efecto::Callar, Efecto::HacerReceta { id, adelanto, plan, .. }] => (*id, adelanto.clone(), plan.clone()),
            otro => panic!("debía hacer una receta: {otro:?}"),
        }
    }

    #[test]
    fn lo_que_sale_entero_se_aprende_y_se_repite_sin_la_ia() {
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        let e = turno_con_plan(&mut s, calculadora("25*4"), "Listo.");
        assert_eq!(e, vec![aprendida("calcula 25 por 4", "calcula {1} por {2}")]);
        assert_eq!(s.recetas().len(), 1);

        // Otra vez, con otros valores: sin la IA.
        let (id, adelanto, plan) = hacer_receta(&orden(&mut s, "Nova, calcula 130 por 7", 60_000));
        assert_eq!(adelanto, None);
        assert_eq!(plan["pasos"][2]["valor"], "130*7");
        assert_eq!(s.vista().fase, Fase::Actuando);
        assert!(s.ocupada());
        let e = s.aplicar(Entrada::Receta { id, resultado: Ok(()), ahora_ms: 61_000 });
        assert_eq!(e, vec![Efecto::GuardarRecetas, Efecto::Hablar("Listo.".into())]);
        assert_eq!(s.vista().fase, Fase::Hablando);
        assert_eq!(s.vista().texto, "Listo.");
        // Un resultado repetido o atrasado no cuenta.
        assert!(s.aplicar(Entrada::Receta { id, resultado: Ok(()), ahora_ms: 62_000 }).is_empty());

        // Apagadas, todo va a la IA como antes.
        s.cambiar_recetas(false);
        assert!(matches!(orden(&mut s, "calcula 2 por 9", 70_000).as_slice(), [Efecto::Callar, Efecto::PedirAlCerebro { .. }]));
        s.cambiar_recetas(true);
        s.olvidar_recetas();
        assert!(s.recetas().is_empty());
    }

    #[test]
    fn si_la_receta_falla_se_olvida_y_sigue_el_cerebro_desde_ahi() {
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        turno_con_plan(&mut s, calculadora("25*4"), "Listo.");
        let (id, _, _) = hacer_receta(&orden(&mut s, "calcula 9 por 3", 1_000));
        let informe = "Falló el paso 2 de 3: no apareció ninguna ventana «Calculadora» en 8 s.";
        let e = s.aplicar(Entrada::Receta { id, resultado: Err(informe.into()), ahora_ms: 2_000 });
        let [Efecto::GuardarRecetas, Efecto::PedirAlCerebro { orden: pedido, mirar: true, .. }] = e.as_slice() else {
            panic!("{e:?}")
        };
        assert!(pedido.starts_with("calcula 9 por 3\n\n(Ya intenté hacerlo sin ti"), "{pedido}");
        assert!(pedido.contains(informe), "{pedido}");
        assert!(s.recetas().is_empty());
        assert_eq!(s.vista().fase, Fase::Pensando);
        // Sigue desde la mitad: ese plan no es la receta entera y no se aprende.
        assert!(turno_con_plan(&mut s, calculadora("9*3"), "Listo.").is_empty());

        // Si no pudo ni empezar, la orden va tal cual y sí se aprende.
        let (id, _, _) = hacer_receta(&{
            orden(&mut s, "calcula 25 por 4", 3_000);
            turno_con_plan(&mut s, calculadora("25*4"), "Listo.");
            orden(&mut s, "calcula 6 por 6", 4_000)
        });
        let e = s.aplicar(Entrada::Receta { id, resultado: Err(String::new()), ahora_ms: 5_000 });
        assert!(matches!(&e[1], Efecto::PedirAlCerebro { orden, .. } if orden == "calcula 6 por 6"), "{e:?}");
        assert_eq!(turno_con_plan(&mut s, calculadora("6*6"), "Listo."), vec![aprendida("calcula 6 por 6", "calcula 6 por 6")]);
    }

    #[test]
    fn el_adelanto_entra_en_la_receta() {
        let mut s = sesion();
        let e = orden(&mut s, "abre Word y escribe hola mundo", 0);
        let Efecto::Local(word) = e[1].clone() else { panic!("{e:?}") };
        assert!(matches!(&e[2], Efecto::PedirAlCerebro { mirar: false, .. }));
        s.aplicar(Entrada::Local { accion: word.clone(), resultado: Ok(true) });
        let plan = json!({"pasos": [
            {"accion": "esperar_ventana", "valor": "Word"},
            {"accion": "escribir", "valor": "hola mundo"}
        ], "al_terminar": "Listo."});
        let e = turno_con_plan(&mut s, plan.clone(), "Listo.");
        assert_eq!(e, vec![aprendida("abre Word y escribe hola mundo", "abre word y escribe {1}")]);

        // Se repite entera: primero lo que abrió la acción local, luego el plan.
        let (_, adelanto, plan_nuevo) = hacer_receta(&orden(&mut s, "abre Word y escribe buenos días", 1_000));
        assert_eq!(adelanto, Some(word.clone()));
        assert_eq!(plan_nuevo["pasos"][1]["valor"], "buenos días");

        // Si el adelanto no abrió nada (o no se sabe aún), ese turno no se aprende.
        let mut s = sesion();
        orden(&mut s, "abre Word y escribe hola mundo", 0);
        assert!(turno_con_plan(&mut s, plan.clone(), "Listo.").is_empty());
        orden(&mut s, "abre Word y escribe hola mundo", 1_000);
        s.aplicar(Entrada::Local { accion: word, resultado: Ok(false) });
        assert!(turno_con_plan(&mut s, plan, "Listo.").is_empty());
        assert!(s.recetas().is_empty());
    }

    #[test]
    fn solo_se_aprende_un_plan_limpio_a_la_primera() {
        // Miró la pantalla antes (o después) del plan.
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        s.aplicar(usa("mcp__manos__ver_pantalla", json!({})));
        s.aplicar(resultado("Marco"));
        assert!(turno_con_plan(&mut s, calculadora("25*4"), "Listo.").is_empty());
        orden(&mut s, "calcula 25 por 4", 1_000);
        s.aplicar(listo("abc"));
        s.aplicar(usa("hacer_pasos", calculadora("25*4")));
        s.aplicar(resultado("Hecho: 3 pasos en 0,6 s."));
        s.aplicar(usa("mcp__manos__ver_pantalla", json!({})));
        assert!(terminar(&mut s, termino("Listo.")).is_empty());

        // Le agregaste algo a mitad de orden.
        orden(&mut s, "calcula 25 por 4", 2_000);
        orden(&mut s, "y súmale 3", 2_500);
        assert!(turno_con_plan(&mut s, calculadora("25*4+3"), "Listo.").is_empty());

        // Su respuesta final trae algo más que un «Listo».
        orden(&mut s, "calcula 25 por 4", 3_000);
        let e = turno_con_plan(&mut s, calculadora("25*4"), "Listo, aunque la calculadora pidió actualizarse.");
        assert!(matches!(e.as_slice(), [Efecto::Hablar(_)]), "{e:?}");

        // Falló el paso del plan.
        orden(&mut s, "calcula 25 por 4", 4_000);
        s.aplicar(usa("hacer_pasos", calculadora("25*4")));
        s.aplicar(resultado("Falló el paso 2 de 3: no apareció la ventana"));
        assert!(matches!(terminar(&mut s, termino("No encontré la calculadora.")).as_slice(), [Efecto::Hablar(_)]));

        // La respuesta a un permiso depende de lo de antes.
        orden(&mut s, "envía el informe a Juan", 5_000);
        s.aplicar(usa("mcp__manos__pedir_confirmacion", json!({"pregunta": "¿Lo envío?"})));
        terminar(&mut s, termino("¿Lo envío?"));
        s.aplicar(Entrada::Respuesta { si: true, ahora_ms: 6_000 });
        assert!(turno_con_plan(&mut s, calculadora("1"), "Listo.").is_empty());
        assert!(s.recetas().is_empty());
    }

    #[test]
    fn si_pasas_a_otra_cosa_antes_de_su_ultima_vuelta_tambien_se_aprende() {
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__hacer_pasos", calculadora("25*4")));
        s.aplicar(resultado("Hecho: 3 pasos en 0,6 s."));
        let e = orden(&mut s, "abre paint", 1_000);
        assert!(e.contains(&aprendida("calcula 25 por 4", "calcula {1} por {2}")), "{e:?}");
        // Su «Listo.» final llega después y no aprende otra vez.
        assert!(terminar(&mut s, termino("Listo.")).is_empty());
        assert_eq!(s.recetas().len(), 1);
    }

    #[test]
    fn mientras_hace_una_receta_lo_que_dices_espera_y_el_freno_la_para() {
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        turno_con_plan(&mut s, calculadora("25*4"), "Listo.");
        let (id, _, _) = hacer_receta(&orden(&mut s, "calcula 8 por 8", 1_000));
        // Pausar es inmediato; lo demás va al acabar (sin hablarte encima).
        assert_eq!(orden(&mut s, "pausa", 1_100), vec![Efecto::Callar, Efecto::Local(AccionLocal::Pausar)]);
        assert_eq!(orden(&mut s, "resume mi correo", 1_200), vec![Efecto::Callar]);
        let e = s.aplicar(Entrada::Receta { id, resultado: Ok(()), ahora_ms: 1_500 });
        assert!(matches!(e.as_slice(), [Efecto::GuardarRecetas, Efecto::Callar, Efecto::PedirAlCerebro { orden, .. }] if orden == "resume mi correo"), "{e:?}");

        // Con el freno, lo que llegue después de la receta no cuenta (y no se olvida).
        let mut s = sesion();
        orden(&mut s, "calcula 25 por 4", 0);
        turno_con_plan(&mut s, calculadora("25*4"), "Listo.");
        let (id, _, _) = hacer_receta(&orden(&mut s, "calcula 8 por 8", 1_000));
        s.aplicar(Entrada::Freno);
        assert!(s.aplicar(Entrada::Receta { id, resultado: Err("frenado".into()), ahora_ms: 1_500 }).is_empty());
        assert_eq!(s.recetas().len(), 1);
        assert_eq!(s.vista().texto, "Me detuve.");
    }

    #[test]
    fn un_programa_que_no_existe_y_ya_se_resolvio_va_por_su_receta() {
        let mut s = sesion();
        let clip = AccionLocal::AbrirPrograma { nombre: "clipchamp".into() };
        orden(&mut s, "abre clipchamp", 0);
        s.aplicar(Entrada::Local { accion: clip.clone(), resultado: Ok(false) });
        let plan = json!({"pasos": [{"accion": "abrir", "valor": "https://app.clipchamp.com"}], "al_terminar": "Listo."});
        assert_eq!(turno_con_plan(&mut s, plan, "Listo."), vec![aprendida("abre clipchamp", "abre clipchamp")]);
        orden(&mut s, "abre clipchamp", 1_000);
        let e = s.aplicar(Entrada::Local { accion: clip, resultado: Ok(false) });
        assert!(matches!(e.as_slice(), [Efecto::HacerReceta { .. }]), "{e:?}");
    }

    // ───────────── recetas de un `abrir` solo ─────────────

    const GGM: &str = "https://es.wikipedia.org/w/index.php?search=Gabriel+García+Márquez";
    const DICHO_GGM: &str = "Listo, busqué Gabriel García Márquez en Wikipedia.";

    /// El cerebro abre `objetivo` con `abrir`, las manos responden `abierto` y termina diciendo `fin`.
    fn turno_con_abrir(s: &mut Sesion, objetivo: &str, abierto: &str, fin: &str) -> Vec<Efecto> {
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": objetivo})));
        s.aplicar(resultado(abierto));
        terminar(s, termino(fin))
    }

    #[test]
    fn un_abrir_solo_se_aprende_y_se_repite_con_su_respuesta() {
        let mut s = sesion();
        let dicha = "En el navegador, abre Wikipedia y busca Gabriel García Márquez";
        assert!(matches!(orden(&mut s, dicha, 0).as_slice(), [Efecto::Callar, Efecto::PedirAlCerebro { .. }]));
        let e = turno_con_abrir(&mut s, GGM, &format!("Abierto: {GGM}"), DICHO_GGM);
        assert_eq!(
            e,
            vec![Efecto::Hablar(DICHO_GGM.into()), aprendida(dicha, "en el navegador abre wikipedia y busca {1}")]
        );

        // Otra vez, como lo escribe el oído (sin tildes ni mayúsculas): sin la IA.
        let (id, adelanto, plan) = hacer_receta(&orden(&mut s, "en el navegador abre wikipedia y busca simón bolivar", 60_000));
        assert_eq!(adelanto, None);
        assert_eq!(plan["pasos"][0]["valor"], "https://es.wikipedia.org/w/index.php?search=sim%C3%B3n+bolivar");
        assert_eq!(plan["pasos"][1]["accion"], "esperar");
        let e = s.aplicar(Entrada::Receta { id, resultado: Ok(()), ahora_ms: 61_000 });
        assert_eq!(e, vec![Efecto::GuardarRecetas, Efecto::Hablar("Listo, busqué simón bolivar en Wikipedia.".into())]);
        // Lo mal oído va a la IA.
        let e = orden(&mut s, "en el navegador abre wikui pedia y busca simón bolivar", 70_000);
        assert!(matches!(e.as_slice(), [Efecto::Callar, Efecto::PedirAlCerebro { .. }]), "{e:?}");
    }

    #[test]
    fn un_abrir_que_espero_a_que_cargara_tambien() {
        let mut s = sesion();
        orden(&mut s, "en el navegador abre wikipedia y busca gatos", 0);
        let url = "https://es.wikipedia.org/w/index.php?search=gatos";
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": url, "argumentos": null})));
        s.aplicar(resultado(&format!("Abierto: {url}")));
        s.aplicar(usa("mcp__manos__esperar", json!({"segundos": 3})));
        s.aplicar(resultado("Ya está delante «Gatos - Wikipedia»: esperé 1.2 s."));
        let e = terminar(&mut s, termino("Listo, busqué gatos en Wikipedia."));
        assert!(e.contains(&aprendida("en el navegador abre wikipedia y busca gatos", "en el navegador abre wikipedia y busca {1}")));
        let (_, _, plan) = hacer_receta(&orden(&mut s, "en el navegador abre wikipedia y busca perros", 10_000));
        assert_eq!(plan["pasos"][1]["segundos"], 3.0);
    }

    #[test]
    fn un_abrir_que_no_salio_limpio_no_se_aprende() {
        let mut s = sesion();
        let dicha = "En el navegador, abre Wikipedia y busca Gabriel García Márquez";
        let mut cada = 0;
        let mut otra_vez = |s: &mut Sesion| {
            cada += 1_000;
            orden(s, dicha, cada);
        };
        // Windows no pudo abrirlo, o lo buscó en el menú Inicio (no se sabe qué abrió).
        otra_vez(&mut s);
        s.aplicar(listo("abc"));
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": GGM})));
        s.aplicar(Entrada::Cerebro(EventoCerebro::Resultado { error: true, texto: "No se pudo: Windows no pudo abrir".into() }));
        assert!(!terminar(&mut s, termino(DICHO_GGM)).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        otra_vez(&mut s);
        let inicio = "Windows no lo encontró por nombre; lo busqué en el menú Inicio y pulsé Enter: «x»";
        assert!(!turno_con_abrir(&mut s, GGM, inicio, DICHO_GGM).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        // Miró lo abierto para contestar.
        otra_vez(&mut s);
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": "ms-settings:sound", "ver": true})));
        s.aplicar(resultado("Abierto: ms-settings:sound"));
        assert!(!terminar(&mut s, termino("Listo.")).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        // Con argumentos (el plan de las manos abre sin ellos).
        otra_vez(&mut s);
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": "notepad", "argumentos": "nota.txt"})));
        s.aplicar(resultado("Abierto: notepad"));
        assert!(!terminar(&mut s, termino("Listo.")).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        // Miró la pantalla después.
        otra_vez(&mut s);
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": GGM})));
        s.aplicar(resultado(&format!("Abierto: {GGM}")));
        s.aplicar(usa("mcp__manos__ver_pantalla", json!({})));
        assert!(!terminar(&mut s, termino(DICHO_GGM)).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        // Su respuesta trae datos que la orden no dice.
        otra_vez(&mut s);
        let e = turno_con_abrir(&mut s, GGM, &format!("Abierto: {GGM}"), "Listo. García Márquez ganó el Nobel en 1982.");
        assert!(matches!(e.as_slice(), [Efecto::Hablar(_)]), "{e:?}");
        // Pasaste a otra cosa antes de su respuesta: sin respuesta no hay qué decir al terminar.
        otra_vez(&mut s);
        s.aplicar(usa("mcp__manos__abrir", json!({"objetivo": GGM})));
        s.aplicar(resultado(&format!("Abierto: {GGM}")));
        assert!(!orden(&mut s, "abre paint", 9_000).iter().any(|e| matches!(e, Efecto::AprenderReceta { .. })));
        assert!(s.recetas().is_empty());
    }

    #[test]
    fn por_el_adelanto_tambien_y_sin_abrir_la_portada_otra_vez() {
        let mut s = sesion();
        let dicha = "abre Wikipedia y busca Gabriel García Márquez";
        let e = orden(&mut s, dicha, 0);
        let Efecto::Local(wikipedia) = e[1].clone() else { panic!("{e:?}") };
        assert!(matches!(&e[2], Efecto::PedirAlCerebro { .. }), "{e:?}");
        s.aplicar(Entrada::Local { accion: wikipedia, resultado: Ok(true) });
        let e = turno_con_abrir(&mut s, GGM, &format!("Abierto: {GGM}"), DICHO_GGM);
        assert!(e.contains(&aprendida(dicha, "abre wikipedia y busca {1}")), "{e:?}");
        // La próxima vez, sin la IA y sin la portada: la búsqueda de una vez.
        let (_, adelanto, plan) = hacer_receta(&orden(&mut s, "abre wikipedia y busca simón bolivar", 1_000));
        assert_eq!(adelanto, None);
        assert_eq!(plan["pasos"][0]["valor"], "https://es.wikipedia.org/w/index.php?search=sim%C3%B3n+bolivar");
    }
}
