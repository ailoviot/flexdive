//! Una sola copia abierta: si se abre otra (por ejemplo desde el acceso directo), despierta a la primera.

pub enum Instancia {
    Primera,
    YaAbierta,
}

/// Solo para pruebas: una copia aparte (FLEXDIVE_INSTANCIA=prueba) que no despierta a la tuya ni choca con ella.
pub fn sufijo() -> String {
    std::env::var("FLEXDIVE_INSTANCIA").ok().filter(|s| !s.trim().is_empty()).map(|s| format!(".{}", s.trim())).unwrap_or_default()
}

pub fn asegurar_unica(al_despertar: impl Fn() + Send + 'static) -> Instancia {
    crate::so::instancia::asegurar_unica(&sufijo(), al_despertar)
}
