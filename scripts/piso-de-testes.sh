#!/usr/bin/env bash
# Roda `cargo test` numa pasta e falha se passarem menos testes que o piso.
# Assim a suíte não "passa" rodando nada (teste apagado ou filtrado sem querer).
# Uso: bash scripts/piso-de-testes.sh <pasta> <mínimo>
set -euo pipefail
dir="$1"
min="$2"
out=$(mktemp)
(cd "$dir" && cargo test 2>&1) | tee "$out"
total=$(grep -oE "test result: ok\. [0-9]+ passed" "$out" | grep -oE "[0-9]+" | awk '{s+=$1} END {print s+0}')
rm -f "$out"
if [ "$total" -lt "$min" ]; then
  echo "::error::$dir: passaram $total testes, menos que o piso de $min. Se tirou testes de propósito, baixe o piso no ci.yml."
  exit 1
fi
echo "$dir: $total testes (piso $min)"
