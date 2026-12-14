#!/bin/bash
# Abre a Oficina num Linux de verdade (o runner do GitHub, num Xvfb, sem placa
# de vídeo), tira print da Dock e mede CPU e memória parada, com os widgets
# padrão e sem o widget Sistema. HOME próprio: nada toca a casa do runner.
# Uso: linux.sh <pasta com Oficina e oficinad> <pasta de saída>
set -u
bin="$(cd "$1" && pwd)"; out="$2"; mkdir -p "$out"; out="$(cd "$out" && pwd)"
export HOME="$(mktemp -d)"; unset XDG_DATA_HOME XDG_CONFIG_HOME
Xvfb :77 -screen 0 1366x768x24 >/dev/null 2>&1 &
xvfb=$!
export DISPLAY=:77
sleep 2

run() { # <rótulo> <espera> <segundos de medida>
  "$bin/Oficina" >> "$out/oficina-saida.txt" 2>&1 &
  local p=$!
  sleep "$2"
  local pids hz=$(getconf CLK_TCK) tot=0
  pids=$(pgrep -f "$bin/|WebKitWebProcess|WebKitNetworkProcess")
  declare -A a
  for i in $pids; do a[$i]=$(awk '{print $14+$15}' /proc/$i/stat 2>/dev/null); done
  sleep "$3"
  echo "== $1 ($3 s; % de um núcleo) ==" >> "$out/relatorio.txt"
  for i in $pids; do
    [ -r /proc/$i/stat ] || continue
    local b n rss pct
    b=$(awk '{print $14+$15}' /proc/$i/stat); n=$(cat /proc/$i/comm); rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/$i/status)
    pct=$(echo "scale=2; 100*($b-${a[$i]:-0})/$hz/$3" | bc)
    printf "%7s%%  %5s MB  %s\n" "$pct" "$rss" "$n" >> "$out/relatorio.txt"
    tot=$(echo "$tot+$pct" | bc)
  done
  echo "  total: $tot%" >> "$out/relatorio.txt"
  import -window root "$out/$1.png"
  kill $p; sleep 1; pkill -f "$bin/oficinad"; pkill -f WebKitWebProcess; pkill -f WebKitNetworkProcess; sleep 2
}

run widgets-padrao 30 90
# Sem o widget Sistema (a Dock não recebe processador e memória).
python3 - "$HOME/.local/share/oficina/dock.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
d["look"] = dict(d.get("look") or {}, widgets=["relogio", "clima", "downloads", "lixeira"])
json.dump(d, open(p, "w"))
PY
run sem-sistema 30 90
# Mascote: com o processador ocupado (por outro programa) ele passeia.
python3 - "$HOME/.local/share/oficina/dock.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
d["look"] = dict(d.get("look") or {}, widgets=["relogio", "sistema", "lixeira"], pet={"kind": "raposa", "coat": 0, "size": 1.35, "follows": "cpu"})
json.dump(d, open(p, "w"))
PY
yes > /dev/null & c1=$!; yes > /dev/null & c2=$!
run mascote 30 60
kill $c1 $c2
# Tema Juízo Final: as faíscas sobem uns segundos a cada 90 s; a medida pega uma subida.
python3 - "$HOME/.local/share/oficina/dock.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
d["look"] = dict(d.get("look") or {}, widgets=["relogio", "clima", "downloads", "lixeira"], theme="juizo-final", pet=None)
json.dump(d, open(p, "w"))
PY
run juizo-final 30 95
kill $xvfb
