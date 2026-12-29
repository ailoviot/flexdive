use std::thread;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey, VK_F1, VK_RETURN,
    VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT};

use crate::atajo::{Atajo, SinAtajo, Tecla};

/// El hilo que espera el atajo.
pub struct Registrado(u32);

impl Registrado {
    pub fn soltar(&self) {
        // SAFETY: solo deja un mensaje a ese hilo; si ya terminó, no pasa nada.
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

fn modificadores(a: &Atajo) -> HOT_KEY_MODIFIERS {
    [(a.ctrl, MOD_CONTROL), (a.alt, MOD_ALT), (a.mayus, MOD_SHIFT), (a.win, MOD_WIN)]
        .into_iter()
        .filter(|(si, _)| *si)
        .fold(MOD_NOREPEAT, |todos, (_, m)| todos | m)
}

/// El código de tecla de Windows.
fn codigo(t: Tecla) -> u32 {
    match t {
        Tecla::Espacio => VK_SPACE.0.into(),
        Tecla::Enter => VK_RETURN.0.into(),
        Tecla::Caracter(c) => c.to_ascii_uppercase().into(),
        Tecla::F(n) => u32::from(VK_F1.0) + u32::from(n) - 1,
    }
}

pub fn registrar(atajo: &Atajo, al_pulsar: impl Fn() + Send + 'static) -> Result<Registrado, SinAtajo> {
    let (m, t) = (modificadores(atajo), codigo(atajo.tecla));
    let (tx, rx) = std::sync::mpsc::channel();
    // SAFETY: el atajo se registra, se espera y se suelta en este mismo hilo.
    thread::spawn(move || unsafe {
        let r = RegisterHotKey(None, 1, m, t);
        let _ = tx.send(r.as_ref().map(|_| GetCurrentThreadId()).map_err(|e| e.message().to_string()));
        if r.is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                al_pulsar();
            }
        }
        let _ = UnregisterHotKey(None, 1);
    });
    let hilo = rx.recv().map_err(|e| SinAtajo::Ocupado(e.to_string()))?.map_err(SinAtajo::Ocupado)?;
    Ok(Registrado(hilo))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::atajo::parsear;

    #[test]
    fn codigos_de_windows() {
        let a = parsear("ctrl+alt+espacio").unwrap();
        assert_eq!((codigo(a.tecla), modificadores(&a)), (0x20, MOD_NOREPEAT | MOD_CONTROL | MOD_ALT));
        let a = parsear("Win + Shift + K").unwrap();
        assert_eq!((codigo(a.tecla), modificadores(&a)), ('K' as u32, MOD_NOREPEAT | MOD_WIN | MOD_SHIFT));
        assert_eq!(codigo(parsear("alt+f9").unwrap().tecla), 0x78);
    }
}
