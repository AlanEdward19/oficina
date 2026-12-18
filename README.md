<p align="center">
  <img src="docs/media/en-hero.jpg" alt="Oficina: a Dock with themes, widgets and Faísca, a mascot that asks before spending tokens on a new outfit, on macOS, Windows and Linux" width="100%">
</p>

<h3 align="center">A Dock your computer deserves, and a tiny creature that runs your Claude agents.</h3>

<p align="center">
  Themes, 35+ widgets and Faísca, a pet who lives on your screen, learns what you work on<br>
  and runs a factory of Claude agents on the account you already log in with. No API key.
</p>

<p align="center">
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-macOS.zip"><img alt="Download for macOS" src="https://img.shields.io/badge/Download-macOS-111111?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Instalador.exe"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows-0078D4?style=for-the-badge&logo=windows11&logoColor=white"></a>
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Linux.tar.gz"><img alt="Download for Linux" src="https://img.shields.io/badge/Download-Linux-E95420?style=for-the-badge&logo=linux&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/AlanEdward19/oficina/releases/latest"><img alt="Latest build" src="https://img.shields.io/github/v/release/AlanEdward19/oficina?style=flat-square&label=build&color=FF9E29"></a>
  <img alt="Idle CPU about 0.5%" src="https://img.shields.io/badge/idle%20CPU-~0.5%25-20C997?style=flat-square">
  <img alt="25 themes" src="https://img.shields.io/badge/themes-25-B56CFF?style=flat-square">
  <img alt="35+ widgets" src="https://img.shields.io/badge/widgets-35%2B-5B8CFF?style=flat-square">
  <img alt="Rust core" src="https://img.shields.io/badge/core-Rust-FF5C8A?style=flat-square&logo=rust&logoColor=white">
  <img alt="Claude login, no API key" src="https://img.shields.io/badge/Claude-login%2C%20no%20API%20key-5B8CFF?style=flat-square">
</p>

<p align="center">
  <a href="#download"><b>Download</b></a> · <a href="#the-dock">The Dock</a> · <a href="#faísca">Faísca</a> · <a href="#the-agent-factory">Agent factory</a> · <a href="docs/ARQUITETURA.md">Architecture</a> · <a href="CONTRIBUTING.md">Contributing</a> · <a href="README.pt-BR.md">Português</a>
</p>

## The Dock

Spaces for Work, Personal and whatever else, switched with <kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>1</kbd>–<kbd>9</kbd>. Pinned apps, open windows, a live preview of each window on hover (Windows and Mac), and widgets that open a panel with one click. On Windows it replaces the taskbar; on the Mac it replaces the system Dock and gives it back when you quit.

<p align="center"><img src="docs/media/en-themes.jpg" alt="Twenty-five Dock themes side by side, from Glass and Neon to Christmas lights, candy cane stripes, a haunted night and the magic set" width="100%"></p>

- **25 themes**, from Glass, Graphite and Neon to Midnight, Galaxy and four kinds of magic. Christmas and Halloween arrive with lights, snow and pumpkins at the right time of year, if you turn that on.
- **35+ widgets:** weather for the week, Claude usage, timer, countdown, network speed, screenshot, bookmarks, an app collection, media, battery, focus, notes, to-dos, emoji, clipboard, the Windows tray and more. The Mac adds AirDrop, a file shelf, keyboard lock and fan speed.
- **Effects and placement:** magnify, bounce or nothing; bottom, top, left or right; per-monitor docks; auto-hide.

<p align="center"><img src="docs/media/en-widgets.jpg" alt="Widgets in action: the Claude usage panel and quick settings over a Midnight Dock" width="100%"></p>

### On Windows

<p align="center"><img src="docs/media/en-windows.jpg" alt="The Oficina Start menu rising from the Dock, and Faísca's room with her wardrobe of outfits" width="100%"></p>

- **A Start menu of its own.** The Windows key opens it, and it rises from the Dock: pinned apps, all apps, recent files and search.
- **The whole screen for your windows.** Maximized windows take the taskbar's space, like on a Mac: all of it when the Dock auto-hides, up to the Dock when it stays.
- **Follows the taskbar settings,** like which monitors show a Dock and where each window appears. The Dock slides away when it hides and slides back.
- **Faísca in and out of the Dock.** Drag her out to walk the screen and back home to sleep in her bed. Her room has outfits, beds and her personality, or you can turn her off.

### On Linux

The same Dock, agents island and menus, in WebKitGTK:

- **Agents island** at the top of the screen, as a panel: out of the taskbar, on every workspace, below GNOME's top bar.
- **Open windows in the Dock** (X11): a dot under running apps, click to bring to front or minimize, close from the menu. Icons come from the icon theme.
- **Start menu, quick settings and calendar** of its own: apps, recent files, volume, system settings and power.
- **Wayland**: Oficina runs through XWayland, so the Dock and the island stay where they belong. There the Dock only sees apps that also run through XWayland; set `OFICINA_WAYLAND=1` to stay on pure Wayland, where the compositor picks window positions and there is no window list.
- Windows-only for now: window previews, jump lists, the tray, the Super key opening Start and the wallpaper behind glass themes.

### Light on purpose

Every pull request opens the Dock on a real Mac, a real Windows PC and a real Linux box in CI, takes screenshots and measures it sitting idle with every widget on:

| | Idle CPU (one core) | Memory |
| --- | --- | --- |
| macOS (`Oficina.app` + core) | 0.47% | 25 MB |
| Windows (app + WebView2 + core) | 0.42% | 140 MB |
| Linux (app + WebKitGTK + core) | 0.49% | 380 MB |

Nothing animates forever. Clocks tick once a minute, live numbers arrive every few seconds, and screens exist only while they're open. On the Mac, motion runs in Core Animation inside the window server, so the app sleeps between changes. [docs/PARIDADE.md](docs/PARIDADE.md) has the full comparison.

## Download

Every push to `main` builds the app for all three systems and publishes it as a [release](https://github.com/AlanEdward19/oficina/releases/latest). Installed apps check for a newer build every few hours and offer an **Atualizar** (Update) button when one is out. That check is a single request to GitHub's public API with no data about you.

| System | File | How to open |
| --- | --- | --- |
| macOS 14+ (Apple Silicon) | [Oficina-macOS.zip](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-macOS.zip) | Unzip, move to Applications, then right-click → Open the first time (the app isn't notarized). |
| Windows 10/11 (x64) | [Oficina-Instalador.exe](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Instalador.exe) | Run it: it installs for your user (no admin), adds Start menu and desktop shortcuts and can start with Windows. Allow it on private networks if the firewall asks. To turn Oficina off, right-click Faísca, the Dock or the tray icon › **Sair da Oficina**; uninstall from Settings › Apps. Prefer no installer? [Oficina-Windows.zip](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Windows.zip). |
| Linux x64 | [Oficina-Linux.tar.gz](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Linux.tar.gz) | Needs WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 36+, Debian 12+). Extract and run `./Oficina`. |

For Faísca to live on a computer, install the [Claude Code](https://claude.com/claude-code) CLI and log in with `claude auth login`. Without it, a Windows or Linux machine on the same Wi-Fi as your Mac becomes another body of the same Faísca.

## Faísca

- **A pet with a nervous system.** Faísca runs on a small spiking neural network (12 inputs, 49 interneurons, 7 motor neurons) with reward learning, so her moods and habits come from what happens to her. She walks your screen, naps in a bed on your Dock and crawls out from under the edge when the Dock is hidden.
- **She learns what you do.** She notices which projects and apps you use, reads your project's git and PR checks, and offers help when CI goes red. She only sees app names and time of use, never your screen or window titles.
- **One Faísca, anywhere on your Wi-Fi.** Speakers and other computers find her on the network and join without pairing. She is in one place at a time: ask her to call someone in the living room and she walks off your screen and talks there.
- **Meeting notes, if you say yes.** When Zoom, Teams, Discord or WhatsApp starts using the microphone, she asks whether to listen. Transcription runs on your Mac and audio is never stored.
- **Make her yours.** Name, personality, colors, eyes, antenna, size and the model behind her brain. She asks for outfits that match what you really do: a Game Dev look after hours in Godot, a Rustacean one for a Rust project, Christmas in December.
- **A real chat.** Every conversation is a genuine Claude Code session you can resume in your terminal later. Press <kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>Space</kbd> from anywhere.
- **Claude usage in the notch,** and work that goes where it should: `/nuvem` opens a cloud agent, `/pc` uses one of your machines, `/chat` just talks. Anything that touches your computer asks first.
- **She can improve herself.** Ask for a feature, widget, outfit or bed and she opens a GitHub issue. Issues labeled `agente` get implemented by a Claude agent, which opens a pull request.

## The agent factory

Create agents with a role, a project and a place to run, then talk to them directly or put them in a team.

- **Team channels.** `@Name` calls an agent, and agents can call each other, with a relay limit so they can't chat forever.
- **Missions in stages.** Investigate → Propose → Execute → Verify. Read-only until you approve the Execute stage.
- **Verdicts need receipts.** A stage only counts as done if it cites evidence: a `file:line`, a command or a link. "Trust me" fails the stage.
- **Agents ask before they create.** Faísca can propose new agents, and you approve each one.

### The cheapest model that gets it done

Agents on **Automatic** don't burn Opus on a summary. A local classifier picks the model before anything is sent, and it costs zero tokens.

| Step | What happens |
| --- | --- |
| **Estimate** | Keyword and size rules plus 256 learned weights per tier pick Haiku, Sonnet or Opus. |
| **Measure** | A mission stage that fails or lacks evidence reruns one tier up, and the mission stays there. |
| **Learn** | Every result adjusts the tier that ran. Saying "that didn't work" in chat counts too. |
| **Probe** | One in eight read-only stages tries a tier lower, the only way to find out a smaller model was enough. |

Verification never runs below Sonnet, since nothing would catch a wrong approval. Fable runs only when you pick it, and access or rate-limit errors never trigger a more expensive retry.

## The hardware workshop

Describe a gadget, say AI glasses with a camera, mic and four hours of battery, and an agent builds the project package: requirements, research, block diagram and wiring map, parts list with prices, a parametric 3D model in build123d, simulations and assembly steps. Battery life, weight, center of mass, cost, heat and part interference are checked on your Mac without spending tokens. Agents get no free shell, only the workshop's own `oficinad hw` commands.

## How it works

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/how-it-works-dark.svg">
    <img alt="Oficina.app and future clients talk to the oficinad core over local HTTP and SSE. The core drives the claude CLI for quick chat, cloud agents and agents on your machines." src="docs/media/how-it-works-light.svg" width="100%">
  </picture>
</p>

The core and the UI are separate processes, so an Echo, a kitchen panel or a phone can become just another client of the same API.

## Build from source

You need Rust, and on the Mac the Swift toolchain (Xcode or its Command Line Tools).

```bash
git clone https://github.com/AlanEdward19/oficina && cd oficina
```

On the Mac:

```bash
bash scripts/build.sh && open build/Oficina.app
```

On Windows (Git Bash) or from Linux/macOS with mingw-w64:

```bash
bash scripts/build-windows.sh
```

On Linux (WebKitGTK 4.1 and GTK 3 development packages installed):

```bash
(cd core && cargo build --release) && (cd desktop && cargo build --release)
```

Builds made at home have no build number, so they never check for updates.

## Status

Oficina is young, and its interface is in Brazilian Portuguese for now (the screenshots above show it with English text). Chat, the pet, the Dock and cloud agents have been used for real. Team channels, missions and automatic model routing pass an end-to-end suite against a fake `claude` CLI, but have had little mileage against the real one, so expect rough edges there.

## Contributing

Features, Dock widgets, themes, outfits and beds are all welcome. [CONTRIBUTING.md](CONTRIBUTING.md) maps each one to the code (in Portuguese for now), and [docs/ARQUITETURA.md](docs/ARQUITETURA.md) records the decisions behind it.

```bash
cd core && cargo test
```

```bash
cd core && cargo build --release && bash tests/e2e.sh
```

The end-to-end suite brings up two real daemons with a fake `claude`, so it never touches your subscription.

## Security

What stays on your computer, what goes to Claude, the known limits and how to report a problem privately: [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
