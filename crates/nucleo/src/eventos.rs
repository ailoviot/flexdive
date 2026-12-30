use serde_json::Value;

/// Lo que cuenta el cerebro mientras trabaja, ya traducido de su formato propio.
#[derive(Clone, Debug, PartialEq)]
pub enum EventoCerebro {
    /// Arrancó: id de la conversación (para continuarla), modelo y si las manos quedaron conectadas.
    Listo { sesion: String, modelo: String, manos: bool },
    /// Un comentario mientras trabaja ("Voy a abrir YouTube").
    Dice(String),
    /// Está pensando o escribiendo: da señales de vida, aunque aún no haya nada que mostrar.
    Piensa,
    /// Lo que va escribiendo de su respuesta, a trozos (también es señal de vida).
    Escribe(String),
    /// Empezó a escribir algo largo y no volverá a dar señales hasta acabarlo.
    EscribeLargo,
    /// Va a usar una herramienta.
    Usa { herramienta: String, entrada: Value },
    /// Lo que devolvió la herramienta.
    Resultado { error: bool, texto: String },
    /// Terminó su turno.
    Termino { respuesta: String, error: bool, segundos: f64, turnos: u32 },
    /// El proceso no arrancó o se cayó.
    Fallo(String),
}
