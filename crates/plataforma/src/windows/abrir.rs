use std::path::Path;
use std::process::Command;

use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

pub fn texto(archivo: &Path) -> std::io::Result<()> {
    Command::new("notepad.exe").arg(archivo).spawn().map(drop)
}

pub fn permisos_del_microfono() -> std::io::Result<()> {
    Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn().map(drop)
}

pub fn ceder_el_frente() {
    // SAFETY: solo cambia quién puede ponerse delante.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}
