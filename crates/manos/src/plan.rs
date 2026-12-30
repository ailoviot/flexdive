//! Planes de varios pasos (`hacer_pasos`): las manos los hacen solas, esperando cada ventana y cada control en vez de
//! mirar la pantalla, y solo devuelven el mando al cerebro si algo falla (con una captura para seguir desde ahí).
//!
//! La lógica (esperas, freno, informe) trabaja contra `Escritorio`: en la vida real son las funciones de `sistema`;
//! en las pruebas, un escritorio de mentira con su propio reloj, que no toca nada.

use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::dominio::{
    AJUSTES_PLAN, AjustesPlan, Marco, PasoPlan, Tecla, es_nombre_igual, mejor_control, segundos_es, ventana_encaja,
};
use crate::sistema::{self, Boton, Lectura, Ventana};

/// Lo que un plan necesita del escritorio.
pub trait Escritorio {
    /// ¿La persona pulsó Esc dos veces?
    fn frenado(&self) -> bool;
    /// Milisegundos desde un instante cualquiera (solo se restan).
    fn ahora_ms(&self) -> u64;
    fn dormir(&mut self, ms: u64);
    fn anotar(&mut self, accion: &str, detalle: &str);
    fn abrir(&mut self, objetivo: &str) -> Result<String>;
    fn ventana_activa(&mut self) -> Option<Ventana>;
    fn ventanas(&mut self) -> Vec<Ventana>;
    fn enfocar(&mut self, id: isize) -> Result<Ventana>;
    /// La ventana activa: su título, sus controles cuyo nombre contiene `nombre` (centros en el marco) y la huella
    /// de todos sus controles.
    fn controles(&mut self, nombre: &str) -> Result<Lectura>;
    /// ¿La pantalla está quieta y nada carga? Se mira solo cuando la ventana ya no cambia.
    fn pantalla_quieta(&mut self) -> bool;
    /// Vuelve cuando el programa de delante atiende, como mucho en `ms`.
    fn esperar_atencion(&mut self, ms: u64);
    /// Clic izquierdo en píxeles reales de la pantalla.
    fn clic(&mut self, x: i32, y: i32) -> Result<()>;
    fn doble_clic(&mut self, x: i32, y: i32) -> Result<()>;
    /// La rueda sobre un punto real de la pantalla: positivo baja.
    fn desplazar(&mut self, x: i32, y: i32, pasos: i32) -> Result<()>;
    /// Arrastra con el botón izquierdo por puntos reales de la pantalla, sosteniendo `mantener`.
    fn arrastrar(&mut self, puntos: &[(i32, i32)], mantener: &[Tecla]) -> Result<()>;
    fn escribir(&mut self, texto: &str) -> Result<()>;
    fn pulsar(&mut self, teclas: &[Tecla]) -> Result<()>;
    /// Una espera que se corta si la persona frena.
    fn esperar(&mut self, ms: u64) -> Result<()>;
    /// Captura cuando la pantalla se queda quieta, como `ver_pantalla`.
    fn capturar(&mut self) -> Result<(Vec<u8>, Marco)>;
}

/// El escritorio de verdad. Debe usarse desde un hilo sin COM de un solo hilo (por ejemplo `spawn_blocking`).
pub struct EscritorioReal {
    marco: Marco,
    lado_captura: u32,
    inicio: Instant,
    /// La última captura de `pantalla_quieta` y cuándo se hizo.
    vista: Option<(Instant, image::RgbaImage)>,
}

impl EscritorioReal {
    pub fn nuevo(marco: Marco, lado_captura: u32) -> Self {
        EscritorioReal { marco, lado_captura, inicio: Instant::now(), vista: None }
    }
}

impl Escritorio for EscritorioReal {
    fn frenado(&self) -> bool {
        sistema::frenado()
    }
    fn ahora_ms(&self) -> u64 {
        self.inicio.elapsed().as_millis() as u64
    }
    fn dormir(&mut self, ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }
    fn anotar(&mut self, accion: &str, detalle: &str) {
        sistema::anotar(accion, detalle);
    }
    fn abrir(&mut self, objetivo: &str) -> Result<String> {
        sistema::abrir(objetivo, None)
    }
    fn ventana_activa(&mut self) -> Option<Ventana> {
        sistema::ventana_activa()
    }
    fn ventanas(&mut self) -> Vec<Ventana> {
        sistema::ventanas()
    }
    fn enfocar(&mut self, id: isize) -> Result<Ventana> {
        sistema::enfocar(id)
    }
    fn controles(&mut self, nombre: &str) -> Result<Lectura> {
        sistema::sondear_interfaz(&self.marco, Some(nombre), 60)
    }
    fn pantalla_quieta(&mut self) -> bool {
        if sistema::ocupado() {
            self.vista = None;
            return false;
        }
        // Se compara con la captura de la vuelta anterior; si no hay una reciente, con otra un momento después.
        let antes = match self.vista.take() {
            Some((cuando, img)) if cuando.elapsed() < Duration::from_millis(1_000) => img,
            _ => match sistema::captura_cruda() {
                Ok(img) => {
                    thread::sleep(Duration::from_millis(130));
                    img
                }
                Err(_) => return false,
            },
        };
        let Ok(ahora) = sistema::captura_cruda() else { return false };
        let quieta = sistema::parecidas(&antes, &ahora);
        self.vista = Some((Instant::now(), ahora));
        quieta
    }
    fn esperar_atencion(&mut self, ms: u64) {
        sistema::esperar_atencion(ms);
    }
    fn clic(&mut self, x: i32, y: i32) -> Result<()> {
        sistema::clic(x, y, Boton::Izquierdo, false)
    }
    fn doble_clic(&mut self, x: i32, y: i32) -> Result<()> {
        sistema::clic(x, y, Boton::Izquierdo, true)
    }
    fn desplazar(&mut self, x: i32, y: i32, pasos: i32) -> Result<()> {
        sistema::desplazar(x, y, pasos)
    }
    fn arrastrar(&mut self, puntos: &[(i32, i32)], mantener: &[Tecla]) -> Result<()> {
        sistema::arrastrar(puntos, Boton::Izquierdo, mantener)
    }
    fn escribir(&mut self, texto: &str) -> Result<()> {
        sistema::escribir(texto)
    }
    fn pulsar(&mut self, teclas: &[Tecla]) -> Result<()> {
        sistema::pulsar(teclas, 1)
    }
    fn esperar(&mut self, ms: u64) -> Result<()> {
        // En un plan, «esperar» es «a que cargue»: como mucho `ms`, y termina en cuanto la pantalla se queda quieta.
        let minimo = ms.min(250);
        sistema::esperar(minimo)?;
        sistema::esperar_quieta(ms - minimo)
    }
    fn capturar(&mut self) -> Result<(Vec<u8>, Marco)> {
        sistema::capturar_en_calma(self.lado_captura)
    }
}

/// Cómo terminó un plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fin {
    Hecho,
    /// Falló este paso (contando desde 1): lo que queda lo decide el cerebro.
    Fallo(usize),
    /// La persona frenó con Esc dos veces en este paso.
    Frenado(usize),
}

pub struct Resultado {
    pub fin: Fin,
    /// El informe: una línea por paso hecho, con su tiempo.
    pub texto: String,
    /// La captura (JPEG) y su marco: siempre que falla un paso, y al final si se pidió.
    pub captura: Option<(Vec<u8>, Marco)>,
}

/// Cómo acabó un paso.
enum Salida {
    /// Con un detalle opcional (la ventana o el control que encontró).
    Hecho(Option<String>),
    Fallo(String),
    Frenado,
}

/// Hace un plan ya validado en el escritorio de verdad. Espera y usa COM: llámala fuera del hilo de tokio.
pub fn hacer(plan: &[PasoPlan], marco: Marco, ver_al_final: bool, lado_captura: u32) -> Resultado {
    ejecutar(plan, &marco, ver_al_final, &AJUSTES_PLAN, &mut EscritorioReal::nuevo(marco, lado_captura))
}

/// Hace los pasos en orden y se detiene en el primero que falla o cuando la persona frena.
/// `marco`: el de la última captura (para los clics por coordenadas y los centros de los controles).
pub fn ejecutar(
    plan: &[PasoPlan],
    marco: &Marco,
    ver_al_final: bool,
    aj: &AjustesPlan,
    e: &mut impl Escritorio,
) -> Resultado {
    let total = plan.len();
    let inicio = e.ahora_ms();
    e.anotar("PLAN", &format!("{total} pasos"));
    let mut lineas: Vec<String> = Vec::new();
    let mut fin = Fin::Hecho;
    let mut motivo = String::new();
    for (i, paso) in plan.iter().enumerate() {
        let n = i + 1;
        if e.frenado() {
            fin = Fin::Frenado(n);
            break;
        }
        let que = paso.describir();
        let t0 = e.ahora_ms();
        // Un programa ocupado con el paso anterior puede tirar el siguiente.
        if i > 0 && usa_raton_o_teclas(paso) {
            e.esperar_atencion(aj.atencion_ms);
        }
        let salida = hacer_paso(paso, marco, aj, e);
        let tardo = segundos_es(e.ahora_ms().saturating_sub(t0));
        let linea = match &salida {
            Salida::Hecho(None) => format!("{n}. {que} ✓ {tardo}"),
            Salida::Hecho(Some(d)) => format!("{n}. {que} ✓ {tardo} — {d}"),
            Salida::Fallo(m) => format!("{n}. {que} ✗ {tardo} — {m}"),
            Salida::Frenado => format!("{n}. {que} ✗ frenado"),
        };
        e.anotar("PASO", &linea);
        lineas.push(linea);
        match salida {
            Salida::Hecho(_) => {}
            Salida::Fallo(m) => {
                fin = Fin::Fallo(n);
                motivo = m;
                break;
            }
            Salida::Frenado => {
                fin = Fin::Frenado(n);
                break;
            }
        }
    }
    let tardo = segundos_es(e.ahora_ms().saturating_sub(inicio));
    let mut texto = match fin {
        Fin::Hecho => format!("Hecho: {total} {} en {tardo}.", if total == 1 { "paso" } else { "pasos" }),
        Fin::Fallo(n) => {
            let resto = match total - n {
                0 => String::new(),
                1 => format!(" No hice el paso {total}."),
                _ => format!(" No hice los pasos {} a {total}.", n + 1),
            };
            format!("Falló el paso {n} de {total}: {motivo}.{resto} Mira la captura y sigue desde ahí.")
        }
        Fin::Frenado(n) => format!(
            "La persona me frenó con Esc dos veces en el paso {n} de {total}. No hago nada más; avísale y espera una nueva orden."
        ),
    };
    e.anotar("PLAN", &format!("fin en {tardo}: {texto}"));
    for l in &lineas {
        texto.push('\n');
        texto.push_str(l);
    }
    // Al fallar, la captura va sola: el cerebro sigue desde ahí sin pedir otra. Si frenaron, no se mira nada más.
    let mirar = matches!(fin, Fin::Fallo(_)) || (fin == Fin::Hecho && ver_al_final);
    let mut captura = None;
    if mirar {
        match e.capturar() {
            Ok((jpg, m)) => {
                let activa = e.ventana_activa().map(|v| v.titulo).unwrap_or_default();
                e.anotar("VER", &format!("{}×{} «{activa}»", m.ancho, m.alto));
                texto.push_str(&format!(
                    "\nMarco {}×{} (x a la derecha, y hacia abajo). Ventana activa: «{activa}».",
                    m.ancho, m.alto
                ));
                captura = Some((jpg, m));
            }
            Err(err) => texto.push_str(&format!("\nNo pude capturar la pantalla: {err}")),
        }
    }
    Resultado { fin, texto, captura }
}

fn usa_raton_o_teclas(paso: &PasoPlan) -> bool {
    use PasoPlan::*;
    matches!(
        paso,
        Escribir { .. } | Teclas { .. } | Clic { .. } | DobleClic { .. } | Desplazar { .. } | Arrastrar { .. }
    )
}

fn hacer_paso(paso: &PasoPlan, marco: &Marco, aj: &AjustesPlan, e: &mut impl Escritorio) -> Salida {
    let hecho = match paso {
        PasoPlan::Abrir { objetivo } => e.abrir(objetivo).map(Some),
        PasoPlan::Enfocar { titulo, espera_ms } | PasoPlan::EsperarVentana { titulo, espera_ms } => {
            return traer_ventana(e, titulo, *espera_ms, aj);
        }
        PasoPlan::Pulsar { nombre, espera_ms } => return buscar_control(e, marco, nombre, *espera_ms, true, aj),
        PasoPlan::EsperarControl { nombre, espera_ms } => return buscar_control(e, marco, nombre, *espera_ms, false, aj),
        PasoPlan::Escribir { texto, enter } => escribir(e, texto, *enter).map(|_| None),
        PasoPlan::Teclas { teclas, .. } => e.pulsar(teclas).map(|_| None),
        PasoPlan::Clic { x, y } => {
            let (rx, ry) = marco.a_pantalla(*x, *y);
            e.clic(rx, ry).map(|_| None)
        }
        PasoPlan::DobleClic { x, y } => {
            let (rx, ry) = marco.a_pantalla(*x, *y);
            e.doble_clic(rx, ry).map(|_| None)
        }
        PasoPlan::Desplazar { pasos, en } => {
            let (x, y) = en.unwrap_or((marco.ancho as i32 / 2, marco.alto as i32 / 2));
            let (rx, ry) = marco.a_pantalla(x, y);
            e.desplazar(rx, ry, *pasos).map(|_| None)
        }
        PasoPlan::Arrastrar { puntos, mantener, .. } => {
            let reales: Vec<(i32, i32)> = puntos.iter().map(|&(x, y)| marco.a_pantalla(x, y)).collect();
            e.arrastrar(&reales, mantener).map(|_| None)
        }
        PasoPlan::Esperar { ms } => e.esperar(*ms).map(|_| None),
    };
    match hecho {
        Ok(detalle) => Salida::Hecho(detalle),
        Err(err) => por_error(e, err),
    }
}

/// Un error de `sistema` tras un freno es el freno, no un fallo del paso.
fn por_error(e: &impl Escritorio, err: anyhow::Error) -> Salida {
    if e.frenado() { Salida::Frenado } else { Salida::Fallo(err.to_string()) }
}

fn escribir(e: &mut impl Escritorio, texto: &str, enter: bool) -> Result<()> {
    if !texto.is_empty() {
        e.escribir(texto)?;
    }
    if enter {
        e.pulsar(&[Tecla::Enter])?;
    }
    Ok(())
}

/// Espera a que haya una ventana así y la deja delante. Una ventana que se abre sola delante (un diálogo como
/// «Guardar como») cuenta en cuanto aparece; una que está detrás se trae, y si Windows no deja, se reintenta.
fn traer_ventana(e: &mut impl Escritorio, parte: &str, espera_ms: u64, aj: &AjustesPlan) -> Salida {
    let fin = e.ahora_ms() + espera_ms;
    let mut ultimo_intento: Option<u64> = None;
    let mut no_dejo: Option<String> = None;
    loop {
        if e.frenado() {
            return Salida::Frenado;
        }
        if let Some(a) = e.ventana_activa().filter(|a| ventana_encaja(&a.titulo, &a.programa, parte)) {
            return Salida::Hecho(Some(format!("«{}»", a.titulo)));
        }
        let ahora = e.ahora_ms();
        let detras = e.ventanas().into_iter().find(|v| ventana_encaja(&v.titulo, &v.programa, parte));
        if let Some(v) = detras {
            if ultimo_intento.is_none_or(|t| ahora.saturating_sub(t) >= aj.reintento_enfocar_ms) {
                ultimo_intento = Some(ahora);
                match e.enfocar(v.id) {
                    Ok(delante) => return Salida::Hecho(Some(format!("«{}»", delante.titulo))),
                    Err(err) => {
                        if e.frenado() {
                            return Salida::Frenado;
                        }
                        no_dejo = Some(format!("la ventana «{}» está abierta, pero {err}", v.titulo));
                    }
                }
            }
        }
        if e.ahora_ms() >= fin {
            let nunca = format!("no apareció ninguna ventana «{parte}» en {}", segundos_es(espera_ms));
            return Salida::Fallo(no_dejo.unwrap_or(nunca));
        }
        e.dormir(aj.sondeo_ms);
    }
}

/// Espera a que la ventana activa tenga un control con ese nombre y, si `pulsar`, le hace clic. Uno que se llama
/// igual vale al momento; uno que solo se parece («Guardar como» para «Guardar»), si en un momento no sale el igual.
/// Si la ventana ya no cambia (sus controles iguales un rato y la pantalla quieta), no espera al máximo: ese control
/// no va a salir (21-12: el cronómetro ya corría, no había «Iniciar» y se esperaron 5 s para nada).
fn buscar_control(
    e: &mut impl Escritorio,
    marco: &Marco,
    nombre: &str,
    espera_ms: u64,
    pulsar: bool,
    aj: &AjustesPlan,
) -> Salida {
    let inicio = e.ahora_ms();
    let fin = inicio + espera_ms;
    // Si el plan pidió esperar más de lo normal, sabe que tarda: se espera entero.
    let puede_rendirse = espera_ms <= aj.espera_control_ms;
    let mut parecido_desde: Option<u64> = None;
    let mut donde: Option<String> = None;
    let mut ultimo_error: Option<String> = None;
    // La huella de la ventana y desde cuándo está igual.
    let mut huella: Option<(u64, u64)> = None;
    loop {
        if e.frenado() {
            return Salida::Frenado;
        }
        match e.controles(nombre) {
            Ok(Lectura { titulo, elementos, huella: h, .. }) => {
                donde = Some(titulo);
                let ahora = e.ahora_ms();
                if huella.is_none_or(|(antes, _)| antes != h) {
                    huella = Some((h, ahora));
                }
                if let Some(c) = mejor_control(&elementos, nombre) {
                    let desde = *parecido_desde.get_or_insert(ahora);
                    if es_nombre_igual(&c.nombre, nombre) || ahora.saturating_sub(desde) >= aj.gracia_parecido_ms || ahora >= fin {
                        let que = format!("{} «{}»", c.tipo, c.nombre);
                        if !pulsar {
                            return Salida::Hecho(Some(que));
                        }
                        let (rx, ry) = marco.a_pantalla(c.centro.0, c.centro.1);
                        return match e.clic(rx, ry) {
                            Ok(()) => Salida::Hecho(Some(que)),
                            Err(err) => por_error(e, err),
                        };
                    }
                }
            }
            Err(err) => {
                if e.frenado() {
                    return Salida::Frenado;
                }
                ultimo_error = Some(err.to_string());
                huella = None;
            }
        }
        let ahora = e.ahora_ms();
        if ahora >= fin {
            let mut m = format!("no apareció el control «{nombre}» en {}", segundos_es(espera_ms));
            match (donde, ultimo_error) {
                (Some(t), _) => m.push_str(&format!(" (ventana activa: «{t}»)")),
                (None, Some(err)) => m.push_str(&format!(" ({err})")),
                (None, None) => {}
            }
            return Salida::Fallo(m);
        }
        // ¿Rendirse antes? Solo si ya pasó un momento, la ventana lleva un rato igual y la pantalla está quieta.
        let asentada = huella.is_some_and(|(_, desde)| {
            puede_rendirse
                && parecido_desde.is_none()
                && ahora.saturating_sub(inicio) >= aj.rendirse_desde_ms
                && ahora.saturating_sub(desde) >= aj.ventana_quieta_ms
        });
        if asentada && e.pantalla_quieta() {
            let t = donde.unwrap_or_default();
            let tardo = segundos_es(e.ahora_ms().saturating_sub(inicio));
            return Salida::Fallo(format!(
                "no apareció el control «{nombre}» en {tardo} (ventana activa: «{t}», que ya no cambiaba; no esperé los {})",
                segundos_es(espera_ms)
            ));
        }
        e.dormir(aj.sondeo_ms);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dominio::{Elemento, Huella};
    use anyhow::{anyhow, bail};

    /// Un escritorio de mentira: no toca nada y su reloj solo avanza cuando el plan actúa o espera.
    #[derive(Default)]
    struct Falso {
        /// Cuánto calcula tras cada clic, y hasta cuándo: mientras, pierde los clics.
        calcula_ms: u64,
        ocupado_hasta: u64,
        reloj: u64,
        /// La persona pulsa Esc dos veces en este momento.
        frenar_en: Option<u64>,
        /// Ventanas y desde cuándo existen.
        ventanas: Vec<(u64, Ventana)>,
        activa: Option<isize>,
        /// Windows no deja traer ventanas al frente.
        enfoque_bloqueado: bool,
        /// Controles de la ventana activa y desde cuándo están.
        controles: Vec<(u64, Elemento)>,
        /// La ventana tiene un cronómetro en marcha: un texto con la hora, que cambia en cada vuelta.
        cronometro: bool,
        /// La pantalla se mueve (algo carga) hasta este momento.
        movida_hasta: u64,
        hecho: Vec<String>,
        notas: Vec<String>,
    }

    impl Falso {
        fn visibles(&self) -> Vec<Ventana> {
            self.ventanas
                .iter()
                .filter(|(desde, _)| *desde <= self.reloj)
                .map(|(_, v)| Ventana { activa: Some(v.id) == self.activa, ..v.clone() })
                .collect()
        }
    }

    impl Escritorio for Falso {
        fn frenado(&self) -> bool {
            self.frenar_en.is_some_and(|t| self.reloj >= t)
        }
        fn ahora_ms(&self) -> u64 {
            self.reloj
        }
        fn dormir(&mut self, ms: u64) {
            self.reloj += ms;
        }
        fn anotar(&mut self, accion: &str, detalle: &str) {
            self.notas.push(format!("{accion} {detalle}"));
        }
        fn abrir(&mut self, objetivo: &str) -> Result<String> {
            self.reloj += 100;
            self.hecho.push(format!("abrir {objetivo}"));
            Ok(format!("Abierto: {objetivo}"))
        }
        fn ventana_activa(&mut self) -> Option<Ventana> {
            let id = self.activa?;
            self.visibles().into_iter().find(|v| v.id == id)
        }
        fn ventanas(&mut self) -> Vec<Ventana> {
            self.visibles()
        }
        fn enfocar(&mut self, id: isize) -> Result<Ventana> {
            self.reloj += 200;
            if self.enfoque_bloqueado {
                bail!("el sistema no dejó traer la ventana al frente");
            }
            self.activa = Some(id);
            self.hecho.push(format!("enfocar {id}"));
            self.ventana_activa().ok_or_else(|| anyhow!("no está"))
        }
        fn controles(&mut self, nombre: &str) -> Result<Lectura> {
            self.reloj += 20;
            let mut todos: Vec<Elemento> =
                self.controles.iter().filter(|(desde, _)| *desde <= self.reloj).map(|(_, c)| c.clone()).collect();
            if self.cronometro {
                let t = self.reloj;
                todos.push(control("Text", &format!("00:00:{:02},{:02}", t / 1000 % 60, t / 10 % 100), (50, 50)));
            }
            let mut huella = Huella::nueva(1, "Prueba");
            for c in &todos {
                huella.sumar(&c.tipo, &c.nombre);
            }
            let n = nombre.to_lowercase();
            let elementos = todos.into_iter().filter(|c| c.nombre.to_lowercase().contains(&n)).collect();
            Ok(Lectura { titulo: "Prueba".into(), elementos, recortados: 0, huella: huella.valor() })
        }
        fn pantalla_quieta(&mut self) -> bool {
            self.reloj += 30;
            self.reloj >= self.movida_hasta
        }
        fn esperar_atencion(&mut self, ms: u64) {
            self.reloj = self.reloj.max(self.ocupado_hasta.min(self.reloj + ms));
        }
        fn clic(&mut self, x: i32, y: i32) -> Result<()> {
            if self.reloj < self.ocupado_hasta {
                self.hecho.push(format!("perdido {x},{y}"));
                return Ok(());
            }
            self.reloj += 80;
            self.ocupado_hasta = self.reloj + self.calcula_ms;
            self.hecho.push(format!("clic {x},{y}"));
            Ok(())
        }
        fn doble_clic(&mut self, x: i32, y: i32) -> Result<()> {
            self.hecho.push(format!("doble {x},{y}"));
            Ok(())
        }
        fn desplazar(&mut self, x: i32, y: i32, pasos: i32) -> Result<()> {
            self.hecho.push(format!("rueda {x},{y} {pasos}"));
            Ok(())
        }
        fn arrastrar(&mut self, puntos: &[(i32, i32)], mantener: &[Tecla]) -> Result<()> {
            self.reloj += 150;
            if self.frenado() {
                bail!("La persona me frenó con Esc dos veces.");
            }
            let camino: Vec<String> = puntos.iter().map(|(x, y)| format!("{x},{y}")).collect();
            self.hecho.push(format!("arrastrar {} {mantener:?}", camino.join(" → ")));
            Ok(())
        }
        fn escribir(&mut self, texto: &str) -> Result<()> {
            self.reloj += 30;
            self.hecho.push(format!("escribir {texto}"));
            Ok(())
        }
        fn pulsar(&mut self, teclas: &[Tecla]) -> Result<()> {
            self.reloj += 60;
            self.hecho.push(format!("teclas {teclas:?}"));
            Ok(())
        }
        fn esperar(&mut self, ms: u64) -> Result<()> {
            let fin = self.reloj + ms;
            while self.reloj < fin {
                if self.frenado() {
                    bail!("La persona me frenó con Esc dos veces.");
                }
                self.reloj += 100u64.min(fin - self.reloj);
            }
            Ok(())
        }
        fn capturar(&mut self) -> Result<(Vec<u8>, Marco)> {
            Ok((vec![0xFF, 0xD8], marco()))
        }
    }

    /// Pantalla de 2732 × 1536 vista en un marco de 1366 × 768: cada punto del marco son 2 píxeles.
    fn marco() -> Marco {
        Marco::para(0, 0, 2732, 1536, 1366)
    }

    fn ventana(id: isize, titulo: &str) -> Ventana {
        Ventana { id, titulo: titulo.into(), programa: "prueba.exe".into(), minimizada: false, activa: false }
    }

    fn control(tipo: &str, nombre: &str, centro: (i32, i32)) -> Elemento {
        Elemento { numero: 0, tipo: tipo.into(), nombre: nombre.into(), valor: String::new(), centro }
    }

    fn correr(e: &mut Falso, plan: &[PasoPlan], ver_al_final: bool) -> Resultado {
        ejecutar(plan, &marco(), ver_al_final, &AJUSTES_PLAN, e)
    }

    #[test]
    fn un_programa_ocupado_no_pierde_el_paso_siguiente() {
        let mut e = Falso { calcula_ms: 400, ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Clic { x: 10, y: 10 }, PasoPlan::Clic { x: 20, y: 20 }], false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        assert_eq!(e.hecho, ["clic 20,20", "clic 40,40"]);
    }

    #[test]
    fn hace_el_plan_entero_esperando_ventanas_y_controles() {
        let mut e = Falso {
            ventanas: vec![(500, ventana(7, "Sin título: Bloc de notas"))],
            controles: vec![(900, control("Button", "Guardar", (300, 400)))],
            ..Default::default()
        };
        let plan = [
            PasoPlan::Abrir { objetivo: "Bloc de notas".into() },
            PasoPlan::EsperarVentana { titulo: "Bloc de notas".into(), espera_ms: 8_000 },
            PasoPlan::Escribir { texto: "Hola".into(), enter: true },
            PasoPlan::Teclas { combinacion: "ctrl+s".into(), teclas: vec![Tecla::Ctrl, Tecla::Caracter('s')] },
            PasoPlan::Pulsar { nombre: "Guardar".into(), espera_ms: 5_000 },
        ];
        let r = correr(&mut e, &plan, false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        assert_eq!(
            e.hecho,
            [
                "abrir Bloc de notas",
                "enfocar 7",
                "escribir Hola",
                "teclas [Enter]",
                "teclas [Ctrl, Caracter('s')]",
                // El centro del control está en el marco: en pantalla es el doble.
                "clic 600,800",
            ]
        );
        assert!(r.texto.starts_with("Hecho: 5 pasos en "), "{}", r.texto);
        assert!(r.texto.contains("\n1. abrir «Bloc de notas» ✓ 0,1 s — Abierto: Bloc de notas"), "{}", r.texto);
        assert!(r.texto.contains("\n2. esperar_ventana «Bloc de notas» ✓ "), "{}", r.texto);
        assert!(r.texto.contains("\n5. pulsar «Guardar» ✓ ") && r.texto.contains("— Button «Guardar»"), "{}", r.texto);
        assert!(r.captura.is_none(), "sin ver_al_final no se captura");
        // Cada paso queda en el registro, con su tiempo.
        assert_eq!(e.notas.iter().filter(|n| n.starts_with("PASO ")).count(), 5);
    }

    #[test]
    fn clic_en_el_marco_y_captura_al_final_si_se_pide() {
        let mut e = Falso { ventanas: vec![(0, ventana(3, "Sin título: Paint"))], activa: Some(3), ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Clic { x: 100, y: 200 }], true);
        assert_eq!(r.fin, Fin::Hecho);
        assert_eq!(e.hecho, ["clic 200,400"]);
        assert!(r.captura.is_some());
        assert!(r.texto.starts_with("Hecho: 1 paso en "), "{}", r.texto);
        assert!(r.texto.contains("Marco 1366×768") && r.texto.contains("Ventana activa: «Sin título: Paint»"), "{}", r.texto);
    }

    #[test]
    fn si_no_aparece_el_control_para_y_manda_la_captura() {
        // La pantalla se mueve todo el rato (algo carga): espera los 5 s enteros.
        let mut e = Falso { movida_hasta: u64::MAX, ..Default::default() };
        let plan = [
            PasoPlan::Teclas { combinacion: "ctrl+s".into(), teclas: vec![Tecla::Ctrl, Tecla::Caracter('s')] },
            PasoPlan::Pulsar { nombre: "Guardar".into(), espera_ms: 5_000 },
            PasoPlan::Escribir { texto: "no".into(), enter: false },
            PasoPlan::Escribir { texto: "tampoco".into(), enter: false },
        ];
        let r = correr(&mut e, &plan, false);
        assert_eq!(r.fin, Fin::Fallo(2));
        assert_eq!(e.hecho.len(), 1, "solo el primer paso: {:?}", e.hecho);
        assert!(e.reloj >= 5_000, "esperó los 5 s: {}", e.reloj);
        assert!(r.captura.is_some(), "al fallar, la captura va sola");
        assert!(
            r.texto.starts_with(
                "Falló el paso 2 de 4: no apareció el control «Guardar» en 5 s (ventana activa: «Prueba»). \
                 No hice los pasos 3 a 4. Mira la captura y sigue desde ahí."
            ),
            "{}",
            r.texto
        );
        assert!(r.texto.contains("\n2. pulsar «Guardar» ✗ 5"), "{}", r.texto);
        assert!(!r.texto.contains("\n3."), "{}", r.texto);
    }

    #[test]
    fn se_rinde_antes_si_la_ventana_ya_no_cambia() {
        // El cronómetro del Reloj ya corre: hay «Pausar» y no «Iniciar», y nada más cambia (la hora no cuenta).
        let mut e = Falso {
            controles: vec![(0, control("Button", "Pausar", (10, 10))), (0, control("Button", "Vuelta", (30, 10)))],
            cronometro: true,
            ..Default::default()
        };
        let plan = [
            PasoPlan::Pulsar { nombre: "Iniciar".into(), espera_ms: 5_000 },
            PasoPlan::Escribir { texto: "no".into(), enter: false },
        ];
        let r = correr(&mut e, &plan, false);
        assert_eq!(r.fin, Fin::Fallo(1));
        assert!(e.hecho.is_empty(), "{:?}", e.hecho);
        assert!(
            e.reloj >= AJUSTES_PLAN.rendirse_desde_ms && e.reloj < 2_000,
            "se rindió pasado 1,5 s, sin esperar los 5: {}",
            e.reloj
        );
        assert!(
            r.texto.starts_with(
                "Falló el paso 1 de 2: no apareció el control «Iniciar» en 1,6 s (ventana activa: «Prueba», que ya no \
                 cambiaba; no esperé los 5 s). No hice el paso 2."
            ),
            "{}",
            r.texto
        );
        assert!(r.captura.is_some());

        // Lo mismo con esperar_control; pero si el plan pidió esperar más de lo normal, espera entero.
        let mut e = Falso::default();
        let r = correr(&mut e, &[PasoPlan::EsperarControl { nombre: "Listo".into(), espera_ms: 2_000 }], false);
        assert_eq!(r.fin, Fin::Fallo(1));
        assert!(e.reloj < 2_000, "{}", e.reloj);
        let mut e = Falso::default();
        let r = correr(&mut e, &[PasoPlan::EsperarControl { nombre: "Listo".into(), espera_ms: 12_000 }], false);
        assert_eq!(r.fin, Fin::Fallo(1));
        assert!(e.reloj >= 12_000, "{}", e.reloj);
        assert!(r.texto.contains("no apareció el control «Listo» en 12 s (ventana activa: «Prueba»)."), "{}", r.texto);
    }

    #[test]
    fn espera_entero_si_la_ventana_sigue_cambiando() {
        // Una página que carga: cada 400 ms sale un control nuevo, y «Aceptar» nunca.
        let cargando: Vec<(u64, Elemento)> =
            (0..20).map(|i| (i * 400, control("ListItem", &format!("Resultado {}", (b'a' + i as u8) as char), (5, 5)))).collect();
        let mut e = Falso { controles: cargando, ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Aceptar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Fallo(1));
        assert!(e.reloj >= 5_000, "esperó los 5 s: {}", e.reloj);
        assert!(r.texto.contains("no apareció el control «Aceptar» en 5 s (ventana activa: «Prueba»)."), "{}", r.texto);
        assert!(!r.texto.contains("ya no cambiaba"), "{}", r.texto);
    }

    #[test]
    fn encuentra_el_control_que_sale_tarde() {
        // La ventana cambia hasta los 2,4 s y «Aceptar» sale a los 3 s: no se rinde entre medias.
        let mut controles: Vec<(u64, Elemento)> =
            (0..7).map(|i| (i * 400, control("ListItem", &format!("Fila {}", (b'a' + i as u8) as char), (5, 5)))).collect();
        controles.push((3_000, control("Button", "Aceptar", (100, 50))));
        let mut e = Falso { controles, ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Aceptar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        assert_eq!(e.hecho, ["clic 200,100"]);
        assert!(e.reloj >= 3_000 && e.reloj < 3_500, "{}", e.reloj);

        // Los controles no cambian pero la pantalla sí (algo se dibuja) hasta los 3,5 s; «Aceptar» sale a los 3,2 s.
        let mut e = Falso {
            controles: vec![(0, control("Text", "Cargando…", (5, 5))), (3_200, control("Button", "Aceptar", (100, 50)))],
            movida_hasta: 3_500,
            ..Default::default()
        };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Aceptar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        assert_eq!(e.hecho, ["clic 200,100"]);
    }

    #[test]
    fn arrastra_por_los_puntos_del_marco() {
        let mut e = Falso { ventanas: vec![(0, ventana(3, "Sin título: Paint"))], activa: Some(3), ..Default::default() };
        let plan = [
            PasoPlan::Pulsar { nombre: "Elipse".into(), espera_ms: 5_000 },
            PasoPlan::Arrastrar { puntos: vec![(100, 200), (300, 350)], teclas: "shift".into(), mantener: vec![Tecla::Mayus] },
            PasoPlan::Arrastrar { puntos: vec![(10, 10), (20, 30), (40, 10)], teclas: String::new(), mantener: vec![] },
        ];
        e.controles = vec![(0, control("Button", "Elipse", (500, 60)))];
        let r = correr(&mut e, &plan, false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        // En pantalla, cada punto del marco es el doble.
        assert_eq!(e.hecho, ["clic 1000,120", "arrastrar 200,400 → 600,700 [Mayus]", "arrastrar 20,20 → 40,60 → 80,20 []"]);
        assert!(r.texto.contains("\n2. arrastrar (100, 200) → (300, 350) con «shift» ✓ 0,2 s"), "{}", r.texto);
        assert!(r.texto.contains("\n3. arrastrar (10, 10) → (40, 10) por 3 puntos ✓"), "{}", r.texto);

        // Si la persona frena a mitad del trazo, es un freno, no un fallo.
        let mut e = Falso { frenar_en: Some(100), ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Arrastrar { puntos: vec![(1, 1), (9, 9)], teclas: String::new(), mantener: vec![] }], false);
        assert_eq!(r.fin, Fin::Frenado(1));
        assert!(r.captura.is_none());
    }

    #[test]
    fn el_freno_para_en_seco_sin_captura() {
        let mut e = Falso { frenar_en: Some(1_000), ..Default::default() };
        let plan = [PasoPlan::Esperar { ms: 3_000 }, PasoPlan::Escribir { texto: "x".into(), enter: false }];
        let r = correr(&mut e, &plan, true);
        assert_eq!(r.fin, Fin::Frenado(1));
        assert!(e.hecho.is_empty());
        assert!(r.captura.is_none());
        assert!(r.texto.starts_with("La persona me frenó con Esc dos veces en el paso 1 de 2."), "{}", r.texto);
        assert!(r.texto.contains("\n1. esperar 3 s ✗ frenado"), "{}", r.texto);

        // También mientras espera un control.
        let mut e = Falso { frenar_en: Some(300), ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Nada".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Frenado(1));
        assert!(e.reloj < 1_000, "paró enseguida: {}", e.reloj);
    }

    #[test]
    fn trae_la_ventana_de_atras_y_acepta_la_que_ya_esta_delante() {
        let mut e = Falso {
            ventanas: vec![(0, ventana(1, "Sin título: Paint")), (0, ventana(2, "notas.txt: Bloc de notas"))],
            activa: Some(1),
            ..Default::default()
        };
        let plan = [
            PasoPlan::EsperarVentana { titulo: "Paint".into(), espera_ms: 8_000 },
            PasoPlan::Enfocar { titulo: "bloc de notas".into(), espera_ms: 2_000 },
        ];
        let r = correr(&mut e, &plan, false);
        assert_eq!(r.fin, Fin::Hecho, "{}", r.texto);
        assert_eq!(e.hecho, ["enfocar 2"], "Paint ya estaba delante");
        assert!(r.texto.contains("— «notas.txt: Bloc de notas»"), "{}", r.texto);

        // Si Windows no deja traerla, se reintenta y al final se dice por qué.
        let mut e = Falso {
            ventanas: vec![(0, ventana(1, "Sin título: Paint")), (0, ventana(2, "notas.txt: Bloc de notas"))],
            activa: Some(1),
            enfoque_bloqueado: true,
            ..Default::default()
        };
        let r = correr(&mut e, &[PasoPlan::Enfocar { titulo: "notas".into(), espera_ms: 2_000 }], false);
        assert_eq!(r.fin, Fin::Fallo(1));
        assert!(
            r.texto.contains("la ventana «notas.txt: Bloc de notas» está abierta, pero el sistema no dejó traer la ventana al frente"),
            "{}",
            r.texto
        );

        // Y si nunca aparece, cuánto esperó.
        let mut e = Falso::default();
        let r = correr(&mut e, &[PasoPlan::EsperarVentana { titulo: "Guardar como".into(), espera_ms: 8_000 }], false);
        assert!(r.texto.contains("no apareció ninguna ventana «Guardar como» en 8 s"), "{}", r.texto);
    }

    #[test]
    fn prefiere_el_control_que_se_llama_igual() {
        // «Guardar como» ya está; «Guardar» sale un momento después: se pulsa «Guardar».
        let mut e = Falso {
            controles: vec![(0, control("Button", "Guardar como", (10, 10))), (200, control("Button", "Guardar", (50, 50)))],
            ..Default::default()
        };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Guardar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Hecho);
        assert_eq!(e.hecho, ["clic 100,100"]);

        // Si el igual no sale, vale el parecido, tras un momento.
        let mut e = Falso { controles: vec![(0, control("Button", "Guardar como", (10, 10)))], ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::Pulsar { nombre: "Guardar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Hecho);
        assert_eq!(e.hecho, ["clic 20,20"]);
        assert!(e.reloj >= AJUSTES_PLAN.gracia_parecido_ms && e.reloj < 1_000, "{}", e.reloj);

        // Esperar un control no hace clic.
        let mut e = Falso { controles: vec![(0, control("Button", "Aceptar", (10, 10)))], ..Default::default() };
        let r = correr(&mut e, &[PasoPlan::EsperarControl { nombre: "aceptar".into(), espera_ms: 5_000 }], false);
        assert_eq!(r.fin, Fin::Hecho);
        assert!(e.hecho.is_empty());
        assert!(r.texto.contains("esperar_control «aceptar» ✓ 0 s — Button «Aceptar»"), "{}", r.texto);
    }
}
