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
screencapture -x "$out/01-dock.png"
system_profiler SPDisplaysDataType | grep -i resolution >> "$out/relatorio.txt"
sleep 20
pids=$(pgrep -f "$app/Contents/MacOS" | tr '\n' ',' | sed 's/,$//')
echo "== parada, 60 s (% de um núcleo; amostras de 5 s) ==" >> "$out/relatorio.txt"
top -l 13 -s 5 -stats pid,command,cpu,mem -pid ${pids//,/ -pid } | awk '/^PID/{n++} n>1' >> "$out/relatorio.txt"
screencapture -x "$out/02-fim.png"
kill $pid; pkill -f "$app/Contents/MacOS/oficinad"
