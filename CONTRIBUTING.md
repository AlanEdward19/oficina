# Contributing to Oficina

Thanks for helping make Oficina better. Oficina is the home of **Faísca**, an assistant that lives on your Mac. This guide covers how to contribute, where things live in the code and what we look for in a pull request.

## Ways to contribute

- **Report a bug** or **request a feature, Dock widget, outfit or house** with the [issue templates](https://github.com/AlanEdward19/oficina/issues/new/choose). Faísca can open these for you too, through the chat or the **Pedir melhoria…** menu item.
- **Pick up an issue.** Issues labelled [`good first issue`](https://github.com/AlanEdward19/oficina/labels/good%20first%20issue) are small and well scoped; [`help wanted`](https://github.com/AlanEdward19/oficina/labels/help%20wanted) ones are bigger.
- **Add to Faísca's world**: outfit pieces, beds and blankets, or new Dock widgets.
- **Improve the docs.**

For larger changes, please open an issue first so we can agree on the approach before you invest time in it.

Issues labelled [`agente`](https://github.com/AlanEdward19/oficina/labels/agente) are implemented by a Claude agent, which opens a pull request. Only people with write access can apply that label, so a maintainer decides what goes to the agent.

## Development setup

The core is Rust and the app is Swift, with no packages. You need macOS 14 or later, the [Rust toolchain](https://rustup.rs/) and Xcode or the Swift 6 command line tools.

1. Run the core tests: `cd core && cargo test`
2. Run the end-to-end tests: `cd core && cargo build --release && bash tests/e2e.sh`
   Pushing to a `claude/**` branch also opens the app on a real Windows, Mac and Linux (GitHub runners; Linux in Xvfb, without a GPU), takes screenshots of the Dock and measures idle CPU: `.github/workflows/telas.yml`, artifacts `telas-windows`, `telas-mac` and `telas-linux`. On Linux, `.github/telas/linux.sh` also runs locally (it uses its own `HOME`).
3. Build the app: `cd app && swift build -c release`
4. Build and open the full app: `bash scripts/build.sh && open build/Oficina.app`

Every push to `main` builds the app for macOS, Windows and Linux and publishes a release tagged `b<number>` (`.github/workflows/release.yml`; changes to only `.md` files or `docs/` don't make a build). The build number reaches the code as `OFICINA_BUILD`: the Windows/Linux app reads it at compile time and the Mac app from `OficinaBuild` in `Info.plist`. Only builds with a number look for a newer one: half a minute after opening and every 6 hours, one request to `api.github.com/repos/AlanEdward19/oficina/releases/latest`, with no user data. Desktop: `Oficina.update` in `core/ui/app.js` plus `update_link` in `desktop/src/main.rs`; Mac: `app/Sources/Oficina/Update.swift`. **Atualizar** opens the download of the new build; it never replaces the app by itself.

CI runs the first three on every pull request, plus `python3 scripts/textos.py` (every text translated in the complete catalogs). The end-to-end script uses a fake `claude`, so it spends no tokens. Each `cargo test` in CI also has a floor (`scripts/piso-de-testes.sh`, numbers in `.github/workflows/ci.yml`): if fewer tests pass than the floor, the job fails, so a deleted or filtered test can't make the suite pass by running nothing. Raise the floor when you add tests. Architecture and decisions are in [docs/ARQUITETURA.md](docs/ARQUITETURA.md).

## Code map

| To change… | Look at |
|---|---|
| Outfits (new pieces) | Vocabulary in `core/src/mind/outfit.rs` (`HEADS`, `FACES`, `NECKS`, `PROPS`); drawing in `app/Sources/Oficina/Pet.swift` (`wear`) |
| Houses (beds, blankets, decorations) | Vocabulary in `core/src/mind/decor.rs` (`BEDS`, `BLANKETS`, `EXTRAS`); drawing in `Pet.swift` (`setDecor`) |
| Dock widgets and themes (Mac) | `app/Sources/Oficina/DockWidgets.swift`; widget stack and converter in `DockExtras.swift`; window preview in `DockPeek.swift`; theme decorations, snow and the newer widgets (timer, countdown, network, shelf, AirDrop, keyboard lock, fans) in `DockMore.swift`; stations that follow the macOS Focus in `DockFocus.swift`; the bar itself in `Dock.swift` |
| Faísca's behaviour and mood | Network and mind in `core/src/mind/` (`net.rs`, `mod.rs`); animations in `Pet.swift` (`PetFigure`) |
| Initiatives (what she suggests) | `core/src/mind/mod.rs`, function `best` |
| Conversation, agents and routing | `core/src/engine.rs` and `core/src/route.rs` |
| Notch and Claude usage | `app/Sources/Oficina/Notch.swift` and `core/src/usage.rs` |
| Chat | `app/Sources/Oficina/Chat.swift` |
| Agents, teams, missions and settings | `core/src/factory.rs` and `app/Sources/Oficina/Factory.swift` |
| Agent routines (scheduled runs) | `core/src/routines.rs`; on Windows and Linux, `calendarPanel`, `routinePanel` and `routineForm` in `core/ui/dock.html` |
| What agents ask before doing (pay, delete, send, share, publish, push) | `core/src/approvals.rs`; limits in `docs/APROVACOES.md` |
| Automatic model choice | `core/src/router.rs` |
| Undoing what an agent did (restore points) | `core/src/undo.rs`; screen in `core/ui/dock.html` (`loadUndo`) |
| Shared screen pieces (pet preview, monogram, models) | `app/Sources/Oficina/Theme.swift` |
| Disk cleaning | `core/src/clean.rs` and `app/Sources/Oficina/Clean.swift` |
| Menu bar panel and tools | `app/Sources/Oficina/Tools.swift` |
| Text in the Mac's language | `app/Sources/Oficina/L10n.swift` |
| Text in the person's language (Windows, Linux, core) | `core/ui/t.js`, `desktop/src/lang.rs`, `core/src/lang.rs`; catalogs and fallback rules in `core/lang/`; check with `scripts/textos.py` |
| Work context (project, git, PR) and the day's diary | `core/src/mind/context.rs`; collected in `core/src/engine.rs` (`refresh_context`) |
| Call detection | `app/Sources/Oficina/Call.swift` (`CallWatcher.known`) |
| One Faísca across devices | `core/src/presence.rs`, `core/src/body.rs`, `app/Sources/Oficina/Devices.swift`; speaker in `devices/caixa/` |
| Windows and Linux | `core/src/platform.rs`; desktop app in `desktop/`; its screens in `core/ui/`; package with `scripts/build-windows.sh` |
| Asking about the front window (Windows Start menu) | `desktop/src/frente.rs` and `start::front`; `askBlock` in `core/ui/dock.html`; the data block in `core/src/janela.rs` |
| Windows installer | `instalador/` (`Oficina-Instalador.exe`: install, shortcuts, uninstall, start with Windows); tests with `cd instalador && cargo test` |
| macOS-like Dock behaviour on Windows and Linux (attention bounce, badges, minimized, recent apps, files dropped on icons, open at login) | `desktop/src/attention.rs`, `marks.rs`, `filedrop.rs`, `startup.rs`; in the page, the block `// MARK: Como no macOS` in `core/ui/dock.html` |
| Folder stacks, the Prateleira (shelf) and Travar o teclado (keyboard lock) | `desktop/src/stacks.rs`, `kbdlock.rs`; in the page, the block `// MARK: Pilhas de pasta, Prateleira e Travar o teclado` |
| Dock on Windows and Linux (themes, widgets, settings) | `core/ui/dock.html`; open windows, CPU, battery, Trash and Downloads in `desktop/src/system.rs`; environments and app icons in `desktop/src/dock.rs`; window previews in `desktop/src/peek.rs`; what's playing in `desktop/src/media.rs`; icon packs in `desktop/src/packs.rs`; tray icons and their menus in `desktop/src/tray.rs`; what the Dock follows by system events (capture overlays, tray menus) in `desktop/src/vigia.rs`, with the capture-overlay rule in `desktop/src/captura.rs`; the quick-settings panels (Wi-Fi in `desktop/src/wifi.rs`; Bluetooth, Projetar, brightness and radios in `desktop/src/central.rs`; page side in `centralSub`) |
| Calendar (opt-in) | `app/Sources/Oficina/Agenda.swift`; reminders in `core/src/mind/mod.rs` |
| Listening and transcription | `app/Sources/Oficina/Listen.swift`; meetings in `core/src/meeting.rs` and `app/Sources/Oficina/Meetings.swift` |
| Hardware workshop | `core/src/hardware/` (`sim.rs` for simulations, `oficina_cad.py` for the CAD helper) and `app/Sources/Oficina/Hardware.swift` |

A new outfit or house piece needs two changes: its name goes in the core vocabulary, so Claude can choose it, and its drawing goes in `Pet.swift`. Pieces outside the vocabulary are ignored, so the app never draws something it doesn't know.

## Text and languages

The Windows and Linux app follows the person's language list (on Windows, the MUI list, which already brings a partial language pack followed by its base language). For each text, the first language in the list with a translation wins; at the end of the list, English. Brazilian Portuguese is the source: the key of every text is the text itself in pt-BR.

- **Pages** (`core/ui/`): `t("Abrir {0}", name)`, plurals with `tn(n, "1 afazer", "{0} afazeres")`, dates and numbers with `LOC` (`toLocaleString(LOC)`, `Intl.*`). Static markup: `<button data-t>Enviar</button>`, or `data-t="placeholder title"` for attributes.
- **Desktop app** (`desktop/src/`): `tr("Sair da Oficina")` and `trf("Conectado à Faísca de {0}", &[&host])`.
- **Core** (`core/src/`): `lang::tr` / `lang::trf` for what Faísca says by herself; `lang::reply_rule()` in prompts, so she answers in the person's language.
- The first argument is always a string literal in double quotes: the build and the check find keys by reading the code. Never `t(variable)`.
- A value that comes from the core (a tool name, a result, an action waiting for approval) goes through `tv(value)` in the page, and each possible value is listed once in that page with `texto("criou")`, which only puts the key in the page's catalog. In the core, the same marker is `lang::texto("…")`, translated later with `lang::traduz`.
- Brand names are not translated: Oficina, Faísca, Claude.

To add or change a text:

1. Write it in pt-BR inside `t()` / `tr()`, with the terms in [docs/GLOSSARIO.md](docs/GLOSSARIO.md).
2. Run `python3 scripts/textos.py --faltando en` and add the missing entries to `core/lang/en.json` (and to the other complete catalogs, same command with their tag). Keep `{0}`, `{1}`… exactly; for plural keys, languages with more than two forms write `form|form|…` in the order zero, one, two, few, many, other (only the categories `Intl.PluralRules` has for that language).
3. Run `python3 scripts/textos.py`: CI fails if a complete catalog misses a text or a translation has different placeholders.

Catalogs live in `core/lang/<tag>.json` (`{"texto em pt-BR": "tradução"}`); the list of languages and the fallback rules are in `core/lang/cadeia.rs`. The build (`core/build.rs`, `desktop/build.rs`) keeps only the keys each binary uses and embeds each language compressed; pt-BR costs nothing, and only the person's languages are ever opened.

## Branches and pull requests

1. Fork the repo and create a branch from `main`: `feat/…`, `fix/…`, `docs/…`, `chore/…`.
2. Don't push to `main` directly; changes land through pull requests.
3. Keep the change focused. Unrelated refactors make reviews slow.
4. Add or update tests for behaviour you change.
5. Run the same checks as CI before you push.
6. Describe how to verify the change in the app and link the issue (`Closes #123`).

### Code style

- Match the style of the surrounding code.
- Write interface text in Brazilian Portuguese, short and direct, with the names in [docs/GLOSSARIO.md](docs/GLOSSARIO.md): one name per concept. Every text goes through `t()` / `tr()` (see *Text and languages*).
- Screens follow the Bench language in `Theme.swift`: one surface, hierarchy through type and hairlines, one filled action per screen, and an accent taken from Faísca's color. No gradients, cards or rounded fonts.
- Continuous animation goes to Core Animation, never to per-frame timers in the app.
- In the web pages (`core/ui/`), nothing animates forever: no `infinite` CSS animation and no endless `requestAnimationFrame`. Each one redraws the window 60 times a second. Use short bursts triggered by an event, or a class toggled by the page's one-second tick, and stop when the page is hidden.
- Keep dependencies to a minimum; discuss new ones in the issue first.
- Never commit secrets, API keys or real user data. Test fixtures must be synthetic.

### Project rules

- Anything that spends the user's tokens asks for permission first.
- Faísca doesn't read screen content or window titles, only app names and usage time. Two exceptions, on demand. "Perguntar à Faísca sobre esta janela" in the Windows Start menu sends the front window's app name, title and selected text only when you send that question, shows what goes along before you send it, never reads password fields or administrator windows, and reads the clipboard only when you tap "Usar o que copiei" (`desktop/src/frente.rs`, `core/src/janela.rs`). And, opt-in: the Dock's window preview (Windows thumbnails and, on the Mac, "Prévia das janelas" with the Screen Recording permission) shows windows of the app under the mouse, on demand; the images stay in memory, disappear with the preview and are never saved, sent or read by Faísca. Also opt-in and only on Windows: "Contagem nos ícones" reads the number an app puts at the start or end of its window title ("(3) WhatsApp") to draw the red badge on its Dock icon; the title never leaves the function that reads it (`marks::window_count`), and only the number reaches the page. Work context comes from git and Claude Code logs of your projects: branch, counts, file names and commit subjects, never file contents.
- She only listens to a call after you say yes to that call. Audio is never stored, transcription happens on the Mac, and only the summary you ask for goes to Claude.
- Disk cleaning tests need their own `HOME`. Never run cleaning against a real home folder.

### Commit messages

We use [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `docs:`, `refactor:`, `test:`, `chore:`. Write the subject in the imperative ("add", not "added").

## Reporting security issues

Please don't open public issues for vulnerabilities. Use GitHub's [private vulnerability reporting](https://github.com/AlanEdward19/oficina/security/advisories/new).

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
