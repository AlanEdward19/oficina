#!/usr/bin/env python3
"""Confere os textos da interface contra os catálogos de idiomas.

Acha cada texto em t("…") / tn(n, "…", "…") e data-t nas páginas (core/ui) e em
tr("…") / trf("…") no núcleo (core/src) e no app de desktop (desktop/src), com as
mesmas regras do build (core/lang/gerar.rs). Falha quando:

- um catálogo completo (os 38 idiomas do Windows) não tem um texto;
- uma tradução não tem os mesmos {0}, {1}… do texto em pt-BR;
- t()/tr() recebe algo que não é um literal entre aspas duplas;
- um catálogo não é um objeto JSON de textos.

Uso:
  python3 scripts/textos.py                 # confere tudo (a CI roda assim)
  python3 scripts/textos.py --chaves        # lista os textos (JSON), para traduzir
  python3 scripts/textos.py --faltando de   # os textos sem tradução em de.json
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LANG = ROOT / "core" / "lang"
PH = re.compile(r"\{(\d+)\}")


def literal_at(src, i):
    """O texto do literal entre aspas duplas que começa em src[i] e o fim dele."""
    if i >= len(src) or src[i] != '"':
        return None
    i += 1
    out = []
    while i < len(src):
        c = src[i]
        i += 1
        if c == '"':
            return "".join(out), i
        if c == "\n":
            return None
        if c == "\\":
            if i >= len(src):
                return None
            e = src[i]
            i += 1
            if e == "n":
                out.append("\n")
            elif e == "t":
                out.append("\t")
            elif e == "r":
                out.append("\r")
            elif e == "0":
                out.append("\0")
            elif e == "u" and i < len(src) and src[i] == "{":
                end = src.index("}", i)
                out.append(chr(int(src[i + 1:end], 16)))
                i = end + 1
            elif e == "u":
                out.append(chr(int(src[i:i + 4], 16)))
                i += 4
            elif e == "\n":
                while i < len(src) and src[i].isspace():
                    i += 1
            else:
                out.append(e)
            continue
        out.append(c)
    return None


def scan_calls(src, names, keys, path, errors, plural):
    for name in names:
        for m in re.finditer(r"(?<![\w$.])" + re.escape(name) + r"\(", src):
            i = m.start()
            line_start = src.rfind("\n", 0, i) + 1
            head = src[line_start:i].lstrip()
            if head.startswith(("//", "/*", "*")):
                continue
            j = m.end()
            line = src.count("\n", 0, i) + 1
            if name == "tn":
                depth = 0
                while j < len(src) and not (depth == 0 and src[j] == ","):
                    if src[j] in "([{":
                        depth += 1
                    elif src[j] in ")]}":
                        depth -= 1
                        if depth < 0:
                            break
                    j += 1
                j += 1
                found = []
                for _ in range(2):
                    while j < len(src) and src[j].isspace():
                        j += 1
                    r = literal_at(src, j)
                    if not r:
                        break
                    found.append(r[0])
                    j = r[1]
                    while j < len(src) and (src[j].isspace() or src[j] == ","):
                        j += 1
                if len(found) != 2:
                    errors.append(f"{path}:{line}: tn() precisa de dois literais entre aspas duplas (singular e plural)")
                for k in found:
                    keys.setdefault(k, set()).add(path)
                if len(found) == 2:
                    plural.add(found[1])
                continue
            while j < len(src) and src[j].isspace():
                j += 1
            if j < len(src) and src[j] == ")":
                continue
            r = literal_at(src, j)
            if r is None:
                errors.append(f"{path}:{line}: {name}() precisa de um literal entre aspas duplas, não {src[j:j + 30]!r}")
                continue
            keys.setdefault(r[0], set()).add(path)


def unescape_html(s):
    return s.replace("&quot;", '"').replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")


def scan_static(html, keys, path):
    for m in re.finditer(r"<[^<>]*\sdata-t(?:=\"([^\"]*)\")?[\s/>][^<>]*>", html):
        tag, attrs = m.group(0), (m.group(1) or "").split()
        if not attrs:
            text = html[m.end():html.find("<", m.end())].strip()
            if text:
                keys.setdefault(unescape_html(text), set()).add(path)
        for a in attrs:
            v = re.search(r"\s" + re.escape(a) + r"=\"([^\"]*)\"", tag)
            if v:
                keys.setdefault(unescape_html(v.group(1)), set()).add(path)


def collect():
    keys, errors, plural = {}, [], set()
    ui = ROOT / "core" / "ui"
    for f in sorted(ui.glob("*.html")):
        src = f.read_text(encoding="utf-8")
        rel = f.relative_to(ROOT).as_posix()
        scan_calls(src, ["t", "tn", "texto"], keys, rel, errors, plural)
        scan_static(src, keys, rel)
    for f in sorted(ui.glob("*.js")):
        scan_calls(f.read_text(encoding="utf-8"), ["t", "tn", "texto"], keys, f.relative_to(ROOT).as_posix(), errors, plural)
    for d in ("core/src", "desktop/src"):
        for f in sorted((ROOT / d).rglob("*.rs")):
            if f.name == "lang.rs":
                continue
            scan_calls(f.read_text(encoding="utf-8"), ["tr", "trf", "texto"], keys, f.relative_to(ROOT).as_posix(), errors, plural)
    return keys, errors, plural


def languages():
    """Os idiomas de core/lang/cadeia.rs: {etiqueta: completo?}."""
    src = (LANG / "cadeia.rs").read_text(encoding="utf-8")
    return {m.group(1): m.group(2) == "true" for m in re.finditer(r'\("([\w-]+)", "[^"]*", "[^"]*", (true|false)\)', src)}


# Variantes regionais: só o que muda em relação ao idioma geral (en-GB → en).
REGIONAL = {"en-GB", "es-MX", "fr-CA"}


def placeholders(s):
    return sorted(set(PH.findall(s)))


def main(argv):
    sys.stdout.reconfigure(encoding="utf-8")
    keys, errors, plural = collect()
    if "--chaves" in argv:
        print(json.dumps({k: ("plural" if k in plural else "") for k in sorted(keys)}, ensure_ascii=False, indent=1))
        return 0
    if "--faltando" in argv:
        tag = argv[argv.index("--faltando") + 1]
        path = LANG / f"{tag}.json"
        have = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
        print(json.dumps({k: ("plural" if k in plural else "") for k in sorted(keys) if not have.get(k)}, ensure_ascii=False, indent=1))
        return 0
    langs = languages()
    full = {t for t, f in langs.items() if f and t != "pt-BR" and t not in REGIONAL}
    if not (LANG / "en.json").exists():
        errors.append("core/lang/en.json não existe: o inglês é o fim de toda cadeia")
    for path in sorted(LANG.glob("*.json")):
        tag = path.stem
        rel = path.relative_to(ROOT).as_posix()
        if tag not in langs:
            errors.append(f"{rel}: idioma fora da lista de core/lang/cadeia.rs")
        try:
            cat = json.loads(path.read_text(encoding="utf-8"))
        except ValueError as e:
            errors.append(f"{rel}: JSON inválido: {e}")
            continue
        if not isinstance(cat, dict) or not all(isinstance(v, str) for v in cat.values()):
            errors.append(f"{rel}: precisa ser um objeto de textos")
            continue
        if tag in full:
            missing = [k for k in keys if not cat.get(k)]
            for k in sorted(missing)[:20]:
                errors.append(f"{rel}: falta {k!r} (de {', '.join(sorted(keys[k]))})")
            if len(missing) > 20:
                errors.append(f"{rel}: e mais {len(missing) - 20} textos sem tradução")
        for k, v in cat.items():
            if not v:
                continue
            want = placeholders(k)
            forms = v.split("|") if k in plural and "|" in v else [v]
            for form in forms:
                got = placeholders(form)
                if (got != want) if len(forms) == 1 else not set(got) <= set(want):
                    errors.append(f"{rel}: {k!r} tem {{{','.join(want)}}} e a tradução {form!r} tem {{{','.join(got)}}}")
    missing_files = sorted(t for t in full if not (LANG / f"{t}.json").exists())
    for e in errors:
        print("erro:", e)
    print(f"{len(keys)} textos; catálogos completos sem arquivo: {', '.join(missing_files) or 'nenhum'}")
    if errors:
        print(f"{len(errors)} erro(s). Como adicionar texto: CONTRIBUTING.md, seção Textos e idiomas.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
