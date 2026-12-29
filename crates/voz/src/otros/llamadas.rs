#[cfg(target_os = "linux")]
#[path = "../linux/pulso.rs"]
mod pulso;

/// En Linux lo dice el servidor de sonido (PulseAudio, o PipeWire por su puente). En macOS falta.
pub fn usando_microfono() -> Vec<String> {
    #[cfg(target_os = "linux")]
    return pulso::grabando().unwrap_or_default();
    #[cfg(not(target_os = "linux"))]
    Vec::new()
}
