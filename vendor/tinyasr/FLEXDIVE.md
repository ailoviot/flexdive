# tinyasr en flexDive

Copia de https://github.com/dkaraush/tinyasr en `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` (Apache-2.0). Solo cambia esto:

- `src/segment.rs` (nuevo) y sus dos líneas en `src/lib.rs`: reconocer un trozo de voz ya recortado, sin su detector de voz. flexDive recorta antes con el suyo, y el de aquí se saltaba frases con la tele de fondo.
- `Cargo.toml`: sin la biblioteca estática ni el perfil de compilación (los pone flexDive).
