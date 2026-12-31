nu=$1; bad=0; H=$(cd "$(mktemp -d)" && pwd -P); P="$H/Library/Application Support/nushell"; D="$H/.config/nushell"
dir(){ env -u XDG_CONFIG_HOME HOME="$H" "$@" "$nu" -c '$nu.default-config-dir'; }
t(){ got=$(dir "${@:3}"); if [ "$got" = "$2" ]; then echo "ok: $1"; else echo "BAD: $1: $got, not $2"; bad=1; fi; }
t "nothing there" "$P"
mkdir -p "$D"; echo '$env.FROM = "dot"' > "$D/config.nu"
t "only .config" "$D"
[ "$(env -u XDG_CONFIG_HOME HOME="$H" "$nu" -i -c '$env.FROM')" = dot ] && echo "ok: config.nu is read" || { echo "BAD: config.nu"; bad=1; }
rm -rf "$H/Library"; mkdir -p "$P/vendor/autoload"; t "only data in the platform dir" "$D"
echo > "$P/config.nu"; t "both" "$P"
t "XDG wins" "$H/x/nushell" XDG_CONFIG_HOME="$H/x"
mkdir -p "$H/m"; rm -rf "$D"; mv "$P" "$D"; t "after moving the folder" "$D"
exit $bad
