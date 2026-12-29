//! Comprobar que algo lo firmó quien hace flexDive (Ed25519).

/// «0aff…» en bytes.
fn de_hex(t: &str) -> Option<Vec<u8>> {
    let t = t.trim();
    let bien = t.len().is_multiple_of(2) && t.bytes().all(|c| c.is_ascii_hexdigit());
    bien.then(|| (0..t.len()).step_by(2).filter_map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect())
}

/// ¿`firma` es la de `mensaje`, hecha con la mitad privada de `llave`? (Las dos, en hexadecimal.)
pub fn vale(mensaje: &[u8], firma: &str, llave: &str) -> bool {
    match (de_hex(firma), de_hex(llave)) {
        (Some(f), Some(l)) => crate::so::firma::vale(mensaje, &f, &l),
        _ => false,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La prueba 2 del RFC 8032.
    #[test]
    fn solo_la_firma_exacta() {
        let llave = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
        let firma = "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00";
        assert!(vale(&[0x72], firma, llave));
        assert!(vale(&[0x72], &format!("{firma}\r\n"), llave));
        assert!(!vale(&[0x73], firma, llave));
        assert!(!vale(&[0x72], &firma.replacen('9', "8", 1), llave));
        for mala in ["", "zz", "ñ1", &firma[2..]] {
            assert!(!vale(&[0x72], mala, llave), "{mala}");
        }
        assert!(!vale(&[0x72], firma, ""));
    }
}
