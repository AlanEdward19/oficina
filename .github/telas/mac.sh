#!/bin/bash
# Abre a Oficina num Mac de verdade (o runner do GitHub), tira prints da Dock e mede CPU e memória parada.
# Uso: mac.sh <Oficina.app> <pasta de saída>
set -u
app="$1"; out="$2"; mkdir -p "$out"
open -a TextEdit; open -a Calculator; sleep 3
"$app/Contents/MacOS/Oficina" > "$out/oficina-saida.txt" 2> "$out/oficina-erros.txt" &
pid=$!
sleep 25
kill -0 $pid 2>/dev/null || echo "A Oficina fechou sozinha" >> "$out/relatorio.txt"
swiftc -O -o /tmp/mouse "$(dirname "$0")/mouse.swift"
read -r W H < <(swift -e 'import AppKit; let f = NSScreen.main!.frame; print(Int(f.width), Int(f.height))' 2>/dev/null || echo "1024 768")
echo "tela: ${W}x${H}" >> "$out/relatorio.txt"
/tmp/mouse $((W / 2)) 200; sleep 2
screencapture -x "$out/01-parada.png"
# A Dock some como a do Mac: encostar o mouse embaixo traz de volta.
for x in $((W / 2)) $((W / 2 + 2)); do /tmp/mouse $x $((H - 2)); sleep 0.4; done
sleep 1.5
screencapture -x "$out/01-dock.png"
i=0
for x in $(seq $((W * 25 / 100)) 60 $((W * 75 / 100))); do
  /tmp/mouse $x $((H - 30)); sleep 1.2
  screencapture -x "$out/$(printf '02-mouse-%02d' $i).png"; i=$((i + 1))
done
/tmp/mouse $((W / 2)) 200
system_profiler SPDisplaysDataType | grep -i resolution >> "$out/relatorio.txt"
sleep 20
pids=$(pgrep -f "$app/Contents/MacOS" | tr '\n' ',' | sed 's/,$//')
echo "== parada, 60 s (% de um núcleo; amostras de 5 s) ==" >> "$out/relatorio.txt"
top -l 13 -s 5 -stats pid,command,cpu,mem -pid ${pids//,/ -pid } | awk '/^PID/{n++; next} n>1 && /^[0-9]/ {c[$2]+=$3; k[$2]++; m[$2]=$4} END {for (p in c) printf "%7.2f%%  %s  %s\n", c[p]/k[p], m[p], p}' >> "$out/relatorio.txt"
echo "Dock do macOS some sozinha: $(defaults read com.apple.dock autohide 2>&1)" >> "$out/relatorio.txt"
screencapture -x "$out/02-fim.png"
kill $pid; pkill -f "$app/Contents/MacOS/oficinad"
