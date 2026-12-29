//! Recorrer los controles de una ventana y saber qué es cada uno.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use plataforma::mac::ax::{self, Elemento, Visto};
use plataforma::mac::{Bordes, ventanas};

/// Hasta dónde se lee.
const PLAZO: Duration = Duration::from_millis(2_500);

pub fn ventana(id: isize) -> Result<Elemento> {
    if !ax::permitido() {
        bail!("falta el permiso de Accesibilidad: dale a flexDive en Ajustes del Sistema > Privacidad y seguridad > Accesibilidad");
    }
    u32::try_from(id).ok().and_then(ventanas::elemento).ok_or_else(|| anyhow!("esa ventana no publica sus controles"))
}

/// Recorre por capas desde `raices`. `entrar`: si se miran los de dentro de ese.
pub fn recorrer(raices: Vec<Elemento>, tope: usize, entrar: impl Fn(&Visto) -> bool) -> Vec<Visto> {
    let fin = Instant::now() + PLAZO;
    let (mut todos, mut faltan) = (Vec::new(), VecDeque::from(raices));
    while let Some(e) = faltan.pop_front() {
        if todos.len() >= tope || Instant::now() >= fin {
            break;
        }
        let Some(mut v) = e.ver() else { continue };
        if entrar(&v) {
            faltan.extend(std::mem::take(&mut v.hijos));
        }
        todos.push(v);
    }
    todos
}

pub fn dentro(de: Bordes, s: Bordes) -> bool {
    s.2 > de.0 && s.0 < de.2 && s.3 > de.1 && s.1 < de.3
}

/// Los tipos de control, con los nombres que usa el resto (los de Windows).
pub fn tipo(papel: &str, subpapel: &str) -> Option<&'static str> {
    Some(match (papel, subpapel) {
        (_, "AXTabButton") => "TabItem",
        ("AXRow", "AXOutlineRow") => "TreeItem",
        ("AXButton" | "AXMenuButton" | "AXDisclosureTriangle" | "AXColorWell", _) => "Button",
        ("AXTextField" | "AXTextArea" | "AXSearchField", _) => "Edit",
        ("AXStaticText" | "AXHeading", _) => "Text",
        ("AXLink", _) => "Hyperlink",
        ("AXCheckBox", _) => "CheckBox",
        ("AXRadioButton", _) => "RadioButton",
        ("AXPopUpButton" | "AXComboBox", _) => "ComboBox",
        ("AXSlider", _) => "Slider",
        ("AXIncrementor", _) => "Spinner",
        ("AXMenuItem" | "AXMenuBarItem", _) => "MenuItem",
        ("AXImage", _) => "Image",
        ("AXCell", _) => "DataItem",
        ("AXRow", _) => "ListItem",
        ("AXWebArea", _) => "Document",
        ("AXToolbar", _) => "ToolBar",
        _ => return None,
    })
}

/// Cómo se llama un control: su título, su descripción o, si es un texto, lo que dice.
pub fn nombre(v: &Visto) -> String {
    let lleno = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
    let dice = || v.valor.as_ref().filter(|_| matches!(v.papel.as_str(), "AXStaticText" | "AXHeading")).and_then(ax::texto);
    lleno(&v.titulo).or_else(|| lleno(&v.descripcion)).or_else(dice).unwrap_or_default()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todos_los_tipos_valen_para_la_ia() {
        let papeles = [
            "AXButton", "AXMenuButton", "AXTextField", "AXTextArea", "AXStaticText", "AXLink", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
            "AXComboBox", "AXSlider", "AXIncrementor", "AXMenuItem", "AXMenuBarItem", "AXImage", "AXCell", "AXRow", "AXWebArea", "AXToolbar",
        ];
        for (p, s) in papeles.iter().map(|p| (*p, "")).chain([("AXRadioButton", "AXTabButton"), ("AXRow", "AXOutlineRow")]) {
            let t = tipo(p, s).unwrap_or_else(|| panic!("{p}"));
            assert!(crate::dominio::tipo_util(t), "{p}: {t}");
        }
        assert_eq!((tipo("AXGroup", ""), tipo("AXRadioButton", "AXTabButton")), (None, Some("TabItem")));
    }

    #[test]
    fn lo_que_cae_fuera_no_se_ve() {
        let v = (100, 100, 200, 200);
        assert!(dentro(v, (150, 150, 160, 160)) && dentro(v, (90, 90, 110, 110)));
        assert!(!dentro(v, (200, 100, 210, 110)) && !dentro(v, (100, 300, 200, 400)));
    }
}
