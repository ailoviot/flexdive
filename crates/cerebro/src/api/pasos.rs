//! Planes (`hacer_pasos`) ejecutados mientras el modelo los escribe: cada paso se hace en cuanto está completo en
//! los argumentos a medias, y al final se arma el mismo informe que dan las manos para el plan entero
//! («Hecho: N pasos en X s.» / «Falló el paso N de M…»). Puro, con pruebas.

use serde_json::Value;

/// Los pasos ya completos del arreglo `pasos` de unos argumentos JSON que aún se están escribiendo, en orden.
/// Solo cuenta la clave `pasos` del objeto de fuera; las comillas, llaves y corchetes dentro de textos no cuentan.
pub fn pasos_completos(parcial: &str) -> Vec<Value> {
    let b = parcial.as_bytes();
    let mut pila: Vec<u8> = Vec::new();
    let (mut en_texto, mut escape) = (false, false);
    let mut inicio_texto = 0;
    // El último texto del objeto de fuera (si le sigue «:», es una clave) y la clave en curso.
    let mut texto_reciente: Option<(usize, usize)> = None;
    let mut clave: Option<String> = None;
    let mut en_pasos = false;
    let mut inicio_paso: Option<usize> = None;
    let mut salida = Vec::new();
    for (i, &c) in b.iter().enumerate() {
        if en_texto {
            if escape {
                escape = false;
            } else if c == b'\\' {
                escape = true;
            } else if c == b'"' {
                en_texto = false;
                if pila.len() == 1 {
                    texto_reciente = Some((inicio_texto, i + 1));
                }
            }
            continue;
        }
        match c {
            b'"' => {
                en_texto = true;
                inicio_texto = i;
            }
            b':' if pila.len() == 1 => {
                clave = texto_reciente.take().and_then(|(a, z)| serde_json::from_str::<String>(&parcial[a..z]).ok());
            }
            b',' if pila.len() == 1 => {
                clave = None;
                texto_reciente = None;
            }
            b'{' | b'[' => {
                if pila.is_empty() && c != b'{' {
                    // No es un objeto: no hay pasos que sacar.
                    return salida;
                }
                pila.push(c);
                if pila.len() == 2 && c == b'[' && clave.as_deref() == Some("pasos") {
                    en_pasos = true;
                } else if pila.len() == 3 && en_pasos && c == b'{' && inicio_paso.is_none() {
                    inicio_paso = Some(i);
                }
            }
            b'}' | b']' => {
                pila.pop();
                if en_pasos && pila.len() == 2 {
                    if let Some(a) = inicio_paso.take() {
                        if let Ok(v) = serde_json::from_str::<Value>(&parcial[a..=i]) {
                            salida.push(v);
                        }
                    }
                } else if en_pasos && pila.len() == 1 {
                    en_pasos = false;
                }
            }
            _ => {}
        }
    }
    salida
}

/// Segundos a la española, con una cifra decimal si hace falta: «0,4 s», «5 s», «12,5 s» (igual que las manos).
pub fn segundos_es(ms: u64) -> String {
    let decimas = (ms + 50) / 100;
    if decimas % 10 == 0 { format!("{} s", decimas / 10) } else { format!("{},{} s", decimas / 10, decimas % 10) }
}

/// Cómo salió un paso suelto (un plan de un paso) según el informe de las manos.
#[derive(Clone, Debug, PartialEq)]
pub enum SalidaPaso {
    /// `linea`: «1. abrir «Paint» ✓ 0,3 s — …».
    Hecho { linea: String },
    /// `cola`: lo que va tras la línea del paso (el marco y la ventana de la captura, empezando por «\n»).
    Fallo { motivo: String, linea: String, cola: String },
    Frenado { linea: String },
    /// El paso no pasó la validación (las manos no hicieron nada).
    Invalido { error: String },
    /// Algo que no es un informe de plan (por ejemplo «No se pudo: …»).
    Otro { texto: String },
}

const MIRA: &str = ". Mira la captura y sigue desde ahí.";
const NO_VALIDO: &str = "No se pudo: el plan tiene errores y no hice ningún paso.\n";

/// Lee el informe de las manos para un plan de un solo paso.
pub fn leer_paso(texto: &str, error: bool) -> SalidaPaso {
    let tras_primera = |t: &str| t.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or_default();
    if !error && texto.starts_with("Hecho: 1 paso en ") {
        return SalidaPaso::Hecho { linea: tras_primera(texto) };
    }
    if let Some(resto) = texto.strip_prefix("Falló el paso 1 de 1: ") {
        if let Some(i) = resto.find(MIRA) {
            let motivo = resto[..i].to_string();
            let tras = resto[i + MIRA.len()..].strip_prefix('\n').unwrap_or(&resto[i + MIRA.len()..]);
            let corte = tras.rfind("\nMarco ").or_else(|| tras.rfind("\nNo pude capturar la pantalla: ")).unwrap_or(tras.len());
            return SalidaPaso::Fallo { motivo, linea: tras[..corte].to_string(), cola: tras[corte..].to_string() };
        }
    }
    if texto.starts_with("La persona me frenó con Esc dos veces en el paso 1 de 1.") {
        return SalidaPaso::Frenado { linea: tras_primera(texto) };
    }
    if let Some(e) = texto.strip_prefix(NO_VALIDO) {
        let e = e.trim();
        return SalidaPaso::Invalido { error: e.strip_prefix("paso 1: ").unwrap_or(e).to_string() };
    }
    SalidaPaso::Otro { texto: texto.to_string() }
}

/// «1. abrir…» → «n. abrir…».
pub fn renumerar(linea: &str, n: usize) -> String {
    match linea.strip_prefix("1. ") {
        Some(r) => format!("{n}. {r}"),
        None => linea.to_string(),
    }
}

/// Cómo terminó el plan entero.
#[derive(Clone, Debug, PartialEq)]
pub enum Fin {
    Hecho,
    Fallo { n: usize, motivo: String },
    Frenado { n: usize },
}

/// El informe del plan entero, con el mismo formato que las manos (`plan::ejecutar`): encabezado, una línea por
/// paso hecho y, al final, `cola` (el marco de la captura, si la hay, empezando por «\n»).
pub fn informe(fin: &Fin, total: usize, ms: u64, lineas: &[String], cola: &str) -> String {
    let mut texto = match fin {
        Fin::Hecho => format!("Hecho: {total} {} en {}.", if total == 1 { "paso" } else { "pasos" }, segundos_es(ms)),
        Fin::Fallo { n, motivo } => {
            let resto = match total.saturating_sub(*n) {
                0 => String::new(),
                1 => format!(" No hice el paso {total}."),
                _ => format!(" No hice los pasos {} a {total}.", n + 1),
            };
            format!("Falló el paso {n} de {total}: {motivo}.{resto} Mira la captura y sigue desde ahí.")
        }
        Fin::Frenado { n } => format!(
            "La persona me frenó con Esc dos veces en el paso {n} de {total}. No hago nada más; avísale y espera una nueva orden."
        ),
    };
    for l in lineas {
        texto.push('\n');
        texto.push_str(l);
    }
    texto.push_str(cola);
    texto
}

/// El texto con que `ver_pantalla` describe la captura, como cola del informe (si falló, como lo dicen las manos).
pub fn cola_de_captura(texto: &str, error: bool) -> String {
    if error {
        format!("\nNo pude capturar la pantalla: {}", texto.strip_prefix("No se pudo: ").unwrap_or(texto))
    } else {
        format!("\n{texto}")
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn saca_los_pasos_completos_a_medida_que_llegan() {
        let entero = r#"{"pasos":[{"accion":"abrir","valor":"Paint"},{"accion":"esperar_ventana","valor":"Paint"},{"accion":"teclas","valor":"ctrl+s"}],"al_terminar":"Listo."}"#;
        let mut vistos = 0;
        let mut orden = vec![];
        for fin in 0..=entero.len() {
            let p = pasos_completos(&entero[..fin]);
            assert!(p.len() >= vistos, "nunca se pierde un paso");
            assert_eq!(p[..vistos], orden[..vistos]);
            if p.len() > vistos {
                orden = p.clone();
                vistos = p.len();
            }
        }
        assert_eq!(orden.len(), 3);
        assert_eq!(orden[0], json!({"accion":"abrir","valor":"Paint"}));
        assert_eq!(orden[2]["valor"], "ctrl+s");
        // Un paso sale justo al cerrar su llave, no antes.
        let i = entero.find("},").unwrap();
        assert_eq!(pasos_completos(&entero[..i]).len(), 0);
        assert_eq!(pasos_completos(&entero[..=i]).len(), 1);
    }

    #[test]
    fn textos_con_comillas_llaves_y_unicode() {
        let a = r#"{ "ver_al_final" : true, "pasos" : [ {"accion":"escribir","valor":"dijo \"hola\" {y} [chao] \\","enter":true},
            {"accion":"escribir","valor":"ñandú 😀 \u00e9 \\\" }"}, {"accion":"clic","x":10,"y":20,"extra":{"a":[1,{"b":2}]}} ]"#;
        let p = pasos_completos(a);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0]["valor"], "dijo \"hola\" {y} [chao] \\");
        assert_eq!(p[1]["valor"], "ñandú 😀 é \\\" }");
        assert_eq!(p[2]["extra"]["a"][1]["b"], 2);
    }

    #[test]
    fn solo_la_clave_pasos_de_fuera() {
        // «pasos» dentro de otro objeto, o como texto, no cuenta.
        assert!(pasos_completos(r#"{"otro":{"pasos":[{"a":1}]},"x":"pasos"}"#).is_empty());
        assert!(pasos_completos(r#"{"nota":"pasos","lista":[{"a":1}]}"#).is_empty());
        assert!(pasos_completos(r#"["pasos",[{"a":1}]]"#).is_empty());
        assert!(pasos_completos(r#""{\"pasos\":[{\"a\":1}]}""#).is_empty());
        // Tras el arreglo de pasos, otros arreglos no suman.
        assert_eq!(pasos_completos(r#"{"pasos":[{"a":1}],"mas":[{"b":2}]}"#).len(), 1);
        // Elementos que no son objetos se saltan.
        assert_eq!(pasos_completos(r#"{"pasos":["x",[1],{"a":1}]}"#), vec![json!({"a":1})]);
        assert!(pasos_completos("").is_empty());
    }

    #[test]
    fn lee_el_informe_de_un_paso() {
        let h = "Hecho: 1 paso en 0,3 s.\n1. abrir «Paint» ✓ 0,3 s — Abierto: Paint";
        assert_eq!(leer_paso(h, false), SalidaPaso::Hecho { linea: "1. abrir «Paint» ✓ 0,3 s — Abierto: Paint".into() });
        let f = "Falló el paso 1 de 1: no apareció el control «Guardar» en 5 s (ventana activa: «Prueba»). Mira la captura y sigue desde ahí.\n1. pulsar «Guardar» ✗ 5 s — no apareció el control «Guardar» en 5 s (ventana activa: «Prueba»)\nMarco 1366×768 (x a la derecha, y hacia abajo). Ventana activa: «Prueba».";
        assert_eq!(
            leer_paso(f, false),
            SalidaPaso::Fallo {
                motivo: "no apareció el control «Guardar» en 5 s (ventana activa: «Prueba»)".into(),
                linea: "1. pulsar «Guardar» ✗ 5 s — no apareció el control «Guardar» en 5 s (ventana activa: «Prueba»)".into(),
                cola: "\nMarco 1366×768 (x a la derecha, y hacia abajo). Ventana activa: «Prueba».".into(),
            }
        );
        let fr = "La persona me frenó con Esc dos veces en el paso 1 de 1. No hago nada más; avísale y espera una nueva orden.\n1. esperar 3 s ✗ frenado";
        assert_eq!(leer_paso(fr, true), SalidaPaso::Frenado { linea: "1. esperar 3 s ✗ frenado".into() });
        let inv = "No se pudo: el plan tiene errores y no hice ningún paso.\npaso 1: clic necesita x e y (en el marco de la última captura)";
        assert_eq!(leer_paso(inv, true), SalidaPaso::Invalido { error: "clic necesita x e y (en el marco de la última captura)".into() });
        assert_eq!(leer_paso("No se pudo: estado", true), SalidaPaso::Otro { texto: "No se pudo: estado".into() });
    }

    #[test]
    fn el_informe_es_igual_al_de_las_manos() {
        let lineas = vec!["1. abrir «Bloc de notas» ✓ 0,1 s — Abierto: Bloc de notas".to_string(), renumerar("1. escribir «Hola» ✓ 0 s", 2)];
        assert_eq!(
            informe(&Fin::Hecho, 2, 1_260, &lineas, ""),
            "Hecho: 2 pasos en 1,3 s.\n1. abrir «Bloc de notas» ✓ 0,1 s — Abierto: Bloc de notas\n2. escribir «Hola» ✓ 0 s"
        );
        assert!(informe(&Fin::Hecho, 1, 400, &lineas[..1], "").starts_with("Hecho: 1 paso en 0,4 s.\n1. "));
        let f = informe(&Fin::Fallo { n: 2, motivo: "no apareció el control «Guardar» en 5 s".into() }, 4, 0, &lineas, "\nMarco 1366×768.");
        assert!(f.starts_with(
            "Falló el paso 2 de 4: no apareció el control «Guardar» en 5 s. No hice los pasos 3 a 4. Mira la captura y sigue desde ahí.\n1. "
        ));
        assert!(f.ends_with("\n2. escribir «Hola» ✓ 0 s\nMarco 1366×768."));
        assert!(informe(&Fin::Fallo { n: 3, motivo: "x".into() }, 4, 0, &[], "").contains(": x. No hice el paso 4. Mira"));
        assert!(informe(&Fin::Fallo { n: 4, motivo: "x".into() }, 4, 0, &[], "").contains(": x. Mira"));
        assert!(informe(&Fin::Frenado { n: 1 }, 2, 0, &[], "").starts_with("La persona me frenó con Esc dos veces en el paso 1 de 2."));
        assert_eq!(cola_de_captura("Marco 1366×768 (x a la derecha, y hacia abajo). Ventana activa: «P».", false), "\nMarco 1366×768 (x a la derecha, y hacia abajo). Ventana activa: «P».");
        assert_eq!(cola_de_captura("No se pudo: sin pantalla", true), "\nNo pude capturar la pantalla: sin pantalla");
        assert_eq!(segundos_es(5_000), "5 s");
        assert_eq!(segundos_es(12_460), "12,5 s");
    }
}
