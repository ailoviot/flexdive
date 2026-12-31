<p align="center"><img src="crates/app/assets/flexdive.svg" width="120" alt="flexDive logo: a folded manta ray shaped like a cursor"></p>
<h1 align="center">flexDive</h1>
<p align="center"><b>Talk to your computer. It does the work.</b></p>
<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>
<p align="center"><b><a href="#install">⬇ Download for Windows, Mac and Linux</a></b></p>

flexDive is a voice assistant for your desktop. You say what you want in your own words, and it uses your mouse, your keyboard and your own apps to do it, in front of you.

> "Create a black hole in 3D" · "Open YouTube and play some jazz" · "Close that tab" · "Design a 120-millimetre flange" · "Search for flights to Cartagena"

## See it work

**Build something out of nothing, just by talking.** Start with an ocean. Ask for a ship. Turn it into night. Then unleash a storm. Every command changes what is already on the screen, and you can say "undo that" at any time.

![flexDive creates a 3D ocean and adds a sailing ship, a full moon and a storm, one spoken command at a time](docs/build-ocean.webp)

**Or a world.** A planet, its rings, a moon and a black hole that bends the light around it. It is a live scene, not a video: drag to orbit, scroll to zoom.

![flexDive creates planet Earth and adds rings, a moon and a black hole, one spoken command at a time](docs/build-space.webp)

**Or a game.** A car on an empty road becomes a city, it starts to rain, and four commands later you are the one driving.

![flexDive creates a 3D sports car and turns it into a driving game in a rainy city, one spoken command at a time](docs/build-car.webp)

**Real work: a circuit board ready for the factory.** "Export the Gerber files for manufacturing and show the board in 3D." flexDive drives KiCad, answers its warnings, and leaves the 24 manufacturing files in 32 seconds.

![flexDive exports the manufacturing files of a circuit board in KiCad and opens it in 3D](docs/kicad.webp)

**A mechanical part, from its measurements.** One spoken command on Windows 11, in Spanish, and flexDive models the flange in FreeCAD with the mouse and keyboard: nine cylinders with their dimensions, unions and cuts. A single take, 85 seconds from the command, with FreeCAD already open; the work is shown at 6×.

![flexDive designs a flange with a bored hub and six bolt holes in FreeCAD from one spoken command](docs/windows.gif)

**A PowerPoint presentation.** It writes three slides and uses Designer to pick a look for each one: 36 seconds.

![flexDive prepares three PowerPoint slides about solar energy from one spoken command](docs/powerpoint.gif)

**An Excel budget.** Data, 28 formulas, formatting and a chart in 39 seconds. Excel shows it two warnings along the way; it closes them and carries on.

![flexDive builds a restaurant budget in Excel with formulas and a chart](docs/excel.gif)

**A Word report.** With headings and a table, in 28 seconds.

![flexDive writes a Word report about Colombian coffee](docs/word.gif)

<sub>The voice in the test is synthetic. We added the text at the bottom, because GIFs have no sound, and hid the account details. The Office ones are spoken in Spanish and start with a blank document already open; part of the work is sped up, as each one says. The first three are single takes made with Claude Opus 5.6: the commands and the changes run at normal speed, the wait (27 seconds to 4 minutes per command) is sped up, and we cut the seconds each scene takes to load. Lighter models answer sooner with simpler scenes. In the game, our recorder presses real keys. The board is [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather), an open design (CERN-OHL-P) that comes with KiCad, already open at the start. Results depend on the AI you choose and can vary between attempts.</sub>

**Speak to it in any language you like.** It understands 30 languages and speaks 28 of them. It works on Windows, Mac and Linux.

**The interface changes language too.** There are 30, one click away:

![flexDive settings in eleven languages](docs/idiomas.gif)

**It thinks with the AI you choose.** Use a subscription you already pay for (left) or a provider key (right). You paste the key once and it is never shown again.

![AI settings: with your subscription or with your key](docs/ia.en.png)

<sub>The settings screens are the real app, with sample data.</sub>

## Install

| Your system | Download | Good to know |
|---|---|---|
| **Windows** 10 or 11 | **[flexDive-Windows.exe](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows.exe)** (0.17 GB) | Used every day on Windows 11; not tested on Windows 10 |
| **Linux** | **[flexDive-Linux.tar.xz](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux.tar.xz)** (0.17 GB) | Early version. Ubuntu 24.04, Debian 13, Fedora 40 or newer |
| **Mac** with Apple chip (M1 or newer) | **[flexDive-Mac.dmg](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac.dmg)** (0.17 GB) | Preview. It works on a test Mac (macOS 15), but nobody has tried it on a physical one yet: microphone, speaker and permissions are untested. [Tell us how it goes](https://github.com/ailoviot/flexdive/issues) |

The voice is included. The speech recognition for your language downloads by itself while you set up the rest: 0.47 GB for European languages and 0.04 GB for Arabic, Chinese, Hindi, Japanese and Korean. Until it arrives you can type, and it tells you when it can hear you.

No internet on that computer? Use the full version, with everything included (about 0.8 GB): [Windows](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows-offline.exe) · [Linux](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux-offline.tar.xz) · [Mac](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac-offline.dmg).

You need a Mac with Apple chip or a 64-bit PC with AVX2 (Intel since 2013, AMD since 2015), 2.5 GB of free disk space and, ideally, 8 GB of memory.

**Windows**

1. Download the file and open it.
2. If you see "Windows protected your PC", click **More info › Run anyway**. It appears because the installer is not digitally signed yet.
3. Follow the steps. It does not ask for administrator rights.

To remove it, go to **Settings › Apps**.

**Mac**

1. Open `flexDive-Mac.dmg` and drag flexDive to **Applications**.
2. Open it. macOS will say it cannot verify it, because it is not signed with an Apple account yet. Click **Done**.
3. Go to **System Settings › Privacy & Security**, scroll down and click **Open Anyway**. You only do this once.
4. Allow the permissions it asks for: microphone to hear you, and accessibility and screen recording to use your apps.

**Linux**

Open a terminal in the folder where you downloaded it:

```
tar -xf flexDive-Linux.tar.xz
./flexDive/instalar.sh
```

Then look for flexDive in your applications. It does not use `sudo`, and if a system library is missing it tells you which one. On GNOME with Wayland, open it once, then log out and back in. To remove it: `./flexDive/instalar.sh --quitar`.

**Updates**

flexDive updates itself, on all three systems. It checks for a new version once a day and tells you. Go to **Settings › Version** and click **Update**: it downloads only what changed, reopens and keeps your settings. If something fails, it goes back to the version you had. Every update is signed, and flexDive rejects any that is not ours. On a Mac, macOS may ask for the permissions again after updating.

Versions 0.1.0 and 0.1.1 could not do this yet: install the current one on top, one last time.

**The first time**

1. Pick your language, give your assistant a name and choose its voice.
2. In **Settings › AI**, choose which AI will think: a subscription you already have, or a provider key. Some subscriptions also need [Node.js](https://nodejs.org); flexDive tells you when. Simple commands work without any AI.
3. Say its name and ask for something: *"Luna, open the calculator"*. You don't have to be brief: one command can last up to a minute, and it waits for you to finish.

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

1. **Ears** detect that you are talking, turn it into text and work out who is speaking. While you are still talking, long commands are already being turned into text, so the answer does not take longer.
2. **Core** decides whether it was a command. If it is simple, it goes straight to the hands.
3. **Brain** asks your AI when some thinking is needed, and gets back the steps.
4. **Hands** carry out the steps in your apps and log each one.
5. **Voice** tells you how it went.

**Each language uses the ear that hears it best.** All of them run on your computer:

| Languages | Speech recognition | Download |
|---|---|---|
| 25 European languages | [Parakeet v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | 467 MB |
| Arabic, Chinese, Hindi, Japanese and Korean | [TinyASR](https://github.com/dkaraush/tinyasr) | 31 to 39 MB each |

**Where each piece lives:**

| Folder | What it does |
|---|---|
| `crates/app` | The capsule, the settings, the updates and the thread that ties everything together |
| `crates/nucleo` | The core: understands commands, keeps the conversation and decides. It has no windows, network or files |
| `crates/cerebro` | Talks to each AI, by subscription or by key, and turns its answer into steps |
| `crates/manos` | A separate program that moves the mouse, types and reads windows. It speaks [MCP](https://modelcontextprotocol.io) |
| `crates/voz` | Opens the microphone, cancels the echo and coordinates the ears and the voice |
| `oido`, `escucha`, `boca`, `crates/ligero` | The speech engines. Each one runs as its own program: if one fails, flexDive stays open and starts it again |
| `crates/plataforma` | What changes from one system to another: network, keyring, clipboard and processes |

The core knows nothing about Windows, Linux or any AI provider, so it can be tested on its own. Whatever depends on the system lives in `windows/`, `linux/`, `mac/` or `otros/` ("others") folders, and a test fails if it leaks out.

## Status

| System | Today |
|---|---|
| Windows 11 | Used every day |
| Linux (X11, and GNOME on Wayland) | Works on test desktops. KDE and physical machines are pending |
| macOS (Apple chip) | Preview. On a test Mac (macOS 15) it installs, opens, controls TextEdit and Safari, and the voice engines listen and speak. The microphone, speaker and permissions still have to be tested on a physical Mac |

## Build it

You need [Rust](https://rustup.rs). This builds the app and the hands, and runs the tests:

```
cargo build --release -p flexdive -p manos -p ligero --bins
cargo test -p plataforma -p cerebro -p nucleo -p voz -p manos -p flexdive -p ligero --lib --bins --tests
```

<details>
<summary><b>Add listening and the natural voice</b></summary>

The three speech engines are in C++ and are built with CMake. Each `CMakeLists.txt` starts with its own commands. Their libraries and models are not in this repository:

| Folder | Program | Put this in place first |
|---|---|---|
| `oido` | `oido`: voice detection | [whisper.cpp](https://github.com/ggml-org/whisper.cpp) 1.8.3 in `oido/whisper.cpp`, with `oido/whisper.patch` applied |
| `escucha` | `escucha`: fast listening and speaker recognition | [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4 in `boca/sherpa` |
| `boca` | `boca`: natural voice | the same sherpa-onnx |

Arabic, Chinese, Hindi, Japanese and Korean use a fourth one, `ligero`. It is in Rust, in `crates/ligero`, with [TinyASR](https://github.com/dkaraush/tinyasr) in `vendor/tinyasr`.

Put the programs next to `flexdive`, and the models in `datos/voz`. The expected names are in [`rutas.rs`](crates/app/src/rutas.rs), and where each model comes from is in [TERCEROS.txt](TERCEROS.txt).

</details>

## License

flexDive is **open source** under the [GNU AGPL v3](LICENSE). You can use it, study it, change it and share it, also at work. In return, if you distribute it or offer a modified version over a network, you must share your source code under the same license and keep the author's credit.

**Want to put it in a closed product?** That needs a [paid commercial license](LICENSING.md). It is what supports the project.

Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). The code and its comments are written in Spanish.
