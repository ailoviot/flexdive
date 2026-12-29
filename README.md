<p align="center"><img src="crates/app/assets/flexdive.svg" width="120" alt="flexDive logo: a folded manta ray shaped like a cursor"></p>
<h1 align="center">flexDive</h1>
<p align="center"><b>Talk to your computer. It does the work.</b></p>
<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

flexDive is a voice assistant for your desktop. You say what you want in your own words, and it uses your mouse, your keyboard and your own apps to do it, in front of you.

> "Open YouTube and play some jazz" · "Close that tab" · "Draw a house with a tree" · "Search for flights to Cartagena"

## What makes it different

| | |
|---|---|
| **Your voice stays home** | Speech is turned into text on your computer. The audio is never uploaded or stored. |
| **You pick the AI** | Use a subscription or your own key: Claude, Codex, Gemini, DeepSeek and others. If one runs out of quota, another one takes over. |
| **Simple things are instant** | "Pause", "volume up" or "open Paint" are solved on your computer, without AI. |
| **You stay in charge** | It is told to ask before sending, buying, paying, publishing or deleting. Press Esc twice, or say "stop", and it lets go. |
| **Speaks your language** | The interface and the listening work in 30 languages. It answers aloud in 28; Chinese and Maltese get written answers. |

**What does leave your computer:** when a request needs AI, the text of your request and a screenshot go to the AI provider you chose. If you turn on the optional Fish Audio voice, the text it reads aloud goes there.

## Architecture

![flexDive architecture](docs/arquitectura.en.svg)

1. **Ears** turn your voice into text and work out who is talking.
2. **Core** decides whether it was a command. If it is simple, it goes straight to the hands.
3. **Brain** asks your AI when some thinking is needed, and gets back the steps.
4. **Hands** carry out the steps in your apps and log each one.
5. **Voice** tells you how it went.

The core knows nothing about Windows, Linux or any AI provider, so it can be tested on its own. Whatever depends on the system lives in `windows/`, `linux/` or `otros/` ("others") folders, and a test fails if it leaks out.

## Status

| System | Today |
|---|---|
| Windows 11 | Used every day |
| Linux (X11, and GNOME on Wayland) | Works on test desktops. KDE and physical machines are pending |
| macOS (Apple Silicon) | Builds and passes the tests. It cannot control apps yet |

There is no installer to download yet.

## Build it

You need [Rust](https://rustup.rs). This builds the app and the hands, and runs the tests:

```
cargo build --release -p flexdive -p manos --bins
cargo test -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive --lib --bins --tests
```

<details>
<summary><b>Add listening and the natural voice</b></summary>

The three speech engines are in C++ and are built with CMake. Each `CMakeLists.txt` starts with its own commands. Their libraries and models are not in this repository:

| Folder | Program | Put this in place first |
|---|---|---|
| `oido` | `oido`: Whisper and voice detection | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) 1.8.3 in `oido/whisper.cpp` |
| `escucha` | `escucha`: fast listening and speaker recognition | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4 in `boca/sherpa` |
| `boca` | `boca`: natural voice | the same sherpa-onnx |

Put the programs next to `flexdive`, and the models in `datos/voz`. The expected names are in [`rutas.rs`](crates/app/src/rutas.rs), and where each model comes from is in [TERCEROS.txt](TERCEROS.txt).

</details>

## License

flexDive is **open source** under the [GNU AGPL v3](LICENSE). You can use it, study it, change it and share it, also at work. In return, if you distribute it or offer a modified version over a network, you must share your source code under the same license and keep the author's credit.

**Want to put it in a closed product?** That needs a [paid commercial license](LICENSING.md). It is what supports the project.

Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). The code and its comments are written in Spanish.
