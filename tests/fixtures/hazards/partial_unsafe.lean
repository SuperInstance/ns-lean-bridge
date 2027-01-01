partial def loop : Nat → Nat
  | 0 => 0
  | n + 1 => loop n

unsafe def raw_read (p : UIntPtr) : UInt8 := 0

def safe_fn (x : Nat) : Nat := x
