use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};

pub fn vale(mensaje: &[u8], firma: &[u8], llave: &[u8]) -> bool {
    UnparsedPublicKey::new(&ED25519, llave).verify(mensaje, firma).is_ok()
}
