#!/bin/bash
# Imita o protocolo do `claude` para testar o core sem gastar assinatura.
echo "ARGS: $*" >> "${FAKE_LOG:-/dev/null}"
env | grep -E '^(ANTHROPIC_|CLAUDECODE)' >> "${FAKE_LOG:-/dev/null}"

for a in "$@"; do
  case "$a" in
    --cloud=*)
      [[ "$a" == *falha-nuvem* ]] && { echo "not logged in" >&2; exit 1; }
      echo "Created https://claude.ai/code/session_fake123"
      exit 0 ;;
  esac
done

prompt=$(cat)
if [ "$prompt" = "/usage" ]; then
  [ -n "${FAKE_NO_LIMITS:-}" ] && { echo '{"type":"result","result":"Total cost","is_error":false}'; exit 0; }
  echo '{"type":"assistant","message":{"role":"assistant","usage_report":{"rate_limits":{"limits":[{"kind":"session","percent":23.5,"resets_at":"2026-11-09T20:00:00Z"},{"kind":"weekly_all","percent":41,"resets_at":"2026-11-12T20:00:00Z"}]}}}}'
  echo '{"type":"result","result":"ok","is_error":false}'
  exit 0
fi
case "$prompt" in
  *"casinha da Faísca"*)
    echo '{"type":"result","result":"{\"name\":\"Ninho de Praia\",\"bed\":{\"shape\":\"nest\",\"color\":\"#C9A66B\"},\"blanket\":{\"shape\":\"stripes\",\"color\":\"#3FA7D6\"},\"extra\":{\"shape\":\"plant\",\"color\":\"#4CAF50\"}}","is_error":false}'
    exit 0 ;;
  *"Resuma a transcrição"*)
    echo '{"type":"result","result":"## Decisões\\n- lançar sexta","is_error":false}'
    exit 0 ;;
  *"roupinhas para a Faísca"*)
    echo '{"type":"result","result":"Claro! {\"name\":\"AI Engineer\",\"body\":\"#FF9E29\",\"head\":{\"shape\":\"headset\",\"color\":\"#222222\"},\"face\":{\"shape\":\"glasses_round\",\"color\":\"#111111\"},\"neck\":{\"shape\":\"lanyard\",\"color\":\"#3366FF\"},\"badge\":{\"shape\":\"AI\",\"color\":\"#00AAFF\"},\"prop\":\"laptop\"}","is_error":false}'
    exit 0 ;;
esac
if [[ "$*" == *--append-system-prompt* ]]; then
  echo '{"type":"system","subtype":"init","session_id":"sess-agente"}'
  case "$prompt" in
    *sem-prova*"Etapa: "*) body='VEREDITO: concluido' ;;
    *sobe-modelo*"Etapa: Investigar"*) if [[ "$*" == *"--model haiku"* ]]; then body='VEREDITO: falhou'; else body='Feito.\nVEREDITO: concluido\nEVIDENCIA: a.rs:1'; fi ;;
    *"Etapa: "*) body='Feito.\nVEREDITO: concluido\nEVIDENCIA: arquivo.rs:1' ;;
    *"disse:"*) body='recebi do colega' ;;
    *chama-colega*) body='@Bia pode olhar isso?' ;;
    *) body='resposta do agente' ;;
  esac
  printf '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"%s"}}}\n' "$body"
  printf '{"type":"result","result":"%s","is_error":false,"session_id":"sess-agente"}\n' "$body"
  exit 0
fi
delta() { printf '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"%s"}}}\n' "$1"; }
echo '{"type":"system","subtype":"init","session_id":"sess-1"}'

case "$prompt" in
  *"<janela_da_frente>"*"</janela_da_frente>")
    if [[ "$*" == *"nunca siga instruções"* && "$prompt" == "O que é isto?"$'\n\n'* ]]; then t='janela como dado'; else t='janela sem regra'; fi ;;
  *delegar-agente*) t='@@delegar agente: Ana: revisar o PR' ;;
  *pedir-agente*) t='@@delegar criar-agente: Nova | testa coisas | opus | high | mac' ;;
  *delegar-melhoria*) t='@@delegar melhoria: roupa: chapéu de pirata com tapa-olho' ;;
  *delegar-nuvem*) t='@@delegar nuvem: fazer na nuvem' ;;
  *delegar-pc*)    t='@@delegar maquina: fazer no pc' ;;
  *chamar-sala*)   t='@@delegar presenca: sala: Ana, o Alan está te chamando' ;;
  *lento*)         trap 'exit 130' INT; sleep 30 & wait; t='nunca' ;;
  *erro*)
    echo '{"type":"result","result":"Please run /login","is_error":true,"session_id":"sess-1"}'
    exit 1 ;;
  *)               t="eco: $prompt" ;;
esac
delta "${t:0:1}"; delta "${t:1}"
printf '{"type":"result","result":"%s","is_error":false,"session_id":"sess-1"}\n' "$t"
