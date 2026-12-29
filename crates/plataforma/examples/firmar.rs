//! Firma el aviso de una versión nueva. Solo lo usa quien publica flexDive, en Windows.
//! `firmar nueva <llave>` crea la llave (si no existe) y escribe su mitad pública; `firmar <llave> <archivo>` deja `<archivo>.firma`.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [uno, dos] = a.as_slice() else { return Err("firmar nueva <llave> | firmar <llave> <archivo>".into()) };
    let leer = |ruta: &str| -> Result<Ed25519KeyPair, Box<dyn std::error::Error>> {
        Ed25519KeyPair::from_pkcs8(&std::fs::read(ruta)?).map_err(|e| e.to_string().into())
    };
    if uno == "nueva" {
        let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).map_err(|_| "no pude crear la llave")?;
        std::io::Write::write_all(&mut std::fs::File::create_new(dos)?, doc.as_ref())?;
        println!("{}", hex(leer(dos)?.public_key().as_ref()));
    } else {
        let firma = hex(leer(uno)?.sign(&std::fs::read(dos)?).as_ref());
        std::fs::write(format!("{dos}.firma"), firma)?;
        println!("firmado");
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
