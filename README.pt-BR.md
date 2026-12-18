<p align="center">
  <img src="docs/media/vitrine-hero.jpg" alt="Oficina: uma Dock com temas, 30 widgets e a Faísca, uma mascote que trabalha com você, no macOS, no Windows e no Linux" width="100%">
</p>

<h3 align="center">A Dock que o seu computador merecia, e uma criaturinha que comanda os seus agentes do Claude.</h3>

<p align="center">
  Temas, 30 widgets e a Faísca: um pet que mora na tela, aprende no que você trabalha<br>
  e comanda uma fábrica de agentes do Claude na conta que você já usa. Sem chave de API.
</p>

<p align="center">
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-macOS.zip"><img alt="Baixar para macOS" src="https://img.shields.io/badge/Baixar-macOS-111111?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Instalador.exe"><img alt="Baixar para Windows" src="https://img.shields.io/badge/Baixar-Windows-0078D4?style=for-the-badge&logo=windows11&logoColor=white"></a>
  <a href="https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Linux.tar.gz"><img alt="Baixar para Linux" src="https://img.shields.io/badge/Baixar-Linux-E95420?style=for-the-badge&logo=linux&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/AlanEdward19/oficina/releases/latest"><img alt="Build mais nova" src="https://img.shields.io/github/v/release/AlanEdward19/oficina?style=flat-square&label=build&color=FF9E29"></a>
  <img alt="CPU parada perto de 0,5%" src="https://img.shields.io/badge/CPU%20parada-~0%2C5%25-20C997?style=flat-square">
  <img alt="16 temas" src="https://img.shields.io/badge/temas-16-B56CFF?style=flat-square">
  <img alt="30 widgets" src="https://img.shields.io/badge/widgets-30-5B8CFF?style=flat-square">
  <img alt="Núcleo em Rust" src="https://img.shields.io/badge/n%C3%BAcleo-Rust-FF5C8A?style=flat-square&logo=rust&logoColor=white">
</p>

<p align="center">
  <a href="#baixar"><b>Baixar</b></a> · <a href="#a-dock">A Dock</a> · <a href="#a-faísca">A Faísca</a> · <a href="docs/ARQUITETURA.md">Arquitetura</a> · <a href="CONTRIBUTING.md">Contribuir</a> · <a href="README.md">English</a>
</p>

## A Dock

Ambientes para Trabalho, Pessoal e o que mais quiser, trocados com <kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>1</kbd>–<kbd>9</kbd>. Apps fixados, janelas abertas, prévia das janelas ao passar o mouse (Windows e Mac) e widgets que abrem um painel num clique. No Windows ela substitui a barra de tarefas; no Mac substitui a Dock do sistema e a devolve quando você sai.

<p align="center"><img src="docs/media/vitrine-temas.jpg" alt="Os dezesseis temas da Dock lado a lado, do Vidro e do Neon ao pisca-pisca de Natal, à bengala doce e à noite assombrada" width="100%"></p>

- **16 temas**, do Vidro, Grafite e Neon ao Meia-noite, Cristal e Foguete. Natal e Halloween chegam com pisca-pisca, neve e abóboras na época certa, se você ligar.
- **30 widgets:** clima da semana, uso do Claude, temporizador, contagem regressiva, rede, captura de tela, favoritos, coleção de apps, mídia, bateria, foco, nota, tarefas, emojis, área de transferência, bandeja do Windows e mais. No Mac ainda tem AirDrop, prateleira de arquivos, trava do teclado e ventoinhas.
- **Efeitos e posição:** ampliar, pular ou nada; embaixo, em cima, à esquerda ou à direita; uma Dock por monitor; ocultar sozinha.

<p align="center"><img src="docs/media/vitrine-widgets.jpg" alt="Widgets em ação: o painel de uso do Claude sobre a Dock Meia-noite e a previsão do tempo sobre a Dock de vidro" width="100%"></p>

### Leve de propósito

<p align="center"><img src="docs/media/vitrine-sistemas.jpg" alt="Prints reais da Dock tirados pelo CI no macOS, no Windows e no Linux, cada um usando cerca de meio por cento de um núcleo parado" width="100%"></p>

A cada pull request o CI abre a Dock num Mac, num Windows e num Linux de verdade, tira os prints acima e mede a Dock parada com todos os widgets ligados:

| | CPU parada (um núcleo) | Memória |
| --- | --- | --- |
| macOS (`Oficina.app` + núcleo) | 0,47% | 25 MB |
| Windows (app + WebView2 + núcleo) | 0,42% | 140 MB |
| Linux (app + WebKitGTK + núcleo) | 0,49% | 380 MB |

Nada anima para sempre: o relógio muda uma vez por minuto, os números chegam a cada poucos segundos e as telas só existem enquanto estão abertas. A comparação completa está em [docs/PARIDADE.md](docs/PARIDADE.md).

## Baixar

Cada push na `main` gera o app para os três sistemas e publica como [release](https://github.com/AlanEdward19/oficina/releases/latest). Os apps instalados procuram build nova a cada poucas horas e mostram o botão **Atualizar** quando sai uma. Essa procura é um único pedido à API pública do GitHub, sem dado nenhum seu.

| Sistema | Arquivo | Como abrir |
| --- | --- | --- |
| macOS 14+ (Apple Silicon) | [Oficina-macOS.zip](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-macOS.zip) | Descompacte, mova para Aplicativos e, na primeira vez, botão direito › Abrir (o app não é notarizado). |
| Windows 10/11 (x64) | [Oficina-Instalador.exe](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Instalador.exe) | Abra e pronto: instala só para você (sem administrador), com atalhos no Menu Iniciar e na Área de Trabalho, e pode começar com o Windows. Se o firewall perguntar, permita em redes privadas. Para desligar, botão direito na Faísca, na Dock ou no ícone da bandeja › **Sair da Oficina**; para desinstalar, Configurações › Aplicativos. Sem instalar: [Oficina-Windows.zip](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Windows.zip). |
| Linux x64 | [Oficina-Linux.tar.gz](https://github.com/AlanEdward19/oficina/releases/latest/download/Oficina-Linux.tar.gz) | Precisa de WebKitGTK 4.1 (Ubuntu 22.04+, Fedora 36+, Debian 12+). Extraia e rode `./Oficina`. |

Para a Faísca morar num computador, instale o [Claude Code](https://claude.com/claude-code) e faça login com `claude auth login`. Sem ele, um Windows ou Linux no mesmo Wi-Fi do Mac vira mais um corpo da mesma Faísca.

## A Faísca

<p align="center">
  <img src="docs/media/team-channel.png" alt="Um canal de equipe na Oficina: Ana é chamada, responde e chama a Bia, cada resposta com o modelo que a fez" width="76%">
</p>

- **Um pet com sistema nervoso.** Uma pequena rede neural de pulsos com aprendizado por recompensa decide humor e hábitos. Ela anda pela tela, dorme numa casinha na Dock e sai de baixo da borda quando a Dock está escondida.
- **Aprende o que você faz.** Percebe projetos e apps em uso, lê o git e os checks do PR e oferece ajuda quando o CI fica vermelho. Só vê nomes de apps e tempo de uso, nunca a tela nem títulos de janela.
- **Uma Faísca só, em qualquer lugar do Wi-Fi.** Caixas de som e outros computadores a encontram na rede sem parear. Ela está em um lugar por vez.
- **Anotações de reunião, se você deixar.** Quando Zoom, Teams, Discord ou WhatsApp pegam o microfone, ela pergunta se pode ouvir. A transcrição é feita no Mac e o áudio nunca é guardado.
- **Conversa de verdade.** Cada conversa é uma sessão do Claude Code que você retoma no terminal. <kbd>Ctrl</kbd><kbd>Alt</kbd><kbd>Espaço</kbd> de qualquer lugar. `/nuvem`, `/pc` e `/chat` escolhem o destino; o que mexe no seu computador pede aprovação antes.
- **Fábrica de agentes.** Agentes com papel, projeto e lugar para rodar; canais de equipe com `@Nome`; missões em etapas (Investigar → Propor → Executar → Verificar) que só contam com evidência; e o modelo mais barato que dá conta, escolhido sem gastar tokens.
- **Ela se melhora.** Peça uma função, widget, roupinha ou casinha e ela abre uma issue. Issues com a etiqueta `agente` são implementadas por um agente do Claude.

<table>
  <tr>
    <td width="42%"><img src="docs/media/personalize.png" alt="A tela Personalizar: a Faísca no palco com o nome dela, ao lado de cores, olhos, jeitos de falar e opções do cérebro"></td>
    <td width="58%"><img src="docs/media/factory.png" alt="A Fábrica: agentes agrupados por equipe, cada um numa linha de produção na etapa atual da missão"></td>
  </tr>
</table>

## Como funciona

```text
Oficina.app (Swift) / Oficina (Windows, Linux)  ──HTTP/SSE──►  oficinad (Rust)  ──►  claude CLI (seu login)
pet, conversa, Dock                                            fila, roteamento       ├─ conversa rápida
                                                               máquinas, estado       ├─ agente na nuvem
futuro: Echo, painel, celular  ──►  (mesma API)                                       └─ agente numa máquina online
```

Detalhes e decisões em [docs/ARQUITETURA.md](docs/ARQUITETURA.md).

## Compilar

Precisa de Rust e, no Mac, das ferramentas do Swift (Xcode ou Command Line Tools).

```bash
bash scripts/build.sh && open build/Oficina.app
```

```bash
bash scripts/build-windows.sh
```

```bash
(cd core && cargo build --release) && (cd desktop && cargo build --release)
```

Compilado em casa, o app não tem número de build e não procura atualização.

## Contribuir

Funcionalidades, widgets, temas, roupinhas e casinhas são bem-vindos. O [CONTRIBUTING.md](CONTRIBUTING.md) mostra onde cada coisa fica no código.

```bash
cd core && cargo test
```

```bash
cd core && cargo build --release && bash tests/e2e.sh
```

O `e2e.sh` sobe dois daemons reais e usa um `claude` falso, sem consumir a assinatura.

## Segurança

O que fica no seu computador, o que vai para o Claude, os limites conhecidos e como avisar de um problema em particular: [SECURITY.md](SECURITY.md) (em inglês).

## Licença

[MIT](LICENSE)
