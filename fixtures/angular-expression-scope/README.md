# Structural and explicit-template scopes

Both external owners share the same template, while both inline owners repeat it with physical
source lines. Each pair includes an owner declaring the hidden local names and another omitting
them. The graph must retain the same component reads with no unknown-member rows for locals.

The forms include a same-name conditional alias, iterable and tracking reads on distinct lines,
ordinary shorthand host bindings, explicit-template inputs/events, event-only `$event`, visible
references, nested aliases, scope exit and a hidden loop item. The cache tests replace both
persisted scan shapes with prior-build facts, then check warm reuse and external/inline edits.
