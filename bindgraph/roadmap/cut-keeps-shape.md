# Bounds that cut a content keep its shape

**Problem.** What a name is given is kept inside the bounds it is declared at,
and inside those closing narrowed it to, by `Known::within` in
[domain.rs](../src/domain.rs). It cuts by the ends alone: a content holding a
rigid or an open name, whose ends the bounds cut, becomes the plain range
between the cut ends and loses its shape. Only a name declared at one content
that lies between what was worked out keeps that content whole. The result is
sound but less precise: an ask the shape would settle reads the name at its
bounds and can come back undecided.

**Acceptance criteria.**

- A content with a rigid or an open name, kept inside bounds that cut its ends,
  keeps every part of it that lies between them.
- A property test over generated contents and bounds shows the kept content
  lies within both what was worked out and the bounds, and the bounds laws
  hold as before.

**Directions.**

- *Who cuts a content — open.* A door on the domain that cuts a content to two
  bounds keeping its shape, which every domain then owes and every bounds law
  reads; or the crate keeps cutting by ends, and this item closes as not worth
  the door.

## Dependencies

**Requires:** none.

**Unblocks:** none — precision only.
