# Spliced code is typed at load

Code composed by a splice keeps, at load, the names its pieces need, so a
program hands it to a parameter that offers those names with no test first.

**Problem.** Composing code from a list of pieces and handing it to a callable
that offers it names is the routine way to metaprogram, and the load refuses it:

```koan
LET stmts = [#(LET x = 4), #(PRINT (x + \y))]
LET s = #($..stmts)
LET take = (FN :{c :(Block NEEDING #[y])} -> Str = #((LET y = 2) (EVAL c -> Str)))
PRINT "start"
take {c = (BUILD s)}
```

```text
error: <input>:5:1: this argument is :{c ::(UNBUILT Block)}, which may not satisfy the parameters :{c ::(Block NEEDING #[y])} of :(FN :{c ::(Block NEEDING #[y])} -> Str)
```

The program guards the call with a `MATCH` instead, whose second arm no run of
it takes:

```koan
MATCH (BUILD s) WITH #{
  :(Block NEEDING #[y]): (take {c = it})
  _: (PRINT "other")
}
```

The load has what it needs to admit the call. It types `stmts` at
`:(LIST OF :(Expression NEEDING #[y]))`, so each piece needs at most `y`. A
binder in one piece only takes a name off what the whole needs: the code of
`[#(LET y = 4), #(PRINT \y)]` needs nothing. So the spliced block needs at most
what some piece does. The load drops that: a splice is typed
`:(UNBUILT Block)`, "needing whatever it needs"
([the code family](../../lattice/src/types/vocabulary.md#the-code-family)), and
`BUILD` of it is typed no closer.

Taking code apart is different. `#((LET y = 4) (PRINT 1) (PRINT \y))` needs
nothing, and its slice from part `1` needs `y`, since the binder is left
behind.

**Acceptance criteria.**

- The first program above loads and prints `start`, then `6`.
- With `\z` in place of `\y` in `stmts`, it is refused at load, naming `z`, and
  prints nothing.
- Where `stmts` is a parameter `stmts :(LIST OF :(Expression NEEDING #[y]))`, the
  same splice, `BUILD` and call load, whatever list a call passes.
- Where a piece's own type does not say what it needs, as over
  `stmts :(LIST OF Code)`, the call is refused at load, and the `MATCH` on
  `:(Block NEEDING #[y])` still loads.
- A callable that grows code by a splice each turn and hands the result to
  `take` loads where every piece it adds needs at most `y`.
- For any list of code, the type the load gives a splice of it, and `BUILD` of
  that, lies above the type the run gives. A property law holds it over
  generated pieces, binders and splice levels.

**Directions.**

- *Where the needs are read from — open.* Recommended: the element type of the
  list a `$..` splices, and the types of the quote's own parts. Nothing follows
  the list's value, so a list a parameter holds is typed as a written one is.
- *Whether `take {c = s}` loads with no `BUILD` — open.* (1) No: `BUILD` stays
  the step that turns composed code into code a `NEEDING` parameter takes, and
  only the type of `BUILD s` changes. (2) Yes: composed code whose needs are
  known is admitted where built code is, and `BUILD` is left as the way to
  build once and run many times.
- *How a splice's type carries its needs — open.* `s` itself must keep them for
  `BUILD s` to read. (1) An unbuilt kind with a list of needs, spelled
  `:(UNBUILT Block NEEDING #[y])`, which a parameter could name and which grown
  code keeps from turn to turn. (2) `Block NEEDING #[y]` itself, which removes
  the difference between built and unbuilt code from the type. Either changes
  the [type lattice](../../lattice/src/types/README.md) or what its code family
  means, which needs approval. The second goes with a yes above.
- *A slice — open.* It needs at most what the whole does and every `\` name a
  binder left behind had filled. Recommended: a slice stays `UNBUILT` with no
  list, and the program tests it.

## Dependencies

**Requires:** none.

**Unblocks:** none — a leaf.
