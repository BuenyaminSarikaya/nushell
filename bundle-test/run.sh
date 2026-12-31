# run.sh <app>: run a bundled program and check what it prints
app=$1; [ -e "$app" ] || app=$app.exe; ls -la "$app"; bad=0
t(){ want=$1; shift; got=$("$app" "$@" 2>&1 </dev/null | tr -d '\r'); case $got in *"$want"*) echo "ok: $*";; *) echo "BAD: $* -> $got"; bad=1;; esac; }
t "hi Ann" Ann; t "sub" Ann; t '[a, "b c"]' list a "b c"; t "Say hello" --help; t oops fail; t "git version" ext
if [ "$(uname)" = Darwin ]; then
  codesign -v --strict "$app" && echo "ok: signature"; codesign -dv "$app" 2>&1 | head -8
  cp "$app" resigned; codesign -f -s - resigned && codesign -v --strict resigned && app=$PWD/resigned && t "hi Ann" Ann && echo "ok: signed again"
fi
exit $bad
