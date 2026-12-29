//! Las pestañas y la barra de direcciones de un navegador, con UI Automation (sin leer la página).

use anyhow::{Result, anyhow};
use uiautomation::patterns::{UIInvokePattern, UISelectionItemPattern, UIValuePattern};
use uiautomation::types::{ControlType, Handle};
use uiautomation::{UIAutomation, UIElement, UITreeWalker};

/// Lo que se recorre, como mucho, de los controles propios de un navegador (sin la página).
const MAX_CONTROLES: usize = 900;
const MAX_HONDO: usize = 18;

/// Necesita un hilo sin COM de un solo hilo: siempre uno propio.
pub struct Lector(UIAutomation);

pub struct Pestana {
    pub titulo: String,
    pub elegida: bool,
    el: UIElement,
}

/// Un navegador abierto: sus pestañas y su barra de direcciones.
pub struct Navegador {
    pub ventana: isize,
    pub pestanas: Vec<Pestana>,
    barra: Option<UIElement>,
}

impl Lector {
    pub fn nuevo() -> Result<Self> {
        UIAutomation::new().map(Lector).map_err(|e| anyhow!("UI Automation: {e}"))
    }

    pub fn leer(&self, ventana: isize) -> Result<Navegador> {
        let e = |e: uiautomation::Error| anyhow!("{e}");
        let raiz = self.0.element_from_handle(Handle::from(ventana)).map_err(e)?;
        let w = self.0.get_control_view_walker().map_err(e)?;
        let mut n = Navegador { ventana, pestanas: Vec::new(), barra: None };
        recorrer(&w, &raiz, 0, &mut 0, &mut n);
        Ok(n)
    }
}

impl Navegador {
    pub fn tiene_barra(&self) -> bool {
        self.barra.is_some()
    }

    pub fn direccion(&self) -> String {
        self.barra.as_ref().and_then(|b| b.get_pattern::<UIValuePattern>().ok()?.get_value().ok()).unwrap_or_default()
    }

    /// Le da el teclado a la barra. `false` si no se deja.
    pub fn ir_a_la_barra(&self) -> bool {
        self.barra.as_ref().is_some_and(|b| b.set_focus().is_ok())
    }

    /// ¿Lo que se escriba cae en la barra?
    pub fn en_la_barra(&self, lector: &Lector) -> bool {
        let auto = &lector.0;
        self.barra.as_ref().is_some_and(|b| auto.get_focused_element().and_then(|f| auto.compare_elements(&f, b)).unwrap_or(false))
    }
}

impl Pestana {
    /// Pide pasar a ella.
    pub fn elegir(&self) -> bool {
        self.el.get_pattern::<UISelectionItemPattern>().and_then(|p| p.select()).is_ok()
    }

    pub fn esta_elegida(&self) -> Option<bool> {
        self.el.get_pattern::<UISelectionItemPattern>().and_then(|p| p.is_selected()).ok()
    }

    pub fn titulo_ahora(&self) -> Option<String> {
        self.el.get_name().ok()
    }

    /// Pulsa su botón de cerrar, si lo enseña (Chrome, Edge y los demás de su familia).
    pub fn cerrar(&self, lector: &Lector) -> bool {
        self.boton_de_cerrar(lector).is_some_and(|b| b.invoke().is_ok())
    }

    fn boton_de_cerrar(&self, lector: &Lector) -> Option<UIInvokePattern> {
        let w = lector.0.get_control_view_walker().ok()?;
        let mut hijo = w.get_first_child(&self.el).ok();
        while let Some(h) = hijo {
            if h.get_classname().is_ok_and(|c| c.contains("CloseButton")) {
                return h.get_pattern().ok();
            }
            hijo = w.get_next_sibling(&h).ok();
        }
        None
    }
}

fn recorrer(w: &UITreeWalker, el: &UIElement, hondo: usize, vistos: &mut usize, n: &mut Navegador) {
    let mut hijo = w.get_first_child(el).ok();
    while let Some(h) = hijo {
        *vistos += 1;
        if *vistos > MAX_CONTROLES {
            return;
        }
        match h.get_control_type() {
            // La página: ni se mira (puede tener miles de controles, y pestañas suyas).
            Ok(ControlType::Document) => {}
            Ok(ControlType::TabItem) => {
                let elegida = h.get_pattern::<UISelectionItemPattern>().and_then(|p| p.is_selected()).unwrap_or(false);
                let titulo = h.get_name().unwrap_or_default();
                n.pestanas.push(Pestana { titulo, elegida, el: h.clone() });
            }
            Ok(ControlType::Edit) if n.barra.is_none() => n.barra = Some(h.clone()),
            _ if hondo < MAX_HONDO => recorrer(w, &h, hondo + 1, vistos, n),
            _ => {}
        }
        hijo = w.get_next_sibling(&h).ok();
    }
}
