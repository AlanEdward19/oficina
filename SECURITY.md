# Security

Oficina runs on your own computer, drives the `claude` CLI with your subscription and can edit files in your projects. This page says how to report a problem, what leaves your computer, and which limits are known today.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use **Report a vulnerability** on the repository's **Security** tab, which opens a private advisory only the maintainers can see. If that button is not available, open an issue that only asks for a private contact, without details.

Include what you did, what happened and what you expected. A minimal reproduction helps more than a long explanation.

## What stays on your computer

- **The API listens only on `127.0.0.1`** and every route except `/v1/health` needs the `Authorization: Bearer` token that the app injects into its own pages.
- **The device port is closed by default.** The core has a separate port for devices (`body_listen`, `0.0.0.0:7879`), but on a new install nothing listens outside localhost until you generate a 6-digit pairing code (valid for 10 minutes, once) or turn on "accept devices on its own". The UDP discovery broadcast only gets an answer in those cases, and the answer does not include the computer's name. Only `/v1/body/*` routes exist on that port.
- **Usage numbers** come from the local `/usage` command and the logs in `~/.claude/projects`. Only numbers are kept, never the text of your conversations. The core never reads the macOS Keychain.
- **What Faísca notices** about your day: the name of the app in focus, how long the computer has been idle, which app is using the microphone, and the git state of your latest Claude Code project (branch, how many files changed, recent commit subjects, languages by file name). Never window titles or screen contents.
- **Voice audio** is kept only in memory (at most 30 MB) and never written to disk.
- **The Dock** reads your installed apps, Start menu shortcuts and the Windows recent and frequent lists to build its menus. All of that stays in the app.
- Settings and state live in your user data folder (`config.json`, `mind.json`, `dock.json`, `presenca.json`, `state.json` and the `token` file).

## What goes to Claude

Everything below goes through the `claude` CLI, logged in with your subscription. The core removes every `ANTHROPIC_*` variable from the environment, so it never bills an API key.

- What you type in the chat, in team channels and in missions.
- A short summary from Faísca's memory in each conversation: apps you use most, recurring words, facts you asked her to remember ("lembre que…") and the work context listed above.
- Title, start and end of your next calendar events, only if you turn on "Usar a agenda" (macOS).
- Meeting transcripts, only when you ask for a summary.
- Files the agents read or change while working. Agents on your computer run with `acceptEdits` and the `allowed_tools` list in `config.json`, with no free shell. Mission stages that only investigate run with read-only tools, and the stage that changes things waits for your approval.

Anything Faísca does on her own that would spend tokens asks you first.

## Known limits

These are real gaps today. Each one points to the issue that tracks it.

| Limit | Issue |
|---|---|
| The API token is a plain file in the user data folder, not in the system keychain or credential store. | [#11](https://github.com/AlanEdward19/oficina/issues/11) |
| Approvals are per task. There is no approval by action name with a scope ("may push to this repository"). | [#17](https://github.com/AlanEdward19/oficina/issues/17) |
| The activity log (`atividade.jsonl`, Dock settings › Atividade) records each tool an agent uses and who asked, but as the CLI reports it, not before it runs, and it cannot block an action. | [#13](https://github.com/AlanEdward19/oficina/issues/13) |
| Devices use a bearer token each; there is no per-device signed credential (HMAC) or output filter. | [#28](https://github.com/AlanEdward19/oficina/issues/28) |
| Some core code still uses `unwrap`/`expect`, which can stop the daemon instead of returning an error. | [#16](https://github.com/AlanEdward19/oficina/issues/16) |
| State files have no verified backup, rollback or versioned schema. | [#22](https://github.com/AlanEdward19/oficina/issues/22) |
| Tests do not block network access, so a test could reach the internet by mistake. | [#24](https://github.com/AlanEdward19/oficina/issues/24) |
| CI does not yet run clippy, `cargo audit` or pin actions by SHA. | [#6](https://github.com/AlanEdward19/oficina/issues/6) |
| Release builds are not notarized (macOS) or signed (Windows), and releases are not automated. | [#26](https://github.com/AlanEdward19/oficina/issues/26) |

Agents editing files without asking is a design choice, not a bug: widen or narrow `allowed_tools` in `config.json` to decide what they may do.
