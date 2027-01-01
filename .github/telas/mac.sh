#!/bin/bash
# Abre a Oficina num Mac de verdade (o runner do GitHub), tira prints da Dock em
# cada tema (os de época também), mostra música, conversor e pilha, e mede CPU e
# memória parada com todos os widgets.
# Uso: mac.sh <Oficina.app> <pasta de saída>
set -u
app="$1"; out="$2"; mkdir -p "$out"
here="$(cd "$(dirname "$0")" && pwd)"
id=dev.oficina.app
swiftc -O -o /tmp/mouse "$here/mouse.swift"
swiftc -O -o /tmp/notify "$here/notify.swift"
swiftc -O -o /tmp/drag "$here/drag.swift"
open -a TextEdit; open -a Calculator; sleep 3
# Cidade fixa para o clima (São Paulo), sem pedir localização.
city=$(printf '{"name":"São Paulo","lat":-23.55,"lon":-46.63}' | xxd -p | tr -d '\n')
defaults write $id dockCity -data "$city"
defaults write $id dockWidgets -array claude relogio clima agenda sistema foco agua downloads lixeira
defaults write $id dockWater -int 3
# Estações de exemplo com poucos apps, como num Mac de uso normal.
mkdir -p "$HOME/Library/Application Support/Oficina"
cat > "$HOME/Library/Application Support/Oficina/dock.json" <<'JSON'
{"environments":[
 {"id":"t","name":"Trabalho","symbol":"briefcase.fill","preset":"Trabalho","apps":["com.apple.finder","com.apple.Safari","com.apple.mail","com.apple.Terminal","com.apple.Notes","com.apple.iCal","com.apple.TextEdit"]},
 {"id":"p","name":"Pessoal","symbol":"house.fill","preset":"Pessoal","apps":["com.apple.finder","com.apple.Music","com.apple.Photos","com.apple.MobileSMS"]}],
 "active":0}
JSON
defaults write $id dockWaterDay -string "$(date +%Y-%-m-%-d)"
# Prévia das janelas: liga e tenta dar a Gravação de Tela à Oficina no runner
# (o banco de permissões do sistema; se o runner não deixar, a prévia não aparece).
defaults write $id dockPreviews -bool true
for c in "$id:0" "$app/Contents/MacOS/Oficina:1"; do
  sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" \
    "INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,flags,last_modified) VALUES ('kTCCServiceScreenCapture','${c%:*}',${c##*:},2,4,1,0,$(date +%s));" \
    >> "$out/relatorio.txt" 2>&1 && echo "Gravação de Tela liberada para ${c%:*}" >> "$out/relatorio.txt"
done
echo "Dock do macOS some sozinha: $(defaults read com.apple.dock autohide 2>&1), atraso: $(defaults read com.apple.dock autohide-delay 2>&1)" >> "$out/relatorio.txt"

start() {
  OFICINA_DOCK_FIXA=1 OFICINA_ENFEITE=1.5 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
  pid=$!
  sleep "$1"
  kill -0 $pid 2>/dev/null || echo "A Oficina fechou sozinha" >> "$out/relatorio.txt"
}
stop() { kill $pid 2>/dev/null; pkill -f "$app/Contents/MacOS/oficinad"; sleep 2; }

read -r W H < <(swift -e 'import AppKit; let f = NSScreen.main!.frame; print(Int(f.width), Int(f.height))' 2>/dev/null || echo "1024 768")
echo "tela: ${W}x${H}" >> "$out/relatorio.txt"

for theme in vidro claro vidro-liquido grafite faisca flutuante prateleira neon papel canarinho meia-noite cristal foguete natal noite-de-neve bengala halloween noite-assombrada doces juizo-final armadura mutante galaxia lado-sombrio magia-escarlate magia-esmeralda magia-safira magia-ambar; do
  defaults write $id dockTheme -string $theme
  start 18
  /tmp/mouse $((W / 2)) 200; sleep 1
  screencapture -x "$out/tema-$theme.png"
  stop
done

# Tema ajustado: vidro tingido de roxo, cantos redondos e contorno na cor de destaque.
defaults write $id dockTheme -string vidro
defaults write $id dockBarTint -string "#bf5af2"; defaults write $id dockCorners -string redondos; defaults write $id dockOutline -string cor
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/tema-ajustado.png"
stop
defaults delete $id dockBarTint; defaults delete $id dockCorners; defaults delete $id dockOutline

# Mais ajustes: grafite a 70%, brilho forte, reflexos, ponto na cor da estação e ícones de 64 pt.
defaults write $id dockTheme -string grafite
defaults write $id dockBarOpacity -float 0.7; defaults write $id dockGlow -string forte; defaults write $id dockReflect -string sim
defaults write $id dockIndColor -string estacao; defaults write $id dockSize -float 64
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/tema-ajustes-novos.png"
stop
for k in dockBarOpacity dockGlow dockReflect dockIndColor dockSize; do defaults delete $id $k; done

# Mascote: com o processador ocupado ele sai passeando pela barra.
defaults write $id dockPet -string raposa
defaults write $id dockPetSize -float 1.35; defaults write $id dockPetReading -bool true
yes > /dev/null & carga=$!
start 18
sleep 6
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/mascote.png"
stop
kill $carga 2>/dev/null
defaults delete $id dockPet; defaults delete $id dockPetSize; defaults delete $id dockPetReading

# Guerreiro com a espada de luz (vermelha), andando com o processador ocupado.
defaults write $id dockPet -string guerreiro; defaults write $id dockPetCoat -int 1; defaults write $id dockPetSize -float 1.7
yes > /dev/null & carga=$!
start 18
sleep 6
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/guerreiro.png"
stop
# A Dock se esconde e o mascote fica na beirada da tela.
OFICINA_DOCK_OCULTA=1 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
pid=$!
sleep 14
/tmp/mouse $((W / 2)) 200; sleep 4
screencapture -x "$out/guerreiro-dock-escondida.png"
stop
kill $carga 2>/dev/null
defaults delete $id dockPet; defaults delete $id dockPetCoat; defaults delete $id dockPetSize

# Rodada 7: estação Pessoal com widgets próprios, ícone próprio (letras) no Música
# e o gato na 4ª pelagem.
icons="$HOME/Library/Application Support/Oficina/icones-proprios"; mkdir -p "$icons"
cp "$HOME/Library/Application Support/Oficina/dock.json" /tmp/dock-antes.json
python3 - "$HOME/Library/Application Support/Oficina/dock.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
d["environments"][1]["widgets"] = ["relogio", "foco", "agua", "captura", "lixeira"]
d["active"] = 1
json.dump(d, open(p, "w"))
PY
ICON="$icons/com.apple.Music.png" swift -e 'import AppKit
let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 512, pixelsHigh: 512, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
let r = NSRect(x: 50, y: 50, width: 412, height: 412)
NSGradient(starting: NSColor(srgbRed: 1, green: 0.22, blue: 0.37, alpha: 1), ending: NSColor(srgbRed: 0.72, green: 0.09, blue: 0.24, alpha: 1))!.draw(in: NSBezierPath(roundedRect: r, xRadius: 93, yRadius: 93), angle: -90)
let a: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: 173, weight: .bold), .foregroundColor: NSColor.white]
let s = ("MÚ" as NSString).size(withAttributes: a)
("MÚ" as NSString).draw(at: NSPoint(x: 256 - s.width / 2, y: 256 - s.height / 2), withAttributes: a)
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: ProcessInfo.processInfo.environment["ICON"]!))' >> "$out/relatorio.txt" 2>&1
defaults write $id dockPet -string gato; defaults write $id dockPetCoat -int 3; defaults write $id dockPetSize -float 1.7
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/rodada7-estacao-icone-pelagem.png"
stop
defaults delete $id dockPet; defaults delete $id dockPetCoat; defaults delete $id dockPetSize
rm -rf "$icons"; cp /tmp/dock-antes.json "$HOME/Library/Application Support/Oficina/dock.json"

# Arrastar o Mail para longe da Dock tira ele da estação (com a fumacinha).
defaults write $id dockTheme -string vidro
start 18
/tmp/drag 196 735 520 300; sleep 3
screencapture -x "$out/rodada7-arrastou-mail-para-fora.png"
stop
python3 -c 'import json,sys; d=json.load(open(sys.argv[1])); print("Mail na estação depois de arrastar para fora:", "com.apple.mail" in d["environments"][0]["apps"])' "$HOME/Library/Application Support/Oficina/dock.json" >> "$out/relatorio.txt" 2>&1
cp /tmp/dock-antes.json "$HOME/Library/Application Support/Oficina/dock.json"

# Ocultar "quando uma janela encosta": sem janela perto da barra ela fica à
# mostra; a Calculadora volta no canto de baixo, encosta na barra e ela some.
defaults write $id dockSmartHide -bool true
pkill -x Calculator; sleep 2
OFICINA_DOCK_OCULTA=1 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
pid=$!
sleep 14
/tmp/mouse $((W / 2)) 200; sleep 3
screencapture -x "$out/rodada7-ocultar-sem-janela.png"
open -a Calculator; sleep 5
/tmp/mouse $((W / 2)) 200; sleep 3
screencapture -x "$out/rodada7-ocultar-com-janela.png"
stop
defaults delete $id dockSmartHide

# Neve que acumulou em cima da barra, com os dois bonecos de neve.
defaults write $id dockTheme -string noite-de-neve
defaults write $id dockSnowPile -array $(python3 -c 'import math; print(" ".join("%.1f" % max(0, min(13, 10.5 + math.sin(i * .7) * 2.2 + math.sin(i * 2.3) * 1.2)) for i in range(48)))')
defaults write $id dockSnowmen -data "$(printf '%s' '[{"x":0.2,"hat":0,"scarf":0},{"x":0.8,"hat":1,"scarf":2}]' | python3 -c 'import sys; print(sys.stdin.read().encode().hex())')"
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/neve.png"
stop
defaults delete $id dockSnowPile; defaults delete $id dockSnowmen

# Neve na tela toda: cai por cima de tudo e assenta em cima das janelas.
defaults write $id dockScreenSnow -bool true
defaults write $id dockSnowIntensity -int 2
echo "Feliz Natal" > /tmp/natal.txt; open -a TextEdit /tmp/natal.txt; open -a Calculator; sleep 4
# O runner vem com "Reduzir movimento" ligado, e aí a neve (com razão) não cai.
movimento=$(defaults read com.apple.universalaccess reduceMotion 2>/dev/null || echo 0)
defaults write com.apple.universalaccess reduceMotion -bool false >> "$out/relatorio.txt" 2>&1 || sudo defaults write com.apple.universalaccess reduceMotion -bool false >> "$out/relatorio.txt" 2>&1
echo "Reduzir movimento: antes $movimento, agora $(defaults read com.apple.universalaccess reduceMotion 2>&1)" >> "$out/relatorio.txt"
start 24
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/neve-tela.png"
stop
grep "neve na tela" "$out/oficina-erros.txt" >> "$out/relatorio.txt"
pkill -x TextEdit; pkill -x Calculator
defaults write com.apple.universalaccess reduceMotion -bool "$([ "$movimento" = 1 ] && echo true || echo false)" 2>/dev/null
defaults delete $id dockScreenSnow; defaults delete $id dockSnowIntensity
defaults write $id dockTheme -string doces

# Estilos dos widgets (botão direito › Estilo), dois jeitos de cada.
defaults write $id dockWidgets -array sistema rede clima agua agenda lembretes nota lixeira
defaults write $id dockIndicator -string linha
defaults write $id dockWidgetStyles -dict sistema barras rede grafico clima agora agua copo agenda data-proximo lembretes proximo nota rosa
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/estilos-a.png"
stop
defaults write $id dockWidgets -array claude sistema rede clima agua agenda lembretes nota lixeira
defaults write $id dockWidgetStyles -dict claude tokens sistema numeros rede numeros clima previsao agua aquario agenda data-agenda lembretes contagem nota azul
defaults write $id dockClaudeBudget -int 5000000
start 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/estilos-b.png"
stop
defaults delete $id dockWidgetStyles
defaults delete $id dockClaudeBudget
defaults delete $id dockIndicator

# Música, conversor e uma pilha (Água + Foco, a roda do mouse troca).
defaults write $id dockWidgets -array relogio midia agua foco conversor lixeira
defaults write $id dockStacks '((agua, foco))'
start 18
/tmp/notify; sleep 2
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/extras.png"
stop
defaults delete $id dockStacks

# Widgets novos: temporizador andando, contagem para daqui a 28 dias, rede,
# captura, favoritos, coleção, AirDrop, prateleira, teclado e ventoinhas.
defaults write $id dockWidgets -array temporizador contagem rede captura favoritos colecao airdrop prateleira teclado ventoinhas
defaults write $id dockTimerMinutes -int 10
defaults write $id dockTimerEnd -date "$(date -u -v+7M '+%Y-%m-%d %H:%M:%S +0000')"
cd_json=$(printf '{"title":"Férias","date":%d}' $(( $(date +%s) + 28 * 86400 - 978307200 )) | xxd -p | tr -d '\n')
defaults write $id dockCountdown -data "$cd_json"
defaults write $id dockCollection -array /System/Applications/Calculator.app /System/Applications/Notes.app /System/Applications/TextEdit.app /Applications/Safari.app
echo "arquivo de exemplo" > /tmp/exemplo.txt
defaults write $id dockShelf -array /tmp/exemplo.txt
start 18
curl -s -o /dev/null https://www.apple.com/ || true
sleep 6
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/widgets-novos.png"
stop

# Uso do Codex e do OpenCode (registros sintéticos nas pastas de cada um),
# cronômetro correndo há 12 min, relógio mundial e progresso do tempo.
mkdir -p "$HOME/.codex/sessions/x" "$HOME/.local/share/opencode/storage/message/ses_x"
agora=$(date -u +%Y-%m-%dT%H:%M:%S.000Z); semana=$(( $(date +%s) + 4 * 86400 ))
printf '{"timestamp":"%s","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"total_tokens":2340000}},"rate_limits":{"primary":{"used_percent":37,"window_minutes":300,"resets_in_seconds":7200},"secondary":{"used_percent":12,"window_minutes":10080,"resets_at":%d}}}}\n' "$agora" $semana > "$HOME/.codex/sessions/x/rollout-x.jsonl"
printf '{"role":"assistant","providerID":"anthropic","cost":1.84,"tokens":{"input":900000,"output":80000,"reasoning":0},"time":{"created":%d000}}' $(date +%s) > "$HOME/.local/share/opencode/storage/message/ses_x/msg_x.json"
defaults write $id dockWidgets -array codex opencode cronometro mundial progresso layout contribuicoes claude lixeira
defaults write $id dockCronoStart -date "$(date -u -v-754S '+%Y-%m-%d %H:%M:%S +0000')"
defaults write $id dockZones -array Lisboa "Nova York" "Tóquio"
start 18
sleep 4
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/widgets-agentes.png"
stop
defaults delete $id dockCronoStart; defaults delete $id dockZones
rm -rf "$HOME/.codex/sessions/x" "$HOME/.local/share/opencode/storage/message/ses_x"
defaults write $id dockWidgets -array claude relogio clima agenda sistema foco agua downloads lixeira

# Estação que segue o Foco: o leitor com arquivos de exemplo (um Foco próprio
# "Estudos" e o Foco Trabalho do sistema) e se o runner deixa ler os de verdade.
mk() { printf '{"data":[{"storeAssertionRecords":[{"assertionDetails":{"assertionDetailsModeIdentifier":"%s"}}]}]}' "$1" > /tmp/foco-a.json; }
printf '{"data":[{"modeConfigurations":{"com.apple.focus.work":{"mode":{"modeIdentifier":"com.apple.focus.work","name":""}},"x-estudos":{"mode":{"modeIdentifier":"x-estudos","name":"Estudos"}}}}]}' > /tmp/foco-m.json
echo "== estação que segue o Foco ==" >> "$out/relatorio.txt"
for m in x-estudos com.apple.focus.work com.apple.focus.sleep; do mk $m; "$app/Contents/MacOS/Oficina" --testar-foco /tmp/foco-a.json /tmp/foco-m.json >> "$out/relatorio.txt" 2>&1; done
echo '{"data":[{"storeAssertionRecords":[]}]}' > /tmp/foco-a.json
"$app/Contents/MacOS/Oficina" --testar-foco /tmp/foco-a.json /tmp/foco-m.json >> "$out/relatorio.txt" 2>&1
ls ~/Library/DoNotDisturb/DB/ >> "$out/relatorio.txt" 2>&1 || echo "sem acesso a ~/Library/DoNotDisturb/DB" >> "$out/relatorio.txt"
# Liga o "seguir o Foco" no app de verdade: sem Foco ativo, ele não pode reclamar de permissão.
defaults write $id dockFollowFocus -bool true

# Aviso de Atualizar: esta é a build 0, então meio minuto depois de abrir a Oficina
# acha uma build nova e a Faísca avisa. A release vem de um servidor local, com o
# mesmo formato da API do GitHub (a API limita os pedidos do IP do runner).
mkdir -p /tmp/rel
printf '{"tag_name":"b99","html_url":"https://github.com/AlanEdward19/oficina/releases/tag/b99","assets":[{"name":"Oficina-macOS.zip","browser_download_url":"https://github.com/AlanEdward19/oficina/releases/download/b99/Oficina-macOS.zip"}]}' > /tmp/rel/latest
(cd /tmp/rel && python3 -m http.server 8765 --bind 127.0.0.1 >/dev/null 2>&1) & srv=$!
export OFICINA_RELEASES_URL=http://127.0.0.1:8765/latest
start 5
unset OFICINA_RELEASES_URL
/tmp/mouse $((W / 2)) 200
for _ in $(seq 60); do grep -q "build nova" "$out/oficina-erros.txt" && break; sleep 1; done
sleep 1.5
screencapture -x "$out/atualizar.png"
grep -h "Foco" "$out/oficina-erros.txt" >> "$out/relatorio.txt" 2>/dev/null
grep -h "build nova" "$out/oficina-erros.txt" "$out/oficina-saida.txt" >> "$out/relatorio.txt" 2>/dev/null || echo "aviso de build nova: não apareceu" >> "$out/relatorio.txt"
stop
kill $srv 2>/dev/null
defaults delete $id dockFollowFocus

# Painel da barra: IP e total da sessão na rede, links limpos ao copiar,
# conta-gotas em HSL e a Calculadora protegida do "Encerrar Vários".
# "Só os apps desta Mesa" procura o TextEdit com janela na frente.
open -a TextEdit; sleep 3
"$app/Contents/MacOS/Oficina" --testar-ferramentas >> "$out/relatorio.txt" 2>&1 || echo "autoteste das ferramentas FALHOU" >> "$out/relatorio.txt"
defaults write $id cleanLinksOn -bool true
defaults write $id colorFormat -string HSL
defaults write $id quitKeep -string com.apple.calculator
defaults write $id clipboardOn -bool true
screencapture -x -R 0,0,520,300 /tmp/amostra.png
# Histórico com texto, arquivo e imagem; o app da frente vira o ícone de origem.
start 6
open -a TextEdit; sleep 1
printf 'Reunião às 15h com o time de design' | pbcopy; sleep 2
osascript -e 'set the clipboard to POSIX file "/tmp/exemplo.txt"'; sleep 2
osascript -e 'set the clipboard to (read (POSIX file "/tmp/amostra.png") as «class PNGf»)'; sleep 3
stop
defaults write $id rascunhos -string '[{"id":"6F1D0C2A-3B4E-4C5D-8E9F-0A1B2C3D4E5F","text":"# Lançamento\n\nPlano da **sexta**, às 15h.\n\n- [x] Prints aprovados\n- [ ] Publicar a build\n- Avisar o time no `#geral`"},{"id":"7A2E1D3B-4C5F-4D6E-9F0A-1B2C3D4E5F60","text":"Ideias soltas"}]'
defaults write $id rascunhoPrevia -bool true
for tab in sistema acoes clipboard notas apps; do
  extra=""; [ $tab = apps ] && extra="--fixar=/tmp/amostra.png"
  OFICINA_DOCK_FIXA=1 OFICINA_ENFEITE=1.5 "$app/Contents/MacOS/Oficina" --abrir-barra=$tab $extra >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
  pid=$!
  sleep 10
  if [ $tab = acoes ]; then
    printf 'https://exemplo.com/p?utm_source=news&id=7&fbclid=abc' | pbcopy; sleep 3
    echo "link copiado com rastreador virou: $(pbpaste)" >> "$out/relatorio.txt"
  fi
  kill -0 $pid 2>/dev/null || echo "A Oficina fechou sozinha na aba $tab" >> "$out/relatorio.txt"
  screencapture -x "$out/barra-$tab.png"
  if [ $tab = clipboard ]; then
    ps -o pcpu=,rss= -p $pid | sed 's/^/aba Cópias, CPU e memória: /' >> "$out/relatorio.txt"
    sample $pid 3 -file "$out/amostra-copias.txt" >/dev/null 2>&1
  fi
  stop
done
grep -h "Oficina: painel" "$out/oficina-erros.txt" | tail -2 >> "$out/relatorio.txt"
for f in ~/Library/Logs/DiagnosticReports/Oficina*; do [ -f "$f" ] && cp "$f" "$out/"; done
defaults delete $id cleanLinksOn; defaults delete $id colorFormat; defaults delete $id quitKeep; defaults delete $id clipboardOn; defaults delete $id rascunhos; defaults delete $id rascunhoPrevia

# Tour da primeira vez: o primeiro passo em cima da Dock.
OFICINA_TOUR=1 OFICINA_DOCK_FIXA=1 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
pid=$!
sleep 16
screencapture -x "$out/rodada8-tour.png"
stop

# Galeria de ícones: o pacote Noite instalado e ligado.
OFICINA_GALERIA=Noite OFICINA_DOCK_FIXA=1 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
pid=$!
sleep 18
/tmp/mouse $((W / 2)) 200; sleep 1
screencapture -x "$out/rodada8-galeria-noite.png"
stop
grep "galeria Noite" "$out/oficina-saida.txt" | tail -1 >> "$out/relatorio.txt"
ls "$HOME/Library/Application Support/Oficina/icones/Noite" 2>/dev/null | wc -l | sed 's/^/ícones do Noite na pasta: /' >> "$out/relatorio.txt"
defaults delete $id dockIconPack 2>/dev/null || true

# Estilos dos ícones: os widgets vestem o mesmo estilo (placas, mono, na cor dela).
defaults write $id dockTheme -string vidro
for style in placas mono faisca claro-placas; do
  [ $style = claro-placas ] && { defaults write $id dockTheme -string claro; style=placas; tag=claro-placas; } || tag=$style
  defaults write $id dockIconStyle -string $style
  start 16
  /tmp/mouse $((W / 2)) 200; sleep 1
  screencapture -x "$out/rodada8-estilo-$tag.png"
  stop
done
defaults delete $id dockIconStyle
defaults write $id dockTheme -string vidro

# Medida: tema padrão, todos os widgets, parada.
defaults write $id dockTheme -string vidro
start 25
i=0
for x in $(seq $((W * 20 / 100)) 70 $((W * 80 / 100))); do
  /tmp/mouse $x $((H - 30)); sleep 1.2
  screencapture -x "$out/$(printf 'mouse-%02d' $i).png"; i=$((i + 1))
done
/tmp/mouse $((W / 2)) 200
sleep 20
pids=$(pgrep -f "$app/Contents/MacOS" | tr '\n' ',' | sed 's/,$//')
echo "== parada, 60 s, todos os widgets (% de um núcleo; média de amostras de 5 s) ==" >> "$out/relatorio.txt"
top -l 13 -s 5 -stats pid,command,cpu,mem -pid ${pids//,/ -pid } | awk '/^PID/{n++; next} n>1 && $2 ~ /^(Oficina|oficinad)$/ {c[$2]+=$3; k[$2]++; m[$2]=$4} END {for (p in c) printf "%7.2f%%  %s  %s\n", c[p]/k[p], m[p], p}' >> "$out/relatorio.txt"
stop

# Uma Dock em cada monitor: o runner só tem uma tela, então um monitor virtual
# faz o segundo; com "Em todos os monitores" ligado, os dois ganham uma Dock.
if clang -fobjc-arc -framework Foundation -framework CoreGraphics -o /tmp/tela2 "$here/tela2.m" 2>> "$out/relatorio.txt"; then
  /tmp/tela2 1280 720 >> "$out/relatorio.txt" 2>&1 & tela=$!
  sleep 4
  swift -e 'import AppKit; for s in NSScreen.screens { print("monitor:", s.localizedName, Int(s.frame.minX), Int(s.frame.minY), Int(s.frame.width), Int(s.frame.height)) }' >> "$out/relatorio.txt" 2>&1
  defaults write $id dockTheme -string vidro
  defaults write $id dockAllScreens -bool true
  start 20
  /tmp/mouse $((W / 2)) 200; sleep 2
  swift -e 'import AppKit; let l = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []; for w in l where (w[kCGWindowOwnerName as String] as? String) == "Oficina" && (w[kCGWindowLayer as String] as? Int ?? 0) > 0 { let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]; if (b["Height"] ?? 0) > 40 { print("janela da Oficina:", Int(b["X"] ?? 0), Int(b["Y"] ?? 0), Int(b["Width"] ?? 0), Int(b["Height"] ?? 0)) } }' >> "$out/relatorio.txt" 2>&1
  screencapture -x "$out/rodada7-monitor-1.png" "$out/rodada7-monitor-2.png"
  stop
  # "Ocultar em: só nos outros": com a ocultação ligada, a do principal fica e a do outro some.
  defaults write $id dockHideOn -string outros
  OFICINA_DOCK_OCULTA=1 "$app/Contents/MacOS/Oficina" >> "$out/oficina-saida.txt" 2>> "$out/oficina-erros.txt" &
  pid=$!
  sleep 16
  /tmp/mouse $((W / 2)) 200; sleep 3
  screencapture -x "$out/rodada8-ocultar-so-outros-1.png" "$out/rodada8-ocultar-so-outros-2.png"
  stop
  defaults delete $id dockHideOn
  defaults delete $id dockAllScreens
  kill $tela 2>/dev/null
fi
