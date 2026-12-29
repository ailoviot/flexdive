//! Lo que hay en `sonido/sonido.h`, con la memoria y los punteros a cargo de Rust.

use std::ffi::{CStr, CString, c_char, c_void};
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::NonNull;

#[repr(C)]
struct AltavozC {
    _privado: [u8; 0],
    _marca: PhantomData<(*mut u8, PhantomPinned)>,
}

#[repr(C)]
struct MicrofonoC {
    _privado: [u8; 0],
    _marca: PhantomData<(*mut u8, PhantomPinned)>,
}

unsafe extern "C" {
    fn sonido_salidas(ver: extern "C" fn(*mut c_void, *const c_char, i32), dato: *mut c_void) -> i32;
    fn sonido_altavoz_abrir(salida: *const c_char, hz: u32) -> *mut AltavozC;
    fn sonido_altavoz_tocar(a: *mut AltavozC, muestras: *const i16, cuantas: usize);
    fn sonido_altavoz_pausar(a: *mut AltavozC, si: i32);
    fn sonido_altavoz_sonando(a: *mut AltavozC) -> i32;
    fn sonido_altavoz_cerrar(a: *mut AltavozC);
    fn sonido_microfono_abrir(hz: u32) -> *mut MicrofonoC;
    fn sonido_eco_abrir(salida: *const c_char, hz: u32) -> *mut MicrofonoC;
    fn sonido_microfono_leer(m: *mut MicrofonoC, muestras: *mut f32, caben: i32, espera_ms: i32) -> i32;
    fn sonido_microfono_cerrar(m: *mut MicrofonoC);
}

/// Las salidas conectadas: su nombre y si es la del sistema.
pub(super) fn salidas() -> Vec<(String, bool)> {
    extern "C" fn ver(dato: *mut c_void, nombre: *const c_char, predeterminada: i32) {
        // SAFETY: `dato` es el vector de abajo, que vive durante toda la llamada, y el nombre termina en cero.
        let (v, nombre) = unsafe { (&mut *dato.cast::<Vec<(String, bool)>>(), CStr::from_ptr(nombre)) };
        v.push((nombre.to_string_lossy().into_owned(), predeterminada != 0));
    }
    let mut v: Vec<(String, bool)> = Vec::new();
    // SAFETY: solo llama a `ver` antes de volver.
    unsafe { sonido_salidas(ver, (&raw mut v).cast()) };
    v
}

pub(super) struct Parlante(NonNull<AltavozC>);

// SAFETY: por dentro va con candado; aquí además tiene un solo dueño.
unsafe impl Send for Parlante {}

impl Parlante {
    pub(super) fn abrir(salida: &str, hz: u32) -> Option<Parlante> {
        let nombre = CString::new(salida).unwrap_or_default();
        // SAFETY: el nombre vive durante la llamada.
        NonNull::new(unsafe { sonido_altavoz_abrir(nombre.as_ptr(), hz) }).map(Parlante)
    }

    pub(super) fn tocar(&mut self, m: &[i16]) {
        // SAFETY: copia las muestras antes de volver.
        unsafe { sonido_altavoz_tocar(self.0.as_ptr(), m.as_ptr(), m.len()) }
    }

    pub(super) fn pausar(&mut self, si: bool) {
        // SAFETY: el puntero vale hasta `drop`.
        unsafe { sonido_altavoz_pausar(self.0.as_ptr(), i32::from(si)) }
    }

    pub(super) fn sonando(&self) -> bool {
        // SAFETY: igual que arriba.
        unsafe { sonido_altavoz_sonando(self.0.as_ptr()) != 0 }
    }
}

impl Drop for Parlante {
    fn drop(&mut self) {
        // SAFETY: nadie más lo tiene.
        unsafe { sonido_altavoz_cerrar(self.0.as_ptr()) }
    }
}

pub(super) struct Captura(NonNull<MicrofonoC>);

impl Captura {
    pub(super) fn abrir(hz: u32) -> Option<Captura> {
        // SAFETY: sin parámetros que cuidar.
        NonNull::new(unsafe { sonido_microfono_abrir(hz) }).map(Captura)
    }

    /// Lo que está sonando por esa salida (o por la del sistema). `None` si este sistema no lo permite.
    pub(super) fn de_la_salida(salida: &str, hz: u32) -> Option<Captura> {
        let nombre = CString::new(salida).unwrap_or_default();
        // SAFETY: el nombre vive durante la llamada.
        NonNull::new(unsafe { sonido_eco_abrir(nombre.as_ptr(), hz) }).map(Captura)
    }

    /// Cuántas muestras copió en `v` (0 si no llegó nada a tiempo); `None` si el micrófono se cortó.
    pub(super) fn leer(&mut self, v: &mut [f32], espera_ms: i32) -> Option<usize> {
        let caben = i32::try_from(v.len()).unwrap_or(i32::MAX);
        // SAFETY: no escribe más de lo que cabe.
        usize::try_from(unsafe { sonido_microfono_leer(self.0.as_ptr(), v.as_mut_ptr(), caben, espera_ms) }).ok()
    }
}

impl Drop for Captura {
    fn drop(&mut self) {
        // SAFETY: nadie más lo tiene.
        unsafe { sonido_microfono_cerrar(self.0.as_ptr()) }
    }
}

#[cfg(test)]
mod pruebas {
    use std::time::{Duration, Instant};

    use super::*;

    const HZ: u32 = 16_000;

    fn tono(ms: u32) -> Vec<i16> {
        (0..HZ * ms / 1000).map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / HZ as f32).sin() * 16_000.0) as i16).collect()
    }

    /// Lo fuerte que suena de media lo que oye el micrófono durante ese tiempo.
    fn nivel(m: &mut Captura, ms: u64) -> f32 {
        let (mut v, mut suma, mut n) = ([0f32; 1024], 0f32, 0usize);
        let fin = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < fin {
            let k = m.leer(&mut v, 20).expect("micrófono");
            suma += v[..k].iter().map(|x| x * x).sum::<f32>();
            n += k;
        }
        assert!(n as u64 > u64::from(HZ) * ms / 1000 / 2, "llegaron {n} muestras en {ms} ms");
        (suma / n as f32).sqrt()
    }

    /// Necesita una sala donde el micrófono oiga lo que suena (un «null sink» de PulseAudio llamado «Sala», como salida del sistema).
    #[test]
    #[ignore = "necesita una sala de sonido de prueba"]
    fn lo_que_suena_se_oye() {
        let salidas = salidas();
        println!("{salidas:?}");
        // Nunca con el micrófono y los parlantes de verdad.
        assert!(salidas.iter().any(|s| s.1 && s.0 == "Sala"), "la salida del sistema no es la sala de prueba");
        let mut m = Captura::abrir(HZ).expect("micrófono");
        // La sala de prueba despierta en bloques de hasta 2 s.
        let t = Instant::now();
        while m.leer(&mut [0f32; 1024], 50).expect("micrófono") == 0 {
            assert!(t.elapsed() < Duration::from_secs(4), "el micrófono no manda nada");
        }
        println!("primera muestra a los {} ms", t.elapsed().as_millis());
        assert!(nivel(&mut m, 400) < 0.001);

        let t = Instant::now();
        let mut p = Parlante::abrir("", HZ).expect("altavoz");
        println!("abre en {} ms", t.elapsed().as_millis());
        p.tocar(&tono(600));
        let t = Instant::now();
        while nivel(&mut m, 20) < 0.05 {
            assert!(t.elapsed() < Duration::from_secs(1));
        }
        println!("se oye a los {} ms", t.elapsed().as_millis());
        // Un seno de 16 000 sobre 32 768 tiene 0,345 de media.
        let n = nivel(&mut m, 200);
        assert!((0.30..0.40).contains(&n), "{n}");

        // En pausa no suena, pero sigue pendiente; luego retoma y termina.
        p.pausar(true);
        let t = Instant::now();
        while nivel(&mut m, 20) > 0.05 {
            assert!(t.elapsed() < Duration::from_secs(1));
        }
        println!("calla a los {} ms de la pausa", t.elapsed().as_millis());
        assert!(nivel(&mut m, 300) < 0.001 && p.sonando());
        p.pausar(false);
        assert!(nivel(&mut m, 250) > 0.1);
        let t = Instant::now();
        while p.sonando() {
            assert!(t.elapsed() < Duration::from_secs(2), "no termina");
            std::thread::sleep(Duration::from_millis(5));
        }

        // La elegida es otra sala: aquí no se oye. Si no existe, suena por la del sistema.
        drop(p);
        nivel(&mut m, 200);
        let otra = salidas.iter().find(|s| !s.1).expect("otra salida").0.clone();
        for (nombre, se_oye) in [(otra.as_str(), false), ("Una que no existe", true)] {
            let mut p = Parlante::abrir(nombre, HZ).expect("altavoz");
            p.tocar(&tono(400));
            assert_eq!(nivel(&mut m, 500) > 0.05, se_oye, "{nombre}");
        }
    }
}
