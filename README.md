<p align="center"><img src="crates/app/assets/flexdive.svg" width="150" alt="flexDive logo: a folded manta ray shaped like a cursor"></p>
<h1 align="center">flexDive</h1>

<p align="center">
A manta ray for your desktop.<br>
It rests at the top of your screen, listens when you call it,<br>
and dives into your own apps to do the work while you watch.
</p>

<p align="center">
<b>An open-source alternative to OpenAI's Skydive</b> for Windows, Mac and Linux.<br>
You talk, it takes the mouse and keyboard, and it thinks with the AI you choose.
</p>

<p align="center">
<a href="#install"><b>Download</b></a> · <a href="#see-it-work">See it work</a> · <a href="#choose-who-does-the-thinking">Choose your AI</a> · <a href="#architecture">How it works</a> · <a href="CONTRIBUTING.md">Contribute</a> · <a href="README.es.md">Español</a>
</p>

<p align="center">
<b>Windows</b> (Linux and Mac in early versions) · Claude, Codex, Gemini, DeepSeek and others · 30 languages · AGPL-3.0
</p>

> "Export the Gerber files for this board" · "Add a chart comparing the three products" · "Design a 120-millimetre flange" · "Open YouTube and play some jazz" · "Close that tab"

## See it work

Each demo comes from a single take: you say something, flexDive does it in the real app with the mouse and keyboard, and you ask for the next thing.

**A circuit board, on its way to the factory.** "Run the design rules check and tell me what it finds." "Show me the board in 3D." "Export the Gerber and drill files." flexDive drives KiCad, reads you the result, and when it hands over the files it reminds you which errors to review before manufacturing.

![flexDive checks a circuit board in KiCad, opens it in 3D and exports the manufacturing files, one spoken command at a time](docs/work-kicad.webp)

**A year of sales in Excel.** A table for twelve months and three product lines, the best months in green and the worst in red, a chart, and next year's forecast. All with real formulas, and it tells you the total out loud.

![flexDive builds a sales table in Excel, colors it, adds a chart and a forecast, one spoken command at a time](docs/work-excel.webp)

**From a web page to a chart.** "Find the ten largest cities in the world on Wikipedia." "Put them in Excel with their country and population." "Sort them and add a bar chart." Two programs, no copying and pasting.

![flexDive finds the largest cities on Wikipedia, puts them in Excel and adds a bar chart](docs/work-web.webp)

**An investor pitch in PowerPoint.** It writes the slides, gives them a design, adds a sales chart and starts the presentation.

![flexDive prepares an investor pitch in PowerPoint with a design and a chart, and starts the presentation](docs/work-powerpoint.webp)

**A mechanical part that changes with the customer.** A disc in FreeCAD, a hub with its bore, six bolt holes. Then the customer wants eight, and flexDive changes the part.

![flexDive models a flange in FreeCAD and changes it from six bolt holes to eight](docs/work-freecad.webp)

**A proposal in Word.** Scope, schedule and prices, then a cover page and a table of contents. The client asks for 10% off, and the price table is updated.

![flexDive writes a solar panel proposal in Word, adds a cover page and applies a discount](docs/work-word.webp)

<sub>Recorded on Windows 11 with Claude Opus 5.6. The commands and the results run at normal speed; the work in between is sped up, and each demo shows how long it really took. We trimmed the pauses and, in the KiCad one, the first-time setup screens that flexDive went through before the board appeared. The program or a blank document was already open at the start. The voice giving the commands is synthetic, and we added the text at the bottom because these images have no sound. We hid the account's name and initials. The menus are in Spanish because that is the language of the Office on the test computer. The AI made up the sales, prices and dates in the examples. The city figures come from [Wikipedia](https://en.wikipedia.org/wiki/List_of_largest_cities) (CC BY-SA). The board is the copy of [RoyalBlue54L Feather](https://www.crowdsupply.com/lords-boards/royalblue54l-feather) (CERN-OHL-P) that comes with KiCad as an example; the errors are from checking that copy, not the board on sale. Results depend on the AI you choose and can vary between attempts.</sub>

**It also creates from nothing.** Ask for a 3D scene or a small game and it opens on your screen; keep talking to change it, or say "undo that".

**Speak to it in any language you like.** It understands 30 languages and speaks 28 of them. It works on Windows, Mac and Linux.

## Choose who does the thinking

**flexDive is not tied to one model: it works with any that is available to you.** Today it can be Claude, tomorrow Gemini, a free model or one running on your own computer. flexDive is the ears, the voice and the hands; the AI you prefer does the thinking, and you change it in **Settings › AI** whenever you want, without losing your settings.

There are four ways to connect one:

| | Good if… | What it costs | What you need |
|---|---|---|---|
| **Your subscription** | You already pay for an AI | Nothing extra: it uses your plan's allowance | Sign in with your account |
| **OpenCode** | You want to start without paying | It has free models, with limits | Click **Install** in flexDive, or already have [OpenCode](https://opencode.ai) for the terminal |
| **Your API key** | You want to choose the exact model and pay for what you use | Whatever the provider charges | Paste your key once |
| **An AI on your computer** | You don't want to depend on the internet | Nothing | [Ollama](https://ollama.com) or [LM Studio](https://lmstudio.ai), and a computer powerful enough for the model |

![AI settings: with your subscription or with your key](docs/ia.en.png)

**Your subscription.** Pick yours, click **Install** if its tool is missing, and sign in on the company's own page. flexDive never sees your password.

| Subscription | Plans |
|---|---|
| Claude | Pro, Max |
| ChatGPT · Codex | Plus, Pro, Business |
| Gemini · Antigravity | Google AI Pro, Ultra |
| Copilot | Free, Pro, Pro+ |
| Grok | SuperGrok, X Premium+ |
| Mistral | Le Chat Pro, Team |
| Cursor | Pro, Ultra |
| Kimi, Qwen | Their own plans |

**Your API key.** OpenAI, Gemini, Groq, OpenRouter, DeepSeek, Mistral, xAI and Anthropic are one click away, with a link to get the key. For any other service compatible with OpenAI, choose **URL** and type its address. The key is kept in your user account or the system keyring and is never shown again.

**An AI on your computer.** Your requests and screenshots go to that model instead of to a provider. It is the newest option and the least tested: it needs a model that can use tools and, ideally, see images.

**Whichever you choose:**

- **Automatic** picks the model with the best balance of speed, reasoning and cost. You can also choose any model yourself: in most services the list comes from the provider, so new ones appear as they come out. It shows which are free or cheap, which can see the screen, and which are not suited to controlling a computer. If yours is not listed, type its name.
- **Measure** tells you how many seconds your model takes to reply.
- **If one runs out of quota, the task goes on.** Another subscription you have connected, or OpenCode, picks it up where it was. This also happens if the AI on your computer stops replying. flexDive never switches to an API key by itself, so it won't spend your money without asking.
- **Speed** goes from *Faster*, for everyday use, to *More careful*, for difficult tasks.

## Make it yours

Everything is changed from the settings, with one click, and is saved by itself.

| | Your options |
|---|---|
| **Its voice** | Ten natural voices, free and offline: click one to hear it. You can also connect [Fish Audio](https://fish.audio), an online paid service, with your own key |
| **Its name and personality** | Call it whatever you like. Friendly, formal, fun or direct, or describe it in your own words |
| **How you call it** | By its name, with a keyboard shortcut (`Ctrl+Alt+Space`), or by clicking the microphone. You can also let it follow commands without saying its name |
| **Where it sits** | Drag the bar anywhere and it stays there. The **–** button shrinks it to a thin line: it keeps listening and working, and only opens if it has to ask or show you something |
| **Who it listens to** | Everyone, or only the voices it knows. It learns yours as you talk, without storing audio, so the TV doesn't give it orders |
| **How it answers** | Out loud or only in writing. If you can't talk, type |
| **Your language** | 30 languages for the interface and for listening |
| **What it remembers** | It repeats tasks that went well without using AI. You can see everything it did, and make it forget the tasks and the voices |
| **Whether it asks first** | Turn on *Act without asking* and it does what you ask for without waiting for your Yes. It is still told to ask before paying, and before anything you didn't ask for yourself, such as an instruction inside an email |

![flexDive settings in eleven languages](docs/idiomas.gif)

<sub>The settings screens are the real app, with sample data.</sub>

## Install

**With one command**

It downloads flexDive, checks the file and installs it for your user, without administrator rights.

Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/ailoviot/flexdive/main/install.ps1 | iex
```

Linux or Mac, in the terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/ailoviot/flexdive/main/install.sh | bash
```

**With your AI agent.** Do you use Claude Code, Codex, Gemini CLI or another agent that can run commands? Paste this:

```
Install flexDive on this computer. Read the "Install" section of https://github.com/ailoviot/flexdive first
and use the command for my system. Ask me first which folder or disk to use
and if I want a desktop shortcut. If my antivirus blocks something, do not turn it off or add
exceptions: stop and show me the message.
```

<details>
<summary>Options and how to remove it</summary>

| | Windows | Linux or Mac |
|---|---|---|
| Another folder, without being asked | `$env:FLEXDIVE_DIR = 'D:\flexDive'` before the command | Not available |
| Desktop shortcut without being asked | `$env:FLEXDIVE_DESKTOP = '1'` before the command (`'0'`: no shortcut) | Add `FLEXDIVE_DESKTOP=1` before `bash` (`0`: no shortcut) |
| Do not open it when done | `$env:FLEXDIVE_NO_OPEN = '1'` before the command | Mac: add `FLEXDIVE_NO_OPEN=1` before `bash`. On Linux it never opens by itself |
| Remove it | **Settings › Apps** | Add `-s -- --remove` after `bash` |
| Read it first | [install.ps1](install.ps1) | [install.sh](install.sh) |

They only ask whether you want a desktop shortcut and, on Windows, which folder to use. When an agent runs them they do not ask, or they go on by themselves after 30 seconds with the proposed folder and no shortcut. On Windows they propose your programs folder; if the terminal is on another internal disk (say you typed `D:`), they propose that disk: `D:\flexDive`. By installing you accept the [terms of use](instalador/CONDICIONES.txt).

</details>

**With the installer**

| Your system | Download | Good to know |
|---|---|---|
| **Windows** 10 or 11 | **[flexDive-Windows.exe](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows.exe)** (0.17 GB) | Used every day on Windows 11; on Windows 10, only tried on one older PC |
| **Linux** | **[flexDive-Linux.tar.xz](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux.tar.xz)** (0.17 GB) | Early version. Ubuntu 24.04, Debian 13, Fedora 40 or newer |
| **Mac** with Apple chip (M1 or newer) | **[flexDive-Mac.dmg](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac.dmg)** (0.17 GB) | Preview. It works on a test Mac (macOS 15), but nobody has tried it on a physical one yet: microphone, speaker and permissions are untested. [Tell us how it goes](https://github.com/ailoviot/flexdive/issues) |

The voice is included. The speech recognition for your language downloads by itself while you set up the rest: 0.47 GB for European languages and 0.04 GB for Arabic, Chinese, Hindi, Japanese and Korean. Until it arrives you can type, and it tells you when it can hear you.

No internet on that computer? Use the full version, with everything included (about 0.8 GB): [Windows](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Windows-offline.exe) · [Linux](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Linux-offline.tar.xz) · [Mac](https://github.com/ailoviot/flexdive/releases/latest/download/flexDive-Mac-offline.dmg).

You need a Mac with Apple chip or a 64-bit PC (2010 or newer), 2.5 GB of free disk space and, ideally, 8 GB of memory.

**Windows**

1. Download the file and open it.
2. If you see "Windows protected your PC", click **More info › Run anyway**. It appears because the installer is not digitally signed yet.
3. Follow the steps. You can choose the folder and a desktop shortcut, and it does not ask for administrator rights.

Did your antivirus block it? The installer is new and not signed yet, so some antivirus programs distrust it. Do not turn yours off: [tell us which one and what it said](https://github.com/ailoviot/flexdive/issues), or try the command above, which does not use the installer.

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

flexDive updates itself, on all three systems. It checks for a new version once a day and tells you with a small notice at the top of the screen, never in the middle of a conversation or over a full-screen program. Click **Update** and it downloads only what changed, reopens and keeps your settings. Click **Later** and an amber light reminds you; the button also stays in the quick settings and in **Settings › Version**. If something fails, it goes back to the version you had. Every update is signed, and flexDive rejects any that is not ours. On a Mac, macOS may ask for the permissions again after updating.

Versions 0.1.0 and 0.1.1 could not do this yet: install the current one on top, one last time.

**The first time**

1. Pick your language, give your assistant a name and choose its voice.
2. In **Settings › AI**, choose which AI will think: a subscription, OpenCode, your own key or an AI on your computer ([compare them](#choose-who-does-the-thinking)). Some subscriptions also need [Node.js](https://nodejs.org); flexDive tells you when. Simple commands work without any AI.
3. Say its name and ask for something: *"Luna, open the calculator"*. You don't have to be brief: one command can last up to a minute, and it waits for you to finish.

## What makes it different

| | |
|---|---|
| **Your voice stays home** | Speech is turned into text on your computer. The audio is never uploaded or stored. |
| **Any model you have** | Use a subscription, your own key or an AI on your computer: Claude, Codex, Gemini, DeepSeek and others. If one runs out of quota, another one takes over. |
| **Simple things are instant** | "Pause", "volume up" or "open Paint" are solved on your computer, without AI. |
| **You stay in charge** | It is told to ask before sending, buying, paying, publishing or deleting (you can turn part of this off). Press Esc twice, or say "stop", and it lets go. |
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

**Where each piece lives.** The code is written in Spanish, so the folders have Spanish names. This is what each one is:

| Folder | What it does |
|---|---|
| `crates/app` | **Capsule and settings.** The capsule, the settings, the updates and the thread that ties everything together |
| `crates/nucleo` | **Core.** Understands commands, keeps the conversation and decides. It has no windows, network or files |
| `crates/cerebro` | **Brain.** Talks to each AI, by subscription or by key, and turns its answer into steps |
| `crates/manos` | **Hands.** A separate program that moves the mouse, types and reads windows. It speaks [MCP](https://modelcontextprotocol.io) |
| `crates/voz` | **Ears and voice.** Opens the microphone, cancels the echo and coordinates the ears and the voice |
| `oido`, `escucha`, `boca`, `crates/ligero` | The speech engines. Each one runs as its own program: if one fails, flexDive stays open and starts it again |
| `crates/plataforma` | **Platform.** What changes from one system to another: network, keyring, clipboard and processes |

The core knows nothing about Windows, Linux or any AI provider, so it can be tested on its own. Whatever depends on the system lives in `windows/`, `linux/`, `mac/` or `otros/` ("others") folders, and a test fails if it leaks out.

## Status

| System | Today |
|---|---|
| Windows 11 | Used every day |
| Linux (X11, and GNOME on Wayland) | Works on test desktops. KDE and physical machines are pending |
| macOS (Apple chip) | Preview. On a test Mac (macOS 15) it installs, opens, controls TextEdit and Safari, and the voice engines listen and speak. The microphone, speaker and permissions still have to be tested on a physical Mac |

## Build it

**For developers only.** To use flexDive, just [download it](#install).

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

flexDive is an independent project, not affiliated with OpenAI. Skydive and the other names mentioned here belong to their owners.
