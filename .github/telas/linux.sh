#!/bin/bash
# Abre a Oficina num Linux de verdade (o runner do GitHub, num Xvfb, sem placa
# de vídeo), tira print da Dock e mede CPU e memória parada, com os widgets
# padrão e sem o widget Sistema; no fim, a ilha dos agentes (com um agente
# trabalhando, pelo Claude falso) e a lista de janelas com o openbox.
# HOME próprio: nada toca a casa do runner.
# Uso: linux.sh <pasta com Oficina e oficinad> <pasta de saída>
set -u
bin="$(cd "$1" && pwd)"; out="$2"; mkdir -p "$out"; out="$(cd "$out" && pwd)"
export HOME="$(mktemp -d)"; unset XDG_DATA_HOME XDG_CONFIG_HOME
Xvfb :77 -screen 0 1366x768x24 >/dev/null 2>&1 &
xvfb=$!
export DISPLAY=:77
sleep 2

measure() { # <rótulo> <segundos de medida>
  local pids hz=$(getconf CLK_TCK) tot=0
  pids=$(pgrep -f "$bin/|WebKitWebProcess|WebKitNetworkProcess")
  declare -A a
  for i in $pids; do a[$i]=$(awk '{print $14+$15}' /proc/$i/stat 2>/dev/null); done
  sleep "$2"
  echo "== $1 ($2 s; % de um núcleo) ==" >> "$out/relatorio.txt"
  for i in $pids; do
    [ -r /proc/$i/stat ] || continue
    local b n rss pct
    b=$(awk '{print $14+$15}' /proc/$i/stat); n=$(cat /proc/$i/comm); rss=$(awk '/VmRSS/{print int($2/1024)}' /proc/$i/status)
    pct=$(echo "scale=2; 100*($b-${a[$i]:-0})/$hz/$2" | bc)
    # O pid separa as páginas: a do WebKit mais nova é a da ilha (nasce por último).
    printf "%7s%%  %5s MB  %s (%s)\n" "$pct" "$rss" "$n" "$i" >> "$out/relatorio.txt"
    tot=$(echo "$tot+$pct" | bc)
  done
  echo "  total: $tot%" >> "$out/relatorio.txt"
  import -window root "$out/$1.png"
}
stop() { # <pid do app>
  kill $1; sleep 1; pkill -f "$bin/oficinad"; pkill -f WebKitWebProcess; pkill -f WebKitNetworkProcess; sleep 2
}
run() { # <rótulo> <espera> <segundos de medida>
  "$bin/Oficina" >> "$out/oficina-saida.txt" 2>&1 &
  local p=$!
  sleep "$2"
  measure "$1" "$3"
  stop $p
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

# Ilha dos agentes, com um gerenciador de janelas (openbox) para valer o que o
# Linux usa: a ilha como painel, fora da barra de tarefas, e a lista de janelas
# abertas pelo EWMH (um xterm aberto aparece na Dock). O Claude falso demora nos
# agentes: a Bia fica trabalhando.
python3 - "$HOME/.local/share/oficina/dock.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
d["look"] = dict(d.get("look") or {}, widgets=["iniciar", "relogio", "ajustes", "lixeira"], theme=None, pet=None)
json.dump(d, open(p, "w"))
PY
cat > "$HOME/claude-falso" <<'SH'
#!/bin/bash
cat > /dev/null
if [[ "$*" == *--append-system-prompt* ]]; then
  echo '{"type":"system","subtype":"init","session_id":"sess-agente"}'
  trap 'exit 130' INT TERM; sleep 600 & wait; exit 0
fi
echo '{"type":"system","subtype":"init","session_id":"sess-1"}'
echo '{"type":"result","result":"ok","is_error":false,"session_id":"sess-1"}'
SH
chmod +x "$HOME/claude-falso"
openbox >/dev/null 2>&1 & wm=$!
sleep 1
xterm -geometry 60x10+40+120 >/dev/null 2>&1 & term=$!
OFICINA_CLAUDE="$HOME/claude-falso" "$bin/Oficina" >> "$out/oficina-saida.txt" 2>&1 &
p=$!
for _ in $(seq 1 60); do curl -s -m1 -o /dev/null http://127.0.0.1:7878/v1/health && break; sleep 1; done
sleep 20
import -window root "$out/ilha-sem-agente.png"
# Cada janela da Oficina: nome, moldura pedida, tipo, estado e onde está.
janelas() {
  xprop -root _NET_CLIENT_LIST _NET_ACTIVE_WINDOW _NET_WORKAREA
  for w in $(xdotool search --pid $p 2>/dev/null); do
    echo "-- $w"; xprop -id "$w" WM_NAME WM_NORMAL_HINTS _MOTIF_WM_HINTS _NET_WM_WINDOW_TYPE _NET_WM_STATE 2>&1
    xwininfo -id "$w" 2>&1 | grep -E "Absolute|Width|Height|Map State"
  done
}
janelas > "$out/x11-antes.txt" 2>&1
measure openbox-sem-agente 30
tok=$(cat "$HOME/.local/share/oficina/token")
api() { curl -s -m 8 -H "Authorization: Bearer $tok" -H 'content-type: application/json' "$@"; }
api -X POST -d '{"name":"Bia","role":"Escreve testes"}' http://127.0.0.1:7878/v1/agents > /dev/null
conv=$(api http://127.0.0.1:7878/v1/factory | python3 -c 'import json,sys;d=json.load(sys.stdin);print([a for a in d["agents"] if a["name"]=="Bia"][0]["conversation"])')
api -X POST -d "{\"text\":\"revisar os testes\",\"conversation\":\"$conv\"}" http://127.0.0.1:7878/v1/messages > /dev/null
sleep 15
api http://127.0.0.1:7878/v1/agents > "$out/ilha-agentes.json"
# A lista do gerenciador e o tipo da ilha, para conferir sem olhar a imagem.
janelas > "$out/x11-ilha.txt" 2>&1
# A Faísca andando também gasta: onde ela estava antes e depois de cada medida.
pet_at() { xdotool search --name '^Faísca$' getwindowgeometry 2>/dev/null | grep Position | sed "s/^/  Faísca $1: /" >> "$out/relatorio.txt"; }
pet_at antes
measure ilha 30
pet_at depois
# A mesma ilha um minuto depois, com o agente ainda trabalhando: o que sobra é o
# compasso de um segundo da ilha.
sleep 60
measure ilha-depois 30
pet_at depois
# Mouse em cima: a lista abre.
xdotool mousemove 683 16; sleep 2
import -window root "$out/ilha-aberta.png"
xdotool mousemove 683 400; sleep 2
stop $p
kill $term $wm 2>/dev/null
kill $xvfb
