open Lean in
macro "foo" x : term => quote $x

elab "bar" : command => pure ()

run_cmd do
  let p := IO.Process.spawn

#eval 1 + 1

theorem t : True := trivial
