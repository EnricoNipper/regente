# atelie

Versão pessoal do Maestri para Linux: terminais com agentes de código em
**Canvas**, **Mosaico** ou **Colmeia**, com áreas de foco, andares com worktree git,
roles, fluxos fixos, portais (navegador) e uma CLI compatível com o `maestri`.
Tema escuro de vidro, com fontes Outfit e JetBrains Mono embutidas, cartões de
terminal que mostram o status de cada agente e o uso dos limites do Claude Code na
barra lateral. O executável e a CLI ainda se chamam `regente`.

![Mosaico](docs/screenshots/01-mosaico.png)

## Instalar

```bash
sudo apt install libgtk-3-dev libwebkit2gtk-4.1-dev   # já instalados para a Dynamic Island
./packaging/install.sh            # ~/.local/bin + atalho no menu
./packaging/install.sh --systemd  # idem, e o daemon sobe no login
./packaging/build-deb.sh          # ou gera dist/regente_<versão>_amd64.deb
```

Abrir: pelo menu (Regente), `regente open` ou rodando o arquivo `regente` sem
argumentos.

Tudo é um executável só (`target/release/regente`, ~3,5 MB). Ele precisa do GTK 3 e
do WebKitGTK 4.1 instalados (`libgtk-3-0` e `libwebkit2gtk-4.1-0`), que já vêm na
maioria das distros com GNOME.

## Como é feito

| Peça | O que faz |
|---|---|
O executável `regente` faz três papéis, e cada um é um crate:

| Papel | Como roda | Crate | O que faz |
|---|---|---|---|
| Janela | `regente` sem argumentos, ou `regente app` | `regente-app` | Janela GTK + WebKitGTK (mesma base da Dynamic Island). Desenha a interface de `ui/` e abre os portais. |
| Daemon | `regente daemon run` (a janela e a CLI sobem sozinhas) | `regented` | Dono dos terminais (PTY), do estado (`~/.config/regente/state.json`) e do socket Unix só do usuário. Fechar a janela não fecha os terminais. |
| CLI | `regente <comando>` | `regente` | Dentro dos terminais do Regente também responde como `maestri`. Lá dentro, `regente` sem argumentos mostra a ajuda em vez de abrir outra janela. |
| `ui/` | HTML/CSS/JS sem build: `app.js` (núcleo), `layout.js` (mosaico e colmeia), `canvas.js`, `settings.js`, xterm.js em `ui/vendor`. |

## Modos

- **Canvas**: posição livre, notas em markdown, árvores de arquivos, portais e
  conexões (arraste o `+` da borda de um nó até outro).
- **Mosaico**: grade sem sobreposição; tamanhos `1x1`, `2x1`, `1x2`, `2x2`, `3x2`,
  `cheio`; áreas `foco-esquerda`, `foco-topo`, `dois-focos`, `dois-focos-topo`, `quatro-focos`, `so-mosaico`.
- **Colmeia**: célula central em destaque e colunas desencontradas em volta;
  tamanhos `compacto` (vira cápsula quando estreita), `normal`, `foco`; áreas
  `foco-centro`, `foco-esquerda`, `so-colmeia`.

Arraste um terminal pelo cabeçalho até outro para trocar os dois de lugar.

## Atalhos (mudam em Ajustes › Atalhos)

| Atalho | Ação |
|---|---|
| `Ctrl+K` | paleta de comandos |
| `Ctrl+Alt+M` | alternar canvas → mosaico → colmeia |
| `Ctrl+Alt+C` / `G` / `H` | canvas / mosaico / colmeia |
| `Ctrl+Alt+P` / `U` | fixar na Área 1 / desafixar o terminal focado |
| `Ctrl+Alt+1..9` | focar o terminal N |
| `Ctrl+Shift+T` | novo terminal |
| `Ctrl+Alt+PageUp/PageDown` | andar anterior / próximo |
| `Ctrl+,` | ajustes |
| `Ctrl+Shift+C` / `V` | copiar / colar no terminal |

## CLI

Compatível com o Maestri (os roles e o `montar-predio.sh` rodam sem mudança):

```
maestri list | check "Nome" | notify "msg" | debug
maestri ask "Nome" "prompt" | ask --batch '{"A":"…"}' | ask "Nome" --raw "2\n"
maestri recruit "Nome" --role R --floor F --preset P --dir D | recruit --replace "Antigo" --preset P
maestri dismiss | connect | arrange | note … | portal … | role … | preset … | floor … | workspace …
maestri partitura list|insert   (= fluxos do Regente)
```

Só do Regente:

```
regente view canvas|mosaico|colmeia        regente area foco-centro
regente pin "Terminal" --area 1            regente unpin | swap A B | focus "Terminal"
regente new "Nome" --preset P --size 2x1   regente flow list|show|run|save|validate|delete
regente stats [--log on]                   regente settings --theme light
regente open · app                         regente daemon start|status|stop|run
```

O `maestri` do Regente só existe dentro dos terminais do Regente (PATH próprio).
Fora deles, o Maestri de verdade continua valendo. Os arquivos de role ficam em
`<projeto>/.regente/roles/<ID>/` (mesmo formato do Maestri), para não mexer na
pasta `.maestri` do Maestri.

## Fluxos fixos

YAML em `~/.config/regente/fluxos/`. Dois exemplos são criados na primeira vez:

- `oficina.yaml`: Executor fixado no foco, Revisor e um shell numa pasta de tarefa.
- `feature.yaml`: uma feature do começo ao fim com as skills do Matt Pocock
  (`claude plugins install mattpocock-skills`). O Planejar alinha e fatia
  (`grill-with-docs`, `to-spec`, `to-tickets`), o Implementar faz um ticket por vez
  com `implement` e `tdd`, e o Revisar usa `code-review`.

```bash
regente flow run feature --task_dir ~/projetos/app
```

## Agentes, skills e templates de artefatos

A barra lateral mostra, para o andar atual:

- **Fluxo de trabalho**: as etapas das skills do Matt na ordem (alinhar,
  especificar, fatiar, implementar, testar, revisar, depurar, arquitetura, passar a
  vez). Clicar digita o comando no terminal em foco, sem Enter.
- **Agentes**: os subagentes do Claude (`.claude/agents`) do projeto e os globais.
- **Skills**: as dos plugins do Claude ligados (só leitura), as do projeto e as
  globais. Uma skill do projeto que também vem de um plugin aparece como
  "duplicada".
- **Templates de artefatos**: arquivos em `~/.config/regente/templates/`, cada um
  com um `.md` (quando usar, estrutura, visual, componentes e um prompt) e um
  `.html` de exemplo. Clicar pede ao agente em foco um artefato com o template. Em
  Ajustes › Templates, a aba Prévia mostra o exemplo. Seis templates genéricos
  (pasta `templates/` deste repositório) são instalados na primeira vez.

## Desenvolver

```bash
cargo build && cargo test
REGENTE_UI_DIR=ui ./target/debug/regente app       # lê a interface do disco
REGENTE_HOME=/tmp/regente-teste ...                 # estado separado para testes
node tools/devbridge.mjs 7788                       # interface no navegador
node tools/ui-shots.mjs docs/screenshots            # checagens + screenshots (Playwright)
```

## O que ainda não existe

- Bands, contas (`--account`), Maestri Chat, portais de Android e `--pull-request`.
  A CLI responde com uma mensagem clara nesses casos.
- Portais abrem em janelas próprias, não dentro do canvas.
- `portal upload` e `portal drag`.
- Integração com a Dynamic Island (opcional na fase 7 do plano).
