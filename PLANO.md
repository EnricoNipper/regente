# Plano: Maestri pessoal (codinome "Regente")

> **Estado (18/11/2026): fases 0 a 8 implementadas.** Veja a seção 7 no fim do
> arquivo para o que foi entregue em cada fase, o que ficou de fora e os desvios
> do plano original (o principal: GTK + WebKitGTK via `wry`, como na Dynamic
> Island, em vez de Tauri; e visual inspirado no iPhone).

Versão pessoal do Maestri para Linux. Mantém o que o Maestri faz hoje e adiciona
dois modos de encaixe (mosaico e colmeia), áreas fixas, tamanhos pré-definidos e
fluxos fixos. Os dois modos de encaixe existem lado a lado para serem testados e
comparados; o que perder pode sair depois (seção 4.1).

## 1. Escopo

### 1.1 Manter (paridade com o Maestri)

| Função | Como usamos hoje |
|---|---|
| Workspace com diretório, layout salvo | abrir e estar tudo como deixei |
| Canvas infinito 2D | terminais, notas e árvore de arquivos soltos |
| Terminal (PTY) rodando agente | `claude --model opus --effort max` |
| Andares (floors) com worktree isolada | Ateliê, Oficina, Sala de máquinas, Cobertura |
| Roles (responsabilidades) | `maestri role create/show`, escopo global |
| Modo Maestro | `recruit`, reatribuir role, dispensar |
| Conexões terminal↔terminal e terminal↔nota | cabos no canvas |
| Comunicação entre agentes | `maestri ask "<nome>" "<msg>"` |
| Notas markdown no canvas | lidas e editadas pelos agentes |
| Portal (navegador embutido) | `maestri portal navigate/evaluate` |
| Notificação do sistema | `maestri notify` |
| Listagem | `maestri list` |

Requisito chave: **a CLI precisa ser compatível com a do Maestri**, para que
`montar-predio.sh` e os prompts dos roles (que chamam `maestri ...`) funcionem
sem alteração. O binário pode se chamar `regente` com um alias `maestri`.

### 1.2 Novo

1. **Três modos de visualização** do mesmo andar, com os mesmos terminais:
   - **Canvas**: o modo atual do Maestri, posição livre.
   - **Mosaico**: células retangulares numa grade, sem sobreposição e sem
     espaço sobrando (estilo tiling window manager).
   - **Colmeia**: células retangulares com cantos contínuos, dispostas ao
     redor de uma célula central como um conjunto de apps/widgets. O nome
     "colmeia" descreve o arranjo; o terminal nunca é recortado, então todas
     as linhas continuam legíveis (detalhes na seção 3.3).
2. **Troca de modo**: `regente view canvas|mosaico|colmeia` ou `Ctrl+Alt+M`
   para alternar em ciclo, por andar, sem matar nenhum processo. Cada modo
   guarda o próprio layout, então dá para ir e voltar para comparar.
3. **Tamanhos pré-definidos**, um conjunto por modo. O motor encaixa sozinho.
   - Mosaico: `1x1`, `2x1`, `1x2`, `2x2`, `3x2`, `cheio`.
   - Colmeia: `compacto`, `normal` e `foco`.
   - Um terminal criado num modo ganha o tamanho equivalente no outro
     (`1x1 ⇄ compacto`, `2x2 ⇄ normal`, `cheio ⇄ foco`), e você pode ajustar
     depois.
4. **Áreas**: a tela se divide em áreas nomeadas, nos dois modos de encaixe.
   - Área 1 = foco (terminal fixado, grande).
   - Área 2 = os demais terminais (grade no mosaico, células na colmeia).
   - Presets no mosaico: `foco-esquerda 60/40`, `foco-topo`,
     `2 focos + mosaico`, `só mosaico`.
   - Presets na colmeia: `foco-centro` (Área 1 grande no meio e os outros
     formam pares laterais), `foco-esquerda`, `só colmeia`.
5. **Comandos de fixar**:
   - `regente pin "<terminal>" --area 1` fixa o terminal na área 1; o que
     estava lá volta para o mosaico.
   - `regente unpin "<terminal>"`, `regente swap <a> <b>`, `regente focus <n>`.
   - Atalhos: `Ctrl+Alt+1..9` foca o terminal N do mosaico;
     `Ctrl+Alt+P` fixa o terminal focado na área 1.
   - Os agentes também podem chamar (ex.: Maestro fixa o Executor quando ele
     começa um passo).
6. **Fluxos fixos**: arquivo declarativo que monta andares, terminais, roles,
   layout, fixações e conexões de uma vez. Substitui scripts como
   `montar-predio.sh`.
7. **Paleta de comandos** (`Ctrl+K`) com todos os comandos acima.
8. **Área de configuração** (depois, fase 8): uma tela para ver e editar
   tudo que define os agentes, sem abrir arquivo na mão.
   - **Agentes (presets)**: nome, comando (`claude --model opus --effort
     max`, `codex`, `kiro`...), diretório padrão, cor do vidro, se é Maestro.
   - **Roles**: lista dos globais e por workspace, com o prompt num editor
     markdown; mostra quais terminais usam cada role. Salvar pergunta se
     quer reiniciar esses agentes com o prompt novo.
   - **Skills**: lista das skills de `~/.claude/skills/` e de
     `.claude/skills/` de cada repo (ex.: `discovery`, `pixforce-issue`,
     `maestri-*`), com o `SKILL.md` e os arquivos ao lado (scripts) para ler
     e editar.
   - **Subagentes do Claude**: os `.claude/agents/*.md` dos repos (ceo, cto,
     dev-senior, qa...), no mesmo editor.
   - **Fluxos fixos**: os YAML da seção 3.4, com validação ao salvar.
   - **Atalhos, tamanhos e presets de área**.
   - Regras: o arquivo no disco continua sendo a fonte da verdade (a tela só
     lê e grava esses arquivos); cada gravação guarda a versão anterior em
     `~/.config/regente/backup/` para poder desfazer; pede confirmação antes
     de apagar; avisa se o arquivo mudou no disco enquanto estava aberto.

### 1.3 Fora do escopo (por enquanto)

- macOS e Windows.
- Sincronização em nuvem, contas, colaboração.
- Esboços (sketches) livres no canvas. Entra depois, se fizer falta.

## 2. Stack proposta

| Camada | Escolha | Motivo |
|---|---|---|
| App desktop | **Tauri 2** (Rust + webview) | leve no Linux, binário pequeno |
| Terminal na UI | **xterm.js** + addon WebGL | padrão de mercado, rápido |
| PTY | crate `portable-pty` | spawn de shells e agentes |
| Daemon | processo Rust separado, socket Unix | terminais sobrevivem se a UI fechar; CLI fala com ele |
| UI | React + TypeScript | canvas com `react-flow` ou similar; mosaico próprio |
| Persistência | JSON por workspace em `~/.config/regente/` | simples, versionável |
| Fluxos | YAML | fácil de escrever à mão |

Alternativa mais leve: TUI em Rust (estilo Zellij). Descartada porque perde
canvas, notas renderizadas e portal.

Alinhamento com a Dynamic Island (`~/pixforce/dynamic-island`): ela já usa Rust +
WebKitGTK (`wry`) com UI em HTML/CSS/JS. O Tauri 2 usa o mesmo WebKitGTK no Linux,
então o CSS e o JS de efeitos (mola, vidro) rodam iguais nos dois.

## 2.1 Design: mesmo estilo da Dynamic Island

Fonte: `~/pixforce/dynamic-island/ui/style.css` e `ui/island.js`. Na fase 0 os
tokens são extraídos para um `tokens.css` compartilhado, para os dois apps não
divergirem.

**Base**

| Token | Valor |
|---|---|
| Fonte | `Inter, Fira Sans, system-ui` |
| Mono (terminal, números, rótulos) | `JetBrains Mono, Fira Mono` |
| Texto | `#f4f1ee`, secundário `rgb(255 255 255 / 0.62)` |
| Fundo do vidro | `linear-gradient(180deg, rgb(26 24 28 / .96), rgb(14 13 16 / .97))` |
| Borda | `inset 0 0 0 1px rgb(255 255 255 / .05)` + realce `inset 0 1px 0 rgb(255 255 255 / .07)` |
| Sombra | `0 14px 36px rgb(0 0 0 / .45)` |
| Raios | cards 18px, tiles 14px, listas 11–12px, pílulas = altura/2 |
| Superfícies internas | `rgb(255 255 255 / .04–.12)`; hover `.09`, ativo `.14` |
| Rótulos | 9.5–10px, `letter-spacing .12em`, opacidade .5, maiúsculas |

**Vidro colorido por contexto.** Cada terminal tem a cor do agente ou do role,
no mesmo esquema `--r --g --b --glow` da ilha: luz radial subindo da borda de
baixo, e a cor anda devagar até o alvo (`k = 1 - 0.94^(dt/16.7)`). O brilho
fica em 45% quando o terminal está ocioso e sobe para 100% quando o agente está
trabalhando ou pede atenção.

| Estado / agente | Cor (vem da ilha) |
|---|---|
| Claude | laranja (`#f2a77f`) |
| Focus / Maestro | roxo (`rgb(200 190 255)`) |
| Rodando / ok | verde `rgb(52 211 135)` com brilho |
| Precisa de você (permissão, `notify`) | âmbar `rgb(255 184 64)` |
| Erro / dispensar | vermelho `rgb(234 67 53)` |

**Componentes reaproveitados**

- **Mosaico = Home da ilha.** Cada célula é um `.hm-tile`: gradiente 135° na cor
  do terminal, tom fraco parado (`--a: .10`) e forte quando pede atenção
  (`--a: .32`). A área 1 (foco) usa o estilo do card grande `.hm-music`.
- **Cabeçalho do terminal** igual ao `.head`: nome à esquerda, pontinhos de estado
  no centro (`.head-dots`), role e tempo à direita em mono.
- **Barra de andares** igual à `.tabs`: andar ativo vira pílula com ícone e nome,
  os outros só ícone com tooltip. `+` à esquerda abre o popover de novo
  terminal/fluxo, no estilo `.apps-pop`.
- **Célula da colmeia** segue uma linguagem inspirada no iPhone: cantos
  contínuos grandes, material translúcido, borda luminosa discreta, fonte do
  sistema e alvo de interação mínimo de 44 px. O arranjo sugere uma colmeia,
  mas o conteúdo permanece retangular e sem `clip-path`.
- **Seletor de modo** canvas / mosaico / colmeia e de preset de área: controle
  segmentado com o item ativo elevado.
- **Escolha de tamanho**: mini-grade (mosaico) ou mini-favos (colmeia) com
  marcador branco brilhante, no espírito da régua `.ruler` do Focus.
- **Botões**: `.pill-btn` (primário branco com texto escuro), `.round-btn`,
  `.mt-btn` (círculo 38px; vermelho para dispensar).
- **Pontos vivos** `.live-dot` e `.remind-dot`, piscando por troca de classe a
  cada segundo, sem animação contínua (economiza CPU com muitos terminais).

**Movimento**

- Mola da ilha para abrir, fechar, fixar e reencaixar no mosaico ou na
  colmeia, e para a troca de modo (cada terminal voa da posição antiga para a
  nova): resposta
  0,42 s, amortecimento 0,8 ao abrir e 1,0 ao fechar. Mesmo código de mola do
  `island.js`, extraído para um módulo comum.
- Troca de página/modo: `opacity .22s` + `translateY(6px)` com
  `cubic-bezier(0.16, 1, 0.3, 1)`, como `.page`.

**Integração com a ilha (opcional, fase 7).** O Regente publica no socket local
da ilha o estado dos agentes (trabalhando, pedindo permissão, terminou), e a
aba Claude da ilha passa a mostrar os terminais do Regente.

## 3. Arquitetura

```
┌──────────── UI (Tauri/React) ────────────┐
│  Canvas | Mosaico | Colmeia (+ áreas)    │
│  Paleta de comandos, atalhos             │
└───────────────▲──────────────────────────┘
                │ eventos / stream PTY
┌───────────────┴──────── regente-daemon ──┐
│ SessionManager (PTY)  LayoutEngine        │
│ Workspaces/Andares    Roles               │
│ Bus de mensagens (ask/notify)             │
│ FlowRunner            Persistência JSON   │
└───────────────▲──────────────────────────┘
                │ socket Unix (JSON-RPC)
        CLI `regente` / alias `maestri`
        (usada por você e pelos agentes)
```

### 3.1 Modelo de dados

```
Workspace { id, nome, dir, andares[] }
Andar     { id, nome, worktree, modo: canvas|mosaico|colmeia,
            layout_canvas, layout_mosaico, layout_colmeia }
Terminal  { id, nome, role?, comando, dir, maestro: bool,
            tamanho_mosaico, tamanho_colmeia }
Role      { nome, prompt, escopo: global|workspace }
Nota      { id, caminho }
Conexão   { de, para }
LayoutMosaico { preset_areas, areas: [{ id, fixados: [terminal_id] }],
                grade: [{ terminal_id, col, lin, w, h }] }
LayoutColmeia { preset_areas, areas: [{ id, fixados: [terminal_id] }],
                celulas: [{ terminal_id, coluna, linha,
                            tamanho: compacto|normal|foco }] }
```

Os três layouts ficam salvos ao mesmo tempo. Trocar de modo só muda qual deles
a UI desenha; nenhum processo é reiniciado.

### 3.2 Motor de layout do mosaico

- A área de mosaico é uma grade de `N` colunas (padrão 4).
- Cada terminal ocupa `w x h` células conforme o tamanho escolhido.
- Encaixe por bin-packing (first-fit por linhas). Se não cabe, a grade cresce
  e a área rola, ou o terminal é reduzido para o menor tamanho que caiba
  (configurável).
- Arrastar um terminal reordena; o resto se reencaixa.
- Fixar: o terminal sai da grade e ocupa a área 1 inteira.
- Ao voltar para o canvas, as posições do canvas são restauradas do
  `layout_canvas`.

### 3.3 Motor de layout da colmeia

- Células retangulares com cantos contínuos, organizadas em três colunas. A
  célula `foco` ocupa o centro; células `normal` formam pares nas laterais;
  células `compacto` ocupam a faixa acima ou abaixo do foco.
- Encaixe por prioridade: foco primeiro, depois células normais e compactas.
  Arrastar troca posições, e o resto se reencaixa com a mola.
- O terminal sempre usa toda a área interna da célula. Nome, estado e role
  ficam no cabeçalho; atividade, conexões e fixação ficam no rodapé.
- Se não houver largura para três colunas, o layout cai para duas colunas e,
  depois, para uma lista. O conteúdo não é recortado.
- Fixar na Área 1 com `foco-centro`: o terminal vira a célula central grande e
  os demais formam pares ao redor.
- Linguagem visual inspirada nas diretrizes do iPhone: hierarquia clara,
  conteúdo principal sem zoom ou rolagem horizontal, tipografia do sistema,
  materiais translúcidos, controles segmentados e alvos de interação de pelo
  menos 44 px. Referência: https://developer.apple.com/design/ e
  https://developer.apple.com/design/tips/.

### 3.4 Exemplo de fluxo fixo

```yaml
# ~/.config/regente/fluxos/oficina.yaml
nome: oficina
parametros: [task_dir]
andar: Oficina
modo: colmeia            # ou mosaico; os dois layouts são gerados
areas: foco-centro       # na colmeia; no mosaico vira foco-esquerda-60
terminais:
  - nome: "Executor · {{task}}"
    role: Executor
    comando: claude --model opus --effort max
    dir: "{{task_dir}}"
    fixar: 1
  - nome: "Revisor · {{task}}"
    role: Revisor
    comando: claude --model opus --effort max
    dir: "{{task_dir}}"
    tamanho: { mosaico: 2x1, colmeia: normal }
  - nome: testes
    comando: ./gradlew test --continuous
    dir: "{{task_dir}}"
    tamanho: { mosaico: 2x1, colmeia: compacto }
conexoes:
  - ["Executor · {{task}}", "Revisor · {{task}}"]
```

Uso: `regente flow run oficina --task_dir ~/pixforce/platapix/worktrees/x/backend`.

## 4. Fases

| Fase | Entrega | Pronto quando |
|---|---|---|
| 0. Fundação | repo, Tauri, daemon, socket, CLI vazia, `tokens.css` + mola extraídos da Dynamic Island | `regente list` responde do daemon; janela vazia já com o vidro da ilha |
| 1. Terminais | PTY no daemon, xterm.js na UI, persistência | abrir 3 terminais, fechar a UI, reabrir e eles continuam rodando |
| 2a. Mosaico | grade, tamanhos pré-definidos, encaixe, reordenar | criar 6 terminais de tamanhos mistos e nenhum se sobrepõe |
| 2b. Colmeia | células arredondadas, tamanhos compacto/normal/foco, arranjo em torno do foco e troca `mosaico ⇄ colmeia` | os mesmos 6 terminais ficam legíveis nos dois modos, sem reiniciar nenhum, e cada modo volta ao layout em que estava |
| 3. Áreas e fixar | presets de área dos dois modos, `pin/unpin/swap/focus`, atalhos | `regente pin "X" --area 1` funciona no mosaico e na colmeia, e o terminal que estava fixado volta para o conjunto de células |
| 3.5. Comparação | roteiro da seção 4.1 e `regente stats` | os dois modos foram usados por uma semana cada e a decisão está registrada |
| 4. Paridade Maestri | workspaces, andares com worktree, roles, `recruit`, `ask`, `notify`, Modo Maestro | `montar-predio.sh` roda sem alterações |
| 5. Canvas | canvas infinito, notas, conexões, árvore de arquivos, troca de modo | alternar entre canvas, mosaico e colmeia mantém os processos e as três posições |
| 6. Fluxos fixos | YAML, parâmetros, `flow run/list/save` | `montar-predio.sh` reescrito como fluxo e funciona |
| 7. Portal e acabamento | portal (webview + `navigate/evaluate`), paleta, temas, atalhos configuráveis, pacote `.deb`/AppImage | uso diário substituindo o Maestri |
| 8. Configuração | tela de agentes, roles, skills, subagentes, fluxos e atalhos (item 8 da seção 1.2), com backup e desfazer | editar um role e uma skill pela tela, reiniciar o agente e ver o prompt novo valendo; desfazer volta o arquivo anterior |

Ordem pensada para você usar cedo: depois da fase 3 o mosaico e a colmeia já
servem no dia a dia com shells e agentes comuns, mesmo sem canvas. A
comparação (3.5) roda em paralelo com as fases 4 e 5.

### 4.1 Como comparar mosaico e colmeia

Mesmo cenário nos dois modos: o andar Oficina com Executor fixado na área 1,
Revisor, terminal de testes e mais 3 agentes, num monitor só.

| Critério | Como medir |
|---|---|
| Área útil de texto | `regente stats` mostra colunas × linhas de cada terminal e o total na tela |
| Legibilidade | quantos terminais dá para ler sem focar/abrir |
| Achar um terminal | tempo até focar o terminal pedido (atalho, clique ou paleta) |
| Ver quem pede atenção | se o âmbar de "precisa de você" é notado sem procurar |
| Desempenho | FPS na troca de modo e com todos os agentes escrevendo ao mesmo tempo |
| Gosto | qual você deixa ligado quando ninguém está medindo |

Regras:
- Uma semana com cada modo como padrão. O modo atual fica salvo por andar.
- `regente stats --log` grava em `~/.config/regente/stats.jsonl` o tempo em
  cada modo, as trocas de modo e os focos. Fica só local e não grava o
  conteúdo dos terminais.
- No fim, uma nota curta com o resultado em `docs/decisao-mosaico-colmeia.md`.
  Se um modo perder em tudo, ele sai; se cada um ganhar em um uso (exemplo:
  colmeia para visão geral, mosaico para trabalhar), os dois ficam.

## 5. Riscos e decisões em aberto

- **Compatibilidade da CLI**: os roles atuais dependem de `maestri ask` e
  `maestri list`. É preciso mapear a saída exata desses comandos (formato do
  `list`, como o `ask` entrega a mensagem no PTY do destino). Ponto de
  partida: as skills do Maestri instaladas em `~/.claude/skills/`
  (`maestri`, `maestri-manager`, `maestri-chat`, `maestri-portal`,
  `maestri-routines`, `maestri-workspace`) descrevem os comandos que os
  agentes usam.
- **Como o `ask` injeta texto no agente**: o Maestri escreve no PTY do
  destinatário. Precisamos replicar isso sem quebrar a entrada do usuário
  (fila por terminal, enviar só quando o agente estiver ocioso).
- **Skill de gerente**: o Maestri injeta `/maestri-manager` e arquivos
  `.maestri/roles/<id>/CLAUDE.md`/`AGENTS.md`. Vamos gerar arquivos
  equivalentes no mesmo formato.
- **Desempenho do xterm.js** com 10+ terminais visíveis no mosaico: usar
  WebGL e pausar a renderização dos que estão fora da tela.
- **Colmeia e densidade**: o arranjo em volta do foco deixa mais espaço vazio
  que o mosaico. A comparação deve medir colunas × linhas reais do xterm.js;
  se a perda passar de 30% sem ganho claro de localização visual, o modo sai.
- **Licença**: o Maestri é proprietário. Refazemos o comportamento, sem copiar
  código ou assets dele.

## 6. Próximo passo

Fase 0: iniciar o repositório em `~/pixforce/regente` (onde está este plano) e
criar o esqueleto Tauri + daemon + CLI.

## 7. Estado da implementação

| Fase | Entregue | Como foi verificado |
|---|---|---|
| 0. Fundação | workspace Cargo (`regente-core`, `regented`, `regente`, `regente-app`), socket Unix 0600, CLI, daemon que sobe sozinho | `regente list` sobe o daemon e responde |
| 1. Terminais | PTY no daemon (`portable-pty`), tela com `vt100`, histórico de 512 KB numerado para reabrir sem duplicar, xterm.js na janela | terminais seguem rodando com a janela fechada; reabrir mostra o histórico |
| 2a. Mosaico | grade first-fit com tamanhos e crescimento para os vãos, arrastar para trocar | checagem automática: 6 terminais sem sobreposição |
| 2b. Colmeia | célula central + colunas desencontradas, compactas viram cápsulas, troca sem reiniciar processos | checagem automática: o fixado vai para o centro |
| 3. Áreas e fixar | presets dos dois modos, `pin/unpin/swap/focus` na CLI, menu e atalhos | `pin` muda a área 1 e devolve o anterior para a grade |
| 3.5. Comparação | `regente stats` (colunas × linhas reais) e `stats --log` em `stats.jsonl` | saída conferida |
| 4. Paridade Maestri | workspaces, andares com worktree git (criar, pousar, apagar), roles, presets, `recruit`, `--replace`, `ask` (com ask back e `--batch`/`--raw`), `check`, `notify`, notas, `connect`, `arrange`, Modo Maestro | `montar-predio.sh` rodou sem mudança dentro de um terminal Maestro |
| 5. Canvas | canvas infinito, pan/zoom, notas markdown editáveis, árvore de arquivos, portais, conexões arrastáveis | screenshot e checagem automática |
| 6. Fluxos fixos | YAML com parâmetros, `{{task}}` automático, roles, andar, modo, áreas, notas, fixações e conexões; `partitura` vira fluxo | `flow run oficina --task_dir …` montou o andar |
| 7. Portal e acabamento | portais como janelas WebKit controladas pela CLI (`snapshot`, `click`, `fill`, `type`, `key`, `evaluate`, `wait`, `screenshot`, `resize`, `ua`, logs…), paleta, tema claro/escuro, atalhos, `.deb` e instalação local | portal testado de ponta a ponta no app real (Xvfb) |
| 8. Configuração | Ajustes com agentes, roles, skills, subagentes, fluxos, atalhos e aparência; backup antes de gravar, desfazer, aviso de conflito, confirmação ao apagar | teste de conflito, desfazer e bloqueio de caminhos fora das pastas permitidas |

**Desvios do plano**

- Stack: GTK 3 + WebKitGTK via `wry` (igual à Dynamic Island) no lugar de Tauri,
  e HTML/CSS/JS sem build no lugar de React. Mesmo motor de página, sem
  ferramenta extra.
- Visual: inspirado no iPhone (cores do sistema, materiais, controles
  segmentados, listas agrupadas, alertas e paleta tipo Spotlight), mantendo a
  cápsula com olhos da Dynamic Island como indicador de atividade.
- Arquivos de role em `<projeto>/.regente/roles/<ID>/` (mesmo formato do Maestri),
  porque `.maestri` é a pasta do Maestri de verdade (em `~` ela guarda os dados
  dele).
- Colmeia com células retangulares arredondadas (decisão da rodada do protótipo).

**Ficou de fora**

- Bands, contas (`--account`), Maestri Chat, portais de Android, `--pull-request`,
  grupos/pastas de workspaces na barra lateral.
- Portais dentro do canvas (abrem em janelas próprias), `portal upload/drag`.
- Integração com a Dynamic Island.
