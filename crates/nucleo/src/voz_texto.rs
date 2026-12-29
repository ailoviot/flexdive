//! Una respuesta escrita no siempre se puede leer en voz alta: se le quitan marcas, enlaces y emojis.

/// Deja el texto listo para la voz: sin markdown, sin emojis, sin direcciones largas y con un tope.
pub fn para_hablar(texto: &str) -> String {
    let mut s = quitar_enlaces(texto);
    for marca in ["**", "__", "`", "#", "*", "~~", ">"] {
        s = s.replace(marca, "");
    }
    let s: String = s
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '•']).trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(". ")
        .replace(".. ", ". ")
        .replace(":. ", ": ")
        .chars()
        .filter(|c| !es_emoji(*c))
        .collect();
    let s = s.split_whitespace().filter(|p| !p.starts_with("http")).collect::<Vec<_>>().join(" ");
    tope(&s, 420)
}

fn quitar_enlaces(texto: &str) -> String {
    // [texto](dirección) → texto
    let mut salida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(i) = resto.find('[') {
        let (antes, desde) = resto.split_at(i);
        salida.push_str(antes);
        match (desde.find("]("), desde.find(')')) {
            (Some(c), Some(p)) if c < p => {
                salida.push_str(&desde[1..c]);
                resto = &desde[p + 1..];
            }
            _ => {
                salida.push('[');
                resto = &desde[1..];
            }
        }
    }
    salida.push_str(resto);
    salida
}

fn es_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0x2300..=0x23FF)
}

/// Corta en el último final de frase antes del tope, para no dejar una idea a medias.
fn tope(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.trim().to_string();
    }
    let corto: String = texto.chars().take(max).collect();
    match corto.rfind(['.', '!', '?', '。', '؟']) {
        Some(i) if i > max / 3 => corto[..=i].trim().to_string(),
        _ => format!("{}…", corto.trim_end()),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn quita_markdown_y_emojis() {
        let r = para_hablar("¡Listo! Te puse **\"Los Villancicos\"** (42:52) 🎄✨");
        assert_eq!(r, "¡Listo! Te puse \"Los Villancicos\" (42:52)");
    }

    #[test]
    fn listas_y_enlaces_se_vuelven_frases() {
        let r = para_hablar("Encontré:\n- [Noche de paz](https://youtu.be/x)\n- El burrito sabanero");
        assert_eq!(r, "Encontré: Noche de paz. El burrito sabanero");
    }

    #[test]
    fn corta_en_un_final_de_frase() {
        let largo = format!("{} Fin.", "Una frase corta. ".repeat(40));
        let r = para_hablar(&largo);
        assert!(r.chars().count() <= 420);
        assert!(r.ends_with('.'));
    }
}
