# Aprovações por nome de ação

Quando um agente da Oficina quer pagar, apagar, enviar, compartilhar, publicar ou fazer push, ele pede aprovação antes. A aprovação aparece na ilha dos agentes, e você responde de uma de quatro formas:

| Resposta | Vale para |
|---|---|
| **Aprovar uma vez** | Só esse pedido. |
| **Aprovar nesta conversa** | A mesma ação, do mesmo agente, no mesmo projeto, enquanto durar a conversa. Some quando o núcleo reinicia. |
| **Aprovar sempre** | A combinação exata de agente + ação + projeto, com prazo opcional (por exemplo, até o fim de hoje). Fica guardada em `aprovacoes.json`. |
| **Recusar** | Nada é feito, e a recusa fica registrada na Atividade. |

"Sempre" nunca se estende: outra ação, outro agente, outro projeto (até uma subpasta) ou outra ferramenta pedem aprovação de novo. O que foi aprovado para sempre aparece em **Ajustes › Atividade › Aprovações guardadas**, cada item com **Revogar**.

Toda resposta (`aprovou`, `recusou`) e também `sem resposta` vira uma linha na Atividade (`/v1/activity`), com o nome da ação e o escopo. O conteúdo do comando nunca é guardado.

## Como a ação é reconhecida

Pelo **nome**, nunca pelo conteúdo:

- **Ferramentas**: o nome da ferramenta, dividido em palavras (`mcp__gmail__send_email` → `send` → enviar; `createPayment` → `payment` → pagar).
- **Comandos de terminal** (`Bash` e, no Windows, `PowerShell`): o nome do programa e, para alguns programas, os subcomandos que fazem parte do nome (`git push`, `gh pr create`, `docker image rm`, `aws s3 rm`). A linha é dividida nos comandos dela (`&&`, `||`, `;`, `|`, `$( )`), e cada um é olhado à parte: `cd x && git push` pergunta sobre `git push`. `sudo`, `env`, `xargs` e variáveis no começo (`FOO=1 rm`) são pulados.
- Argumentos, caminhos, mensagens de commit, endereços e textos ficam de fora. `git commit -m "push depois"` não é push; `cat rm.txt` não apaga nada.

As palavras de cada categoria ficam em `core/src/approvals.rs` (`VERBS`, `COMMANDS`):

| Categoria | Exemplos de nome reconhecido |
|---|---|
| pagar | pay, payment, charge, checkout, purchase, buy, transfer, refund |
| apagar | delete, remove, rm, rmdir, del, erase, destroy, drop, purge, trash, wipe, unlink, shred, clean |
| enviar | send, sendmail, reply, forward, upload, scp, sftp |
| compartilhar | share, invite, grant, `gh gist create` |
| publicar | publish, post, tweet, deploy, release, comment, `gh pr create`, `gh pr merge`, `gh issue create` |
| push | push |

## Como funciona por dentro

Os agentes rodam o Claude Code em modo `-p` com uma lista de ferramentas liberadas. A Oficina liga duas coisas a cada execução:

1. `--permission-prompt-tool`, apontando para um MCP que o próprio núcleo serve (`POST /mcp/{senha}`). O Claude Code só chama essa ferramenta quando uma ação **não** está liberada. Ler, editar e os comandos da lista nunca passam por ela, então nada muda no custo das ferramentas normais. A senha vale só enquanto aquela execução roda e diz ao núcleo de quem é o pedido.
2. Regras `ask` (`--settings`) para os comandos sensíveis conhecidos (`git push`, `rm`, `gh pr create`…). Elas fazem a pergunta acontecer mesmo que a lista da Oficina ou os seus ajustes do Claude Code liberem o comando.

Além disso, qualquer regra sensível em `allowed_tools` (`config.json`) sai da lista antes de rodar. O que chega à ferramenta de aprovação e **não** é sensível continua negado, como era antes: um nome não reconhecido nunca vira permissão.

A consulta ao que já foi aprovado é uma busca numa tabela em memória (O(1)). O arquivo `aprovacoes.json` só é escrito quando você aprova para sempre ou revoga.

## API

- A presença do agente (`GET /v1/agents`, evento `agent`) e a tarefa (evento `task`) trazem `approval: { id, action, category, tool, agent, agent_id, project, scopes }` enquanto a pergunta está aberta. `scopes` é `["once", "conversation", "always"]` (sem `conversation` quando a tarefa não tem conversa).
- Responder: `POST /v1/approvals/{id}` com `{ "decision": "allow" | "deny", "scope": "once" | "conversation" | "always", "until": <ms, opcional> }`. O prazo é calculado pela tela, no fuso da pessoa.
- Tarefas inteiras que esperam aprovação (executar no computador, criar agente, abrir pedido de melhoria, executar o plano da missão) usam o mesmo caminho, com `id` da tarefa e só `scopes: ["once"]`.
- `GET /v1/approvals` devolve `{ pending, saved }`; `DELETE /v1/approvals/saved/{id}` revoga.
- O caminho antigo continua: `POST /v1/tasks/{id}/approve` aprova a ação aberta uma vez, e `POST /v1/tasks/{id}/cancel` recusa e para a tarefa.

Sem resposta em 30 minutos, a ação é recusada sozinha e a Atividade registra "sem resposta". Se o núcleo reinicia com uma aprovação aberta, a tarefa vira falha.

## O que não é reconhecido, e por quê

Reconhecer pelo nome é previsível e não lê o que você escreveu, mas não enxerga intenção escondida no conteúdo. Por isso a regra de segurança é a lista fechada: o que não está liberado nem foi reconhecido é **negado**, não executado.

- **Comandos genéricos**: `curl -X POST`, `wget`, `python script.py`, `node deploy.js`, `make release`. O que eles fazem está nos argumentos ou no arquivo. Não estão na lista de liberados, então são negados (não perguntam).
- **Shell dentro de shell**: `sh -c "git push"`, `bash -c`, `eval`, scripts `.sh`. A Oficina vê `sh`, não o que vai dentro. Também são negados por não estarem liberados.
- **Opções que mudam o sentido**: `git branch -D`, `find -delete`, `git push` disfarçado por alias do git (`git p`). O nome é `git branch`, `find`, `git p`.
- **Programas com subcomandos fora da tabela** (`gcloud`, `az`): entra só o nome do programa. Se o verbo não estiver no nome do programa, não pede aprovação, e o comando é negado se não estiver liberado.
- **Seus ajustes do Claude Code**: se `~/.claude/settings.json` libera um comando sensível que não está nas regras `ask` da Oficina (por exemplo `kubectl delete`), o Claude Code roda sem chamar a Oficina. As regras `ask` cobrem os comandos da lista `ASK_BASH`.
- **Agentes na nuvem** (`--cloud`) e etapas só de leitura das missões: não passam por aqui. Na nuvem, quem controla as permissões é a sessão remota; nas etapas de leitura, tudo que não é leitura é negado.
- **Falsos positivos**: nomes com a palavra, mas inofensivos (`npm remove`, `cargo clean`, `release_lock`), pedem aprovação. É melhor pedir a mais do que fazer sem avisar.
- **"Nesta conversa"** fica só na memória: reiniciar o núcleo esquece.
