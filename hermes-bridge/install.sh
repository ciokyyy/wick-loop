#!/bin/sh
# Copy the bridge to where Hermes, Wick and the shell load it. `install.sh --check` only reports what differs.
set -eu
cd "$(dirname "$0")"
rc=0
put() { # put <mode> <file here> <live file>
    cmp -s "$2" "$3" && return
    if [ "${check:-}" ]; then echo "differs: $3"; rc=1; return; fi
    install -D --backup=simple -m "$1" "$2" "$3"
    echo "installed: $3"
}
case "${1:-}" in
    --check) check=1 ;;
    "") ;;
    *) echo "usage: install.sh [--check]" >&2; exit 2 ;;
esac
hermes="${HERMES_HOME:-$HOME/.hermes}/plugins/wick-bridge"
wick="${XDG_CONFIG_HOME:-$HOME/.config}/emberloop-rs/plugins/hermes-bridge"
put 644 hermes-plugin/__init__.py "$hermes/__init__.py"
put 644 hermes-plugin/plugin.yaml "$hermes/plugin.yaml"
put 644 wick-plugin/plugin.json "$wick/plugin.json"
put 755 wick-plugin/bin/hermes_bridge_mcp.py "$wick/bin/hermes_bridge_mcp.py"
put 644 wick-plugin/skills/hermes-bridge/SKILL.md "$wick/skills/hermes-bridge/SKILL.md"
put 755 bin/hermes-wake "$HOME/.local/bin/hermes-wake"
put 755 bin/wick-say "$HOME/.local/bin/wick-say"
put 755 bin/wick-brake "$HOME/.local/bin/wick-brake"
bridge_home="${HERMES_HOME:-$HOME/.hermes}/wick-bridge"
token="$bridge_home/token"
if [ -s "$token" ]; then
    if [ "$(stat -c %a "$token")" != "600" ]; then
        if [ "${check:-}" ]; then echo "differs: $token (perms not 600)"; rc=1
        else chmod 600 "$token"; echo "chmod 600: $token"; fi
    fi
elif [ "${check:-}" ]; then
    echo "differs: $token (missing; run install.sh)"; rc=1
else
    mkdir -p "$bridge_home"
    tmp="$token.tmp.$$"
    (umask 077; set -C; head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$tmp") || { echo "cannot create token temp file" >&2; exit 1; }
    if ln "$tmp" "$token" 2>/dev/null; then
        echo "created listener token: $token"
    elif [ ! -s "$token" ]; then  # an empty file from a crashed first create: take it over once
        rm -f "$token"; ln "$tmp" "$token" 2>/dev/null || echo "listener token already exists, kept: $token"
    else
        echo "listener token already exists, kept: $token"
    fi
    rm -f "$tmp"
    chmod 600 "$token"
    [ "$(stat -c %a "$token")" = "600" ] || { echo "listener token perms are not 600 after install: $token" >&2; exit 1; }
    case "$(wc -c < "$token" | tr -d ' ')" in 64) ;; *) echo "listener token is not 64 chars after install: $token" >&2; exit 1;; esac
fi
exit $rc
