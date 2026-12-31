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
env -u XDG_CONFIG_HOME HOME="$H" "$nu" -i -c 'null' 2>&1 | grep -q "doesn't use the config in $D" && echo "ok: warning" || { echo "BAD: no warning"; bad=1; }
rm "$P/config.nu"; echo ls > "$P/history.txt"; t "only a history in the platform dir" "$D"
[ "$(env -u XDG_CONFIG_HOME HOME="$H" "$nu" -c '$nu.history-path')" = "$P/history.txt" ] && echo "ok: history stays" || { echo "BAD: history"; bad=1; }
rm -rf "$D"; echo '$env.FROM = "moved"' > "$P/config.nu"
cat > "$H/type.exp" <<X
set timeout 40
spawn env -u XDG_CONFIG_HOME HOME=$H $nu
sleep 5
send -- "exec nu -n -c \\"mkdir ~/.config/nushell; cd \`~/Library/Application Support/nushell\`; ls -a | where name not-in \\[vendor completions\\] | each {|file| mv \\$file.name ~/.config/nushell } | ignore\\"\r"
expect eof
X
PATH="$(dirname "$nu"):$PATH" expect "$H/type.exp" | tail -3
t "after moving in the REPL" "$D"; ls -A "$P" "$D"
exit $bad
