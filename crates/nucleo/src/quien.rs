//! Quién habla, sea cual sea el idioma. Cada frase trae una «huella» de la voz (un vector, ver `voz::huella`) y aquí se
//! compara con las voces conocidas. Se aprenden solas: quien la llama por su nombre y le pide algo varias veces queda
//! conocido. Así, sin decir su nombre, la tele o una visita no dan órdenes, sin reglas para cada idioma.

use serde::{Deserialize, Serialize};

/// La voz de una frase: un vector de norma 1.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Huella(Vec<f32>);

impl Huella {
    /// `None` si no hay números o alguno no es válido.
    pub fn nueva(numeros: Vec<f32>) -> Option<Huella> {
        let norma = numeros.iter().map(|x| x * x).sum::<f32>().sqrt();
        (norma.is_finite() && norma > 0.0).then(|| Huella(numeros.into_iter().map(|x| x / norma).collect()))
    }

    /// De -1 a 1: cuanto más alto, más probable que sea la misma persona.
    fn parecido(&self, otra: &Huella) -> f32 {
        if self.0.len() != otra.0.len() {
            return -1.0;
        }
        self.0.iter().zip(&otra.0).map(|(a, b)| a * b).sum()
    }
}

/// Es un dato biométrico: nunca sale entero en un registro.
impl std::fmt::Debug for Huella {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Huella({})", self.0.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quien {
    /// Todavía no la ha llamado nadie por su nombre.
    Nadie,
    Conocida,
    /// Frase demasiado corta, voz mezclada o sin huella: no se sabe.
    Dudosa,
    Otra,
}

/// Medido con 10 voces en 6 idiomas (`herramientas/medir_huella.py`).
const ES_LA_MISMA: f32 = 0.45;
/// Con 0,35 se rechazaba a su dueño: de lejos o con la tele puesta su voz baja a 0,24-0,34, y la tele casi nunca pasa de
/// 0,20 (registro del 26-12: dos órdenes suyas perdidas con 0,30 y 0,34).
const ES_OTRA: f32 = 0.22;
/// Con la voz a medio aprender hay pocas muestras: hace falta más diferencia para decir que es otra.
const ES_OTRA_A_MEDIAS: f32 = 0.20;
/// Frases con las que una voz queda conocida, y las que se guardan de cada una (las más recientes).
pub const PARA_CONOCERLA: usize = 3;
const GUARDADAS: usize = 12;
/// Voces a medio aprender que se recuerdan.
const A_MEDIAS: usize = 3;
/// Con menos audio que esto la huella no es de fiar.
const SEGUNDOS_PARA_JUZGAR: f32 = 1.0;
const SEGUNDOS_PARA_APRENDER: f32 = 1.2;
/// Dicha encima de otra voz, la huella sale mezclada: una orden de 1,3 s de su dueño dio 0,07 y 0,23 con una película.
const SEGUNDOS_PARA_JUZGAR_MEZCLADA: f32 = 2.0;
/// Dudosa, pero más cerca de ser la misma: vale para una orden clara (a su dueño se le rechazó una con 0,37 el 26-12).
const SE_LE_ACERCA: f32 = 0.30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Persona {
    muestras: Vec<Huella>,
    /// El promedio de sus muestras.
    centro: Option<Huella>,
}

impl Persona {
    fn conocida(&self) -> bool {
        self.muestras.len() >= PARA_CONOCERLA
    }

    fn parecido(&self, h: &Huella) -> f32 {
        self.centro.as_ref().map_or(-1.0, |c| c.parecido(h))
    }

    fn agregar(&mut self, h: Huella) {
        if self.muestras.len() == GUARDADAS {
            self.muestras.remove(0);
        }
        self.muestras.push(h);
        let mut suma = vec![0.0; self.muestras[0].0.len()];
        for m in &self.muestras {
            suma.iter_mut().zip(&m.0).for_each(|(s, x)| *s += x);
        }
        self.centro = Huella::nueva(suma);
    }
}

/// Las voces que conoce o está aprendiendo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Voces {
    personas: Vec<Persona>,
}

impl Voces {
    pub fn desde_json(texto: &str) -> Option<Voces> {
        serde_json::from_str(texto).ok()
    }

    pub fn a_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn conocidas(&self) -> usize {
        self.personas.iter().filter(|p| p.conocida()).count()
    }

    /// Frases que lleva la voz más avanzada de las que aún aprende.
    pub fn aprendidas(&self) -> usize {
        self.personas.iter().filter(|p| !p.conocida()).map(|p| p.muestras.len()).max().unwrap_or(0)
    }

    pub fn quien(&self, huella: Option<&Huella>, segundos: f32) -> Quien {
        if self.personas.is_empty() {
            return Quien::Nadie;
        }
        // Mientras no conoce ninguna del todo, se compara con quien la haya llamado ya, aunque sea una vez.
        let a_medias = self.conocidas() == 0;
        let tope_otra = if a_medias { ES_OTRA_A_MEDIAS } else { ES_OTRA };
        let Some(h) = huella.filter(|_| segundos >= SEGUNDOS_PARA_JUZGAR) else { return Quien::Dudosa };
        match self.personas.iter().filter(|p| a_medias || p.conocida()).map(|p| p.parecido(h)).fold(-1.0, f32::max) {
            p if p >= ES_LA_MISMA => Quien::Conocida,
            p if p >= tope_otra => Quien::Dudosa,
            _ => Quien::Otra,
        }
    }

    /// Lo mismo para una voz oída encima de otra: con poco audio no se le puede decir que no es ella.
    pub fn quien_entre_voces(&self, huella: Option<&Huella>, segundos: f32) -> Quien {
        match self.quien(huella, segundos) {
            Quien::Otra if segundos < SEGUNDOS_PARA_JUZGAR_MEZCLADA => Quien::Dudosa,
            q => q,
        }
    }

    /// ¿Es, probablemente, una voz conocida oída de lejos?
    pub fn se_le_acerca(&self, huella: Option<&Huella>) -> bool {
        self.conocidas() > 0 && huella.is_some_and(|h| self.parecido(h) >= SE_LE_ACERCA)
    }

    /// Cuánto se parece a la voz más cercana de las que tiene: para el registro.
    pub fn parecido(&self, huella: &Huella) -> f32 {
        self.personas.iter().map(|p| p.parecido(huella)).fold(-1.0, f32::max)
    }

    /// Aprende de una frase. `la_llamo`: dijo su nombre o le pidió algo que se cumplió, así que es alguien que la usa y puede empezar una
    /// voz nueva; lo dicho sin el nombre solo refuerza una que ya se le parece. Dice si cambió algo.
    pub fn aprender(&mut self, huella: &Huella, segundos: f32, la_llamo: bool) -> bool {
        if segundos < SEGUNDOS_PARA_APRENDER {
            return false;
        }
        let cerca = self
            .personas
            .iter_mut()
            .map(|p| (p.parecido(huella), p))
            .filter(|(s, _)| *s >= ES_LA_MISMA)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, p)) = cerca {
            p.agregar(huella.clone());
            return true;
        }
        if !la_llamo {
            return false;
        }
        if self.personas.iter().filter(|p| !p.conocida()).count() >= A_MEDIAS
            && let Some(i) = self.personas.iter().position(|p| !p.conocida())
        {
            self.personas.remove(i);
        }
        let mut nueva = Persona::default();
        nueva.agregar(huella.clone());
        self.personas.push(nueva);
        true
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una voz en la dirección `eje`, con un poco de ruido distinto en cada frase.
    fn voz(eje: usize, ruido: usize) -> Huella {
        let mut v = vec![0.0; 32];
        v[eje] = 1.0;
        v[16 + ruido % 16] = 0.6;
        Huella::nueva(v).unwrap()
    }

    fn que_conoce(eje: usize) -> Voces {
        let mut v = Voces::default();
        (0..PARA_CONOCERLA).for_each(|i| assert!(v.aprender(&voz(eje, i), 2.0, true)));
        v
    }

    #[test]
    fn conoce_a_quien_la_llama_varias_veces() {
        let mut v = Voces::default();
        for i in 0..PARA_CONOCERLA {
            // Desde la primera vez que la llama ya distingue su voz de otra.
            assert_eq!(v.quien(Some(&voz(0, 9)), 2.0), if i == 0 { Quien::Nadie } else { Quien::Conocida });
            assert_eq!(v.quien(Some(&voz(1, 9)), 2.0) == Quien::Conocida, false);
            assert_eq!(v.aprendidas(), i);
            v.aprender(&voz(0, i), 2.0, true);
        }
        assert_eq!((v.conocidas(), v.aprendidas()), (1, 0));
        assert_eq!(v.quien(Some(&voz(0, 9)), 2.0), Quien::Conocida);
        assert_eq!(v.quien(Some(&voz(1, 9)), 2.0), Quien::Otra);
    }

    /// Los parecidos del 26-12: su dueño de lejos (0,30 y 0,34) y la tele (0,08 a 0,14).
    #[test]
    fn de_lejos_no_es_otra_persona() {
        let v = que_conoce(0);
        let con = |x: f32| {
            let mut h = vec![0.0; 32];
            h[0] = x;
            h[2] = (1.0 - x * x).sqrt();
            let h = Huella::nueva(h).unwrap();
            (v.parecido(&h), v.quien(Some(&h), 2.0))
        };
        for x in [0.33, 0.38] {
            let (p, q) = con(x);
            assert!((0.28..0.36).contains(&p), "{p}");
            assert_eq!(q, Quien::Dudosa);
        }
        for x in [0.0, 0.1, 0.15] {
            assert_eq!(con(x).1, Quien::Otra);
        }
        // Encima de otra voz y corta, no se sabe; larga, sí.
        assert_eq!(v.quien_entre_voces(Some(&voz(1, 9)), 1.3), Quien::Dudosa);
        assert_eq!(v.quien_entre_voces(Some(&voz(1, 9)), 2.5), Quien::Otra);
        assert!(v.se_le_acerca(Some(&voz(0, 9))) && !v.se_le_acerca(Some(&voz(1, 9))) && !v.se_le_acerca(None));
    }

    #[test]
    fn lo_corto_o_sin_huella_es_dudoso() {
        let v = que_conoce(0);
        assert_eq!(v.quien(Some(&voz(1, 0)), 0.6), Quien::Dudosa);
        assert_eq!(v.quien(None, 3.0), Quien::Dudosa);
    }

    #[test]
    fn la_tele_no_se_aprende_sola() {
        let mut v = que_conoce(0);
        (0..20).for_each(|i| assert!(!v.aprender(&voz(1, i), 3.0, false)));
        assert_eq!(v.quien(Some(&voz(1, 0)), 3.0), Quien::Otra);
        // Ni lo suelto de varias voces distintas junta una conocida, ni borra la tuya.
        (2..14).for_each(|e| _ = v.aprender(&voz(e, e), 3.0, true));
        assert_eq!(v.conocidas(), 1);
        assert_eq!(v.quien(Some(&voz(0, 3)), 3.0), Quien::Conocida);
    }

    #[test]
    fn otra_persona_de_la_casa_tambien_queda_conocida() {
        let mut v = que_conoce(0);
        (0..PARA_CONOCERLA).for_each(|i| _ = v.aprender(&voz(1, i), 2.0, true));
        assert_eq!(v.conocidas(), 2);
        assert_eq!(v.quien(Some(&voz(1, 9)), 2.0), Quien::Conocida);
        assert_eq!(v.quien(Some(&voz(0, 9)), 2.0), Quien::Conocida);
    }

    #[test]
    fn se_guarda_acotada_y_no_se_filtra_al_registro() {
        let mut v = que_conoce(0);
        (0..40).for_each(|i| _ = v.aprender(&voz(0, i), 2.0, false));
        assert_eq!(v.personas[0].muestras.len(), GUARDADAS);
        assert_eq!(Voces::desde_json(&v.a_json()), Some(v.clone()));
        assert_eq!(format!("{:?}", voz(0, 0)), "Huella(32)");
        assert_eq!(Voces::desde_json("roto"), None);
        assert_eq!(Huella::nueva(vec![0.0; 4]), None);
        assert_eq!(Huella::nueva(vec![f32::NAN]), None);
    }
}
