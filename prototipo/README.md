# Protótipo visual do Regente

Protótipo estático em HTML/CSS/JavaScript para avaliar o produto antes da
implementação. Não abre terminais reais nem grava configurações.

## Abrir

```bash
xdg-open ~/pixforce/regente/prototipo/index.html
```

Também funciona abrindo `index.html` diretamente em qualquer navegador.

## Interações

- `1`, `2`, `3`: Canvas, Mosaico e Colmeia.
- `Ctrl+Alt+M`: alterna os três modos.
- `Ctrl+K` ou `+ Terminal`: abre a criação de terminal.
- Avatar `EN`: abre Configurações.
- Clique duplo num terminal: simula fixar na Área 1.
- Parâmetros para cenas reproduzíveis:
  - `index.html?modo=mosaico`
  - `index.html?modo=colmeia`
  - `index.html?modo=canvas`
  - `index.html?modo=mosaico&modal=terminal`
  - `index.html?modo=mosaico&modal=config`

## Screenshots

Os PNGs prontos ficam em `screenshots/`. Para recriá-los:

```bash
./shot.sh
```

As cenas usam os mesmos seis terminais para deixar clara a diferença de área
útil entre Mosaico e Colmeia. Os números na barra inferior são ilustrativos;
a implementação real deverá medi-los pelo tamanho do PTY/xterm.js.
