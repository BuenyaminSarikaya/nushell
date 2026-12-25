print (version | select version allocator build_target | to nuon)
mkdir leakdir; cd leakdir
for i in 0..<1500 { touch $"a-file-with-a-somewhat-longer-name-($i).txt" }
def memory [] { ps --long | where pid == $nu.pid | first | [$in.mem $in.private?] }
def show [name: string, code: closure] {
  print $"== ($name)"
  for round in 1..12 {
    for _ in 1..40 { do $code }
    let m = memory
    print $"round ($round): resident ($m.0) private ($m.1)"
  }
}
show "ls" { ls | ignore }
show "ls with many patterns" { ls ...(glob *7*) | ignore }
show "par-each" { 1..2000 | par-each {|x| [$x ($x | into string) {a: $x}] } | ignore }
show "json" { 1..3000 | each {|x| {a: $x, b: [1 2 3], c: "text"} } | to json | from json | ignore }
