#[cfg(target_os = "linux")]
#[path = "../linux/pulso.rs"]
mod pulso;
#[cfg(target_os = "macos")]
#[path = "../mac/llamadas.rs"]
mod mac;

/// En Linux lo dice el servidor de sonido (PulseAudio, o PipeWire por su puente). En macOS, CoreAudio.
pub fn usando_microfono() -> Vec<String> {
    #[cfg(target_os = "linux")]
    return pulso::grabando().unwrap_or_default();
    #[cfg(target_os = "macos")]
    return mac::grabando();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    Vec::new()
}
