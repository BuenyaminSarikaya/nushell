print (version | select version allocator build_target | to nuon)
mkdir leakdir; cd leakdir
for i in 0..<40 { mkdir $"dir($i)"; for j in 0..<40 { "x" | save $"dir($i)/a-file-with-a-somewhat-longer-name-($j).txt" } }
def memory [] { ps --long | where pid == $nu.pid | first | [$in.mem $in.virtual] }
def show [name: string, code: closure] {
  print $"== ($name)"
  for round in 1..10 {
    do $code
    let m = memory
    print $"round ($round): resident ($m.0) virtual ($m.1)"
  }
}
show "issue 2.1: ls ...(glob **/*)" { ls ...(glob **/*) | ignore }
show "issue 2.2: 0..500 | each { ls }" { seq 0 500 | each { ls } | ignore }
show "par-each" { for _ in 1..60 { seq 1 2000 | par-each {|x| [$x ($x | into string) {a: $x}] } | ignore } }
