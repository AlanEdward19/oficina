#!/bin/bash
# Gera build/Oficina-Instalador.exe (o que se baixa: instala sem administrador, com atalhos,
# desinstalar e começar com o Windows) e build/Oficina-Windows.zip (os mesmos arquivos
# soltos: Oficina.exe, oficinad.exe e WebView2Loader.dll). Roda no Windows (Git Bash, alvo
# msvc, ou gnu se for o toolchain instalado) ou em Linux/macOS com mingw-w64.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
if [[ "${OS:-}" == "Windows_NT" ]]; then
  target="${OFICINA_TARGET:-$(rustc -vV | sed -n 's/^host: //p')}"
else
  target=x86_64-pc-windows-gnu
  export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"
  rustup target add "$target" >/dev/null
fi
(cd "$root/core" && cargo build --release --quiet --target "$target")
(cd "$root/desktop" && cargo build --release --quiet --target "$target")
out="$root/build/Oficina-Windows"
rm -rf "$out" && mkdir -p "$out"
cp "$root/core/target/$target/release/oficinad.exe" "$out/"
cp "$root/desktop/target/$target/release/Oficina.exe" "$out/"
loader=$(find "$root/desktop/target/$target/release/build" -path "*webview2-com-sys*/out/x64/WebView2Loader.dll" | head -1)
[ -n "$loader" ] && cp "$loader" "$out/"
cat > "$out/LEIA-ME.txt" <<'TXT'
Faísca para Windows

O jeito mais fácil é o Oficina-Instalador.exe: ele instala, cria os atalhos e
aparece em Aplicativos instalados. Esta pasta é a versão sem instalar:

1. Deixe os três arquivos na mesma pasta e abra Oficina.exe.
2. Se o Mac com a Oficina estiver no mesmo Wi-Fi, este computador vira um corpo
   da mesma Faísca: ela aparece aqui quando vem para cá. Senão, a Faísca mora aqui.
3. O Windows pode perguntar sobre o firewall: permita em redes privadas.
4. Para desligar: botão direito na Faísca, na Dock ou no ícone da bandeja › Sair da Oficina.

Para a Faísca morar aqui, instale o Claude Code e faça login (claude).
TXT
# O instalador leva os três arquivos dentro dele.
(cd "$root/instalador" && OFICINA_PAYLOAD="$out" cargo build --release --quiet --target "$target")
cp "$root/instalador/target/$target/release/Oficina-Instalador.exe" "$root/build/"
(cd "$root/build" && rm -f Oficina-Windows.zip && (zip -qr Oficina-Windows.zip Oficina-Windows 2>/dev/null || python3 -m zipfile -c Oficina-Windows.zip Oficina-Windows 2>/dev/null || python -m zipfile -c Oficina-Windows.zip Oficina-Windows)) || true
du -sh "$root/build/Oficina-Windows"* "$root/build/Oficina-Instalador.exe" 2>/dev/null || true
