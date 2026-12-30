//! Dominio de flexDive. Nada aquí toca Windows ni a un proveedor de IA: por eso todo se prueba solo.
//!
//! - `sesion`: la máquina de estados (reposo, escuchando, pensando, actuando, permiso, hablando).
//! - `eventos`: lo que cuenta el cerebro mientras trabaja.
//! - `pasos`: convierte cada herramienta en una frase que una persona entiende.
//! - `locales`: órdenes que se resuelven al instante sin gastar la IA ("pausa", "sube el volumen").
//! - `conversacion`: qué hacer con cada frase oída (orden, freno, fin, sí o no).
//! - `escucha`: con el micrófono siempre abierto, qué es una orden y qué es charla.
//! - `dibujo`: escenas que se dictan figura a figura, y las figuras simples sin IA.
//! - `quien`: de quién es la voz que habló, en cualquier idioma.
//! - `voz_texto`: limpia una respuesta para decirla en voz alta.
//! - `config`, `idioma`, `textos`: configuración e idiomas.
//! - `paquetes`: los idiomas que viven en su archivo, con sus avisos y sus órdenes.
//! - `ajustes`: lo que se elige en el panel de ajustes, traducido a la configuración.
//! - `modelos`: qué modelo conviene por defecto entre los de un proveedor (ve, usa herramientas, rápido y barato).
//! - `relevo`: quién sigue con la orden cuando un modelo se queda sin cupo.
//! - `actualizacion`: qué versión nueva hay y si le sirve a esta copia.
//! - `agentes`: los agentes que piensan con tu suscripción (ChatGPT con Codex, Gemini con Antigravity…).

pub mod actualizacion;
pub mod agentes;
pub mod ajustes;
pub mod atencion;
pub mod config;
pub mod conversacion;
pub mod dibujo;
pub mod escucha;
pub mod numeros;
pub mod eventos;
pub mod gestos;
pub mod idioma;
pub mod llamada;
pub mod locales;
pub mod modelos;
pub mod oido_corregido;
pub mod oidos;
pub mod paquetes;
pub mod particulas;
pub mod pasos;
pub mod quien;
pub mod recetas;
pub mod relevo;
pub mod sesion;
pub mod textos;
pub mod voz_texto;

pub use config::Config;
pub use eventos::EventoCerebro;
pub use idioma::Idioma;
pub use locales::AccionLocal;
pub use sesion::{Efecto, Entrada, Fase, Quien, Sesion, Vista};
