# The graph written out and read back

**Problem.** A `Graph` is made only by finishing a `Text`
([lay.rs](../src/graph/lay.rs)), and its fields are private. Nothing writes a
finished graph out or rebuilds one without a text to finish, so a run that
resumes from a build has to describe and finish its text again.

**Acceptance criteria.**

- A finished `Graph` exports to plain data: its ids, sites, owners, nodes, edges,
  site order, [text components](../README.md#instances), each
  `BindingNode`'s handle fields and each question's fields, its no-answer bit
  among them, as integers, and each mapping's, arm's and site edge's term, each
  name's two bounds and the two it was narrowed to where it has them, each
  content a body's frame closes, and each declared ask's `NameQuestion` as the
  facts' own values.
- Importing that data rebuilds a `Graph` without a `Text` and without
  finishing one.
- A property test round-trips every generated text that finishes. The imported
  graph has the same owners, nodes, `BindsAfter` edges, branches, declared
  asks, handle widths, site order and text components as the finished one, and a
  `Bound` over it gives the same handles and answers.
- Instances are not part of the export: it reads a `Graph` alone, and no
  `Bound`.

**Directions.**

- *Who writes a `Term` and a `NameQuestion` — decided.* The export hands the
  values back for the embedder to write, which keeps the crate free of a
  format.
- *Whether import re-checks — open.* Import can re-run the read, edge and
  growth checks over the imported data, or trust data the build wrote.
  Recommended: trust it, since the build image already refuses an image whose
  source digest is not the program's.

## Dependencies

**Requires:** none.

**Unblocks:**

- [The build image](../../roadmap/one-build/build-image.md) — the image writes
  the graph and resumes from it without laying.
