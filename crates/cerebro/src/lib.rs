//! El cerebro de flexDive: el puerto (`Cerebro`) y sus adaptadores.
//!
//! - `traductor`: convierte la salida de Claude Code en eventos del núcleo (puro, con pruebas).
//! - `instrucciones`: arma las instrucciones según el idioma y la personalidad (puro, con pruebas).
//! - `mensaje`: arma cada orden para la sesión en vivo, con la captura de pantalla (puro, con pruebas).
//! - `claude_code`: una sesión de tu Claude Code siempre abierta, con las manos conectadas y solo esas
//!   herramientas permitidas. Al estar ya arrancada, cada orden empieza al instante.
//!
//! Sobre la suscripción: este adaptador usa el Claude Code que tú instalaste y con el que tú iniciaste
//! sesión, para tu uso personal. Para distribuir flexDive hará falta otro adaptador (clave de API,
//! o Codex/opencode por ACP), porque las reglas de Anthropic no permiten ofrecer el inicio de sesión
//! de Claude.ai dentro de un producto de terceros.

pub mod acp;
pub mod acp_traductor;
pub mod api;
pub mod claude_code;
pub mod instrucciones;
pub mod mcp_cliente;
pub mod mensaje;
pub mod traductor;

use nucleo::EventoCerebro;
pub use plataforma::red as http;

/// Una orden, con lo que se ve en pantalla en ese momento (así el cerebro no gasta un paso en mirar).
pub struct Pedido {
    pub texto: String,
    /// Captura en JPEG, en el mismo marco que usan las manos para sus coordenadas.
    pub captura: Option<Captura>,
}

pub struct Captura {
    pub jpeg: Vec<u8>,
    pub ancho: u32,
    pub alto: u32,
    pub ventana_activa: String,
}

pub type AlEvento = Box<dyn Fn(EventoCerebro) + Send + Sync>;

/// Lo que se le pide a cualquier cerebro.
pub trait Cerebro: Send + Sync {
    /// Lo deja arrancado y esperando, para que la primera orden no espere.
    fn preparar(&self);
    /// Cumple una orden contando lo que hace; los eventos llegan hasta `Termino` o `Fallo`.
    fn pedir(&self, pedido: Pedido, al_evento: AlEvento) -> anyhow::Result<()>;
    /// Frena lo que esté haciendo y queda listo otra vez, con la misma conversación.
    fn detener(&self);
    /// Lo que dices mientras trabaja: se le pasa a la orden en curso, sin frenarla (lo lee en su próximo paso).
    /// Sus eventos siguen llegando al mismo oyente, y `Termino` solo llega con el último resultado.
    fn agregar(&self, _texto: String) -> anyhow::Result<()> {
        anyhow::bail!("este cerebro no sabe recibir nada a mitad de una orden")
    }
    /// Empieza una conversación nueva (por ejemplo, tras un rato sin órdenes).
    fn olvidar(&self);
    /// Otra IA igual dentro de lo que este ya tiene encendido, con las instrucciones `aparte` de sus ajustes, sin manos y
    /// pensando lo justo: trabaja a la vez que él sin ocupar más memoria. `None` si este cerebro no sabe hacerlo.
    fn aparte(&self) -> Option<std::sync::Arc<dyn Cerebro>> {
        None
    }
    /// Se apaga del todo y olvida la conversación: no ocupa memoria hasta el próximo `preparar`.
    fn descansar(&self);
}
