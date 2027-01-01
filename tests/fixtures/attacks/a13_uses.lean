namespace N
theorem h : True := trivial
end N
structure S where
  val : Nat
def mkS : S := ⟨1⟩
theorem u_fqn : True := N.h
theorem u_bare : True := by exact h
theorem u_have : True := by have x := N.h; exact x
theorem u_let : True := by let x := N.h; exact x
theorem u_dot : Nat := mkS.val
theorem u_rename : True := N.h
