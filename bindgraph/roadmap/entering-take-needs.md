# What a take into a callee needs, counted as it is written

**Problem.** The builder and the finished graph disagree on what a name typed
through a call needs when the take **enters** the callee: the callee's entry
binds the name it takes, or onward calls reach the node that does. While the
text is written, the builder counts only what the taken name depends on: the
call's mapped names and what their terms mention, its selecting question's
reads, and the taken name (`Text::needs` in
[asked.rs](../src/text/asked.rs)). The finished graph has such a name wait on
everything the call passes, every name the callee inherits from its lexical
chain among them, since the callee's view holds each
(`Graph::waits_on` in [graph.rs](../src/graph.rs), the arcs in
[needs.rs](../src/graph/needs.rs)). So the finished graph can put the name in a
text component with a caller name that only some other question of the callee
reads, after the builder has already closed the name alone, narrowed its bounds
and answered asks from it.

The cost is precision only. In the finished graph the name may lie in a knot
that is not resolved, where it is its own rigid inside its declared and
narrowed bounds. Every early answer was read off those bounds, so it still
holds, and a narrowed point is kept whole. What is lost is the name's content
under a binding that forms that knot, and the agreement between the
components the builder closes and the graph's text components.

**Acceptance criteria.**

- For every generated text built as it is asked, each text component of the
  finished graph lies inside one component the builder closed, takes that
  enter a callee among them.
- The laws "asked early is asked late", "the order of asking does not matter"
  and "narrowing refines" hold over texts whose takes enter their callees.

**Directions.**

- *How the builder and the graph agree — open.* Either the builder counts every
  name the callee inherits among what such a name needs, though a question
  written later can add an inherited name after the name has closed; or an
  evaluation enters a callee with the names that are not yet final read at
  their declared bounds, so an entering take waits only on what reading the
  taken name reads, as a take off what the call passes does, which changes
  evaluation.

## Dependencies

**Requires:** none.

**Unblocks:** none — precision only.
