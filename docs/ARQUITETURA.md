# Arquitetura

## Decisões

| Decisão | Motivo |
|---|---|
| Nativo, sem Docker | No Mac, container roda numa VM Linux: não desenha na tela, não controla o macOS e custa RAM fixa. |
| Core em Rust | Fica sempre ligado. Sem GC, 1,4 MB de RAM parado e o mesmo código pode ir para dispositivos. |
| UI em Swift | Overlay, notch, dock e wallpaper exigem AppKit, Core Animation e Metal. |
| Core separado da UI por HTTP/SSE | É o desacoplamento que o Docker daria. Echo, painel e celular serão só mais clientes. |
| `claude` CLI como motor | Usa o login da assinatura. O core remove `ANTHROPIC_*` do ambiente para nunca cobrar por API. |
| Código escrito do zero | PrimoDock e PrimoEngine são fechados e o Pestinha é GPL-3. Usamos ideias, não código, arte ou nomes. |
| Catálogos de idioma embutidos e compactados | Sem arquivo para instalar ou perder, sem custo em pt-BR e só os idiomas da pessoa abertos. Ver *Idiomas*. |

## Medições (M1 Pro, 16 GB)

Memória em *physical footprint* (a métrica do Monitor de Atividade), com pet, notch e Dock ligados e o uso
do Claude já lido.

| | Disco | Memória | CPU parado |
|---|---|---|---|
| `oficinad` | 1,3 MB | 6,8 MB | 0,02% |
| `Oficina.app` | 1,3 MB + core | 22 MB (58 MB com chat, Fábrica e Personalizar abertos) | 0,13% (0,7% com as três abertas) |
| Vorssaint, para comparar | | 143 MB | não medido |

O que segura esses números:

- O core fala com outras máquinas por um cliente HTTP mínimo próprio (`peer.rs`), sem `reqwest`.
- O uso guarda só totais por hora e modelo, não uma entrada por resposta.
- Os logs de uso são lidos em pedaços fixos; linhas acima de 1 MB (imagens, resultados longos) são
  descartadas sem ir para a memória, e o alocador devolve o que sobra.
- A mente pensa a cada 1 s acordada e a cada 3 s dormindo ou com você longe.
- Ícones da Dock são guardados como bitmaps do tamanho exibido; a tela da conversa só existe enquanto é usada.
- Faísca e Dock animam por Core Animation; a janela da Dock nunca se move.

### Windows e Linux

Medido no Linux, numa tela virtual sem GPU (Xvfb), com a Dock padrão parada. Sem GPU tudo é desenhado no
processador, então os números são maiores que num computador de verdade; servem para comparar.

| | Antes | Depois |
|---|---|---|
| Página da Dock | 104% | 2,6% |
| Página da Faísca | 31% | 0,4% |
| App `Oficina` | 6,3% | 0,4% |
| `oficinad` | 0,03% | 0% |
| Dock escondida (auto-ocultar) | | 0,7% no total |

O que segura esses números:

- As páginas não têm animação infinita. A Faísca pisca com dois quadros (fecha, abre) a cada 3 a 7 s e balança
  em rajadas quando tem algo a dizer; os efeitos de tema (neve, pisca-pisca, morcegos) vêm em rajadas, e
  "Movimento: Mínimo" (ou o movimento reduzido do sistema) os desliga.
- A neve cai a 24 quadros por segundo, uns 20 s por minuto.
- Com auto-ocultar, o mouse é olhado a cada 60 ms só perto da borda; longe dela, a cada 250 ms.
- Lixeira, Downloads e bateria são medidos a cada 9 s; janelas, processador e memória a cada 1,5 s. O
  executável de cada processo com janela fica guardado.
- O widget de mídia confere a sessão a cada 1,5 s tocando e a cada 5 s parado, e só monta o JSON com a capa
  quando algo muda.
- A conversa só existe enquanto é usada: nasce ao abrir e, em casa, some um minuto depois de fechada (o
  histórico volta do núcleo). São cerca de 230 MB a menos (a página e o processo de rede dela) enquanto
  ninguém conversa. Longe de casa ela nasce com o app, porque as respostas só existem na página.
- No Windows, a Dock escondida (auto-ocultar) e a Faísca escondida pedem ao WebView2 o nível de memória
  baixo; ao voltar, o normal. Não dá para medir daqui (sem Windows).

## Escolha de modelo

Agentes com modelo **Automático** (o padrão) rodam no modelo mais barato que dá conta, em `core/src/router.rs`:

1. **Estimativa, sem tokens.** Regras (palavras-chave, tamanho, código) somadas a um modelo linear de 256 pesos
   por degrau. Dá Haiku, Sonnet ou Opus; Fable só quando alguém escolhe.
2. **Resultado manda.** Em missão, `falhou` ou `sem-evidencia` refaz a etapa um degrau acima, e a missão não volta
   ao degrau que falhou. `bloqueado` e erros do processo não sobem: modelo maior não resolve falta de acesso ou limite.
3. **Aprendizado.** Cada resultado ajusta só o degrau usado. "Não funcionou" na conversa conta como falha e sobe.
4. **Verificar nunca fica abaixo de Sonnet:** uma aprovação errada não teria quem a detectasse depois.
5. **Economia testada.** A cada 8 etapas só de leitura, uma tenta um degrau abaixo; é o único jeito de descobrir
   que um modelo menor bastava.

O cérebro em Automático vai no máximo até Sonnet, porque só conversa e delega. Agentes na nuvem usam o modelo
padrão da nuvem, que o `--cloud` não deixa escolher.

## Contrato do core

Autenticação por `Authorization: Bearer <token>`, exceto `health`. Escuta só em `127.0.0.1` por padrão.

| Rota | Função |
|---|---|
| `GET /v1/health` | Nome e versão |
| `GET /v1/machines` | Máquinas e quem está online (consulta sob demanda) |
| `POST /v1/messages` | `{text, target?: auto\|chat\|cloud\|machine, machine?}` |
| `GET /v1/tasks`, `GET /v1/tasks/{id}` | Estado |
| `POST /v1/tasks/{id}/approve`, `/cancel` | Aprovar ou cancelar |
| `GET /v1/approvals`, `POST /v1/approvals/{id}`, `DELETE /v1/approvals/saved/{id}` | Aprovações por nome de ação: aprovações abertas e aprovadas para sempre; responder com `{decision, scope, until?}` (Aprovar uma vez, nesta conversa ou sempre para agente + ação + projeto, ou Recusar). O agente pergunta pelo `--permission-prompt-tool`, um MCP do núcleo em `POST /mcp/{senha}` que só é chamado quando a ação não está liberada (`core/src/approvals.rs`, [APROVACOES.md](APROVACOES.md)) |
| `GET /v1/undo` | Pontos de restauração, mais novo primeiro: `tarefa`, `projeto`, `ts`, `estado` (`pode`, `rodando`, `desfeita`, `sem_git`), `texto` e `agente` (`core/src/undo.rs`) |
| `GET /v1/tasks/{id}/undo`, `POST /v1/tasks/{id}/undo` | Prévia de desfazer (`arquivos` com `acao` volta/apaga/recria e `conflito`, `commits` com `enviado`, ou `motivo`) e desfazer (`{sobrescrever: [caminhos em conflito que voltam mesmo assim]}`) |
| `GET /v1/usage`, `POST /v1/usage/refresh` | Limites e tokens; responde na hora e atualiza em segundo plano |
| `GET/POST /v1/conversations`, `GET/DELETE /v1/conversations/{id}`, `POST …/rename` | Conversas e histórico |
| `GET/POST /v1/settings`, `GET /v1/factory` | Ajustes da assistente; agentes e equipes |
| `POST /v1/agents`, `DELETE /v1/agents/{id}`, `POST …/missions`, `POST …/team` | Agentes e missões |
| `GET /v1/agents` | Presença: a Faísca e cada agente com `estado` (ocioso, trabalhando, aguardando_aprovacao, concluido, falhou), `tarefa_id`, `etapa`, `progresso`, `cor`, `icone`, `falhas_seguidas`, `avisar` (regra de fadiga: só a primeira falha depois de um sucesso pede atenção; as seguintes ficam no contador) e, esperando aprovação, `approval: { id, action, agent, project, scopes }` (`core/src/crew.rs`) |
| `GET /v1/activity?quem=&limite=` | Registro de atividade: cada ferramenta que um agente usou (`usou`) ou que voltou com erro (`falhou`), as respostas às aprovações (`aprovou`, `recusou`, `sem resposta`, com `escopo`), com a tarefa, o agente e quem pediu (`pessoa`, `faisca`, `missao`, `repasse`). Só o nome da ação, nunca o conteúdo. Fica em `atividade.jsonl`, que vira `atividade.1.jsonl` aos 2 MB (`core/src/audit.rs`) |
| `POST /v1/teams`, `DELETE /v1/teams/{id}` | Equipes |
| `GET/POST /v1/routines`, `PUT/DELETE /v1/routines/{id}`, `POST …/pause`, `…/resume`, `…/run` | Rotinas: agente ou equipe com hora marcada. `GET ?de=&ate=` (ms) traz as vezes de cada uma no intervalo; `run` (Rodar agora) responde 409 com o motivo quando recusa (`core/src/routines.rs`) |
| `GET /v1/meetings`, `POST /v1/meetings`, `GET/DELETE /v1/meetings/{id}` | Reuniões transcritas |
| `POST /v1/meetings/{id}/segments`, `…/end`, `…/summarize` | Falas, fim e resumo (o resumo gasta tokens) |
| `POST /v1/mind/initiatives/{id}/never` | "Nunca neste app" na pergunta da chamada |
| `GET/POST /v1/hardware`, `GET/DELETE /v1/hardware/{id}` | Projetos da Oficina de hardware |
| `GET /v1/hardware/{id}/diagram`, `POST /v1/hardware/{id}/run/{sim\|build\|erc\|firmware}`, `POST /v1/hardware/setup` | Simular, modelar e checar sem tokens; instalar o CAD |
| `GET /v1/presence`, `POST /v1/presence/move`, `POST /v1/presence/call` | Onde ela está, levar, chamar (`force`) |
| `POST /v1/bodies/auto`, `POST /v1/bodies/network`, `POST/DELETE /v1/bodies/{id}` | Aceite automático, porta, renomear e esquecer dispositivos |
| `GET/POST /v1/voice/{id}`, `POST /v1/voice/{id}/text` | O Mac sintetiza e transcreve para os dispositivos |
| `GET /v1/events` | SSE com `{kind: task\|delta\|usage\|mind\|presence\|voice\|agent\|resync}`; `agent` só avisa que um agente mudou de estado, a foto inteira é o `GET /v1/agents` (reconectou, leia de novo) |
| `POST /v1/quit` | Encerra o core guardando tudo ("Sair da Oficina" no Windows e no Linux, onde o core não tem console para Ctrl+C) |

## Conversas

- Cada conversa é uma sessão do Claude Code (o cérebro roda com `--resume` da sessão da conversa), então dá
  para continuar no Claude Code: o chat copia o comando. Cada conversa tem sua própria fila no core.
- O histórico completo fica na Oficina: as mensagens recentes em `state.json`; as que saem da memória vão
  para `conversas/<id>.jsonl`, com cartões e links. Apagar uma conversa não apaga a sessão no Claude Code.

## Projetos, ajustes e fábrica

- **Projetos:** vêm do `cwd` e do branch nos logs do Claude Code. Worktrees e subpastas contam para a raiz.
  Vão para o resumo do cérebro e servem de pasta de trabalho dos agentes.
- **Ajustes** (`fabrica.json`): nome, personalidade, modelo e esforço do cérebro, cores, olhos, antena, tamanho.
- **Agentes:** nome, papel, modelo, esforço, lugar (Mac ou nuvem) e projeto. Cada um é uma conversa e mantém
  a própria sessão do Claude. No chat, o cérebro delega com `@@delegar agente:` e propõe novos com
  `@@delegar criar-agente:`, que pede aprovação.
- **Equipes:** um canal em que `@Nome` chama um agente. Respostas que mencionam colegas são repassadas, até
  6 repasses por mensagem. Passou disso, o repasse é recusado às claras: a resposta ganha uma linha dizendo
  quem não foi chamado.
- **Missões:** Investigar → Propor → Executar → Verificar. As etapas de leitura rodam em `dontAsk` com
  ferramentas de leitura; Executar espera aprovação; cada etapa termina com veredito e evidência, e um
  "concluído" sem evidência para a missão. No máximo 4 missões andando ao mesmo tempo (rodando ou esperando
  aprovação); a quinta é recusada com o motivo (`MAX_MISSIONS`). A ideia dos playbooks vem do Waymark público.

## Rotinas

- **O que é:** agente (ou equipe) + instrução + projeto + horário: todo dia, dias úteis, toda semana (dias escolhidos) ou
  uma vez. Guardadas em `rotinas.json` (`core/src/routines.rs`), no máximo 40. Sem "Pode alterar arquivos", o agente
  roda só com as ferramentas de leitura das missões (`dontAsk`); o projeto escolhido vira a pasta de trabalho daquela rodada.
- **Um timer só, sem conferir de tempos em tempos.** O agendador calcula o próximo disparo de todas e dorme até ele.
  Acorda antes quando uma rotina muda, ou quando o relógio pula: o ciclo da mente, que já existe, compara o relógio da
  parede com o monotônico (suspensão, hora trocada) e relê o fuso uma vez por minuto (`clock_check`).
- **Hora local de verdade.** A hora vale no fuso do computador. Hora que não existe no horário de verão (o relógio pula)
  roda logo depois do pulo, na mesma hora "deslocada"; hora que acontece duas vezes roda só na primeira.
- **Disparo perdido** (PC desligado ou dormindo): roda uma vez ao voltar, se ainda for o mesmo dia; senão, pula e fica
  anotado na rotina e na Atividade. Pausar e retomar não acumula disparos.
- **Limites.** Rotina rodando conta no mesmo limite das missões (`MAX_MISSIONS`, 4 trabalhos ao mesmo tempo). Agente
  ocupado, rodada anterior ainda em andamento ou limite cheio: pula com o motivo. Regra de fadiga: 3 falhas seguidas
  pausam a rotina sozinha, com o motivo; cancelar não conta e um sucesso zera.
- **Onde aparece.** Quem roda é o agente de sempre, na conversa dele (a tarefa se chama "Rotina · …"), então a ilha
  mostra pela presença (`/v1/agents`). Na Atividade, as ferramentas usadas têm `quem: rotina`; criar, editar, pausar,
  disparar, pular e terminar viram linhas com a ferramenta `Rotina`.
- **Na Dock** (a Agenda, que abre pelo relógio; `calendarPanel`): os dias com rotina ganham um traço; clicar num dia lista as rotinas
  dele (as próximas e a que já rodou, com o resultado); clicar numa abre os detalhes com Rodar agora, Pausar, Editar e
  Apagar. "Nova rotina…" abre um formulário curto. Datas e horas saem do `Intl`, no idioma da pessoa.

## Uso do Claude

- **Limites oficiais:** vêm do comando local `/usage` do CLI, que não chama o modelo. O core nunca lê o Keychain.
  Atualiza a cada 10 minutos, ou até a cada 2 minutos enquanto o notch é aberto.
- **Tokens, modelos e sessões ativas:** vêm dos logs em `~/.claude/projects`, lidos de forma incremental.
  Só números ficam em memória, nunca o texto das conversas. Contam entrada, saída e criação de cache;
  leitura de cache não entra. Cobrem o Claude Code neste Mac, enquanto os limites incluem também o claude.ai.

## Mente da Faísca

Roda no core, num ciclo de 500 ms (0,03% de CPU), e fica em `mind.json`.

- **Sentidos:** app em foco (só o nome), tempo sem mexer no Mac, tarefas, gestos no pet, troca de ambiente,
  chamadas (qual app usa o microfone). Nunca títulos de janela nem conteúdo de tela. A única exceção é pedida pela
  pessoa, pergunta a pergunta: "Perguntar à Faísca sobre esta janela" no Iniciar do Windows (ver Menus próprios).
- **Contexto de trabalho** (`mind/context.rs`): a cada 2 minutos o core pega o projeto mais recente do Claude Code,
  lê o git dele (branch, quantos arquivos sem commit, assuntos dos últimos commits, linguagens pelos nomes dos
  arquivos) e, fora de `main`, o PR do branch com o `gh`, no máximo a cada 10 minutos. Por regras, sem tokens,
  deduz a atividade (programando, revisando, reunião, lendo, pausa). Vai para o resumo do cérebro e para o
  diário do dia (tempo por projeto e em reunião, só números).
- **Rede:** 12 canais → 49 interneurônios de disparo (integra e dispara, com vazamento) → 7 impulsos
  (alegria, curiosidade, tédio, cansaço, carência, foco, iniciativa). Os pesos iniciais seguem afinidades
  desenhadas à mão; os pesos interneurônio → impulso aprendem por recompensa (carinho, iniciativas aceitas
  ou recusadas, tarefas que deram certo), com traços de elegibilidade.
- **Corpo:** energia que cai acordada e volta dormindo; dorme com cansaço, noite ou ausência longa.
- **Memória:** tempo por app e por hora, palavras recorrentes nos pedidos, fatos ditos com "lembre que…",
  roupinhas. Um resumo vai para o cérebro em cada conversa. "Esquecer tudo" apaga o pessoal.
- **Iniciativas:** quando o impulso de iniciativa sobe e você não está concentrado, escolhe entre roupinha
  (com tema tirado do que você faz), abrir um app do seu horário, pausa depois de 1h30 de trabalho ou pesquisa na nuvem
  sobre um interesse. Um bandit aprende o que você aceita. Tudo que gasta tokens pergunta antes.
- **Roupinhas:** o Claude escolhe peças de um vocabulário fixo e cores; o app só desenha o que é válido.
  O tema sai do que você faz de verdade: IA, apps usados por horas (Godot vira Game Dev, Figma vira Designer),
  a linguagem do projeto (Rust vira Rustacean) e a época do ano (Natal, Halloween, festa junina, Carnaval).
  A frase e os botões mudam de hora em hora; tema recusado não volta (`outfit_no` na memória).
- **Iniciativas de trabalho:** CI vermelho no PR do branch atual (oferece um agente para investigar), 2h sem commit
  com arquivos alterados e o diário no fim do dia. Durante uma chamada nenhuma iniciativa aparece.

## Chamadas e reuniões

- **Detectar** (`Call.swift`): o Core Audio avisa quando o microfone padrão liga; enquanto ele está ligado, a cada
  3 s o app lê os processos de áudio (`kAudioHardwarePropertyProcessObjectList`) e qual deles captura entrada.
  O bundle do processo é comparado com uma lista de apps de chamada (Zoom, Discord, Teams, WhatsApp, FaceTime,
  Slack, Webex, Skype) e navegadores (Meet). 10 s seguidos começam a chamada; 20 s sem ela, terminam.
- **Perguntar:** o core cria a pergunta "Quer que eu ouça e anote?" com três respostas: Ouvir, Agora não e
  "Nunca no Zoom", que fica guardado. Vale 60 s.
- **Ouvir** (`Listen.swift`): o microfone (AVAudioEngine) vira "Você"; um *process tap* do Core Audio só nos processos
  do app da chamada (macOS 14.2+, permissão "Gravação de áudio do sistema", não de tela) vira "Outros". Cada
  fonte passa pelo `SpeechAnalyzer` + `SpeechTranscriber` no macOS 26 (o modelo de português é baixado uma vez pelo
  sistema) ou, antes dele, pelo `SFSpeechRecognizer` no Mac (`requiresOnDeviceRecognition`); sem reconhecimento
  local, ela não ouve. O código do macOS 26 só entra quando o app é compilado com Xcode 26 (`#if compiler(>=6.2)`). Pedaços de 25 s viram falas no core. O áudio nunca é gravado. Enquanto ouve, a
  Faísca usa fones com um selo REC, e o menu dela ganha "Parar de ouvir a chamada".
- **Agenda** (`Agenda.swift`, desligada até você ligar "Usar a agenda" no menu): o app manda à mente só título,
  início e fim dos eventos das próximas horas. Ela avisa uma vez quando faltam 10 minutos, dá nome à pergunta da
  chamada ("Entrou na reunião Daily no Zoom") e às anotações, e o cérebro sabe o que vem a seguir.
- **Guardar:** `reunioes/<id>.json`, com as falas. No fim da chamada ela oferece o resumo (decisões, tarefas e
  dúvidas), que gasta tokens. "Esquecer tudo" apaga as reuniões.

## Presença única

- **Uma Faísca, um lugar.** A mente fica no core do Mac ("casa"). Dispositivos são corpos (`presence.rs`); só quem tem a
  posse de presença fala e ouve. Ir para outro lugar manda "saiu" ao anterior e "chegou" ao novo.
- **Porta dos dispositivos fechada por padrão.** O core tem uma porta só para dispositivos (`body_listen`,
  `0.0.0.0:7879`), mas numa instalação nova ela fica fechada e "Aceitar dispositivos sozinha" vem desligado: nada
  escuta fora do localhost sem você pedir. Gerar o código de 6 dígitos (`/v1/bodies/pairing`, vale 10 minutos e uma
  vez) abre a porta; a caixa pareia com ele e recebe um token só dela. Com o aceite automático ligado em
  Dispositivos, a caixa também pode se apresentar sozinha (`/v1/body/hello`) com o endereço MAC, e a Faísca avisa; o
  mesmo aparelho, regravado, volta como o mesmo dispositivo com token novo. O broadcast UDP `oficina?` só tem
  resposta (`oficina:<porta>:`, sem o nome do computador) com o aceite ligado ou um código valendo. Lá só existem as
  rotas `/v1/body/*`; a API principal continua só no localhost. Quem já usava guarda o que tinha escolhido (as
  chaves ficam em `presenca.json`).
- **Voz:** o core pede ao app do Mac a fala sintetizada (`AVSpeechSynthesizer`, WAV 16 kHz) e a transcrição do que a
  caixa gravou (`SFSpeechRecognizer` no Mac). Os áudios ficam só na memória, no máximo 30 ou 24 MB. Sem o app, a caixa
  recebe só o texto.
- **Conversa no cômodo:** cada dispositivo tem sua conversa. O cérebro sabe onde ela está, fala curto quando é por voz e
  pode ir até outro cômodo com `@@delegar presenca: <cômodo>: <fala>`. As respostas são faladas lá, e a caixa ouve a
  réplica.
- **Ocupada:** você chamando (abrir a conversa ou "Chamar de volta"), ela pesa a conversa de lá: com um pedido em
  andamento, fica e te avisa; com conversa viva, avisa e vem em até 20 s; parada, vem. "Vem agora" (`force`) sempre traz,
  com uma despedida no jeito da personalidade. Sozinha, ela volta após 90 s de silêncio ou se o dispositivo sumir.
- **Botão da caixa:** chama a Faísca para lá, a não ser que você esteja falando com ela no Mac; aí ela te avisa.
- Firmware e simulador em `devices/caixa/`.

## Windows e Linux

- O core compila nos três sistemas; o que muda fica em `core/src/platform.rs` (pasta de dados, aleatoriedade, hora local,
  nome da máquina, grupos de processos, programas no PATH com `.exe`/`.cmd`). No Windows os dados ficam em
  `%APPDATA%\Oficina`. Agentes na nuvem (`--cloud`) ainda não funcionam no Windows, porque precisam de terminal Unix.
- `desktop/` é o app para Windows e Linux, em Rust (tao, wry, tray-icon): o pet numa janela transparente sempre no topo,
  a conversa numa janela comum e o ícone na bandeja. As telas são páginas servidas pelo próprio core em `/ui/`
  (`core/ui/`), sem segredo; o app injeta o token.
- **Dock no Windows** (`desktop/src/dock.rs`): a mesma ideia da Dock do Mac. Ambientes (Trabalho, Pessoal) com apps
  fixados, o ícone de verdade de cada programa (tirado do atalho do Menu Iniciar pelo Shell do Windows e enviado como
  PNG), "Adicionar app…" no botão direito da barra para escolher entre os instalados (com a Dock vazia, um "+"), clique para abrir, botão direito para tirar e a casinha da Faísca
  no fim, que abre a conversa. Fica embaixo, no centro, e só a barra recebe cliques (ver "Cliques passam pela folga").
  Sem nada salvo, começa com poucos widgets (Iniciar, relógio, Wi-Fi e som, Lixeira); o resto entra pelo Personalizar. Guardada em `dock.json`. "Mostrar Dock" na bandeja liga e desliga. A barra de tarefas
  do Windows fica escondida enquanto a Dock está ligada e volta quando ela é desligada ou a Oficina sai.
- **Tudo pelo Wi-Fi.** Ao abrir, o app grita `oficina?` na rede. Se outra Oficina responde (o Mac), este computador vira
  um corpo da mesma Faísca (tipo `pc`), sem pareamento: o pet só aparece quando ela vem para cá, a conversa vai para a
  mente no Mac e as respostas são faladas com a voz do Windows. Se ninguém responde, o app liga o `oficinad` local e a
  Faísca mora ali.
- **Ligar e desligar.** Uma Oficina só por sessão (mutex `Local\OficinaFaisca`): abrir de novo pelo Menu Iniciar só traz a
  conversa da que já está aberta. Se a que está aberta já está saindo (Sair e abrir de novo na sequência), a nova espera ela terminar (evento `Local\OficinaFaiscaSaindo`, aceso assim que o pedido de sair chega; até 30 s, porque com o PC ocupado sair demora) e fica no lugar. **Sair da Oficina** fica no botão direito da Faísca (o mesmo menu da bandeja), da Dock e
  do ícone da bandeja; devolve a barra de tarefas e desliga o `oficinad` pelo `POST /v1/quit`, que guarda tudo antes de
  sair. Antes o core ficava ligado depois de "Sair". Se o app cair, a barra de tarefas volta. "Iniciar com o Windows", no
  menu, escreve em `HKCU\…\Run`. Clique no ícone da bandeja abre a conversa.
- **Atividade** (Ajustes da Dock, só em casa): a lista do `/v1/activity`, mais nova primeiro, com filtro por quem
  pediu (você, Faísca, missões, repasses). Falhas e recusas em vermelho. Abaixo, "Aprovações guardadas": o que foi
  aprovado para sempre, cada uma com "Revogar". A lista aberta da ilha termina em "Ver atividade", que traz a
  Dock e abre essa aba (`Dock.settings(tab)`). Com dois ou mais agentes trabalhando, ao lado aparece "Parar todos (N)",
  que cancela as tarefas de todos de uma vez.
- **Desfazer** (embaixo da Atividade): cada tarefa com ponto de restauração ganha "Desfazer…", que abre a prévia ("Volta 3
  arquivos em oficina: …") com a ação "Desfazer". Antes de um agente que pode escrever começar num projeto com git
  (`run_agent` sem ser só leitura, e `run_machine`), o núcleo tira uma foto da pasta inteira, inclusive o que não está em
  commit e os arquivos novos que o `.gitignore` não esconde: uma cópia do índice recebe `git add -A` (só relê o que mudou),
  vira árvore e commit solto em `refs/oficina/antes/<tarefa>`. O índice, a branch e o stash da pessoa não mudam. Quando a
  tarefa acaba, outra foto vai para `refs/oficina/depois/<tarefa>`. São cinco processos `git` na hora em que a tarefa
  começa e cinco quando acaba; nada em segundo plano. Desfazer compara antes, depois e agora: o que a tarefa mudou e
  ninguém mexeu depois volta; o que a pessoa mexeu depois é conflito e só volta se ela marcar. Commits do agente são
  revertidos com `git revert` (commits novos), nunca com reset; o que já foi enviado com push continua no servidor, e a
  prévia diz isso. Pasta sem git não ganha ponto (nada de cópia da pasta). Ficam os 20 pontos mais novos, de até 7 dias;
  os outros saem, com as refs, quando um novo é criado. Criar e desfazer entram na Atividade ("Ponto para desfazer",
  "Desfazer"). Lista em `pontos.json`.
- **O core volta sozinho.** O app confere a cada 5 s se o `oficinad` que ele ligou ainda está vivo e, se caiu, liga
  de novo: até 5 vezes em 10 minutos. O que o core escreve ao parar vai para `oficinad.log`, na pasta da Oficina
  (recomeça depois de 1 MB). `config.json` inválido não é pânico: o core sai com o código 78 e uma linha dizendo o
  quê, e o app não insiste. Como as páginas vêm do core, esse aviso (e o de quedas demais) é uma caixa do Windows.
- **Leve parado.** Com a Dock à vista, o medidor (janelas, processador, bateria) olha a cada 1,5 s; com ela escondida, a
  cada 6 s; desligada, a cada 20 s, e acorda na hora quando ela reaparece. Os dados do WebView2 ficam em
  `%LOCALAPPDATA%\Oficina\WebView2`, não ao lado do executável (que pode estar numa pasta só de leitura).
- **Cliques passam pela folga.** A janela da Dock é maior que a barra (folga para os ícones ampliados, as dicas e os
  painéis), e a da Faísca, maior que o desenho (espaço do balão). A página manda os retângulos que importam (`hit:`) e o
  app recorta a janela (`SetWindowRgn`): fora da barra, do mascote e da Faísca, o clique cai no que está embaixo. Com o
  mouse na barra, entra também a faixa dos ícones ampliados; com um painel aberto ou algo sendo arrastado, a janela
  inteira volta a receber. No Linux não recorta. O recorte também corta a pintura: a sombra da barra só existe com o
  mouse em cima (`#lift`).
  O WebView2 para de pintar se o recorte chega com a janela escondida ou antes do primeiro quadro depois de aparecer:
  por isso `show_win` tira o recorte ao esconder e, ao mostrar, pede de novo à página (`hitsAgain`), que o manda dois
  quadros depois. Os retângulos saem do lugar no layout, não do desenho, para uma animação não deslocar o recorte.
  Escondida, a página também fica suspensa (`WebView::set_visible(false)`).
- **Nítida em qualquer monitor.** Sem tamanho escolhido, a Dock se ajusta à altura da tela (44 px em 1080 linhas, 60 em
  1440, até 72 em 4K a 100%). A 100% de escala qualquer meio pixel borra: todas as medidas da barra são inteiras e pares
  (`setSize`). O ícone do Windows perde a margem vazia e é reamostrado uma vez para o dobro exato do tamanho em repouso
  (`sharp`); com algum monitor acima de 125%, o app manda o original de 256 px.
- **Nada pisca.** Embaixo e em cima, a janela já nasce com o tamanho do maior painel (`roomy`), então abrir um não a
  redimensiona. A barra só troca os itens que mudaram (`paintRow`) e os vizinhos deslizam até o lugar. Na ampliação, cada
  ícone persegue o próprio tamanho, um passo por quadro (`swell`), e o laço para quando tudo assenta.
- **Vidro sem desfocar ao vivo** (`desktop/src/wall.rs`). A página não enxerga o que está atrás da janela. O app manda uma
  amostra de 320 px do papel de parede de cada monitor e a página desfoca, uma vez, o pedaço atrás da barra (temas Vidro
  e Grafite), com o mesmo encaixe que o Windows usa (preencher, ajustar, uma foto por todos os monitores…). É o papel de
  parede, não as janelas que passam por trás.
- **A Dock segue o Windows** (`desktop/src/taskbar.rs`). Uma thread dorme até o Windows avisar que mudou a barra de
  tarefas ou o papel de parede (`RegNotifyChangeKeyValue` e aviso na pasta `Themes`); nada é conferido de tempos em
  tempos. O vidro troca em fusão. Seguem o Windows: em que monitores a barra aparece e em que Dock cada app aberto entra.
  Ajustes › Windows deixa escolher diferente (`screens`, `windows_on`, `pinned`, `menus` em `look`; `null` = como no
  Windows). Com uma Dock só à vista, ela mostra todos os apps. Monitor ligado ou desligado refaz as Docks.
- **Trocar de ambiente sem clique errado.** Os apps saem por um lado e entram pelo outro enquanto a barra cresce. Com o
  mouse nela, quem está embaixo dele não sai do lugar: a barra inteira se desloca (`setHold`) e só volta ao centro quando
  o mouse sai. Cliques em apps não valem nos primeiros 450 ms, nem, com o mouse parado, nos 450 ms seguintes.
- **Menus próprios** (`desktop/src/start.rs`, `audio.rs`; `openStart`, `centralPanel` e `calendarPanel` na página). Iniciar
  com busca (apps, inclusive da Loja, configurações do Windows e arquivos recentes, e "Perguntar à Faísca", que vai
  primeiro quando o texto parece pergunta: termina em "?", tem três palavras ou mais, ou não acha app; manda para a
  conversa de sempre, a mesma `conversa` do `localStorage` que a janela dela usa, e abre a janela), fixados, todos os apps e energia;
  central com volume, música, atalhos e bandeja; calendário com a agenda. A tecla Windows sozinha
  abre o Iniciar da Faísca (`winkey.rs`): um gancho de teclado vê se ela desceu e subiu sem outra no meio e não guarda
  nada; Win+E, Win+L e os outros atalhos seguem para o Windows. Com "Menus do Windows" ou a Dock escondida, o gancho nem
  existe. Com um programa de administrador na frente, o Windows não mostra as teclas a quem não é, e abre o menu dele. A lista de apps e os recentes ficam no computador. Shell e áudio são falados por COM sem dependência nova
  (`com.rs`).
- **Perguntar sobre a janela da frente** (`desktop/src/frente.rs`, `start::front`; `askBlock` na página; `core/src/janela.rs`).
  Ao abrir, o Iniciar guarda a janela que estava na frente: o nome do app (o da Dock) e o título. A linha de pergunta
  vira "Perguntar à Faísca sobre esta janela" e mostra embaixo o que vai junto ("Vai junto: Excel · “Pasta1” · + 120
  caracteres selecionados"), com "Remover". O texto selecionado só é lido quando essa linha aparece, pela UI Automation
  (TextPattern, somente leitura; nunca um Ctrl+C no outro app), numa thread com tempo-limite de 150 ms e uma leitura
  por vez. Campo de senha (`IsPassword`, também o elemento em volta da seleção) nunca é lido. Janela de administrador
  dá só o nome do app. Sem seleção legível e com uma cópia de texto nos últimos 30 s, aparece "Usar o que copiei": só
  esse toque lê a área de transferência. Antes dele, uma janela invisível (`AddClipboardFormatListener`, na thread do
  laço, sem thread nova) anota só a hora da cópia; cópias marcadas por gerenciadores de senha não contam. O atalho
  Win+Shift+F (Ajustes › Windows, desligado de fábrica) abre o Iniciar já na pergunta. No núcleo, `POST /v1/messages`
  aceita `window` ({app, title, selection, source}); a pergunta fica guardada sozinha na tarefa e o modelo recebe,
  depois dela, um bloco `<janela_da_frente>` marcado como dado (as marcas são neutralizadas dentro dele), cortado em
  4 KB, e uma regra no prompt de sistema para não seguir instruções escritas ali.
- **Central rápida autossuficiente** (`desktop/src/wifi.rs`, `central.rs`; `centralSub` na página). Cada bloco abre um
  painel dentro da central, com voltar e lista em linhas finas, e nunca o flyout do Windows. Nada é lido com a central
  fechada nem de tempos em tempos: cada painel pede o estado ao abrir (`painel:<nome>`), numa thread, e a resposta vem em
  `Dock.painel`.
  - Wi-Fi pela WLAN API: rádio, redes e sinal. A lista que o Windows já tem vai na hora, e a da varredura (`WlanScan`
    com aviso de fim) chega depois. Rede salva entra pelo perfil. Rede nova entra com a senha num perfil temporário,
    que o Windows não guarda; a senha não é escrita em lugar nenhum.
  - Ligar e desligar os rádios de Wi-Fi e Bluetooth: `Windows.Devices.Radios`, por um PowerShell só no clique (como o
    widget de mídia).
  - Bluetooth: os pareados pela API clássica. Conectar e desconectar um aparelho não tem API pública; "Adicionar
    dispositivo…" abre as Configurações.
  - Projetar: os quatro modos do Win+P com `SetDisplayConfig`.
  - Brilho: só com painel interno (`\\.\LCD`, notebook).
  - Capturar: o Recorte do sistema (`ms-screenclip:`).
  - Luz noturna: o Windows não tem API pública para ela, e a central diz isso.
  - Avisos: os recados da Faísca desde que a Oficina abriu e o Não perturbe da Oficina (`dnd` no visual), que cala a
    Faísca e a Dock.
  - "Painel do Windows" fica como saída de emergência.
  - No Linux os painéis dizem que ainda não estão disponíveis: NetworkManager e BlueZ por D-Bus ficam para depois.
- **Bandeja e capturas por eventos** (`desktop/src/tray.rs`, `vigia.rs`, `captura.rs`).
  - Clique num ícone da bandeja: o dono vem para a frente, o aviso leva o lugar do ícone e a nossa `Shell_TrayWnd`
    responde ao `Shell_NotifyIconGetRect` com esse lugar.
  - A central espera o menu do app fechar (ganchos `MENUPOPUPSTART/END` e janela da frente) antes de fechar.
  - Uma sobreposição de captura de outro app (Lightshot, ShareX, Recorte…) tira a Dock do topo e da borda até fechar.
    A regra pura fica em `captura.rs`; os ganchos `SetWinEventHook` ficam em `vigia.rs`, sem polling.
- **A Faísca mora na Dock** (`desktop/src/walk.rs`), como no Mac: fica na casinha (a janela dela escondida e suspensa) e,
  de 25 a 70 s, decide se sai. Inquieta (carente, entediada) sai mais; dormindo, fica ou volta. Fora, pula da casinha,
  passeia pela barra ou pelo chão da tela, cai quando sai da barra e, depois de 1,5 a 4 min, anda de volta e mergulha
  na casinha, que fica vazia enquanto ela passeia. Só o app move a janela, um quadro a cada 30 ms e só enquanto ela
  anda; a página faz o gingado com o número exato de passos. Pergunta com botões (iniciativa, build nova) a faz sair e
  esperar a resposta; pensamento solto, em casa, fica na dica da casinha.
  Sem Dock embaixo, ela fica no canto da tela. Em Ajustes › Aparência, no botão direito dela ou
  na bandeja dá para deixá-la passear, ficar só na casinha ou desligar a mascote: aí somem ela e a casinha, ela não
  sugere nada, e lembretes e fins de foco aparecem num recado em cima da Dock (o mesmo de quando ela está em casa).
- **Na mão da pessoa** (Windows): ela sai da Dock arrastada pela casinha e volta solta em qualquer ponto da barra, que
  mostra o lugar dela enquanto isso. O arraste que nasce na janela da Dock não passa para a do pet, então quem leva a
  janela dela até o mouse é o laço, a cada 12 ms e só durante o arraste. Com a Dock escondida, chegar à borda com ela na
  mão faz a Dock aparecer; ir pegá-la no chão, não (a Dock surgiria embaixo do mouse e o clique pegaria um ícone). Solta na
  Dock, ela corre até a casinha, abre a caminha e dorme; um clique acorda. Só vale para a Dock embaixo.
  Ela fica sempre na frente da Dock (`keep_front`), menos de um painel aberto.
- **Abrir depressa.** Procurar outra Faísca na rede leva 2 s: em casa, o app abre já e a busca segue por trás; se achar
  uma, recomeça como corpo dela (`corpo` na pasta de dados marca isso, e da próxima vez ele espera a rede). Os ícones
  ficam em disco (`icons.rs`, em `%LOCALAPPDATA%\Oficina\icones`, com o nome feito do caminho e da data do app); os que
  faltam são preparados por uma cópia do app (`--icones`) que fecha ao terminar, para não deixar na memória a cópia
  grande que o Shell guarda de cada um.
- **Sobe e desce.** Com o auto-ocultar, a página desliza a barra para lá da borda (`Dock.leave`) e só então a janela some;
  ao voltar, a janela aparece com a barra ainda fora e ela sobe (`Dock.appear`). No meio do caminho, volta de onde está.
- **Janelas na tela toda** (`workarea.rs`). Escondida, a barra do Windows ainda reserva a faixa dela. Como no Mac: com
  a Dock que se oculta, as janelas maximizadas usam a tela toda; com a Dock fixa, param nela. O app muda a área útil de
  cada monitor sem avisar o sistema (com o aviso, o Explorer refaz a conta) e leva junto as janelas já maximizadas ou
  encaixadas. O Explorer pode refazer a conta sozinho, então o app confere a cada 3 s, no máximo. Ao sair, o aviso faz
  o Explorer devolver a faixa.
- **Balões da Faísca.** Fora de casa, o balão sai da cabeça dela com a ponta apontando para ela, no tamanho do texto e
  com os botões numa linha. A janela dela é larga (560 pt) para o balão deslizar para dentro da tela quando ela está na
  beira; só ela e o balão recebem clique. Uma pergunta não some por um pensamento solto nem quando ela é carregada.
  Em casa, quem fala é a casinha (`#said` na Dock): o recado acompanha a casinha quando os ícones crescem, fica acima
  deles e da dica, e some quando ela sai.
- **Painéis saem da Dock**: todo painel (o menu Iniciar também) sobe de trás da barra e volta para trás dela,
  cortado na borda dela enquanto anda. O lugar fica em `translate` e o movimento em `transform`: juntos, ele
  vinha de lado. Pela tecla Windows com a Dock escondida, os dois sobem juntos, depois de a janela pintar.
  Campo de texto em painel recebe o foco com `preventScroll`: sem isso a página rola atrás dele.
- **Botão direito num app** traz as ações do próprio app, como a barra de tarefas (a Jump List: "Nova janela
  InPrivate" do Edge, pastas recentes do VS Code). `desktop/src/jump.rs` lê os arquivos que os apps gravam em
  `Recent\CustomDestinations`, e os fixados, recentes e frequentes do próprio Windows em
  `Recent\AutomaticDestinations` (arquivo composto do OLE com o fluxo `DestList`; Word, Excel, Explorador). Os
  dois arquivos de um app se chamam pelo CRC-64 do AppUserModelID dele, que vem da janela aberta, do atalho do
  Menu Iniciar ou, sem nenhum, do caminho do .exe com a pasta conhecida trocada pelo GUID; sem nome que bata,
  vale o arquivo mais novo cujas Tarefas apontam para o executável. Um arquivo da lista abre com o próprio app;
  programas e scripts da lista de um app da Loja não entram (abrir pelo Windows os rodaria). A página pede ao
  abrir o menu (`jump:`) e devolve só o número da ação (`jumpdo:`).
- **Ilha dos agentes** (Windows e Linux): uma faixa escura pendurada no topo do monitor principal, como o notch do Mac
  (`core/ui/ilha.html`, numa janela sem moldura). Ela só existe enquanto tem o que mostrar: o app ouve o `/v1/events` num fio parado no `read` e cria a ilha quando um agente começa a trabalhar, pede aprovação ou falha pela primeira vez; escondida há 1 min, o WebView dela sai da memória (como a conversa). A página lê `GET /v1/agents` ao conectar e de novo a cada evento
  `agent` do `/v1/events` (uma rajada vira uma leitura só); o resto do SSE passa reto. Linguagem Bench: cada agente é
  um monograma (a inicial na cor dele, a mesma cor do Mac, pelo nome) e a Faísca é a silhueta dela; o estado vem em
  palavras ("pensando", "espera você", "falhou", "pronto"), com cor só em quem espera ou falhou; uma ação preenchida
  (o Aprovar do primeiro pedido) e o resto em texto. Mostra quem trabalha (com a etapa da missão, "Investigar · 1 de 4"),
  quem espera aprovação (a ilha abre sozinha 6 s) e quem terminou (15 s) ou falhou (90 s). A ordem é aprovação, erro,
  trabalhando, terminou; até 3 monogramas na barra e "+K" para o resto. Ao lado do nome, discreto, o custo: quanto do
  limite de 5 horas o agente gastou (`uso` em `/v1/agents`, ver `custo.rs`). Clicar na barra fixa a lista aberta (Esc ou
  outro clique fecha); a barra e cada linha têm rótulo para leitor de tela, e as mudanças são anunciadas numa região
  `status` (só quando alguém muda de estado). Quando o monitor principal ou a beira da Dock mudam, a ilha pede o lugar de
  novo (`Ilha.again()`). Com o mouse em cima abre a lista com Aprovar, Recusar, Parar e Abrir conversa
  (`/v1/tasks/{id}/approve|cancel`). Quando o pedido traz `approval: { id, action, agent, project, scopes }` (#17),
  "Mais opções" oferece "Aprovar nesta conversa", "Hoje, sempre que <agente> pedir <ação> em <projeto>" (`always` com
  `until` no fim do dia no fuso da pessoa, que só a tela sabe) e "Sempre que…"; a resposta vai para
  `POST /v1/approvals/{id}` com `{ decision, scope, until? }` (Recusar: `deny` com `once`). Só aparecem os escopos que o
  núcleo oferece; tarefa inteira (`["once"]`) fica sem menu. `action` passa por `t()`.
  **Modo foco:** com um app em tela cheia que não esteja só maximizado (vídeo, jogo), o app esconde a ilha e avisa a
  página (`Ilha.focus(true)`; ela pergunta ao montar com `ilha:ready`). O mesmo vale para o widget Foco da Dock, que
  guarda o fim do foco em `localStorage` (`oficina.foco`); aí a página pede `ilha:wait` (some sem ser desfeita). Durante o
  foco nada aparece, mas as mudanças ficam guardadas; na volta, a ilha abre 10 s com um resumo ("Enquanto você estava
  em tela cheia: Bia terminou e Faísca espera aprovação."). Ajustes › Windows: no topo, no canto (em cima, à direita, ao
  lado da Dock se ela mora nessa beira), logo acima da Dock ou desligada (guardado no `localStorage` da página, que a ilha
  ouve pelo evento `storage`). Nada anima sem parar e não há compasso: um despertador só, para a hora em que alguém sai
  da ilha. A lógica pura (fila, palavras, resumo) é testada em `core/tests/ilha.test.js`, que roda no `cargo test` do core.
  Tela cheia num monitor esconde a ilha mesmo que ela esteja em outro (o teste é da janela da frente).
- **Linux** (`desktop/src/linux/`; o `main.rs` só chama daqui): a mesma Dock, a ilha e os menus próprios.
  - **X11 primeiro.** Numa sessão Wayland com XWayland, o app roda pelo X11 (`GDK_BACKEND=x11`, em `linux::early_env`):
    no Wayland puro um app não escolhe onde a janela fica nem fica sempre no topo, e a Dock e a ilha iam para onde o
    compositor quisesse. `OFICINA_WAYLAND=1` deixa no Wayland puro. Camada de painel (layer-shell) só existe em alguns
    compositores (KDE, wlroots; o GNOME não tem) e pediria a biblioteca `gtk-layer-shell`: por ora, não.
  - **Ilha**: a mesma `ilha.html`, numa janela sem moldura, transparente e sempre no topo, do tipo painel
    (`_NET_WM_WINDOW_TYPE_DOCK`), fora da barra de tarefas e em toda área de trabalho (`linux::float`). Nasce escondida
    e só existe com agente, como no Windows. Fica logo abaixo do painel de cima (GNOME): a área útil de cada monitor vem
    do `_NET_WORKAREA`; antes era a tela menos 48 pt embaixo, o que também punha a Dock no ar.
  - **Janelas abertas** pelo EWMH, com o `x11rb` que já vinha com o `global-hotkey` (os erros voltam como valor, sem o
    tratador global do Xlib): `_NET_CLIENT_LIST`, o programa de cada uma (`_NET_WM_PID` → `/proc/<pid>/exe`), a da
    frente (`_NET_ACTIVE_WINDOW`) e tela cheia (`_NET_WM_STATE_FULLSCREEN`, que esconde a ilha). Clique traz para a
    frente ou minimiza e Fechar pede ao gerenciador (`_NET_CLOSE_WINDOW`). Um fio parado no servidor X acorda o medidor
    quando uma janela abre, fecha ou vem para a frente; nada é conferido a mais. App fixado (`.desktop`) e processo se
    reconhecem pelo nome do programa: o `.desktop` diz `/snap/bin/firefox` e o processo roda de outra pasta. O ícone é
    o PNG do tema `hicolor` ou de `pixmaps`; ícone só em SVG fica com a letra.
  - **Menus próprios**: Iniciar (apps dos `.desktop`, recentes do `recently-used.xbel`, nome do `/etc/passwd`, energia
    por `loginctl`/`systemctl`), central (volume pelo `pactl`, configurações do sistema pelo `gnome-control-center`, `systemsettings` ou
    `xfce4-settings-manager`) e calendário. O que só o Windows tem (Projetar, Avisos, Painel do Windows, abrir como
    administrador) não aparece.
  - **Não funciona no Linux**: no Wayland puro (sem XWayland), lista de janelas e lugar fixo da Dock e da ilha; com
    XWayland, a lista só vê os apps que rodam por ele. Só no Windows: recorte de cliques (`hit:`), prévia das janelas,
    Jump List, bandeja, a tecla Super abrindo o Iniciar, área de trabalho reservada (`workarea.rs`), papel de parede no
    vidro e o app da frente para a Mente.
- **Como a Dock do macOS** (`attention.rs`, `marks.rs`, `filedrop.rs`, `startup.rs`; na página, `// MARK: Como no macOS`).
  - *Pedir atenção*: quem chama `FlashWindowEx` faz o Windows avisar as janelas do shell (`RegisterShellHookWindow`,
    `HSHELL_FLASH`). Uma thread com uma janela que nunca aparece espera parada no `GetMessage`; nada é conferido de
    tempos em tempos. O ícone dá três pulos e o pontinho fica laranja até o app vir para a frente. No Linux o pedido é
    `_NET_WM_STATE_DEMANDS_ATTENTION` ou a urgência do `WM_HINTS` (`attention::demands`), para ler junto com a lista de
    janelas do X11 quando ela existir aqui.
  - *Minimizado*: app com todas as janelas minimizadas ganha o pontinho vazado. Com "Minimizar janelas: Na Dock", cada
    janela minimizada vira um item antes dos widgets, e o clique traz só ela.
  - *Recentes*: até três apps fechados há pouco, que não estão fixados, depois dos abertos (`recent` em `dock.json`).
    "Apps recentes: Ocultar" tira a seção.
  - *Contagem* (opcional, desligada): o número no começo ou no fim do título da janela ("(3) WhatsApp"). O título não sai
    de `marks::window_count`. O overlay do `ITaskbarList3` e o progresso não servem: só o Explorer recebe; a central de
    notificações (`UserNotificationListener`) só atende app empacotado. No Linux, o caminho seria o
    `com.canonical.Unity.LauncherEntry` por D-Bus (contagem, progresso e urgência).
  - *Arquivos soltos*: num app, ele abre os arquivos; na Lixeira, vão para a Lixeira (dá para desfazer); num vão entre
    os fixados, `.exe` e `.lnk` viram apps fixados. A página não vê o caminho de um arquivo; ela devolve os arquivos com
    `chrome.webview.postMessageWithAdditionalObjects` e o app lê o `ICoreWebView2File`. O `with_drag_drop_handler` do
    wry desligaria o arrastar da página (que reordena os apps). Apps da Loja não recebem arquivo (o Windows não passa
    arquivo por `shell:AppsFolder`). No Linux ainda não: o WebKitGTK não entrega o caminho.
  - *Opções…* no menu do app: "Abrir ao iniciar" (Windows: o `.lnk` vai para a pasta Inicializar, programa e app da Loja
    ganham entrada em `HKCU\…\Run`; vale ligado qualquer entrada que aponte para o mesmo programa, e desligar tira todas;
    Linux: o `.desktop` vai para `~/.config/autostart`), "Mostrar no Explorador" e "Ícone…".
  - *Pilhas de pasta* (`stacks.rs`; na página, `// MARK: Pilhas de pasta, Prateleira e Travar o teclado`): ficam em
    `look.stacks` (`path`, `name`, `sort`, `face`, `view`). A pasta só é lida quando a pessoa abre a pilha (até 60 itens,
    ordem natural ou por data) ou, com "Mostrar como: Pilha", uma vez para desenhar a capa; nada vigia a pasta. O app só
    lista uma pasta que esteja em `look.stacks` ou dentro dela (`stacks::allowed`). Leque só com a Dock embaixo e até 12
    itens; senão grade, com subpastas. "Pilha de pasta…" no menu da barra oferece as pastas do sistema
    (`SHGetKnownFolderPath`; no Linux, `user-dirs.dirs`); uma pasta solta na barra também vira pilha. Arquivo solto numa
    pilha é movido para ela (copiado se for de outro disco), com desfazer.
  - *Prateleira*: guarda só os caminhos (`look.shelf`, até 30). Abrir, mostrar na pasta, tirar ou esvaziar não mexe nos
    arquivos. A página não consegue arrastar um arquivo de volta para fora.
  - *Travar o teclado* (`kbdlock.rs`, só Windows): um `WH_KEYBOARD_LL` engole as teclas por 15 a 60 s numa thread que
    espera parada no `GetMessage` até o `SetTimer` ou o clique no cadeado. Ctrl+Alt+Del continua valendo.
- **Fechar janelas** manda WM_CLOSE. App que pergunta antes ("Fechar todas as abas?") vem para a frente se estava
  minimizado; app de administrador recusa o pedido e a Dock avisa. App aberto sem estar fixado pode sair da Dock
  ("Não mostrar na Dock", em `hidden_apps`; volta em Ajustes › Windows).
- **Quarto da Faísca** (botão direito nela ou bandeja): roupas, caminhas, jeito e mente. O desenho dela é um só
  (`core/ui/faisca.js`), para a janela do pet e a casinha. Dez roupas e cinco caminhas vêm prontas no core
  (`outfit::ready`, `decor::ready`); as outras quem desenha é o Claude, e se ele falhar num tema que já existe pronto,
  ela veste o pronto. Para ela ter o que pedir, o app conta à mente qual programa está na frente (só o nome) e, uma vez
  por minuto, se a pessoa está no computador. No Linux isso ainda não é enviado.
- **Janelas que somem de verdade.** O tao devolve a barra de título a cada `set_visible`, e o Windows 11 anima o fechar de
  qualquer janela com ela: o contorno transparente da Faísca aparecia quando ela entrava em casa. `set_shown` fala direto
  com o Windows, e o recorte só sai depois de a janela sumir.
- **Instalador** (`instalador/`): um `Oficina-Instalador.exe` em Rust, sem dependência nova, que leva os três arquivos dentro.
  Instala para a pessoa, sem administrador, em `%LOCALAPPDATA%\Programs\Oficina`, com atalhos no Menu Iniciar e na Área de
  Trabalho, `Oficina.ico` desenhado na hora, entrada em "Aplicativos instalados" (`HKCU\…\Uninstall\Oficina`, com
  `Desinstalar.exe`) e começar com o Windows se a pessoa quiser. Rodar de novo atualiza: antes de trocar os arquivos, pede à
  Oficina aberta que feche (evento `Local\OficinaFaiscaSair`) e ao `oficinad` que saia; só à força se não responderem.
  `--silencioso` não pergunta nada; `--desinstalar` remove e pergunta se apaga conversas e ajustes.
- `scripts/build-windows.sh` gera `build/Oficina-Instalador.exe` e `build/Oficina-Windows.zip` (no Windows ou por
  compilação cruzada com mingw-w64); o CI tem um job no Windows que roda os testes do core, do app e do instalador,
  instala e desinstala em silêncio e publica o pacote como artefato. **Atualizar** abre o download do instalador.

## Oficina de hardware

- Cada projeto é uma pasta em `hardware/<id>/` com um esqueleto: `requisitos.md`, `pesquisa.md`,
  `eletrica/diagrama.mmd` e `mapa.md`, `especificacao.json`, `mecanica/modelo.py`, `montagem.md`, `firmware/`.
- Criar um projeto cria um agente `HW-<id>` com esse papel e começa a missão de quatro etapas. A etapa Executar
  espera aprovação, como as outras missões.
- O agente não tem shell livre: além das ferramentas da missão, só `oficinad hw sim|build|erc|bom`, que só roda
  dentro de uma pasta de projeto. Nas etapas de leitura ele ganha também WebSearch, WebFetch e `hw sim`.
- `hw sim` calcula, sem tokens e sem dependências, autonomia (bateria × margem ÷ corrente média dos modos), peso e
  centro de massa, custo e calor (ΔT = P / (h · A)), e gera `simulacoes/resultado.md`, `resultado.json` e `bom.csv`.
- `hw build` roda `mecanica/modelo.py` (build123d) num ambiente Python só da Oficina (`hardware/.env`,
  instalado pela tela, cerca de 2 GB). O ajudante `oficina_cad.py` exporta um STL por peça, `montagem.step`, massa
  pelo material e as interferências entre peças, que entram nas simulações como "Encaixe".
- `hw erc` compila o esquemático com atopile ou roda o ERC do KiCad, se algum estiver instalado.
- `hw firmware` compila `firmware/platformio.ini` com o PlatformIO do ambiente da Oficina e, se houver
  `firmware/renode.resc`, roda 5 s no Renode sem janela, com `$bin` (o ELF) e `$uart` (o log serial). Cada linha de
  `firmware/esperado.txt` precisa aparecer na serial; o resultado entra nas simulações como "Firmware". O Renode
  emula Cortex-M e RISC-V; o ESP32-S3 (Xtensa) só compila.
- O diagrama de blocos (`eletrica/diagrama.mmd`) é lido pelo core (`hardware/diagram.rs`): blocos, setas e rótulos,
  em camadas pelo maior caminho. O app desenha no Canvas, sem navegador; `GET /v1/hardware/{id}/diagram`.
- A tela mostra o pacote em abas e o modelo 3D em SceneKit (STL via ModelIO), com vista explodida.

## Idiomas

- A chave de cada texto é o próprio texto em pt-BR (`t()` nas páginas, `tr()` no desktop e no núcleo). Os catálogos
  ficam em `core/lang/<etiqueta>.json`; a lista de idiomas e as regras de cadeia, em `core/lang/cadeia.rs`.
- A cadeia vem da lista de idiomas do sistema (Windows: `GetUserPreferredUILanguages`, que já traz o pacote parcial
  seguido do idioma-base; Linux: `LANGUAGE`/`LC_*`/`LANG`), com o idioma dos Ajustes na frente. Para cada texto vale o
  primeiro idioma da cadeia que tem tradução; no fim, inglês. pt-BR é a fonte: chegou nele, a cadeia para.
- Os 38 idiomas completos do Windows têm todos os textos (a CI confere com `scripts/textos.py`); os ~70 pacotes
  parciais têm a superfície (barra, menus, Iniciar, bandeja, ilha) e caem no idioma-base no resto.
- O build (`core/build.rs`, `desktop/build.rs`) guarda só as chaves que cada binário usa e embute cada idioma como um
  bloco deflate. Em pt-BR nada é aberto. Fora dele, o núcleo descompacta só os idiomas da cadeia, a cada página
  servida, e injeta `window.OFICINA_LANG` com as chaves daquela página no começo do HTML: sem requisição a mais e
  sem piscar em português. O desktop monta o mapa uma vez ao abrir e de novo só quando o idioma muda.
- Por que embutido e não arquivos ao lado do exe: não muda o instalador nem a atualização, não há arquivo para faltar
  ou ficar de outra versão, e o custo é só no disco (ver medições no PR). O núcleo não guarda cache: o catálogo é
  refeito a cada página, que só é servida quando uma janela abre ou recarrega.
- Datas, números e plurais saem do `Intl` com o idioma da página (`LOC`). Árabe, hebraico e afins ganham `dir="rtl"`.
- A Faísca responde no idioma da pessoa: os prompts continuam em pt-BR e terminam com `lang::reply_rule()`.

## Dock

- Segue Mesa e Dock do macOS: ocultar automaticamente, tamanho, ampliação e posição.
- "Substituir a Dock do macOS" vem ligado. Guarda os valores originais, liga ocultar com atraso de 1000 s na Dock do
  sistema e reinicia a Dock. Ao sair da Oficina, devolve tudo com a sua escolha mais recente. Se a Oficina
  fechar à força com a substituição ligada:
  `defaults delete com.apple.dock autohide-delay && killall Dock`

## Pedidos de melhoria

- No chat ("faz uma roupa de pirata pra você"), o cérebro reconhece o pedido e delega como melhoria, com o
  tipo (funcionalidade, widget, roupa, casa, bug). Como abrir issue é publicar, o chat pede aprovação.
- Pelo menu **Pedir melhoria…** o pedido sai na hora, com a opção de pedir um agente.
- O core abre a issue com o `gh` no repositório de `repo` (config.json). A etiqueta `agente` dispara o
  workflow `.github/workflows/agente.yml`, em que um agente do Claude implementa e abre um PR; o CI compila e
  testa. Qualquer pessoa pode abrir issues pelos modelos; só quem tem escrita aplica `agente`.
- Guia para quem contribui: [CONTRIBUTING.md](../CONTRIBUTING.md).

## Limites conhecidos

- **CPU do app:** parado, cerca de 0,5%. A Faísca vive num palco transparente da tela inteira que ignora o
  mouse; os movimentos são animações do Core Animation, executadas pelo servidor de janelas. Numa visita
  à Dock o app caiu de cerca de 12% para cerca de 3% de CPU (o resto é o ícone balançando, em SwiftUI).
  Uma janela invisível do tamanho dela recebe clique, arraste e carinho e só muda de lugar no fim de
  cada movimento, então durante uma caminhada ela não responde a clique.

- **Nuvem:** o `--cloud` exige terminal, então o core o executa num pseudo-terminal (`script`) e guarda o link.
  É frágil a mudanças no CLI. Não há API de status: "concluída" quer dizer sessão aberta, e o acompanhamento é
  em claude.ai/code. A pasta de trabalho precisa ter sido confirmada uma vez no Claude CLI.
- **Conta:** a documentação da Anthropic não permite *oferecer* login claude.ai em produtos de terceiros.
  Para uso próprio, o CLI é o caminho previsto. Se um dia a Oficina for distribuída, cada pessoa
  precisa usar a própria chave de API.
- **Agentes na máquina:** rodam com `acceptEdits` e a lista `allowed_tools` do `config.json`, sem shell
  livre. Ampliar essa lista é uma decisão consciente.
- **Pastas protegidas do macOS:** se um agente tocar em Desktop, Documentos ou Downloads, o processo fica
  parado até a permissão ser respondida (a tarefa pode ser cancelada). O espaço de trabalho padrão fica fora
  delas. Com assinatura ad-hoc, cada novo build pode pedir a permissão de novo; assinar com um
  certificado de desenvolvedor resolve.
- **Máquinas remotas:** precisam de rede entre si (Tailscale é o plano) e `listen` fora do localhost.

## Caminho

1. **Fundação** (feito): core, roteamento, pet, chat, aprovação.
2. **Desktop:** Dock por ambientes (feita, convive com a Dock do macOS), início automático.
3. **Substituir o Vorssaint** (notch e uso do Claude já feitos), por ordem de uso: música e agenda no notch, área de transferência,
   alternador de janelas, layout de janelas, mixer de áudio, captura de tela, limpeza.
4. **Pet com vida:** emoções e aprendizado no core, inspirados nas ideias do Pestinha.
5. **Dispositivos:** rede via Tailscale, celular, painel touchscreen, Alexa.
6. **Oficina de hardware** (primeira versão feita): ideia → pesquisa → protótipo → modelo 3D, com agentes especializados.

Estudos: [Faísca atenta ao trabalho e às chamadas](estudos/contexto-e-chamadas.md),
[Oficina de hardware](estudos/oficina-de-hardware.md) e [Faísca em todo lugar](estudos/faisca-em-todo-lugar.md).
