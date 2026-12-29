//! La pantalla principal: aquí basta `xcap`.

use anyhow::Result;

pub type Pantalla = xcap::Monitor;

pub fn principal() -> Result<Pantalla> {
    crate::sistema::monitor_principal()
}
