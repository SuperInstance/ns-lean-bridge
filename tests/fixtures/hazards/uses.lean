namespace G

def base : Nat := 1

theorem uses_base : base = base := rfl

end

theorem outside : Nat := G.base
