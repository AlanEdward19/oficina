#!/bin/bash
# Gera build/Oficina.app com o core embutido.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"

(cd "$root/core" && cargo build --release --quiet)
# Falhou: mostra os erros do compilador, não só a última linha.
log="$(mktemp)"
if ! (cd "$root/app" && swift build -c release > "$log" 2>&1); then
  grep -A4 "error:" "$log" | head -120
  exit 1
fi
tail -1 "$log"

out="$root/build/Oficina.app/Contents"
rm -rf "$root/build/Oficina.app"
mkdir -p "$out/MacOS"
cp "$root/app/.build/release/Oficina" "$out/MacOS/Oficina"
cp "$root/core/target/release/oficinad" "$out/MacOS/oficinad"
mkdir -p "$out/Resources"
cp -R "$root/app/Localization/"*.lproj "$out/Resources/"
strip "$out/MacOS/Oficina" 2>/dev/null || true
strip "$out/MacOS/oficinad" 2>/dev/null || true

# A build da main recebe um número (OFICINA_BUILD); o app usa para saber se há uma nova.
build="${OFICINA_BUILD:-}"
cat > "$out/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Oficina</string>
  <key>CFBundleIdentifier</key><string>dev.oficina.app</string>
  <key>CFBundleExecutable</key><string>Oficina</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.${build:-0}</string>
  <key>CFBundleVersion</key><string>${build:-0}</string>
${build:+  <key>OficinaBuild</key><string>$build</string>
}  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>CFBundleDevelopmentRegion</key><string>pt-BR</string>
  <key>CFBundleLocalizations</key><array><string>pt-BR</string><string>en</string></array>
  <key>NSMicrophoneUsageDescription</key><string>Com a sua permissão em cada chamada, a Faísca ouve sua voz para anotar a reunião. A transcrição é feita no Mac.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>A transcrição das reuniões é feita no próprio Mac, sem internet.</string>
  <key>NSAudioCaptureUsageDescription</key><string>Para anotar o que os outros dizem na chamada, a Faísca ouve só o áudio do app da chamada, nunca a tela.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Se você ligar "Usar a agenda", a Faísca lê só o título e o horário dos seus eventos para avisar antes das reuniões e dar nome às anotações.</string>
  <key>NSAppleEventsUsageDescription</key><string>A Oficina usa automação para esvaziar a Lixeira, trocar o modo escuro e tocar, pausar ou pular música quando você pede.</string>
</dict></plist>
EOF

codesign --force --deep --sign - "$root/build/Oficina.app" >/dev/null 2>&1
du -sh "$root/build/Oficina.app"
