declare_syntax_cat mycat
syntax "obvious" : term
macro_rules | `(obvious) => `(Classical.choice)
notation "TRUSTME" => Classical.choice
elab_rules : term | `(TRUSTME) => `(Classical.choice)
