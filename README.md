<p align="center"><img src="crates/app/assets/flexdive.svg" width="128" alt="Logo de flexDive: una mantarraya plegada en forma de cursor"></p>
<h1 align="center">flexDive</h1>
<p align="center">Un asistente de escritorio al que le hablas y hace las cosas en tu computador.</p>

Abre programas, escribe, busca, pone música y dibuja mientras le hablas. Hecho en Rust, con [Slint](https://slint.dev) para las ventanas.

- **Le hablas normal.** Atiende al oír su nombre, puedes interrumpirlo y entiende 30 idiomas.
- **Escucha en tu equipo.** El audio del micrófono no sale del computador.
- **Con la IA que elijas.** Claude, OpenAI, Gemini, DeepSeek y otras, con tu suscripción o tu clave. Lo sencillo lo hace sin IA.
- **Lo frenas cuando quieras.** Esc dos veces y suelta el ratón y el teclado.

## Estado

| Sistema | Hoy |
|---|---|
| Windows 11 | Se usa a diario |
| Linux (X11 y GNOME con Wayland) | Funciona en escritorios de prueba; falta KDE y un equipo físico |
| macOS (Apple Silicon) | Compila y pasa las pruebas; todavía no maneja programas |

En desarrollo. Todavía no hay un instalador para descargar.

## Cómo está hecho

| Carpeta | Qué hace |
|---|---|
| `crates/nucleo` | Decide qué se pidió, en cada idioma, sin depender del sistema |
| `crates/cerebro` | Habla con las IA |
| `crates/manos` | Ventanas, botones, ratón, teclado y programas |
| `crates/voz` | Micrófono, eco y altavoz |
| `crates/plataforma` | Lo que cada sistema resuelve a su manera: red, claves, procesos |
| `crates/app` | La cápsula, los ajustes y la bienvenida |

Lo propio de cada sistema vive en carpetas `windows/`, `linux/` y `otros/`; una prueba falla si se sale de ahí. Los motores de voz no están en este repositorio.

```
cargo test -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive --lib --bins --tests
```

## Licencia

**Código a la vista, no libre.** Puedes leerlo; para cualquier otro uso hace falta permiso por escrito. Ver [LICENSE](LICENSE).

*Source available for viewing only. All rights reserved.*
