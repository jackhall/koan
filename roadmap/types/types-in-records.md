# Types held in record values

A type-named field of a record value holds a type, and reads back as one.

**Problem.** A type-named field of a record value need not hold a type, and a
type one holds cannot be read back:

- `LET r = {Ty = 5}` loads: a type-named field holds a number.
- `LET r = {Ty = :Number}` loads, typed `:{Ty :ProperType}`, but `r.Ty`
  cannot read the type back: read as a value or in a type expression,
  `:(r.Ty)`, it loads and faults at run with "`:{Ty :ProperType}` has no
  member Ty". On a parameter `r :{Ty :Type}`, the same read faults at the
  call.
- `NEWTYPE Holder = :{Ty :Type}` refuses with "`Ty` names no binding visible
  here", though `:{Ty :Type}` is accepted as a parameter's type.

A module's type member, by contrast, is read through a path, `m.Carrier`
([comparing two paths](../../design/modules.md#comparing-two-paths)).

**Acceptance criteria.**

- `LET r = {Ty = 5}` refuses the load: a type-named field holds a type.
- `LET r = {t = :Number}` loads, and `r.t` reads the type value `Number`: a
  value-named field may hold a type value.
- `LET r = {Ty = :Number}` loads, and `r.Ty` reads the type it holds, as a
  value and in a type expression, `:(r.Ty)`.
- `NEWTYPE Holder = :{Ty :Type}` loads, as `:{Ty :Type}` does as a
  parameter's type.

**Directions.**

- *Whether `:(r.Ty)` is a type, as `:(m.Carrier)` is — decided.* It is. A
  path through a record value reads its type off the record value the root
  holds at run, so a static type naming it keeps it only where the reader's
  frame reaches such a record value, as for a module's member. A record value
  built in place over load content is closed; one over a parameter is open,
  which needs record values to carry a content tree and identity, as modules
  do.
- *Whether a type-named field must hold a type — decided.* It must: `{Ty = 5}`
  is refused, as `LET Ty = 5` is.
- *A type value under a value name — decided.* Legal, in a field as in a
  `LET`: `{t = :Number}` and `LET t = :Number` load, and a metaprogram uses
  such a type value by binding it into code.

## Dependencies

Where `:(r.Ty)` becomes a type, a path through a record value is reached by
content as a module's is ([paths](../../src/dispatch/README.md#paths)).

**Requires:**

- [A module passed through a nominal value](../one-build/nominal-values-traced.md) — the building tree node a path through a record value reads.

**Unblocks:** none.
