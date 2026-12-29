//! El cifrado de las direcciones https. Se confía en los mismos certificados que el sistema, y sin uno válido no se
//! conecta: no hay forma de saltárselo.

use std::io;
use std::net::TcpStream;
use std::sync::{Arc, LazyLock};

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};

/// Se prepara una vez: así las conexiones siguientes al mismo servidor retoman la sesión y saludan más rápido.
static AJUSTES: LazyLock<Result<Arc<ClientConfig>, String>> = LazyLock::new(preparar);

/// Lee los certificados si aún no se leyeron.
pub(super) fn preparado() {
    LazyLock::force(&AJUSTES);
}

fn preparar() -> Result<Arc<ClientConfig>, String> {
    let mut raices = RootCertStore::empty();
    let del_sistema = rustls_native_certs::load_native_certs();
    raices.add_parsable_certificates(del_sistema.certs);
    if raices.is_empty() {
        let porque = del_sistema.errors.first().map(|e| format!(" ({e})")).unwrap_or_default();
        return Err(format!("este sistema no tiene certificados de confianza{porque}; instala el paquete «ca-certificates»"));
    }
    let mut c = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(raices)
        .with_no_client_auth();
    c.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(c))
}

/// Saluda al servidor y comprueba que es quien dice ser.
pub(super) fn cifrar(mut tcp: TcpStream, servidor: &str) -> io::Result<StreamOwned<ClientConnection, TcpStream>> {
    let ajustes = AJUSTES.as_ref().map_err(|e| io::Error::other(e.as_str()))?;
    let nombre = ServerName::try_from(servidor.to_string()).map_err(|_| io::Error::other("nombre de servidor no válido"))?;
    let mut conexion = ClientConnection::new(ajustes.clone(), nombre).map_err(io::Error::other)?;
    while conexion.is_handshaking() {
        conexion.complete_io(&mut tcp)?;
    }
    Ok(StreamOwned::new(conexion, tcp))
}

/// Si el fallo es del cifrado, dicho claro.
pub(super) fn explicar(e: &io::Error) -> Option<String> {
    use rustls::CertificateError::*;
    let e = e.get_ref()?.downcast_ref::<rustls::Error>()?;
    let rustls::Error::InvalidCertificate(c) = e else { return Some(format!("falló la conexión segura: {e}")) };
    let porque = match c {
        Expired | ExpiredContext { .. } => "está caducado; mira también si la fecha de este equipo es correcta",
        NotValidForName | NotValidForNameContext { .. } => "es de otro servidor",
        UnknownIssuer => "no lo avala nadie de confianza",
        Revoked => "está anulado",
        _ => return Some(format!("el certificado del servidor no es válido: {e}")),
    };
    Some(format!("no me fío del servidor: su certificado {porque}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Lo que se envía hoy no se podrá descifrar mañana con un ordenador cuántico, si el servidor también sabe.
    #[test]
    #[ignore = "usa internet"]
    fn servidores_de_verdad_con_cifrado_poscuantico() {
        for servidor in ["api.openai.com", "api.anthropic.com", "openrouter.ai", "api.deepseek.com"] {
            let c = cifrar(TcpStream::connect((servidor, 443)).unwrap(), servidor).unwrap();
            println!("{servidor}: {:?}, {:?}", c.conn.protocol_version().unwrap(), c.conn.negotiated_key_exchange_group().unwrap().name());
        }
        let c = cifrar(TcpStream::connect(("api.openai.com", 443)).unwrap(), "api.openai.com").unwrap();
        assert_eq!(c.conn.negotiated_key_exchange_group().unwrap().name(), rustls::NamedGroup::X25519MLKEM768);
    }
}
