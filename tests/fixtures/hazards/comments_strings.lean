-- theorem fake : sorry native_decide axiom #exit
/-
set_option maxHeartbeats 0
#exit
sorry
-/
def real : True := by
  trivial  -- sorry must not fire here
def s : String := "sorry native_decide #exit set_option"
