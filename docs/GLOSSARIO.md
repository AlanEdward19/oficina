# Glossário

Cada conceito da Oficina tem um nome só. Use estes nomes em telas, menus, avisos, mensagens de erro, prompts
da Faísca e documentação. Se um texto pede um conceito que não está aqui, acrescente a linha neste arquivo no
mesmo PR.

## Como escrever

- **Verbo no começo**, no infinitivo, em botões e itens de menu: "Abrir conversa", "Apagar ambiente", "Parar todos".
- **Curto e direto.** Uma ideia por frase. Sem "por favor", sem exclamação, sem "Clique aqui".
- **Fale com a pessoa por "você"** e da Faísca por "ela". A Faísca fala em primeira pessoa ("Não consegui…").
- **Sem jargão interno** na tela: nada de core, oficinad, endpoint, JSON, SSE, sessão, token de API, `@@delegar`.
  "Tokens" pode aparecer quando o texto avisa que algo gasta o uso do Claude.
- **Reticências** (…) só em itens que abrem uma escolha antes de agir ("Adicionar app…"), nunca para encurtar.
- **Marcas não se traduzem**: Oficina, Faísca, Claude, Claude Code. Nomes de apps e do sistema seguem o nome
  oficial no idioma da pessoa ("Configurações do Windows", "Ajustes do Sistema", "Explorador de Arquivos").
- **Datas, horas, números e plurais** vêm do `Intl` (páginas) ou do sistema, nunca escritos à mão.
- Todo texto passa por `t()` nas páginas e `tr()` / `trf()` no desktop (veja o CONTRIBUTING).

## Conceitos

| Nome | O que é | Evite |
|---|---|---|
| **Oficina** | O app inteiro: Dock, ilha, conversas, Faísca. Feminino: "a Oficina". | o app, o programa, o sistema |
| **Faísca** | A assistente que mora na Oficina. Feminino: "ela". Pode ter outro nome dado pela pessoa. | bot, IA, assistente virtual, pet, cérebro |
| **mascote** | O desenho animado da Faísca (ou de outro bicho) andando na tela ou na Dock. Feminino: "a mascote". | pet, o mascote, avatar, bichinho |
| **conversa** | Uma troca de mensagens com a Faísca, um agente ou uma equipe. | chat, sessão, thread |
| **agente** | Um ajudante criado pela pessoa, com nome, papel, modelo e projeto. Trabalha sozinho numa tarefa. | bot, subagente, worker, assistente |
| **equipe** | Um grupo de agentes que conversam no mesmo canal; `@Nome` chama um deles. | tripulação, time, squad, grupo |
| **missão** | Trabalho de um agente em quatro etapas: Investigar, Propor, Executar, Verificar. | playbook, fluxo, pipeline, job |
| **etapa** | Cada uma das quatro partes de uma missão. | fase, passo, stage |
| **repasse** | Quando a resposta de um agente cita um colega e a Oficina passa a mensagem para ele. | handoff, encaminhamento, delegação |
| **tarefa** | O que a Faísca ou um agente está fazendo por um pedido seu, do começo ao fim. É o que a ilha mostra e o que tem custo. | job, execução, run, processo |
| **afazer** | Um item da sua lista no widget Afazeres. | tarefa, to-do, pendência |
| **rotina** | Uma tarefa de agente que se repete em hora marcada; aparece na Agenda. | agendamento, cron, job, automação |
| **aprovação** | O pedido que um agente faz antes de uma ação com efeito (executar, publicar, apagar). Respostas: **Aprovar** e **Recusar**. | permissão, autorização, confirmação; Permitir, Negar, Rejeitar, Aceitar |
| **permissão** | Só o acesso que o sistema concede à Oficina (microfone, Acesso Total ao Disco). | aprovação |
| **desfazer** | Voltar o que um agente mudou numa tarefa. | reverter, rollback, restaurar |
| **ilha** | A faixa no topo da tela que mostra os agentes trabalhando e pede aprovações. "Ilha dos agentes" na primeira menção. | notch (no Windows e no Linux), barra de status, pílula, HUD |
| **Dock** | A barra da Oficina com apps, ambientes e widgets. Feminino: "a Dock". | o Dock, barra, taskbar, lançador |
| **ambiente** | Um conjunto de apps fixados na Dock; troca com Ctrl+Alt+1 a 9. | estação, área de trabalho, perfil, espaço, desktop |
| **pilha de pasta** | Uma pasta na Dock (Downloads, Documentos…) que abre o conteúdo em leque, grade ou lista. Feminino: "a pilha". Não confundir com widgets empilhados. | stack, atalho de pasta, pasta fixada |
| **Prateleira** | Widget que guarda arquivos soltos nele para achar depois; os arquivos ficam onde estão. | bandeja, área de espera, shelf |
| **widget** | Uma peça da Dock que mostra uma informação ou um atalho (relógio, clima, Afazeres). | bloco, módulo, componente, applet |
| **tema** | A aparência da Dock: cores, fundo e forma. | skin, estilo, visual |
| **pacote de ícones** | Um conjunto de ícones que troca os dos apps na Dock. | icon pack, tema de ícones |
| **Iniciar** | O menu Iniciar da Oficina, aberto pelo botão da Dock ou pela tecla Windows. | menu Start, lançador, launcher |
| **Agenda** | O widget e o painel com eventos, lembretes e rotinas dos próximos dias. "Calendário" só para o do sistema ou de outro serviço. | calendário (para o da Oficina) |
| **lembrete** | Um aviso que a Faísca dá numa hora marcada. | alarme, notificação, alerta |
| **aviso** | Uma mensagem curta que aparece e some sozinha (da Faísca ou da Oficina). | notificação, toast, popup, alerta |
| **Atividade** | O registro do que a Faísca, os agentes, as missões e os repasses fizeram nesta máquina. | log, auditoria, histórico, eventos |
| **histórico** | Só as mensagens antigas de uma conversa. | Atividade |
| **Ajustes** | As opções da Oficina (Ajustes da Dock, Ajustes da Faísca). "Configurações" só para as do Windows ou de outro serviço. | Configurações, Preferências, Opções, Setup |
| **bandeja** | Os ícones ao lado do relógio do Windows (e do Linux). | área de notificação, system tray, tray |
| **projeto** | Uma pasta de código em que você trabalha; os agentes usam como pasta de trabalho. | repo, workspace, diretório |
| **modelo** | O modelo do Claude que responde (Haiku, Sonnet, Opus…), ou "Automático". | engine, IA |
| **esforço** | Quanto o modelo pensa antes de responder (baixo a máximo). | effort, raciocínio, budget |
| **uso** | Quanto do limite da sua assinatura do Claude já foi gasto. | consumo, cota, quota |
| **custo** | Quanto uma tarefa gastou, em tokens e em dinheiro estimado. | preço, gasto, billing |
| **Mente** | A tela que mostra o que a Faísca pensa, sente e sabe de você. | cérebro, rede neural, IA |
| **iniciativa** | Uma sugestão que a Faísca faz sozinha. | dica, recomendação, proativo |
| **Fábrica** | A tela do Mac onde você cria agentes e equipes. | factory, painel de agentes |
| **janela da frente** | A janela em que você está trabalhando agora. | janela ativa, janela em foco, foreground |
| **modo foco** | O modo da Oficina que segura os avisos e entrega um resumo no fim. Ao falar do sistema, diga "Foco do Windows" ou "Foco do macOS". | não perturbe, concentração |
| **pedido de melhoria** | Uma ideia ou bug que vira issue no GitHub da Oficina. | ticket, feature request, sugestão |
| **núcleo** | A parte da Oficina que fica sempre ligada por trás das telas. Na tela, só em erro e como "núcleo da Oficina". | core, oficinad, servidor, daemon, backend |

## Ações

| Use | Para | Evite |
|---|---|---|
| **Abrir** / **Fechar** | Janelas, painéis, conversas. | Exibir, Mostrar (para janelas) |
| **Sair** | Encerrar a Oficina inteira. | Fechar (para o app), Encerrar |
| **Apagar** | Destruir algo da Oficina sem volta (conversa, agente, ambiente). | Excluir, Deletar |
| **Remover** | Tirar de uma lista sem apagar o original (remover da Dock). | Apagar, Excluir |
| **Fixar** / **Desafixar** | Pôr ou tirar um app da Dock ou do Iniciar. | Pinar, Anexar, Soltar |
| **Ocultar** / **Mostrar** | Esconder e trazer de volta algo que continua existindo. | Esconder, Sumir |
| **Ligar** / **Desligar** | Opções de dois estados. | Ativar, Desativar, Habilitar |
| **Parar** | Interromper uma tarefa de agente. | Cancelar (para tarefas), Abortar, Matar |
| **Cancelar** | Desistir de uma escolha antes de confirmar. | Parar |
| **Aprovar** / **Recusar** | Responder a uma aprovação. | Permitir, Negar, Rejeitar |
| **Desfazer** | Voltar o que um agente mudou. | Reverter |
| **Pedir** | Mandar um pedido à Faísca ou a um agente ("Pedir uma roupa nova"). | Solicitar, Requisitar |

## Inconsistências encontradas

Para corrigir na passada de textos (o desktop e as páginas no PR de idiomas; o Mac num PR próprio):

- **estação × ambiente**: o Mac diz "estação" (`Dock.swift`, `DockFocus.swift`, `L10n.swift`); o Windows e o Linux,
  "ambiente". Fica **ambiente**.
- **core** aparece em mensagens do Mac ("Sem contato com o core.", "Reconectando ao core…", "Não consegui iniciar
  o core.") e do núcleo ("Interrompida: o core foi reiniciado."). Vira "núcleo da Oficina" ou some.
- **chat** em textos do Mac ("Aguardando sua aprovação no chat", "O resumo aparece no chat", "diga no chat").
  Vira **conversa**.
- **o mascote** (Mac, "Guardar o mascote") × **a mascote** (Windows). Fica **a mascote**.
- **tarefa** serve hoje para dois conceitos: o trabalho de um agente e o item do widget "Tarefas". O widget passa a
  se chamar **Afazeres**.
- **Esconder** aparece uma vez no Mac; o resto diz **Ocultar**.
- **Cérebro** é um rótulo da Fábrica no Mac e um nome interno do núcleo. Na tela, é o **modelo da Faísca**.
- **Fábrica** só existe no Mac. No Windows e no Linux, agentes e equipes ficam nos Ajustes da Faísca; se ganharem
  tela própria, ela se chama Fábrica.
- **Configurações** só aparece para o Windows, o Google, o Outlook e o sistema no Linux ("Configurações do sistema"), como deve ser.

## Para quem traduz

- Traduza este glossário primeiro, depois os textos, sempre com o mesmo termo para o mesmo conceito.
- Siga o vocabulário do próprio sistema em cada idioma (bandeja, Configurações, Fixar) quando o conceito for o mesmo.
- Mantenha `{0}`, `{1}`… exatamente como estão; a ordem das palavras pode mudar.
- Faísca é feminina; em idiomas sem gênero gramatical, mantenha o nome.
