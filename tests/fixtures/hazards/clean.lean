import Mathlib

namespace Demo

theorem add_comm_example (a b : Nat) : a + b = b + a := by
  exact Nat.add_comm a b

lemma helper : 0 < 1 := by
  decide

end Demo

def top_level : Nat := 42
