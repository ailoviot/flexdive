<p align="center"><img src="crates/app/assets/flexdive.svg" width="120" alt="Logo de flexDive: una mantarraya plegada en forma de cursor"></p>
<h1 align="center">flexDive</h1>
<p align="center"><b>Háblale a tu computador. Él hace el trabajo.</b></p>
<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

flexDive es un asistente de voz para tu escritorio. Le dices lo que quieres con tus palabras y lo hace con tu ratón, tu teclado y tus propios programas, delante de ti.

> «Abre YouTube y pon algo de jazz» · «Cierra esa pestaña» · «Dibuja una casa con un árbol» · «Busca vuelos a Cartagena»

## Qué lo hace distinto

| | |
|---|---|
| **Tu voz se queda en casa** | Lo que dices se pasa a texto en tu computador. El audio no se sube ni se guarda. |
| **Tú eliges la IA** | Con tu suscripción o tu propia clave: Claude, Codex, Gemini, DeepSeek y otras. Si a una se le acaba el cupo, sigue otra. |
| **Lo simple es al instante** | «Pausa», «sube el volumen» o «abre Paint» se resuelven en tu computador, sin IA. |
| **Tú mandas** | Tiene la instrucción de preguntar antes de enviar, comprar, pagar, publicar o borrar. Pulsa Esc dos veces, o di «para», y suelta todo. |
| **Habla tu idioma** | La interfaz y el oído funcionan en 30 idiomas. Responde en voz alta en 28; en chino y maltés contesta por escrito. |

**Lo que sí sale de tu computador:** cuando una orden necesita IA, su texto y una captura de la pantalla van al proveedor que elegiste. Si activas la voz opcional de Fish Audio, le llega el texto que lee en voz alta.

## Arquitectura

![Arquitectura de flexDive](docs/arquitectura.es.svg)

1. El **oído** pasa tu voz a texto y distingue quién habla.
2. El **núcleo** decide si era una orden. Si es simple, va directo a las manos.
3. El **cerebro** consulta a tu IA cuando hace falta pensar, y recibe los pasos.
4. Las **manos** hacen los pasos en tus programas y anotan cada uno.
5. La **voz** te cuenta cómo quedó.

El núcleo no sabe nada de Windows, de Linux ni de ninguna IA, así que se prueba solo. Lo que depende del sistema vive en carpetas `windows/`, `linux/` u `otros/`, y una prueba falla si se sale de ahí.

## Estado

| Sistema | Hoy |
|---|---|
| Windows 11 | Se usa a diario |
| Linux (X11, y GNOME con Wayland) | Funciona en escritorios de prueba. Faltan KDE y equipos físicos |
| macOS (Apple Silicon) | Compila y pasa las pruebas. Todavía no maneja programas |

Todavía no hay un instalador para descargar.

## Compilarlo

Necesitas [Rust](https://rustup.rs). Esto compila la app y las manos, y pasa las pruebas:

```
cargo build --release -p flexdive -p manos --bins
cargo test -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive --lib --bins --tests
```

<details>
<summary><b>Agregar el oído y la voz natural</b></summary>

Los tres motores de voz están en C++ y se compilan con CMake. Cada `CMakeLists.txt` empieza con sus comandos. Sus bibliotecas y modelos no están en este repositorio:

| Carpeta | Programa | Antes, poner en su sitio |
|---|---|---|
| `oido` | `oido`: Whisper y detector de voz | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) 1.8.3 en `oido/whisper.cpp` |
| `escucha` | `escucha`: oído rápido y quién habla | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4 en `boca/sherpa` |
| `boca` | `boca`: voz natural | el mismo sherpa-onnx |

Los programas van al lado de `flexdive`, y los modelos en `datos/voz`. Los nombres que espera están en [`rutas.rs`](crates/app/src/rutas.rs), y de dónde sale cada modelo, en [TERCEROS.txt](TERCEROS.txt).

</details>

## Licencia

flexDive es **código abierto** con la licencia [GNU AGPL v3](LICENSE). Puedes usarlo, estudiarlo, cambiarlo y compartirlo, también en el trabajo. A cambio, si lo distribuyes u ofreces por internet una versión modificada, debes compartir tu código con la misma licencia y conservar el crédito del autor.

**¿Quieres usarlo en un producto cerrado?** Para eso hace falta una [licencia comercial de pago](LICENSING.md). Es lo que sostiene el proyecto.

Las contribuciones son bienvenidas: mira [CONTRIBUTING.md](CONTRIBUTING.md).
