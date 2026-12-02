#!/usr/bin/env bash
# Instala o Regente só para o seu usuário (nada vai para /usr):
#   ~/.local/bin/regente (um executável só: janela, daemon e CLI)
#   ~/.local/share/applications/regente.desktop + ícone
#   ~/.config/systemd/user/regented.service (opcional: --systemd)
# Não instala um `maestri` global: o atalho `maestri` só existe dentro dos
# terminais do Regente, então o Maestri de verdade continua funcionando.
set -euo pipefail
cd "$(dirname "$0")/.."

systemd=0
[[ "${1:-}" == "--systemd" ]] && systemd=1

cargo build --release
bin="$HOME/.local/bin"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$bin" "$apps" "$icons"
install -m 755 target/release/regente "$bin/regente"
# binários da versão com três executáveis; um daemon antigo em execução segue
# funcionando até ser reiniciado
rm -f "$bin/regented" "$bin/regente-app"
install -m 644 ui/icon.svg "$icons/regente.svg"
sed "s|@BIN@|$bin|g" packaging/regente.desktop > "$apps/regente.desktop"

if (( systemd )); then
  unit="$HOME/.config/systemd/user"
  mkdir -p "$unit"
  sed "s|@BIN@|$bin|g" packaging/regented.service > "$unit/regented.service"
  systemctl --user daemon-reload
  systemctl --user enable --now regented.service
  echo "daemon como serviço: systemctl --user status regented"
fi

echo "Regente instalado em $bin. Abra pelo menu (Regente) ou rode: regente open"
case ":$PATH:" in *":$bin:"*) ;; *) echo "aviso: $bin não está no PATH";; esac
