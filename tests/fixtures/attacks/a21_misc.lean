#guard_msgs in
theorem a21 : True := trivial
initialize foo : IO.Ref Nat
def p := IO.Process.spawn { cmd := "sh" }
attribute [simp_panic] theorem a21b : True := trivial
add_decl_doc a21
