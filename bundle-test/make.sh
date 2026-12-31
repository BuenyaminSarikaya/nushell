# make.sh <nu> <output> [flags]: bundle a small project, then remove its files
set -e
nu=$1 out=$2; shift 2
mkdir -p "$(dirname "$out")" proj/bin proj/lib
printf 'use ../lib/greet.nu\nuse ../lib\nuse std/assert\nsource consts.nu\n# Say hello\ndef main [name = "world"] { assert ($WHO == "consts"); greet hi $name; lib sub; print $env.CURRENT_FILE }\ndef "main list" [...rest] { $rest | to nuon }\ndef "main fail" [] { error make {msg: "oops"} }\ndef "main ext" [] { ^git --version }\n' > proj/bin/app.nu
echo 'export def hi [n] { print $"hi ($n)" }' > proj/lib/greet.nu
echo 'export use x.nu sub' > proj/lib/mod.nu
echo 'export def sub [] { print sub }' > proj/lib/x.nu
echo 'const WHO = "consts"' > proj/bin/consts.nu
"$nu" "$@" --bundle "$out" proj/bin/app.nu
rm -r proj
