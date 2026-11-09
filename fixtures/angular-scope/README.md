# Angular view scopes

The external template has two component owners and an equivalent literal inline template.
Loop, conditional, let and reference declarations collide with component members.
The body preserves real component roots, sibling reads and missing-member diagnostics.
The plain template's reference is outside its child view; its child's reference stays inside.
