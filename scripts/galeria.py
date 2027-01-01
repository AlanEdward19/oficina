#!/usr/bin/env python3
"""Gera core/ui/galeria.json: a galeria de pacotes de ícones da Dock.

Os desenhos são próprios (traços simples, sem logo de marca nenhuma): cada app
conhecido recebe o desenho do que ele faz (navegador, terminal, música...). Cada
pacote veste os mesmos desenhos de um jeito. Rode de novo depois de mudar algo:

    python3 scripts/galeria.py
"""
import json
import pathlib

# Desenho → (matiz, traço em 24×24).
GLYPHS = {
    "terminal": (222, "M5 8l4 4-4 4M12 16h7"),
    "codigo": (210, "M8 7l-5 5 5 5M16 7l5 5-5 5M14 5l-4 14"),
    "globo": (200, "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"),
    "pasta": (40, "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"),
    "musica": (340, "M9 18V6l10-2v12M9 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM19 16a2 2 0 1 1-4 0 2 2 0 0 1 4 0z"),
    "conversa": (140, "M4 5h16v11H9l-5 4z"),
    "foto": (20, "M4 6h16v12H4zM4 16l5-5 4 4 2-2 5 5M15 9h.01"),
    "calculadora": (30, "M6 3h12v18H6zM9 7h6M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01"),
    "nota": (50, "M6 3h9l3 3v15H6zM9 10h6M9 14h6M9 18h4"),
    "email": (205, "M3 6h18v12H3zM3 7l9 6 9-6"),
    "jogo": (265, "M6 9h12a3 3 0 0 1 3 3v2a3 3 0 0 1-5 2l-1-1H9l-1 1a3 3 0 0 1-5-2v-2a3 3 0 0 1 3-3zM8 11v3M6.5 12.5h3M15 12h.01M17 13.5h.01"),
    "video": (190, "M3 7h12v10H3zM15 10l6-3v10l-6-3"),
    "texto": (215, "M6 3h9l3 3v15H6zM9 9l1.5 7L12 11l1.5 5L15 9"),
    "planilha": (145, "M4 4h16v16H4zM4 10h16M4 15h16M10 4v16"),
    "slides": (15, "M3 5h18v11H3zM12 16v4M8 20h8"),
    "caneta": (285, "M12 19l7-7-3-3-7 7-1 4zM14 7l3 3"),
    "play": (25, "M8 5v14l11-7z"),
    "ajustes": (230, "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9L7 7M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"),
    "gravar": (0, "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z"),
    "enviar": (198, "M21 4L3 11l6 2 2 6 3-4 4 3z"),
    "calendario": (355, "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4"),
    "loja": (210, "M5 8h14l-1 12H6zM9 8a3 3 0 0 1 6 0"),
    "mapa": (120, "M12 21s-7-6-7-11a7 7 0 0 1 14 0c0 5-7 11-7 11zM12 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z"),
    "lista": (10, "M4 6h16v14H4zM8 13l3 3 5-6"),
}

# App → desenho. A chave é o nome do app ou do arquivo só com letras e números
# em minúsculas (como a Dock procura): Windows, Linux e Mac.
APPS = {
    "terminal": "terminal windowsterminal wt cmd powershell pwsh terminal orggnometerminal gnometerminal konsole kitty alacritty iterm2 iterm warp ghostty ptyxis orggnomeptyxis",
    "codigo": "code visualstudiocode vscode cursor zed sublimetext devenv visualstudio xcode intellijidea idea pycharm webstorm androidstudio",
    "globo": "navegador chrome googlechrome msedge microsoftedge edge firefox brave bravebrowser opera vivaldi safari arc chromium orgmozillafirefox",
    "pasta": "explorer fileexplorer exploradordearquivos files arquivos nautilus orggnomenautilus dolphin thunar nemo finder",
    "musica": "spotify music musica applemusic rhythmbox deezer tidal",
    "conversa": "discord whatsapp slack teams msteams microsoftteams signal messages mensagens mobilesms element",
    "foto": "photos fotos gimp eog orggnomeeog loupe orggnomeloupe lightroom preview visualizar",
    "calculadora": "calc calculator calculadora calculatorapp gnomecalculator orggnomecalculator kcalc",
    "nota": "notepad blocodenotas notion obsidian notes notas gedit textedit onenote orggnometexteditor texteditor kate stickies",
    "email": "outlook olk thunderbird mail email geary orggnomegeary spark",
    "jogo": "steam epicgameslauncher xbox battlenet lutris heroic",
    "video": "zoom zoomus meet skype webex facetime",
    "texto": "winword word libreofficewriter pages",
    "planilha": "excel libreofficecalc numbers",
    "slides": "powerpnt powerpoint libreofficeimpress keynote",
    "caneta": "figma photoshop inkscape krita paint mspaint illustrator affinitydesigner",
    "play": "vlc mpv movies tv filmesetv quicktimeplayer quicktimeplayerx totem orggnometotem celluloid",
    "ajustes": "settings configuracoes systemsettings systempreferences gnomecontrolcenter orggnomesettings controlpanel control",
    "gravar": "obs64 obs obsstudio comobsprojectobsstudio",
    "enviar": "telegram telegramdesktop orgtelegramdesktop",
    "calendario": "calendar calendario ical gnomecalendar orggnomecalendar",
    "loja": "appstore microsoftstore winstore gnomesoftware orggnomesoftware discover",
    "mapa": "maps mapas orggnomemaps",
    "lista": "reminders lembretes todo microsofttodo",
}

# Pacote → como veste o desenho (fundo, traço).
def pastel(h):
    return f'<rect width="128" height="128" rx="28" fill="hsl({h} 70% 88%)"/>', f"hsl({h} 55% 32%)"

def noite(h):
    bg = ('<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2a2a36"/>'
          '<stop offset="1" stop-color="#121218"/></linearGradient></defs><rect width="128" height="128" rx="28" fill="url(#g)"/>')
    return bg, f"hsl({h} 90% 66%)"

def contorno(h):
    return '<rect x="1" y="1" width="126" height="126" rx="27" fill="#fff" stroke="#d9d9de" stroke-width="2"/>', f"hsl({h} 75% 45%)"

def vivo(h):
    bg = (f'<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl({h} 85% 62%)"/>'
          f'<stop offset="1" stop-color="hsl({(h + 25) % 360} 80% 42%)"/></linearGradient></defs><rect width="128" height="128" rx="28" fill="url(#g)"/>')
    return bg, "#fff"

PACKS = [("Pastel", pastel), ("Noite", noite), ("Contorno", contorno), ("Vivo", vivo)]


def svg(style, glyph):
    h, d = GLYPHS[glyph]
    bg, ink = style(h)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">{bg}'
            f'<g transform="translate(28 28) scale(3)" fill="none" stroke="{ink}" stroke-width="2" '
            f'stroke-linecap="round" stroke-linejoin="round"><path d="{d}"/></g></svg>')


def main():
    apps = {}
    for glyph, names in APPS.items():
        assert glyph in GLYPHS, glyph
        for n in names.split():
            assert n.isalnum() and n == n.lower(), n
            apps.setdefault(n, glyph)
    out = {
        "apps": dict(sorted(apps.items())),
        "packs": [{"name": name, "icons": {g: svg(style, g) for g in GLYPHS}} for name, style in PACKS],
    }
    path = pathlib.Path(__file__).resolve().parent.parent / "core/ui/galeria.json"
    path.write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"{path.name}: {len(out['packs'])} pacotes, {len(GLYPHS)} desenhos, {len(apps)} apps, {path.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
