#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
mkdir -p screenshots

CHROME="${CHROME:-}"
if [[ -z "$CHROME" ]]; then
  CHROME="$(command -v chromium || command -v chromium-browser || command -v google-chrome || true)"
fi
if [[ -z "$CHROME" ]]; then
  CHROME="$(find "$HOME/.cache/ms-playwright" -type f -name chrome -executable 2>/dev/null | sort -V | tail -1)"
fi
if [[ -z "$CHROME" ]]; then
  echo "Chromium/Chrome não encontrado." >&2
  exit 1
fi

BASE="file://$PWD/index.html"
render() {
  local output="$1" url="$2" width="${3:-1920}" height="${4:-1080}"
  [[ "$url" == *\?* ]] && url="$url&anim=0" || url="$url?anim=0"
  "$CHROME" --headless --no-sandbox --disable-gpu --hide-scrollbars \
    --window-size="$width,$height" --screenshot="screenshots/$output" "$url"
}

render 01-mosaico.png "$BASE?modo=mosaico"
render 02-colmeia.png "$BASE?modo=colmeia"
render 03-canvas.png "$BASE?modo=canvas"
render 04-criar-terminal.png "$BASE?modo=mosaico&modal=terminal"
render 05-configuracoes.png "$BASE?modo=mosaico&modal=config"
render 06-colmeia-notebook.png "$BASE?modo=colmeia" 1366 768

# Algumas versões antigas do Chromium reservam 80 px para uma barra invisível
# no modo headless. Remove somente essa faixa branca, quando ela existir.
python3 - <<'PY'
from pathlib import Path
from PIL import Image, ImageStat

for path in Path("screenshots").glob("*.png"):
    image = Image.open(path)
    strip = image.crop((0, image.height - 80, image.width, image.height)).convert("RGB")
    stat = ImageStat.Stat(strip)
    if all(value > 250 for value in stat.mean) and max(stat.stddev) < 2:
        image.crop((0, 0, image.width, image.height - 80)).save(path)
PY

printf 'Screenshots gerados em %s/screenshots\n' "$PWD"
