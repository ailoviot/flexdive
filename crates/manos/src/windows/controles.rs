//! Los botones, textos y menús de otras ventanas, con UI Automation (lo que usan los lectores de pantalla).
//! Todo debe llamarse desde un hilo sin COM de un solo hilo (por ejemplo `spawn_blocking` o uno recién creado).

use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use uiautomation::patterns::UIInvokePattern;
use uiautomation::types::{ControlType, ElementMode, Handle, TreeScope, UIProperty};
use uiautomation::variants::Variant;
use uiautomation::{UIAutomation, UIElement, core::UICondition};

use crate::dominio::{recortar, tipo_util};
use crate::sistema::Control;

fn e(e: uiautomation::Error) -> anyhow::Error {
    anyhow!("{e}")
}

fn automatizacion() -> Result<UIAutomation> {
    UIAutomation::new().map_err(|e| anyhow!("UI Automation: {e}"))
}

/// Los controles a la vista de una ventana. `despertar`: esperar a que un navegador publique los suyos.
pub fn leer(ventana: isize, despertar: bool) -> Result<Vec<Control>> {
    let auto = automatizacion()?;
    let raiz = auto.element_from_handle(Handle::from(ventana)).map_err(e)?;
    let cache = auto.create_cache_request().map_err(e)?;
    for p in [
        UIProperty::Name,
        UIProperty::ControlType,
        UIProperty::BoundingRectangle,
        UIProperty::IsOffscreen,
        UIProperty::IsEnabled,
        UIProperty::ValueValue,
    ] {
        cache.add_property(p).map_err(e)?;
    }
    cache.set_element_mode(ElementMode::None).map_err(e)?;
    let condicion = auto.get_control_view_condition().map_err(e)?;
    let buscar = || raiz.find_all_build_cache(TreeScope::Descendants, &condicion, &cache).map_err(e);
    let mut todos = buscar()?;
    if despertar && todos.len() < 15 {
        // Chrome, Edge y las apps Electron solo publican sus controles cuando alguien los pide:
        // la primera lectura los despierta y la segunda ya los trae.
        thread::sleep(Duration::from_millis(900));
        todos = buscar()?;
    }
    Ok(todos.iter().filter_map(a_la_vista).collect())
}

fn a_la_vista(el: &UIElement) -> Option<Control> {
    if el.is_cached_offscreen().unwrap_or(false) {
        return None;
    }
    let tipo = format!("{:?}", el.get_cached_control_type().ok()?);
    if !tipo_util(&tipo) {
        return None;
    }
    let r = el.get_cached_bounding_rectangle().ok()?;
    if r.get_width() <= 1 || r.get_height() <= 1 {
        return None;
    }
    let valor = el.get_cached_property_value(UIProperty::ValueValue).ok().and_then(|v| v.get_string().ok());
    Some(Control {
        tipo,
        nombre: recortar(&el.get_cached_name().unwrap_or_default(), 120),
        valor: valor.map(|v| recortar(&v, 120)).unwrap_or_default(),
        centro: (r.get_left() + r.get_width() / 2, r.get_top() + r.get_height() / 2),
    })
}

/// Los nombres de todo lo que hay en una ventana.
pub fn nombres(ventana: isize) -> Result<Vec<String>> {
    let auto = automatizacion()?;
    let cache = auto.create_cache_request().map_err(e)?;
    cache.add_property(UIProperty::Name).map_err(e)?;
    let todo = auto.get_control_view_condition().map_err(e)?;
    let raiz = auto.element_from_handle(Handle::from(ventana)).map_err(e)?;
    let hijos = raiz.find_all_build_cache(TreeScope::Descendants, &todo, &cache).map_err(e)?;
    Ok(hijos.iter().filter_map(|h| h.get_cached_name().ok()).collect())
}

/// Encuentra botones por su nombre.
pub struct Botones {
    auto: UIAutomation,
    es_boton: UICondition,
}

pub struct Boton(UIElement);

impl Botones {
    pub fn nuevo() -> Result<Self> {
        let auto = automatizacion()?;
        let es_boton = auto
            .create_property_condition(UIProperty::ControlType, Variant::from(ControlType::Button as i32), None)
            .map_err(e)?;
        Ok(Botones { auto, es_boton })
    }

    pub fn buscar(&self, ventana: isize, es: impl Fn(&str) -> bool) -> Option<Boton> {
        let raiz = self.auto.element_from_handle(Handle::from(ventana)).ok()?;
        let todos = raiz.find_all(TreeScope::Descendants, &self.es_boton).ok()?;
        todos.into_iter().find(|b| es(&b.get_name().unwrap_or_default())).map(Boton)
    }
}

impl Boton {
    pub fn nombre(&self) -> String {
        self.0.get_name().unwrap_or_default()
    }

    /// Lo pulsa sin el ratón. `false` si no se deja.
    pub fn pulsar(&self) -> bool {
        self.0.get_pattern::<UIInvokePattern>().and_then(|p| p.invoke()).is_ok()
    }

    pub fn centro(&self) -> Result<(i32, i32)> {
        let r = self.0.get_bounding_rectangle().map_err(e)?;
        Ok((r.get_left() + r.get_width() / 2, r.get_top() + r.get_height() / 2))
    }
}
