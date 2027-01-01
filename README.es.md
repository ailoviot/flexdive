<p align="center"><img src="crates/app/assets/flexdive.svg" width="150" alt="Logo de flexDive: una mantarraya plegada en forma de cursor"></p>
<h1 align="center">flexDive</h1>

<p align="center">
Una mantarraya para tu escritorio.<br>
Descansa en lo alto de la pantalla, te escucha cuando la llamas<br>
y se sumerge en tus programas para hacer el trabajo delante de ti.
</p>

<p align="center">
<b>Una alternativa de código abierto a Skydive, de OpenAI,</b> para Windows, Mac y Linux.<br>
Tú hablas, ella toma el ratón y el teclado, y piensa con la IA que elijas.
</p>

<p align="center">
<a href="#instalar"><b>Descargar</b></a> · <a href="#míralo-trabajar">Míralo trabajar</a> · <a href="#elige-quién-piensa">Elige tu IA</a> · <a href="#arquitectura">Cómo funciona</a> · <a href="CONTRIBUTING.md">Colaborar</a> · <a href="README.md">English</a>
</p>

<p align="center">
<b>Windows</b> (Linux y Mac en versiones tempranas) · Claude, Codex, Gemini, DeepSeek y otras · 30 idiomas · AGPL-3.0
</p>

> «Exporta los Gerber de esta placa» · «Agrega un gráfico que compare los tres productos» · «Diseña una brida de 120 milímetros» · «Abre YouTube y pon algo de jazz» · «Cierra esa pestaña»

## Míralo trabajar

Cada demo sale de una sola toma: dices algo, flexDive lo hace en el programa real con el ratón y el teclado, y pides lo siguiente. Las grabamos en inglés; en español funciona igual.

**Una placa electrónica, camino de la fábrica.** «Revisa las reglas de diseño y dime qué encuentras». «Muéstrame la placa en 3D». «Exporta los archivos Gerber y de taladrado». flexDive maneja KiCad, te lee el resultado y, al entregar los archivos, te recuerda qué errores revisar antes de fabricar.

![flexDive revisa una placa en KiCad, la abre en 3D y exporta los archivos de fabricación, orden a orden](docs/work-kicad.webp)

**Un año de ventas en Excel.** Una tabla de doce meses y tres líneas de producto, los mejores meses en verde y los peores en rojo, un gráfico y el pronóstico del año siguiente. Todo con fórmulas de verdad, y te dice el total en voz alta.

![flexDive arma en Excel una tabla de ventas, la colorea y agrega un gráfico y un pronóstico, orden a orden](docs/work-excel.webp)

**De una página web a un gráfico.** «Busca en Wikipedia las diez ciudades más grandes del mundo». «Ponlas en Excel con su país y su población». «Ordénalas y agrega un gráfico de barras». Dos programas, sin copiar y pegar.

![flexDive busca las ciudades más grandes en Wikipedia, las pone en Excel y agrega un gráfico de barras](docs/work-web.webp)

**Una presentación para inversionistas en PowerPoint.** Escribe las diapositivas, les da un diseño, agrega un gráfico de ventas y empieza la presentación.

![flexDive prepara en PowerPoint una presentación para inversionistas con diseño y gráfico, y la pone en marcha](docs/work-powerpoint.webp)

**Una pieza mecánica que cambia con el cliente.** Un disco en FreeCAD, un cuello perforado, seis agujeros para tornillos. Luego el cliente quiere ocho, y flexDive cambia la pieza.

![flexDive modela una brida en FreeCAD y la cambia de seis agujeros a ocho](docs/work-freecad.webp)

**Una propuesta en Word.** Alcance, cronograma y precios; después, portada y tabla de contenido. El cliente pide un 10 % de descuento y la tabla de precios queda al día.

![flexDive escribe en Word una propuesta de paneles solares, le pone portada y aplica un descuento](docs/work-word.webp)

<sub>Grabadas en Windows 11 con Claude Opus 5.6. Las órdenes y los resultados van a velocidad normal; el trabajo de en medio va acelerado, y cada demo dice cuánto tardó de verdad. Recortamos las pausas y, en la de KiCad, las pantallas de primer uso que flexDive pasó antes de que apareciera la placa. El programa o un documento en blanco ya estaba abierto al empezar. La voz que da las órdenes es sintética, y el texto de abajo lo añadimos nosotros porque estas imágenes no tienen sonido. Tapamos el nombre y las iniciales de la cuenta. Las ventas, los precios y las fechas de los ejemplos los inventó la IA. Los datos de las ciudades son de [Wikipedia](https://en.wikipedia.org/wiki/List_of_largest_cities) (CC BY-SA). La placa es la copia de [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) (CERN-OHL-P) que KiCad trae de ejemplo; los errores son de revisar esa copia, no de la placa que se vende. El resultado depende de la IA que elijas y puede cambiar de un intento a otro.</sub>

**También crea desde cero.** Pídele una escena en 3D o un juego sencillo y se abre en tu pantalla; sigue hablando para cambiarlo, o di «deshazlo».

**Le hablas en el idioma que quieras.** Entiende 30 idiomas y responde en voz alta en 28. Funciona en Windows, Mac y Linux.

## Elige quién piensa

**flexDive no depende de un solo modelo: funciona con cualquiera que tengas disponible.** Hoy puede ser Claude, mañana Gemini, un modelo gratis o uno que corra en tu propio equipo. flexDive pone el oído, la voz y las manos; piensa la IA que prefieras, y la cambias en **Ajustes › IA** cuando quieras, sin perder tu configuración.

Hay cuatro formas de conectarla:

| | Te conviene si… | Lo que cuesta | Lo que necesitas |
|---|---|---|---|
| **Tu suscripción** | Ya pagas una IA | Nada más: usa el cupo de tu plan | Entrar con tu cuenta |
| **OpenCode** | Quieres empezar sin pagar | Tiene modelos gratis, con límites | Pulsar **Instalar** en flexDive, o tener ya [OpenCode](https://opencode.ai) para la terminal |
| **Tu clave de API** | Quieres elegir el modelo exacto y pagar solo lo que uses | Lo que cobre el proveedor | Pegar tu clave una vez |
| **Una IA en tu equipo** | No quieres depender de internet | Nada | [Ollama](https://ollama.com) o [LM Studio](https://lmstudio.ai), y un equipo con potencia para el modelo |

![Ajustes de IA: con tu suscripción o con tu clave](docs/ia.png)

**Tu suscripción.** Escoge la tuya, pulsa **Instalar** si falta su herramienta y entra en la página de la propia empresa. flexDive nunca ve tu contraseña.

| Suscripción | Planes |
|---|---|
| Claude | Pro, Max |
| ChatGPT · Codex | Plus, Pro, Business |
| Gemini · Antigravity | Google AI Pro, Ultra |
| Copilot | Free, Pro, Pro+ |
| Grok | SuperGrok, X Premium+ |
| Mistral | Le Chat Pro, Team |
| Cursor | Pro, Ultra |
| Kimi, Qwen | Los de cada una |

**Tu clave de API.** OpenAI, Gemini, Groq, OpenRouter, DeepSeek, Mistral, xAI y Anthropic están a un toque, con el enlace para conseguir la clave. Para cualquier otro servicio compatible con OpenAI, elige **URL** y escribe su dirección. La clave se guarda en tu cuenta de usuario o en el llavero del sistema y no se vuelve a mostrar.

**Una IA en tu equipo.** Tus peticiones y las capturas van a ese modelo, no a un proveedor. Es la opción más nueva y la menos probada: necesita un modelo que sepa usar herramientas y, mejor aún, que vea imágenes.

**Elijas la que elijas:**

- **Automático** escoge el modelo con el mejor equilibrio entre rapidez, razonamiento y costo. También puedes elegir tú cualquier modelo: en casi todos los servicios la lista viene del proveedor, así que los nuevos aparecen a medida que salen. Dice cuáles son gratis o baratos, cuáles ven la pantalla y cuáles no sirven para manejar un computador. Si el tuyo no está, escribe su nombre.
- **Medir** te dice cuántos segundos tarda en responder tu modelo.
- **Si una se queda sin cupo, la tarea sigue.** Otra suscripción que tengas conectada, u OpenCode, la retoma donde iba. También pasa si la IA de tu equipo deja de responder. flexDive nunca se cambia solo a una clave de API: no gasta tu dinero sin preguntarte.
- **La rapidez** va de *Más rápido*, para el día a día, a *Más cuidadoso*, para tareas difíciles.

## Hazlo tuyo

Todo se cambia desde los ajustes, con un toque, y se guarda solo.

| | Tus opciones |
|---|---|
| **Su voz** | Diez voces naturales, gratis y sin internet: toca una para oírla. También puedes conectar [Fish Audio](https://fish.audio), un servicio de pago por internet, con tu propia clave |
| **Su nombre y su forma de ser** | Llámalo como quieras. Cercano, formal, divertido o directo, o descríbelo con tus palabras |
| **Cómo lo llamas** | Por su nombre, con un atajo de teclado (`Ctrl+Alt+Espacio`) o pulsando el micrófono. También puedes dejar que cumpla órdenes sin decir su nombre |
| **Dónde se queda** | Arrastra la barra a donde quieras y ahí se queda. El botón **–** la encoge a una rayita: sigue oyendo y trabajando, y solo se abre si tiene que preguntarte o mostrarte algo |
| **A quién escucha** | A todos, o solo a las voces que conoce. Aprende la tuya mientras hablas, sin guardar audio, para que la tele no le dé órdenes |
| **Cómo responde** | En voz alta o solo por escrito. Si no puedes hablar, escríbele |
| **Tu idioma** | 30 idiomas para la interfaz y para escucharte |
| **Lo que recuerda** | Repite sin usar IA las tareas que salieron bien. Puedes ver todo lo que hizo, y hacer que olvide las tareas y las voces |
| **Si pregunta antes** | Activa *Hacer sin preguntar* y hace lo que le pides sin esperar tu Sí. Sigue teniendo la instrucción de preguntar antes de pagar y antes de hacer algo que no pediste tú, como una orden escrita dentro de un correo |

![Los ajustes de flexDive en once idiomas](docs/idiomas.gif)

<sub>Las pantallas de ajustes son las del programa, con datos de ejemplo.</sub>

## Instalar

**Con un comando**

Descarga flexDive, comprueba el archivo y lo instala en tu usuario, sin permisos de administrador.

Windows, en PowerShell:

```powershell
irm https://raw.githubusercontent.com/ailoviot/flexdive/main/install.ps1 | iex
```

Linux o Mac, en la terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/ailoviot/flexdive/main/install.sh | bash
```

**Con tu agente de IA.** ¿Usas Claude Code, Codex, Gemini CLI u otro agente que pueda ejecutar comandos? Pégale esto:

```
Instala flexDive en este equipo. Lee antes la
sección «Instalar» de https://github.com/ailoviot/flexdive/blob/main/README.es.md
y usa el comando de mi sistema. Pregúntame antes en qué carpeta o disco lo quiero
y si quiero un acceso directo en el escritorio. Si mi antivirus bloquea algo, no lo desactives ni agregues
excepciones: detente y muéstrame el mensaje.
```

<details>
<summary>Opciones y cómo quitarlo</summary>

| | Windows | Linux o Mac |
|---|---|---|
| Otra carpeta, sin que pregunte | `$env:FLEXDIVE_DIR = 'D:\flexDive'` antes del comando | No disponible |
| Acceso directo en el escritorio sin que pregunte | `$env:FLEXDIVE_DESKTOP = '1'` antes del comando (`'0'`: sin acceso directo) | Pon `FLEXDIVE_DESKTOP=1` antes de `bash` (`0`: sin acceso directo) |
| No abrirlo al terminar | `$env:FLEXDIVE_NO_OPEN = '1'` antes del comando | Mac: pon `FLEXDIVE_NO_OPEN=1` antes de `bash`. En Linux nunca se abre solo |
| Quitarlo | **Configuración › Aplicaciones** | Agrega `-s -- --remove` después de `bash` |
| Leerlo antes | [install.ps1](install.ps1) | [install.sh](install.sh) |

Solo preguntan si quieres un acceso directo en el escritorio y, en Windows, en qué carpeta instalarlo. Cuando los ejecuta un agente no preguntan, o siguen solos a los 30 segundos con la carpeta propuesta y sin acceso directo. En Windows proponen tu carpeta de programas; si la terminal está en otro disco interno (por ejemplo, escribiste `D:`), proponen ese disco: `D:\flexDive`. Al instalar aceptas las [condiciones de uso](instalador/CONDICIONES.txt).

</details>

**Con el instalador**

| Tu sistema | Descarga | Ten en cuenta |
|---|---|---|
| **Windows** 10 u 11 | **[flexDive-Windows.exe](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows.exe)** (0,17 GB) | Se usa a diario en Windows 11; en Windows 10, solo en un PC antiguo |
| **Linux** | **[flexDive-Linux.tar.xz](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux.tar.xz)** (0,17 GB) | Primera versión. Ubuntu 24.04, Debian 13, Fedora 40 o más nuevos |
| **Mac** con chip de Apple (M1 o más nuevo) | **[flexDive-Mac.dmg](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac.dmg)** (0,17 GB) | Versión preliminar. Funciona en un Mac de prueba (macOS 15), pero nadie la ha usado aún en uno físico: faltan por probar el micrófono, el altavoz y los permisos. [Cuéntanos cómo te va](https://github.com/ailoviot/flexdive/issues) |

La voz viene dentro. El oído de tu idioma se descarga solo mientras configuras lo demás: 0,47 GB en los idiomas europeos y 0,04 GB en árabe, chino, hindi, japonés y coreano. Mientras llega, puedes escribirle, y te avisa cuando ya te oye.

¿Un equipo sin internet? Usa la versión completa, con todo dentro (unos 0,8 GB): [Windows](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows-offline.exe) · [Linux](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux-offline.tar.xz) · [Mac](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac-offline.dmg).

Necesitas un Mac con chip de Apple o un PC de 64 bits (de 2010 o más nuevo), 2,5 GB libres en el disco y, mejor, 8 GB de memoria.

**Windows**

1. Descarga el archivo y ábrelo.
2. Si sale «Windows protegió su PC», pulsa **Más información › Ejecutar de todas formas**. Aparece porque el instalador todavía no tiene firma digital.
3. Sigue los pasos. Puedes elegir la carpeta y un acceso directo en el escritorio, y no pide permisos de administrador.

¿Tu antivirus lo bloqueó? El instalador es nuevo y todavía no tiene firma, así que algunos antivirus desconfían. No desactives el tuyo: [cuéntanos cuál es y qué dijo](https://github.com/ailoviot/flexdive/issues), o prueba el comando de arriba, que no usa el instalador.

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

flexDive se actualiza solo, en los tres sistemas. Mira una vez al día si hay una versión nueva y te lo dice con un pequeño aviso arriba de la pantalla, nunca en plena conversación ni encima de un programa a pantalla completa. Pulsa **Actualizar** y descarga solo lo que cambió, se vuelve a abrir y conserva tu configuración. Pulsa **Después** y te lo recuerda una luz ámbar; el botón también queda en los ajustes rápidos y en **Ajustes › Versión**. Si algo falla, vuelve a la versión que tenías. Cada versión va firmada, y flexDive rechaza las que no son nuestras. En el Mac, macOS puede pedirte otra vez los permisos después de actualizar.

Las versiones 0.1.0 y 0.1.1 todavía no sabían hacerlo: instala la actual encima, por última vez.

**La primera vez**

1. Elige tu idioma, ponle nombre a tu asistente y escoge su voz.
2. En **Ajustes › IA**, elige quién piensa: una suscripción, OpenCode, tu propia clave o una IA en tu equipo ([compáralas](#elige-quién-piensa)). Algunas suscripciones necesitan además [Node.js](https://nodejs.org); flexDive te avisa. Las órdenes simples funcionan sin ninguna IA.
3. Di su nombre y pídele algo: *«Luna, abre la calculadora»*. No hace falta que seas breve: una orden puede durar hasta un minuto, y espera a que termines.

## Qué lo hace distinto

| | |
|---|---|
| **Tu voz se queda en casa** | Lo que dices se pasa a texto en tu computador. El audio no se sube ni se guarda. |
| **Cualquier modelo que tengas** | Con tu suscripción, tu propia clave o una IA en tu equipo: Claude, Codex, Gemini, DeepSeek y otras. Si a una se le acaba el cupo, sigue otra. |
| **Lo simple es al instante** | «Pausa», «sube el volumen» o «abre Paint» se resuelven en tu computador, sin IA. |
| **Tú mandas** | Tiene la instrucción de preguntar antes de enviar, comprar, pagar, publicar o borrar (puedes quitar parte de estas preguntas). Pulsa Esc dos veces, o di «para», y suelta todo. |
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
| `crates/app` | **Cápsula y ajustes.** La cápsula, los ajustes, las actualizaciones y el hilo que une todo |
| `crates/nucleo` | **Núcleo.** Entiende las órdenes, lleva la conversación y decide. No tiene ventanas, red ni archivos |
| `crates/cerebro` | **Cerebro.** Habla con cada IA, por suscripción o con clave, y convierte su respuesta en pasos |
| `crates/manos` | **Manos.** Un programa aparte que mueve el ratón, escribe y lee las ventanas. Habla [MCP](https://modelcontextprotocol.io) |
| `crates/voz` | **Oído y voz.** Abre el micrófono, quita el eco y coordina el oído y la voz |
| `oido`, `escucha`, `boca`, `crates/ligero` | Los motores de voz. Cada uno es un programa propio: si uno falla, flexDive sigue abierto y lo vuelve a arrancar |
| `crates/plataforma` | **Plataforma.** Lo que cambia de un sistema a otro: red, llavero, portapapeles y procesos |

El núcleo no sabe nada de Windows, de Linux ni de ninguna IA, así que se prueba solo. Lo que depende del sistema vive en carpetas `windows/`, `linux/`, `mac/` u `otros/`, y una prueba falla si se sale de ahí.

## Estado

| Sistema | Hoy |
|---|---|
| Windows 11 | Se usa a diario |
| Linux (X11, y GNOME con Wayland) | Funciona en escritorios de prueba. Faltan KDE y equipos físicos |
| macOS (chip de Apple) | Versión preliminar. En un Mac de prueba (macOS 15) se instala, abre, maneja TextEdit y Safari, y los motores de voz entienden y hablan. Falta probar el micrófono, el altavoz y los permisos en un Mac físico |

## Compilarlo

**Solo para programadores.** Para usar flexDive, basta con [descargarlo](#instalar).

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

flexDive es un proyecto independiente, sin relación con OpenAI. Skydive y los demás nombres que se mencionan aquí son de sus dueños.
