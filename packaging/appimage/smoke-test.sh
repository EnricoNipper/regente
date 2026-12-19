#!/usr/bin/env bash
# Smoke test for the AppImage under Xvfb, with its own REGENTE_HOME and an empty
# environment (env -i), so it never talks to a Regente that is already running:
#   1. opens the window; `daemon status` must say "interface conectada: sim"
#   2. creates a Shell terminal and runs `maestri list` and `env` in it; its environment
#      must match a plain login shell's (none of the AppImage's variables)
#   3. opens a portal on https://example.com; `portal info` must show "Example Domain"
#   4. closes the window (SIGTERM: there is no window manager); the daemon and the
#      terminal must stay up
#   5. stops the test daemon (after checking its REGENTE_HOME)
#
#   packaging/appimage/smoke-test.sh [dist/Regente-x86_64.AppImage]
#
# Needs xvfb-run (xvfb + xauth); uses dbus-run-session when available. Without FUSE
# (e.g. in Docker), run it with APPIMAGE_EXTRACT_AND_RUN=1.
set -uo pipefail

appimage=$(readlink -f "${1:-dist/Regente-x86_64.AppImage}")
[[ -x $appimage ]] || { echo "erro: $appimage não existe ou não é executável" >&2; exit 2; }
root=$(mktemp -d /tmp/regente-appimage-teste-XXXXXX)
mkdir -m 700 "$root/xdg-run"
fails=0
ok() { echo "   ok     $*"; }
fail() { echo "   FALHA  $*"; fails=$((fails + 1)); }
# (the runtime prints a line per file when it reuses an extracted copy)
indent() { grep -v 'File exists and file size matches, skipping' | sed 's/^/            /'; }

# the only variables the test processes get
user=${USER:-$(id -un)}
envs=(
    HOME="$HOME" USER="$user" LOGNAME="$user" SHELL=/bin/bash LANG="${LANG:-C.UTF-8}"
    TERM=xterm-256color PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
    REGENTE_HOME="$root" XDG_RUNTIME_DIR="$root/xdg-run" NO_AT_BRIDGE=1
    # session values that must reach the terminals unchanged
    XDG_DATA_DIRS=/usr/local/share:/usr/share GDK_BACKEND=wayland,x11 GTK_IM_MODULE=ibus
)
extract=${APPIMAGE_EXTRACT_AND_RUN:-}
# NO_CLEANUP: the window, the daemon and every CLI call share the same extracted copy
[[ -n $extract ]] && envs+=(APPIMAGE_EXTRACT_AND_RUN=1 NO_CLEANUP=1)
run() { env -i "${envs[@]}" "$@"; }
cli() { run "$appimage" "$@"; }
wait_for() { # seconds command...
    local tries=$(($1 * 4)) i
    shift
    for ((i = 0; i < tries; i++)); do
        "$@" && return 0
        sleep 0.25
    done
    return 1
}
alive() { kill -0 "$1" 2>/dev/null; }
dead() { ! kill -0 "$1" 2>/dev/null; }
env_of() { tr '\0' '\n' < "/proc/$1/environ" 2>/dev/null | sed -n "s/^$2=//p"; }
# the regente process of the window: the launched pid itself, or its child when the
# runtime extracts instead of mounting
window_pid() {
    local p q
    p=$(cat "$root/window.pid" 2>/dev/null) || return 1
    for q in $p $(pgrep -P "$p"); do
        [[ $(readlink "/proc/$q/exe" 2>/dev/null) == */usr/bin/regente ]] && { echo "$q"; return 0; }
    done
    return 1
}
mounted() { grep -q " $1 " /proc/mounts; }
unmounted() { ! mounted "$1"; }

echo "== AppImage: $appimage ($(du -h "$appimage" | cut -f1))"
echo "== estado do teste: $root"

echo "1. janela e daemon"
dbus=()
command -v dbus-run-session >/dev/null && dbus=(dbus-run-session --)
run xvfb-run -a -s "-screen 0 1600x1000x24" "${dbus[@]}" \
    sh -c 'echo $$ > "$1"; exec "$2"' sh "$root/window.pid" "$appimage" > "$root/window.log" 2>&1 &
xvfb=$!
ui_up() { cli daemon status 2>/dev/null | grep -q 'interface conectada: sim'; }
if wait_for 90 ui_up; then ok "daemon status: interface conectada: sim"; else fail "a interface não conectou (veja $root/window.log)"; fi
cli daemon status 2>&1 | indent
daemon=$(cli daemon status 2>/dev/null | sed -n 's/^daemon pid: \([0-9]*\).*/\1/p')
window=$(window_pid)
w_appdir=$(env_of "$window" APPDIR)
d_appdir=$(env_of "$daemon" APPDIR)
echo "            janela: pid $window, APPDIR=$w_appdir, pasta $(readlink "/proc/$window/cwd")"
echo "            daemon: pid $daemon, APPDIR=$d_appdir, pasta $(readlink "/proc/$daemon/cwd")"
[[ $(cli daemon status 2>/dev/null | sed -n 's/^cli: //p') == "$appimage" ]] && ok "o daemon usa o arquivo .AppImage como CLI" || fail "a CLI do daemon não é o .AppImage"
if [[ -z $extract ]]; then
    [[ -n $d_appdir && $d_appdir != "$w_appdir" ]] && ok "o daemon tem montagem própria" || fail "o daemon roda na montagem da janela"
fi

echo "2. terminal Shell"
cli new Shell --preset Shell | indent
cli ask Shell --raw "env | LC_ALL=C sort > '$root/term-env.txt'; maestri list > '$root/term-list.txt' 2>&1; env | grep -E 'LD_LIBRARY_PATH|GTK_|APPDIR' > '$root/term-grep.txt'; readlink -f \"\$(command -v maestri)\" > '$root/term-maestri.txt'; echo feito > '$root/term-done.txt'\\n" > /dev/null
if wait_for 30 test -s "$root/term-done.txt"; then ok "os comandos rodaram no terminal"; else fail "o terminal não rodou os comandos"; cli check Shell 2>&1 | indent; fi
grep -q Shell "$root/term-list.txt" 2>/dev/null && ok "maestri list no terminal:" || fail "maestri list no terminal:"
indent < "$root/term-list.txt"
echo "            env | grep -E 'LD_LIBRARY_PATH|GTK_|APPDIR' no terminal:"
indent < "$root/term-grep.txt"
# the same login shell outside Regente, for comparison
run bash -l -i -c "env | LC_ALL=C sort > '$root/ref-env.txt'" > /dev/null 2>&1
pattern='^(LD_LIBRARY_PATH|GTK_|GDK_|GIO_|GSETTINGS_|GI_TYPELIB_PATH|XDG_DATA_DIRS|PATH|APPDIR|APPIMAGE|ARGV0|OWD|REGENTE_HOST_)'
if diff <(grep -E "$pattern" "$root/ref-env.txt" | grep -v '^PATH=') <(grep -E "$pattern" "$root/term-env.txt" | grep -v '^PATH=') > "$root/env.diff"; then
    ok "o ambiente do terminal é o mesmo de um shell de login fora do Regente"
else
    fail "o ambiente do terminal difere de um shell de login:"
    indent < "$root/env.diff"
fi
term_path=$(sed -n 's/^PATH=//p' "$root/term-env.txt")
# the login shell's rc files may change PATH too; what matters is the shim being there
# and nothing from the AppImage
if [[ ":$term_path:" == *":$root/data/bin:"* && $term_path != *"/.mount_"* && $term_path != *appimage_extracted* ]]; then
    ok "PATH do terminal tem o atalho do Regente e nada do AppImage"
else
    fail "PATH do terminal: $term_path"
fi
[[ $(cat "$root/term-maestri.txt" 2>/dev/null) == "$appimage" ]] && ok "maestri no terminal -> o arquivo .AppImage" || fail "maestri no terminal -> $(cat "$root/term-maestri.txt" 2>/dev/null)"

echo "3. portal"
cli portal create https://example.com Exemplo 2>&1 | indent
title_ok() { cli portal info Exemplo 2>/dev/null | grep -q 'Example Domain'; }
if wait_for 60 title_ok; then ok "portal info mostra Example Domain"; else fail "o portal não carregou"; fi
cli portal info Exemplo 2>&1 | indent

echo "4. fechar a janela"
kill -TERM "$window"
if wait_for 20 dead "$window"; then ok "janela fechada (pid $window)"; else fail "a janela não fechou"; fi
if [[ -z $extract && -n $w_appdir ]]; then
    wait_for 10 unmounted "$w_appdir" && ok "a montagem da janela foi desfeita" || fail "a montagem da janela continua ($w_appdir)"
    mounted "$d_appdir" && ok "a montagem do daemon continua" || fail "a montagem do daemon sumiu"
fi
st=$(cli daemon status 2>&1)
if grep -q "daemon pid: $daemon " <<< "$st" && grep -q 'interface conectada: não' <<< "$st"; then
    ok "o daemon continua de pé (pid $daemon), interface conectada: não"
else
    fail "daemon depois de fechar a janela:"
    indent <<< "$st"
fi
cli ask Shell --raw "maestri list > '$root/term-list2.txt' 2>&1; echo vivo > '$root/term-alive.txt'\\n" > /dev/null
if wait_for 20 test -s "$root/term-alive.txt" && grep -q Shell "$root/term-list2.txt"; then
    ok "o terminal e o maestri continuam funcionando"
else
    fail "o terminal parou de responder"
fi

echo "5. parar o daemon de teste"
if [[ -n $daemon ]] && [[ $(env_of "$daemon" REGENTE_HOME) == "$root" ]]; then
    kill -TERM "$daemon"
    wait_for 15 dead "$daemon" && ok "daemon de teste parado" || fail "o daemon de teste não parou"
else
    fail "o pid '$daemon' não é o daemon deste teste; não parei nada"
fi
alive "$xvfb" && kill "$xvfb" 2>/dev/null
wait 2>/dev/null

if ((fails == 0)); then
    echo "== tudo certo (logs em $root)"
else
    echo "== $fails falha(s); logs em $root (window.log, data/regented.log)"
fi
exit $((fails > 0))
