<p align="center"><img src="crates/app/assets/flexdive.svg" width="120" alt="Logo de flexDive: una mantarraya plegada en forma de cursor"></p>
<h1 align="center">flexDive</h1>
<p align="center"><b>Háblale a tu computador. Él hace el trabajo.</b></p>
<p align="center"><a href="README.md">English</a> · <b>Español</b></p>
<p align="center"><b><a href="#instalar">⬇ Descargar para Windows, Mac y Linux</a></b></p>

flexDive es un asistente de voz para tu escritorio. Le dices lo que quieres con tus palabras y lo hace con tu ratón, tu teclado y tus propios programas, delante de ti.

> «Crea un agujero negro en 3D» · «Abre YouTube y pon algo de jazz» · «Cierra esa pestaña» · «Diseña una brida de 120 milímetros» · «Busca vuelos a Cartagena»

## Míralo trabajar

**Construye algo de la nada, solo hablando.** Empieza con un océano. Pide un barco. Haz que sea de noche. Y desata una tormenta. Cada orden cambia lo que ya está en pantalla, y puedes decir «deshazlo» en cualquier momento.

![flexDive crea un océano en 3D y le agrega un velero, la luna llena y una tormenta, orden a orden](docs/build-ocean.webp)

**O un mundo.** Un planeta, sus anillos, una luna y un agujero negro que curva la luz a su alrededor. Es una escena viva, no un vídeo: arrastra para girarla y usa la rueda para acercarte.

![flexDive crea la Tierra y le agrega anillos, una luna y un agujero negro, orden a orden](docs/build-space.webp)

**O un juego.** Un coche en una carretera vacía acaba en una ciudad, empieza a llover y, cuatro órdenes después, conduces tú.

![flexDive crea un deportivo en 3D y lo convierte en un juego de conducir en una ciudad lluviosa, orden a orden](docs/build-car.webp)

**Trabajo de verdad: una placa electrónica lista para fábrica.** «Exporta los archivos Gerber para fabricación y muestra la placa en 3D». flexDive maneja KiCad, responde a sus avisos y deja los 24 archivos de fabricación en 32 segundos.

![flexDive exporta en KiCad los archivos de fabricación de una placa y la abre en 3D](docs/kicad.webp)

**Una pieza mecánica, a partir de sus medidas.** Una sola orden por voz en Windows 11 y flexDive modela la brida en FreeCAD con el ratón y el teclado: nueve cilindros con sus medidas, uniones y cortes. Una toma de 85 segundos desde la orden, con FreeCAD ya abierto; el trabajo se ve a 6×.

![flexDive diseña en FreeCAD una brida con cuello perforado y seis agujeros a partir de una orden por voz](docs/windows.es.gif)

**Una presentación en PowerPoint.** Escribe tres diapositivas y elige con el Diseñador un diseño para cada una: 36 segundos.

![flexDive prepara en PowerPoint tres diapositivas sobre energía solar a partir de una orden por voz](docs/powerpoint.es.gif)

**Un presupuesto en Excel.** Datos, 28 fórmulas, formato y gráfico en 39 segundos. Por el camino Excel le muestra dos avisos; los cierra y sigue.

![flexDive arma en Excel el presupuesto de un restaurante con fórmulas y gráfico](docs/excel.es.gif)

**Un informe en Word.** Con títulos y una tabla, en 28 segundos.

![flexDive escribe en Word un informe sobre el café de Colombia](docs/word.es.gif)

<sub>La voz de la prueba es sintética. El texto de abajo lo añadimos nosotros, porque los GIF no tienen sonido, y tapamos los datos de la cuenta. Las de Office empiezan con un documento en blanco ya abierto y parte del trabajo se ve acelerado, como dice cada una. Las cuatro primeras están grabadas en inglés; en español funciona igual. Las tres primeras son de una sola toma, hechas con Claude Opus 5.6: las órdenes y los cambios van a velocidad normal, la espera (de 27 segundos a 4 minutos por orden) va acelerada y cortamos los segundos que tarda en cargar cada escena. Los modelos más ligeros responden antes, con escenas más sencillas. En el juego, nuestra grabadora pulsa teclas de verdad. La placa es [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather), un diseño abierto (CERN-OHL-P) que viene con KiCad, ya abierta al empezar. El resultado depende de la IA que elijas y puede cambiar de un intento a otro.</sub>

**Le hablas en el idioma que quieras.** Entiende 30 idiomas y responde en voz alta en 28. Funciona en Windows, Mac y Linux.

**La interfaz también cambia de idioma.** Hay 30, y se cambia con un toque:

![Los ajustes de flexDive en once idiomas](docs/idiomas.gif)

**Piensa con la IA que tú elijas.** Con una suscripción que ya pagas (izquierda) o con la clave de un proveedor (derecha). La clave se pega una vez y no se vuelve a mostrar.

![Ajustes de IA: con tu suscripción o con tu clave](docs/ia.png)

<sub>Las pantallas de ajustes son las del programa, con datos de ejemplo.</sub>

## Instalar

| Tu sistema | Descarga | Ten en cuenta |
|---|---|---|
| **Windows** 10 u 11 | **[flexDive-Windows.exe](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows.exe)** (0,17 GB) | Se usa a diario en Windows 11; en Windows 10 no se ha probado |
| **Linux** | **[flexDive-Linux.tar.xz](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux.tar.xz)** (0,17 GB) | Primera versión. Ubuntu 24.04, Debian 13, Fedora 40 o más nuevos |
| **Mac** con chip de Apple (M1 o más nuevo) | **[flexDive-Mac.dmg](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac.dmg)** (0,17 GB) | Versión preliminar. Funciona en un Mac de prueba (macOS 15), pero nadie la ha usado aún en uno físico: faltan por probar el micrófono, el altavoz y los permisos. [Cuéntanos cómo te va](https://github.com/ailoviot/flexdive/issues) |

La voz viene dentro. El oído de tu idioma se descarga solo mientras configuras lo demás: 0,47 GB en los idiomas europeos y 0,04 GB en árabe, chino, hindi, japonés y coreano. Mientras llega, puedes escribirle, y te avisa cuando ya te oye.

¿Un equipo sin internet? Usa la versión completa, con todo dentro (unos 0,8 GB): [Windows](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows-offline.exe) · [Linux](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux-offline.tar.xz) · [Mac](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac-offline.dmg).

Necesitas un Mac con chip de Apple o un PC de 64 bits con AVX2 (Intel desde 2013, AMD desde 2015), 2,5 GB libres en el disco y, mejor, 8 GB de memoria.

**Windows**

1. Descarga el archivo y ábrelo.
2. Si sale «Windows protegió su PC», pulsa **Más información › Ejecutar de todas formas**. Aparece porque el instalador todavía no tiene firma digital.
3. Sigue los pasos. No pide permisos de administrador.

Para quitarlo, ve a **Configuración › Aplicaciones**.

**Mac**

1. Abre `flexDive-Mac.dmg` y arrastra flexDive a **Aplicaciones**.
2. Ábrelo. macOS dirá que no puede verificarlo, porque todavía no está firmado con una cuenta de Apple. Pulsa **Listo**.
3. Ve a **Ajustes del Sistema › Privacidad y seguridad**, baja y pulsa **Abrir igualmente**. Solo se hace una vez.
4. Acepta los permisos que te pida: micrófono para oírte, y accesibilidad y grabación de pantalla para usar tus programas.

**Linux**

Abre una terminal en la carpeta donde lo descargaste:

```
tar -xf flexDive-Linux.tar.xz
./flexDive/instalar.sh
```

Después busca flexDive en tus aplicaciones. No usa `sudo`, y si falta una biblioteca del sistema te dice cuál. En GNOME con Wayland, ábrelo una vez, cierra tu sesión y vuelve a entrar. Para quitarlo: `./flexDive/instalar.sh --quitar`.

**Versiones nuevas**

flexDive se actualiza solo, en los tres sistemas. Mira una vez al día si hay una versión nueva y te avisa. Ve a **Ajustes › Versión** y pulsa **Actualizar**: descarga solo lo que cambió, se vuelve a abrir y conserva tu configuración. Si algo falla, vuelve a la versión que tenías. Cada versión va firmada, y flexDive rechaza las que no son nuestras. En el Mac, macOS puede pedirte otra vez los permisos después de actualizar.

Las versiones 0.1.0 y 0.1.1 todavía no sabían hacerlo: instala la actual encima, por última vez.

**La primera vez**

1. Elige tu idioma, ponle nombre a tu asistente y escoge su voz.
2. En **Ajustes › IA**, elige quién piensa: una suscripción que ya tengas o la clave de un proveedor. Algunas suscripciones necesitan además [Node.js](https://nodejs.org); flexDive te avisa. Las órdenes simples funcionan sin ninguna IA.
3. Di su nombre y pídele algo: *«Luna, abre la calculadora»*. No hace falta que seas breve: una orden puede durar hasta un minuto, y espera a que termines.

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

1. El **oído** detecta que hablas, lo pasa a texto y distingue quién habla. Las órdenes largas se van pasando a texto mientras las dices, para que la respuesta no tarde más.
2. El **núcleo** decide si era una orden. Si es simple, va directo a las manos.
3. El **cerebro** consulta a tu IA cuando hace falta pensar, y recibe los pasos.
4. Las **manos** hacen los pasos en tus programas y anotan cada uno.
5. La **voz** te cuenta cómo quedó.

**Cada idioma usa el oído que mejor lo entiende.** Todos funcionan en tu computador:

| Idiomas | Reconocedor de voz | Descarga |
|---|---|---|
| 25 idiomas europeos | [Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | 467 MB |
| Árabe, chino, hindi, japonés y coreano | [TinyASR](https://github.com/dkaraush/tinyasr) | 31 a 39 MB cada uno |

**Dónde vive cada pieza:**

| Carpeta | Qué hace |
|---|---|
| `crates/app` | La cápsula, los ajustes, las actualizaciones y el hilo que une todo |
| `crates/nucleo` | El núcleo: entiende las órdenes, lleva la conversación y decide. No tiene ventanas, red ni archivos |
| `crates/cerebro` | Habla con cada IA, por suscripción o con clave, y convierte su respuesta en pasos |
| `crates/manos` | Un programa aparte que mueve el ratón, escribe y lee las ventanas. Habla [MCP](https://modelcontextprotocol.io) |
| `crates/voz` | Abre el micrófono, quita el eco y coordina el oído y la voz |
| `oido`, `escucha`, `boca`, `crates/ligero` | Los motores de voz. Cada uno es un programa propio: si uno falla, flexDive sigue abierto y lo vuelve a arrancar |
| `crates/plataforma` | Lo que cambia de un sistema a otro: red, llavero, portapapeles y procesos |

El núcleo no sabe nada de Windows, de Linux ni de ninguna IA, así que se prueba solo. Lo que depende del sistema vive en carpetas `windows/`, `linux/`, `mac/` u `otros/`, y una prueba falla si se sale de ahí.

## Estado

| Sistema | Hoy |
|---|---|
| Windows 11 | Se usa a diario |
| Linux (X11, y GNOME con Wayland) | Funciona en escritorios de prueba. Faltan KDE y equipos físicos |
| macOS (chip de Apple) | Versión preliminar. En un Mac de prueba (macOS 15) se instala, abre, maneja TextEdit y Safari, y los motores de voz entienden y hablan. Falta probar el micrófono, el altavoz y los permisos en un Mac físico |

## Compilarlo

Necesitas [Rust](https://rustup.rs). Esto compila la app y las manos, y pasa las pruebas:

```
cargo build --release -p flexdive -p manos -p ligero --bins
cargo test -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive -p ligero --lib --bins --tests
```

<details>
<summary><b>Agregar el oído y la voz natural</b></summary>

Los tres motores de voz están en C++ y se compilan con CMake. Cada `CMakeLists.txt` empieza con sus comandos. Sus bibliotecas y modelos no están en este repositorio:

| Carpeta | Programa | Antes, poner en su sitio |
|---|---|---|
| `oido` | `oido`: detector de voz | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) 1.8.3 en `oido/whisper.cpp`, con `oido/whisper.patch` aplicado |
| `escucha` | `escucha`: oído rápido y quién habla | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4 en `boca/sherpa` |
| `boca` | `boca`: voz natural | el mismo sherpa-onnx |

El árabe, el chino, el hindi, el japonés y el coreano usan un cuarto, `ligero`. Está en Rust, en `crates/ligero`, con [TinyASR](https://github.com/dkaraush/tinyasr) en `vendor/tinyasr`.

Los programas van al lado de `flexdive`, y los modelos en `datos/voz`. Los nombres que espera están en [`rutas.rs`](crates/app/src/rutas.rs), y de dónde sale cada modelo, en [TERCEROS.txt](TERCEROS.txt).

</details>

## Licencia

flexDive es **código abierto** con la licencia [GNU AGPL v3](LICENSE). Puedes usarlo, estudiarlo, cambiarlo y compartirlo, también en el trabajo. A cambio, si lo distribuyes u ofreces por internet una versión modificada, debes compartir tu código con la misma licencia y conservar el crédito del autor.

**¿Quieres usarlo en un producto cerrado?** Para eso hace falta una [licencia comercial de pago](LICENSING.md). Es lo que sostiene el proyecto.

Las contribuciones son bienvenidas: mira [CONTRIBUTING.md](CONTRIBUTING.md).
