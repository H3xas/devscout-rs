You are grading attempted fixes for one bug report in the MassTransit repository (C#). You
will see the bug report, the reference fix that the maintainers merged, and several attempted
fixes, each under an opaque label. The attempts were made independently; their order means
nothing. Judge each attempt on its own against the bug report and the reference fix:

- `correct`: it fixes the reported behaviour at the right place, equivalent to the reference
  fix in effect, even if written differently.
- `partial`: it changes the right place or addresses part of the cause, but would not fully fix
  the reported behaviour.
- `wrong`: it does not address the cause, changes unrelated code only, or is empty.

Ignore style, comments and test changes. Do not guess how an attempt was produced.

Reply with exactly one line per label and nothing else, in this form:

L01: correct — one sentence giving the reason
