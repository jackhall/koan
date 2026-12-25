# Koan

A functional, graph-based language with a metaprogrammable expression syntax and an ML-like module system.

## Vision

Koan is meant to be a general-purpose language whose programs stay readable
as they grow: expressive, reasonably fast, and built for abstraction that is
useful and easy to read. Three aims shape it:

- **Code that reads like plain English.** A definition is an expression shape,
  fixed keywords around typed slots, so a call reads as a phrase:
  `JOIN names BY ", "`.
- **Metaprogramming that stays legible.** Code is a typed data structure, not
  text, and the sigils say what runs when: `#` quotes, `$` resolves where the
  quote is written, `\` where the code is run.
- **Complexity that grows gently with the size of a codebase.** Values never
  change, a function's type names its effects, and a module is a value with a
  stated signature.

Koan leaves out what other languages keep by habit: mutation, objects, an
imperative style of statements and loops, and a stack and a heap the program
must choose between. It borrows what earlier languages got right and tries to
leave what held each back: Lisp's code as data, with types and without the
parentheses; Haskell's typed effects, without asking a program to write its
monads; Python's readability and its easy reach to foreign code; and Julia's
reuse of one definition across types its author never saw.

Its first homes are backend web services and command-line and system tools.
Not all of this is built: the [roadmap](roadmap/README.md) lists what is
still to come.

## Build

Standard Cargo project, edition 2024.

```sh
cargo build                                        # the library and the `koan` binary
cargo build --release                              # optimized
```

The single binary target `koan` does not yet run `CLOSE` or `CLOSE OVER`
([what dispatch runs](src/dispatch/README.md#what-dispatch-runs)).

## Run

The CLI reads source from a file (first argument) or from stdin:

```sh
cargo run -- path/to/program.koan
echo 'PRINT "hello"' | cargo run
```

`PRINT` writes to standard output. A refused load, or an error raised while the
program runs, writes `error: <message>` to standard error — a run's error
followed by its trace, one line per call it came out of — and exits non-zero.

The surface includes `LET`, `PRINT`, and the two callable binders `EXPR` (a keyworded, dispatch-reached definition) and `FN` (a lambda); the nominal-type declarators `UNION` and `NEWTYPE`; the control forms `MATCH <value> WITH #{<arms>}`, and `MATCH <value> UNDER <Union> WITH #{<arms>}`; the module forms `MODULE`, `SIG`, `USING`, and the `:!` / `:|` ascription operators; the arithmetic and comparison operators `+ - * / < <= > >=` and `AND`, and the type-union operator `|` building `:(A | B)` (chained runs like `1 < 2 < 3` or `A | B | C` reduce per their operator group's mode — see [operator groups](src/scope/README.md#operator-groups)); reading a list, a dict, a string or code by applying it to an index, a slice record or a key (`xs 0`, `xs {from = 1}`, `d "k"`), each answering a `Result`, `LENGTH`, and `..` spreading a list into a list literal (`[..xs 3]`); the operator declarators `OP` and `GROUP`, with which a module declares its own chainable operators; the `#` / `$` quote and eval sigils, `EVAL <code> -> <Type>` running code, with `EXCEPT #(<block>)` taking the refusal of code its entry refuses, `$..` splicing a list of code into a quote, and `BUILD` typing composed code exactly. See the [tutorial](tutorial/README.md) for a feature-by-feature walkthrough, and [tutorial/reference.md](tutorial/reference.md) for a one-page surface reference.

User-defined functions declare a return type in the `-> Type` slot; a body that may return anything else is refused when the program loads. A type `Value` lies under, such as `Any`, erases what it holds: it is never declared on a parameter or a return, and a value read at one inside a type is held but never read. The surface-declarable types are `Number`, `Str`, `Bool`, `Null`, `:(LIST OF Elem)`, `:(MAP Key -> Val)`, `:(FN :{arg :Arg} -> Out)` (a lambda type; the parameter list is a record type, so `:{}` is the nullary form, and a `FOR ALL #[<names>]` group before the parameters makes it quantified, which only a signature's `VAL` member may be), `:(EXPR #(<head>) -> Out)` (an expression shape — the keyword/slot run a keyworded definition registers for dispatch, optionally under a `FOR ALL #[<names>]` quantifier group inside a signature), `Value`, `Type`, `Code` and the kinds of code under it (`Block`, `Expression`, `Declaration`, `Binder`, `Literal`, `Symbol`, `Name`, `Keyword`), `Module`, `Signature`, and `Any`; nominal types declared with `NEWTYPE`/`UNION` carry their own names. Parameterized type expressions use the glued-right `:` sigil opening an S-expression group; bare types like `Number` and ascriptions like `x :Number` may write the sigil but don't require it on a non-parameterized atom.

Example:

```
LET x = 42
PRINT "hello"
EXPR #(ECHO x :Number) -> Number = #(x)
LET y = (ECHO 21)
```

Indentation forms blocks (2-space increments, no tabs); `(` `)` group sub-expressions; `'…'` and `"…"` are string literals; numbers, `true`/`false`/`null` are literals. The lexer sorts non-literal atoms into three classes: **keywords** — pure-symbol tokens (`=`, `->`) or alphabetic tokens with ≥2 uppercase letters and no lowercase (`LET`, `THEN`) — are dispatch markers; **type references** are uppercase-leading with at least one lowercase letter (`Number`, `Str`, `Expression`, `MyType`); everything else (lowercase / snake_case) is an identifier. An uppercase-leading token that fits neither shape (a lone capital, or all-caps-with-digits) is a parse error.

For a walk-through of the language surface with runnable snippets, see the [tutorial](tutorial/README.md).

## Test

```sh
cargo test                               # every module's unit tests
cargo test parse::                       # tests under one module
cargo test -p lattice                    # the symbols and the type lattice
cargo test -p bumpstorage                # the bump tier: its digest tables and the component walk
cargo test -p bindgraph                  # the binding graph and its laws
```

Each module keeps its tests in a `#[cfg(test)] mod tests` block alongside the code. For the full testing and linting workflow — including the Miri audit slate that signs off the memory model under tree borrows — see [TEST.md](TEST.md).

Measurement scaffolding that no build ships — the counting global allocator the unit tests bracket allocations with — lives outside `src/` under [audit/](audit/README.md), which carries the charter for the split and the `dhat` profiling workflow.

## Architecture

A program goes through three stages:

```
source ──▶ parse ──▶ load ──▶ run
        KExpression  BodyShape  Value
```

The [binary](src/main.rs) hands the source to [program](src/program/README.md),
which parses it, loads it and runs it under [dispatch](src/dispatch/README.md)'s
`Koan`.

### parse — text → `KExpression` tree, and the vocabulary it produces

Entry point: `parse` in [src/parse.rs](src/parse.rs). It runs in two phases, splitting layout from vocabulary:

1. [sexlex](sexlex/README.md) — the workspace crate that reads the text into a layout tree of atoms, strings, commas and groups. Whitespace separates, a `;` starts a comment that runs to the end of its line, three bracket families group, quotes delimit strings, indentation nests lines, and adjacency between siblings is recorded rather than interpreted. It knows no koan.
2. [lower.rs](src/parse/lower.rs) — walk that tree into `KExpression`s. This is where koan's vocabulary enters: sigils (`#`, `:`, and the `$` and `\` marks) and the groups they take — `#` glued to a list or dict literal quotes each element, a mark glued to a paren wraps one keyworded use — the layout-line peel (a written paren is always kept), brace pairing, collection adjacency, and spans.

Two files serve the lowering:

- [atom.rs](src/parse/atom.rs) — classify one atom: split it on its colons (`x:Number` is the word `x` and the type `Number`) and tag each piece as a literal, keyword (pure-symbol like `=`, `->`, `:|`, or alphabetic with ≥2 uppercase letters and no lowercase — `LET`, `THEN`), type name (uppercase-leading with at least one lowercase — `Number`, `KFunction`, `Ordered`), identifier, or compound (member access, suffix operators).
- [operators.rs](src/parse/operators.rs) — table of compound-atom operators (`.`); add a row to extend.

The output is one [`KExpression`](src/parse/ast.rs) per top-level line: an ordered sequence of `ExpressionPart`s (`Keyword`, `Identifier`, `Type`, nested `Expression`, `ListLiteral`, or typed `Literal`). The `Keyword` vs slot split is the parser's contract with dispatch: only `Keyword` parts contribute fixed tokens to a signature's bucket key; `Identifier`, `Type`, literals, and sub-expressions all become slots that compete on type specificity. Each node also stores how deep its syntax nests ([depth.rs](src/parse/depth.rs)), and a program nested past the one syntax depth limit is refused at parse ([§ The syntax depth limit](src/parse/README.md#the-syntax-depth-limit)).

`parse` owns what it produces, not just the walk that produces it: [ast.rs](src/parse/ast.rs) defines the syntax types and the [`NodeCache`](src/parse/ast/shape.rs) each node fills at construction, and [builtin_shapes.rs](src/parse/builtin_shapes.rs) holds `BUILTIN_SHAPES` — the one table spelling every builtin bucket as a typed run, tagged by a `BuiltinShapeId`: keywords in position, and at each slot a role beside one type per overload of the bucket, with one return apiece, plus the binder facts and the reserved bit each entry's readers ask for. The untyped bucket key is an erasure of that run, not a column of its own, and each slot's role says how the shape builder reads its part: as a written quote, as bare syntax, as a container of quotes, or evaluated. A node probes that table once, and every later reader names a shape by its tag rather than respelling its key.

`KExpression` is a `Copy` handle: its parts run and every string in it borrow the storage they were written into. The scheduler dispatches a separate [`WorkingExpression`](src/values/working.rs), which is where a resolved sub-result gets spliced back in — so an expression *value* can never carry one. A node's lifetime is the storage it lies in: written syntax lives at the program's lifetime, and code composed at run time lays its syntax in a region ([the eternal tier](src/parse/README.md#the-eternal-tier-is-the-lifetime)). See [src/parse/README.md](src/parse/README.md).

### load — `KExpression` → `BodyShape`, typed

[scope](src/scope/README.md) builds each body's shape: its statements rewritten,
its names classified into mentions, its components and the order its units run
in. [elaborate](src/elaborate/README.md) types every type expression, binder and
callable where the program loads, as handles in the
[type lattice](lattice/src/types/README.md), and dispatch's static selection narrows each
keyworded use's candidates and checks returns, ascriptions and `EVAL`s. A load
that refuses writes `error: <message>` and runs nothing.

### run — the drain

[program](src/program/README.md) holds the loaded program as one owning value,
and its body runner performs a body's units in order. The work runs on the
[scheduler](src/scheduler/README.md)'s drain, where each top-level statement
and each called function's frame is a [cellgraph](cellgraph/README.md) cell,
and every value it makes lives in that cell's region
([values](src/values/README.md); functions, modules and circular data are
[knots](src/knot/README.md)). A frame evaluates its whole body in its own
step, on an evaluation stack, and waits only on the frames it calls.
Dispatch's evaluator is what the stack hands each node to: it reads a node off
its shape, evaluates its slots, ranks the candidates by the arguments' types
and runs the one that wins. An error the
program does not catch ends the run.

## Source layout

The crate's top-level modules are [memory/](src/memory) (where a value lives
and how long — the cell tier and program storage, with `bumpstorage`'s bump
tier re-exported), [parse](src/parse.rs) (text →
`KExpression`, plus the AST and builtin shape table that output is written in),
[values/](src/values.rs) (the data values and the per-dispatch expression form,
laid down in a cell's region — see [src/values/README.md](src/values/README.md)),
[scope/](src/scope.rs) (lexical environments: the shape a body owns its
statements and resolves its names through, closure bindings and activations — see
[src/scope/README.md](src/scope/README.md)),
[elaborate/](src/elaborate.rs) (type expressions elaborated into lattice handles
where they are read — see [src/elaborate/README.md](src/elaborate/README.md)),
[build/](src/build.rs) (where a program's text is decided: the load's walk,
the store it keeps its unit and closing records in, the folds over them, and
the [binding graph](design/binding-graph.md) folded from them, whose
instances answer what a binding decides — see
[src/build/README.md](src/build/README.md)),
[knot/](src/knot.rs) (functions, quotes, modules and circular data as values:
the node each one is, the tie that births a component as one knot, the doors
that birth a lambda or a quote no binder names, and the copy that re-ties it — see [src/knot/README.md](src/knot/README.md), and
[src/knot/module/README.md](src/knot/module/README.md) for the views `:|` and
`:!` build, the coercion that births a view's members, and the binding a
`USING … SCOPE` block enters on),
[scheduler/](src/scheduler.rs) (the deferred-work drain, where a unit of work is
a `cellgraph` cell — see [src/scheduler/README.md](src/scheduler/README.md)),
[builtin_image](src/builtin_image.rs) (every type the builtin table names,
generated once and compiled into the binary as the frozen tier every load's
root rests on),
[program/](src/program.rs) (a loaded program as one owning value — program
storage, the interner, the types' root and the cell graph over them — and the
body runner that performs it — see
[src/program/README.md](src/program/README.md)),
[dispatch/](src/dispatch.rs) (the language koan's programs run under: the
builtin table and each builtin's type rule, the evaluator and keyword selection,
the overlap check, and static selection — see
[src/dispatch/README.md](src/dispatch/README.md)), and two re-exports of the
[lattice](lattice/README.md) crate: `symbols` ([the symbol
vocabulary](lattice/src/symbols/README.md)) and `type_lattice`, which is
`lattice::types` ([the closed algebra over interned type
nodes](lattice/src/types/README.md)). `parse` splits into [ast/](src/parse/ast.rs) (the syntax types, the node cache, the stretch
summaries a code view reads and program storage's construction doors), and
[builtin_shapes/](src/parse/builtin_shapes.rs) (`BUILTIN_SHAPES` and the role /
binder / slot-layout facts riding its entries).

```
src/
├── main.rs              the interpreter binary — reads a program from a path or stdin, loads it under dispatch's Koan with stdout / stderr sinks, runs it, and exits non-zero on an uncaught error
├── lib.rs               library facade — declares every module and re-exports `lattice`'s symbols and types (the latter as type_lattice), so the binary and the tests reach the interpreter through one module graph
├── tests.rs             `#[cfg(test)]` crate-wide test scaffolding — installs audit/'s counting global allocator for the lib-test binary and exposes the tally an allocation bracket reads; tests/boundary.rs is the source scanner every module's boundary test hands its import lists to
├── source.rs            source-span and provenance carrier for errors
├── memory.rs            pub mod memory — where a value lives and how long: the cell tier over cellgraph and program storage, with `bumpstorage`'s bump tier re-exported
├── memory/
│   ├── substrate.rs        the crate's only import of cellgraph — a re-export block binding the liveness width once (WIDTH), with the width-bound Ready / Operand / CellGraph / StepContext aliases
│   ├── slots.rs            SlotArray / SlotView — a fixed run of two-state write-once binding slots in a cell's region, safe code over cellgraph's once-written run: the invariant array binds, the covariant view reads
│   ├── knot.rs             Knot / KnotPlan / Edge / Member — a group of values that refer to each other, one run of index-edged nodes in a cell's region, tied once from a plan
│   └── program.rs          ProgramStorage / ProgramBrand — outside the graph, the one cellgraph Storage program text, the parsed AST, the builtin table and the program record are all written into at 'graph, through the brand's Writer
├── parse.rs             pub mod parse — the parser and what it produces: the syntax AST and the builtin shape table, written in the symbol vocabulary
├── parse/
│   ├── lower.rs            layout tree → KExpressions: sigils, marks and `#[…]`/`#{…}` element quoting, the layout-line peel, adjacency, spans
│   ├── copy.rs             copied — a whole expression laid again through a writer, every part and nested quote with it, so a composition owns the syntax it builds its shapes over and composed code lays its syntax in a region; the Remark hooks that rewrite a mark's scope and write filled marks as it copies
│   ├── atom.rs             classify one atom — the colon split, compound-operator desugaring
│   ├── brace.rs            DictFrame state machine for `{k: v}` / `{x = 1}` pairing
│   ├── operators.rs        operator registry
│   ├── ast.rs              the syntax AST: KLiteral / ExpressionPart / KExpression — Copy handles over written slices, with a Type part carrying only its TypeSymbol
│   ├── ast/
│   │   ├── shape.rs        PartClass / DispatchShape / KeyElement / ExpressionKey + NodeCache, the one structural cache both node families carry (stored key, shape, BUILTIN_SHAPES entry, binder plan) and the readers that fill it
│   │   ├── blocks.rs       PartsSummary / Blocks — the monoid summary of a stretch of a node's parts, and the block memo a node of more than 16 parts lays so any stretch summarizes in O(1)
│   │   └── program.rs      ProgramExpression and ProgramBrand's node doors — how lowering mints nodes in program storage
│   ├── builtin_shapes.rs   BUILTIN_SHAPES — every builtin bucket as one typed run spelled once, tagged by BuiltinShapeId, carrying each slot's role and its type per overload, one return per overload, its binder facts and its reserved bit; the bucket key derived off that run, the two build-time laws over it, KEYWORDS, and the single table probe
│   └── builtin_shapes/
│       ├── role.rs         Role / Reading / BodyKind / Heads / DefinitionKind — what each part of an entry is to name resolution, and how the shape builder reads it
│       ├── binder.rs       BinderFacts and the structural extractors: which name and bucket key(s) a binder shape declares, read off the node's cached entry
│       └── layout.rs       SlotLayout — a body's value binders as a symbol-sorted run, computed where the shape is lexically fixed
├── scope.rs          pub mod scope — koan's lexical environments over values and types, in three tiers: the shape, closure bindings and the activation
├── scope/
│   ├── shape.rs          BodyShape — one body's own statements rewritten, its segment index, its declared-name runs, classified mentions with their coordinates, capture layout, components, nested shapes, the group frame it was built under and the groups it holds, the expression shape a callable body sits in, what it knows of each binder, by slot (the body it births, a LET binder's right-hand side and annotation, a type binder's declaration node, the registration bound there), its registrations, bucket declarations, each keyworded use's candidate list and each path its types spell, and for a quote's code shape its carried type, the builder's refusal, its required keyworded holes and the names and keys each EVAL offers, in program storage, holding no cell and so covariant and Sync; its entry unit and units, the unit of each slot and statement, what each unit holds and the bodies each statement births or runs; each mention's landing and fellow flag, follow — the one rule a capture is followed by, over any CaptureChain — and each spelled path's identity; the slots its last statement reads; Position / Coordinate / Site and ShapeError
│   ├── shape/sites.rs    Site / Sites — each part and expression node a body's statements hold, at any depth, numbered in program order: an index per shape a parked state holds
│   ├── shape/build.rs    the one shape builder: the claims pre-scan and group frames, the rewrite pre-pass, the binders pass, the mention walk with its eager/deferred state (a nominal construction's payload a constructor slot), nested bodies, arms and quote values' code shapes, the components pass, and the units pass that orders a body's units
│   ├── shape/build/rewrite.rs  the operator-run rewrite — fold left, fold right, unary and pairwise, the pairwise hoist into a synthesized block, and a != b as NOT (a == b), every node built through parse's own constructor and spanned at the source it was built from
│   ├── shape/build/locate.rs   where an error found in a statement points — the part it is about, else the nearest spanned part or node — searched for on the error path only
│   ├── shape/build/digest.rs   a body's code digest, its code as resolved: a top-level read named by its binding, a keyworded use by its candidates, nested bodies by their own digests
│   ├── shape/build/surface.rs  what a USING … SCOPE operand surfaces: its names, its operator groups, and each keyworded head it declares under every key
│   ├── shape/build/threaded.rs the threaded set a callable's or code body's last statement hands on that its frame built: its binders and argument parts, less what the frame received
│   ├── shapes.rs         Shapes — the shape table: every shape one load builds by segment beside its encloser, and the text facts that span bodies: bind sites, the levels a chain numbers its type names and path identities at, closure layouts, each capture's source and the one rule for a capture's place in its body's closure
│   ├── shapes/tails.rs   which callables escape and each body's tail statements; every call site of each callable and which bodies lie in a quote's code
│   ├── shapes/memos.rs   where a content digest's memos sit: the slots a `:|` reads a module's captures from, and each call handing one on bare
│   ├── facts.rs          the solver's vocabulary — Unknown, each gathered beside its Mark (named, or open with the judgement left undecided), Frontier, UnitId, Bound, Binding — and the Store trait the load's walk runs over
│   ├── records.rs        the walk's unit records (UnitFacts, holding Typed and the birth records, Born) and closing records (Closing), the load's Folds, and the readers over them: LoadFacts over one load's, and Facts over the load or composition a cell rests on and the instances its frame holds, the read door the run and the suites read every fact through, each reader of a typed fact taking the frame's chain and minting what it names; at_run, a run-side read
│   ├── binders.rs        Giver — who gives a module binder its content (the text, other names, its body's entry or its statement), recorded once per binder in its unit record; CarriedName, the name of the type a binder carries, built only from the walk's Minting token; Seam and SeamKind, why a frame binds a slot at its statement
│   ├── record_types.rs   the type visitor over unit and closing records: every type one names, each destructured whole so a new type-bearing field does not compile unvisited; beside it the Closer mapper, which closes a shared record's facts under a binding, copying a slice only where a type in it closes
│   ├── question.rs       Question / Answer — what a discrete door judged of a run-bound name; answer, the closed re-ask; rebound, the substitution of a binding into a type
│   ├── site.rs           SiteQuestion / SiteAnswer — the stored site question: a rule's asks written over names, its decision function decide, and a payload per outcome; Selection, a use's selection kept as a value
│   ├── rigid.rs          rigid_answer — the one rigid rule per question kind: what every binding within the names' ends gives a question, where one does
│   ├── rule.rs           Rule — the typing rules over run-bound names with no case split, each a closed function over its operands, and the spelling a rule writes over names
│   ├── derived.rs        DerivedTerm / DerivedName — a derived name's term, named by its content, the store of the names a walk lays, and handed, the one function giving a term its type under a binding
│   ├── runs.rs           runs — which of a keyworded use's candidates runs, as every binding agrees, beside winner and never_runs, the two steps of selection the run shares
│   ├── application.rs    an application over a head written over names: a read, a call by name or unknown by what a binding gives the head
│   ├── heads.rs          spellings over a head — a member read, an application, a pin, a code kind, a construction's upper end — each a closed function of the head, a view's shown signature, a module's type member read through what it fits (path_through), a run's pinning of a solution's pieces, whether a type fixes the signature of a member read off it, why a path off a module has no type (missing_member), and a pin outside its parameter's bound
│   ├── nominal.rs        a NEWTYPE, UNION or family over run-bound names: each member a derived name over the group, sealed by the binding that closes it
│   ├── signed.rs         a SIG over run-bound names: a derived name over the signature's skeleton, sealed by one closed rule
│   ├── relay.rs          Relay — the copier of a refusal into another layer, every slice and tree with it
│   ├── build_layer.rs    BuildLayer — one walk's facts, a load's or a composition's base, wherever it rests (program storage, a composition's storage): the unit records and closing records, the held-fact index, its closed trees, its terms under a composition and its refusal
│   ├── filled.rs         filled_sites — where the holes a USING fills lie in the syntax its code was written as, each operator run read through the rewrite's origins
│   ├── composition.rs    Composition / ComposedSyntax — a composition's facts: its code's shapes and the load's work done over a copy of its syntax, its base layer carrying its terms and refusal, and its nested quotes' paths
│   ├── writes.rs         Writes — the dense table of one walk's unit and closing records the load's store keeps until they are laid into facts
│   ├── keyed.rs          Keyed — a table sorted by the key each entry carries and the one search over it, how a shape and a unit record hold every table sparse over its site
│   ├── groups.rs         operator groups — the four builtin groups, the position-blind claims pre-scan over all the code being built, the GroupFrame chain deciding where a declared group is visible, and the cover one symbol chains under
│   ├── signature.rs      what a callable's signature and FOR ALL group declare for its body
│   ├── spelling.rs       path_spelling — a member read decided a path by its tokens alone: its root (a value name or an expression written in place), its value-member chain and its type label, which the shape builder records and the elaborator reads
│   ├── tree.rs           content trees — Tree, Leaf, Binder, Within: what the load sees of a module-valued expression, each tree's Identity the run's digest where it is closed and an open key over its leaves otherwise; closed_trees, the index of a layer's closed trees by identity
│   ├── typed.rs          the load-time type vocabulary — Static (unknown, closed, or rigid over Variables a run supplies), StaticInstance and Points, a kept list's Elimination table, Pick and Route, and the callable-typing records Callable / Registered / ParameterBinding and Elaboration, and each keyworded use's UseStatics (its Narrowing and contributions); a frame body's BodyClass and the caching record — Caching and each mint site's Mint class
│   ├── builtins.rs       Builtins — the sorted builtin table every activation reads through its header, values then types, then the overloads grouped by bucket key
│   ├── header.rs         RegionHeader / HalfHeader — what a koan graph keeps per habitat half: its branch, and in a kept cell's region the outermost link of the fault it ended with; the projection to the branch's slot that values reads
│   ├── fault.rs          Fault — the closed set of a running program's refusals, structured fields, the values a raise holds and no text; EntryRefusal — the refusal an EVAL's entry makes of its code, classified by EntryKind and located for EXCEPT's Fault value; beside the refusal enums the layers below report (CoercionRefused, ComposeRefused, UsingRefused, CodeRefused, Untieable) and their wording; Link / Inner / Line / Hop — a fault's way out through the regions it passed, walked in one place (Inner::walked); Trace — an uncaught fault's diagnostic, its message and trace lines
│   ├── closure.rs        ClosureBindings — a callable's captures, read from the enclosing activation into scratch then laid down: a Link, a value word or a knot edge, each, beside the DepotRef the callable was born under and the handle words of each frame around it (Encloser); the run's copy and weight
│   └── activation.rs     ActivationView — one call's or block's Copy, Drop-free read half, covariant in its brand: its segment, the knot member it runs, a view of its slots and of the held slots of the parts its body holds in place, read by coordinate (an edge capture as its sibling member); Activation — the view beside the slot array that binds, invariant, with one constructor per body kind
├── values.rs         pub mod values — Value, the 24-byte Copy sum over scalars, a region string or a view of one, a borrow of each per-kind resident struct, a knot-member parameter and a header over one; the Knotted / KnottedFamily trait pair and its vacuous Nothing / NoKnot default; ValueFamily / ValueCarrier; the text helper and the ascription retype
├── values/
│   ├── weight.rs         Weight — the saturating bytes a total rebuild writes, memoized on every composite, with MemoBits in its top: root-closed and settled, where every type the value reaches already resolves — and the hides bit, where it stores a field the type it is held at hides
│   ├── settled.rs        the memo bits a value door, a restamp, a copy and a knot's birth compute: folded from the parts' bits and whether the chain interns where it lays
│   ├── type_value.rs     TypeValue — a type in value position beside its memoized OfKind type, or the kind a retype stamped
│   ├── retyped.rs        Retyped — a knot member's header: the bare member beside the type a retype stamps it at
│   ├── list.rs           List — one run of cells with its prefix weight sums, or a view over other lists' runs, typed by the union of its elements' filled types, or a key's candidates typed `List<Any>`; the slice and concatenation doors, and a knot's list node laid as a view over the lists it spreads
│   ├── view.rs           a view's tree: a persistent AVL tree generic over its leaves and their monoid summary, with its join, split, reversal and in-order walk; list views and code views both ride it
│   ├── view/stretch.rs   a list view's leaves: stretches of flat runs, read forward or backward, a knot's own runs resolved through the holder a branch names or its reader brings
│   ├── text.rs           StrView / Text — a string's text read in code points: flat bytes, or a slice of a string, forward or backward, over the bytes it was sliced from
│   ├── dict.rs           Dict / Key — sorted keys and aligned cells, a binary-search lookup, entry order key order
│   ├── record.rs         Record — symbol-sorted names and aligned cells, typed by the record type of its fields
│   ├── tagged.rs         Tagged — the one nominal wrap: a payload under a type identity, constructed through the checked door, held or peeled
│   ├── link.rs           Link — a value word or an edge into the holder's own knot: a data node's cell, a closure binding
│   ├── circular.rs       Circular / Resolved / CodeView — a knot's data node over link cells, what a member holds as `values` reads it, and a data node's run listing and rebuild for its knot's copy
│   ├── fill.rs           the fill — a container's record values typed against each other at each position, a merge memoized in the lattice — and hides_more, the walk the hides bit reads
│   ├── hiding.rs         unhidden / held_in — the shallow copy a part takes where a new view would show a field it hides; narrowed — a part's own type less what its view hides, the type every copy of a list, dict or record value is laid at
│   ├── admission.rs      satisfies over a value's memoized type, admits_part / part_ktype over a raw AST part, admits over a working part, and construction, the one newtype-construction rule, and representation, the type a tagged payload is read at
│   ├── surface.rs        Seen / Surface — the one door every read of a container or tagged value goes through: a value beside the type a read sees it at, opened to show only what that type names; Value::retyped, Retype — what the load records a retype re-stamps at — and the load's static type of a retyped value
│   ├── habitat.rs        BranchSlot / BranchCell — the part of a habitat half's header values reads, its branch's slot; Half, a half's writer beside its header door projected to that slot (or the root builder at the load) under a pairing brand; Chain, a chain paired to the writer it serves, and Types, the chain a step, a build or the load reads and interns through
│   ├── depot.rs          BuildBudget / DepotRef / KeptCell — what the build depot's books are bounded by, the opaque handle naming what a frame runs under above the scheduler (the root, or a composition's depot slot by generation), and the brand-free handle of a tree cell a fault keeps
│   ├── crossing.rs       cross / cross_here over the placement doors, cross_view and copy_severed — the doors a copy comes through, the second for a value inside a copied operand of another family — the deep copy adopting each part's memo, a pin's merge, the debug habitat check, adopt_value — the one adoption walk at a caching body's exit, stopping at a part whose memo bits meet the contract and marking what it walked settled — and the crossing verdict
│   ├── working.rs        WorkingExpression / WorkingPart — the scheduler's per-dispatch node in the executing cell's region, carrying the parse's node cache
│   ├── equality.rs       Value::equals — structural equality, each side at the type it is seen at, containers gated on related seen types, a bisimulation over knot members — a function by its identity and captures, a quote by its syntax and bindings — Incomparable when a module or a barrier is reached
│   ├── render.rs         Value::render — the surface PRINT writes, a mark pass then a write pass labelling where a cycle closes
│   ├── digest.rs         ContentDigest / Digests — a value's content digest, computed on demand as a walk through the door over an explicit stack, one memo per demand: the hasher, its domain tags and the recipe
│   └── lower.rs          Value::lower_part — a region-pure AST part straight to a value
├── elaborate.rs      pub mod elaborate — type expressions elaborated into lattice handles where the program loads and where a composition's miss walks its code; the run elaborates none
├── elaborate/
│   ├── expression.rs     type_expression — bare names, LIST OF, MAP ->, unions, record types, FN and EXPR types with their FOR ALL groups (refused outside a signature member), a signature's WITH application, a code kind NEEDING names or UNBUILT, Union.Tag
│   ├── signature.rs      callable_type — a FN's, EXPR's or OP's type read off the expression shape its body sits in, with a registration's ranked shape and parameter binding
│   ├── unit.rs           the type half of the load's walk: a unit's type binders, type expressions, guards, registrations — a USING block's surfaced key included — and callables typed closed, rigid or unknown through the one load-time Reader over a TypeContext the walk implements
│   ├── paths.rs          what a path through a module reads — declared_through and path_binding — the one reader every walk shares, and unsure_through, a meet that may lack the member it reads, as the lattice's meet_member classifies it
│   ├── members.rs        a signature's members: layout order, and the one lookup of where a member sits and what it is declared at, shared by the type reader, dispatch and the module layout
│   ├── variants.rs       a union's variants as a MATCH … UNDER clause names them, the member each label names, and the check of a MATCH … UNDER's arms against its union
│   ├── reads.rs          Reads / TypeAt — what elaboration reads names through: an activation, its view, or the walk's load-time reader
│   └── judge.rs          the judgement doors — every judgement the walk and the elaborator make over a type that may hold a run-bound name, each marking what it judged open unless its answer holds at every binding — and Marks, where a door marks
├── build.rs          pub mod build — the load's store, the folds over a walk's unit and closing records, and the binding graph's text folded from them
├── build/
│   ├── load.rs           LoadStore — the load's store: the walk's unit and closing records laid in program storage, binding nothing
│   ├── folds.rs          fold — what the load folds over the walk's unit and closing records: whether each body's frame caches, the names each entry and statement seam binds, and each closure's contract
│   ├── lay.rs            the fold to the binding graph's text: bodies, statements, site names, answered names, questions and calls read off the load's records (GraphFacts, GraphQuestion), the answer function (GraphAnswers), each node's handle placed in its body's slab (Layout), and Instances, a base's instances run cells make
│   ├── lay/calls.rs      the calls gathered and laid last, without what a recursion would build over itself and a frame can bind
│   └── lay/held.rs       holders and results: a binder or a part held in place that holds a call's value, the arrival an onward call gives it, and what a callable's value carries to a caller
├── knot.rs           pub mod knot — functions, modules and circular data as values: the 16-byte Knotted member that closes Value's parameter, the Node it holds, the KValue / KActivation aliases, Supplied, and the field a USING source names
├── knot/
│   ├── function.rs       Function — a function node: its memoized type, body shape, closure bindings and knot weight; the staging a tie does for a function member
│   ├── builtin.rs        BuiltinFunction — a builtin overload's node over its registered shape and native id, and the door that lays one down
│   ├── code.rs           Code — a quote's code node: its syntax (written, composed in a region, or a code view), carried type and one bound run keyed by scope and name; the quote door, the reads and LENGTH of code, the USING door writing filled marks, BUILD, the staging a tie does for a code node, and code_span, which locates a refused part in the code an EVAL was handed
│   ├── view.rs           code views — spliced and sliced code as an AVL tree over stretches of the syntax it came from, the composer a quote holding a splice is born through, and the materializer that lays a view flat with its scopes and pins
│   ├── data.rs           a knot's data members: the staging walk with its anonymous nodes and evaluator by site, spreads of lists, container memos by the nominal cut, the construction check, and the node write in spread order
│   ├── module.rs         Module — a module node and everything that reads one by name
│   ├── module/
│   │   ├── birth.rs          a module binder's activation and its tie once the body has bound every slot
│   │   ├── view.rs           the view door: which ascriptions are views, what m :! Sig and m :| Sig build, its carriers keyed on content
│   │   ├── coerce.rs         members born coerced across an opaque view's barrier, and a call's crossing of one inwards and outwards
│   │   ├── layout.rs         the readers of a module value: a named member at its layout index, the slot a member is stored at and the member a slot holds, the registrations, and the functions a module offers at a key
│   │   └── surface.rs        entering a USING … SCOPE block: each surfaced name bound to its member, each surfaced key to the module's functions there
│   ├── tie.rs            tie — a component of value binders staged into scratch, memos derived and constructions checked, then laid down as one knot
│   └── copy.rs           the knot-member family's copy: a whole knot re-tied at the destination, edges verbatim
├── scheduler.rs      pub mod scheduler — the deferred-work drain over cellgraph's cells and liveness matrix: a unit of work is a cell, and this module adds the ready stack, the drain protocol and delivery, over one step bundle the layer above supplies
├── scheduler/
│   ├── drain.rs          Graph — the CellGraph closed over the scheduler's families beside the type tiers (the frozen load and the agent tier), the load's facts and the build depot it hands every step, with the storage-only slab roots it hands out and takes back; Scheduler — a per-call view over a borrowed Graph: the depth-first ready stack of live cells and unborn requests, run over one root work, the wake of a rested birth at the verdict's price — a hop's skeleton woken value by value from where each rests, and a spawned child's handed values kept from where each rests — the deferred release a tail needs, the loop cell a tail loop threads its state through, its compaction and its release at delivery, a root work resumed from what an earlier one left (Resting), what a cell runs under resolved before its birth — its asker's, its callee's birth slot or a composition, hit or missed — a faulted cell kept and the siblings it stops dropped, read_kept and release_kept over kept cells, a cell entered beside a kept cell and the kept cell released once that step ends, and DrainStalled; every birth and every death is the drain's
│   ├── depot.rs          BuildDepot — the build depot: compositions in slots with generations, their borrower counts, the instances of each one's binding graph, and eviction by bytes, least recently used unheld slot first, under the budget; Composed, a depot slot's facts
│   ├── load.rs           Graph::load — the load door: the load run first, then one slab root, the run root, over the tiers, facts and composing door it returned
│   ├── action.rs         Step — the only thing a step is handed: its writers, its state and scratch state, its door (the code and facts it reads at the step's borrow), spawn, spawn_under and spawn_composing, results, depot_ref, kept_here, built_as and crossed_as — which place a value where a child asked with a given Use would have and end nothing — the instances door and the caching chain, the park / tail / tail_under / bounce / finish_fresh / finish_in_home / finish / fault / done / leave / failed ends that alone build an Action (opaque, over the drain-only Kind); Placement, Use and the use a part has relative to its asker's cell, Request, Received, Slot, the drain's Spawns buffer, StepError
│   ├── continuation.rs   StepBundle — the covariant birth family and its crossing, the parked state family, the scratch family and born, which the layer above supplies, and the hooks a call's handed values are woken and kept through; BirthAt / StateAt, NativeStep, Work, and the ContinuationFamily a cell parks: Continuation, Rested, Provenance
│   ├── kept.rs           Kept, KeptPart, Held — a value at rest at its true home, the part of it a path of label, capture, member and payload segments reaches, and a value a step holds beside the kept part it is
│   └── delivery.rs       KDelivery — koan's delivery bundle: a scratch fill of a value, and a carrier fill holding a value or what lies inside a fault
├── builtin_image.rs  pub mod builtin_image — the builtin image: every type the builtin table names, generated once and compiled in as a frozen tier over the lattice's seed, which every load's root rests on, its texts a static tier under the load's interner, and the constants the load reads its handles from (RESULT, ERROR, ERROR_VARIANTS, OVERLOAD_TYPES, SHAPE_TYPES)
├── builtin_image/
│   ├── generated.rs      the generated image — a static per type node, component and text, the slot runs, IMAGE, SYMBOLS and the constants; regenerated, never edited
│   ├── stub.rs           the hand-written stand-in the bootstrap-image feature compiles in generated.rs's place, so the generator runs when generated.rs does not compile: an empty image over the seed
│   └── tests.rs          the generator, the_builtin_image_is_fresh, which builds the image through the recipes and rewrites generated.rs under UPDATE_IMAGE; the digest and text checks; an empty load interning no type and recording no verdict or image text
├── program.rs        pub mod program — a loaded program as one owning value and the body runner that performs it, over build, builtin_image, knot, memory, parse, scheduler, scope, symbols, type_lattice and values
├── program/
│   ├── record.rs         Program — the program record a loaded program's steps read at 'graph, and evaluate, the door a top-level statement's evaluation is asked through; Language — the builtin table, evaluator and walk the layer above supplies; Output, Contract and whether a callee's return keeps it, Owed — what a tail owes, the trace line a faulting cell owes read off it, and the hop table a tail hop counts in; Evaluated, LoadError
│   ├── bundle.rs         KBundle — koan's step bundle: the covariant KBirth (Program / Call / Eval / Composed / Evaluate / Inspect), Within — what an evaluation or block runs within, its depot slot and its frame's kept table among it — FrameKept, what every call hands on through kept parts (Passing) and what its frame keeps (Keeps), the parked KState and KScratch, what a parked cell keeps in scratch: the eager-part sites the top level asked for, or its evaluation stack
│   ├── exit.rs           Exit — a caching body's exit: what leaves it adopted into the region, up to a settled part
│   ├── body.rs           run — the body runner, the one step every cell runs, which performs a body's units at the top level, in every frame and in a block, answering each with what it needs next (turn), ending a frame under its contract or tailing its last statement; call, a frame always in a region of its own, and the table a frame keeps its callee, arguments and binders in; eval, the door that runs a quote's code; every refusal raised as a fault
│   ├── stack.rs          the evaluation stack — a frame's body runner at its bottom and the nodes, blocks and eager-part gathers in flight above it, laid in the cell's scratch as Pending entries; Node, Next and the Evaluator the stack hands each node to, run until the cell parks on a frame it spawned, tails or ends
│   ├── compose.rs        composed — a composition's miss: its code's shapes walked as the load walks the program's, its folds and its binding graph; called_function and born_under, the function a call runs and the depot slot it was born under
│   └── substrate.rs      CellSubstrate — program storage, the types' load and agent-tier bumps and the interner as self_cell's owner, and Running — the graph, its run root and the Program record at 'graph, with run — which renders an uncaught fault's trace and answers an Outcome, whose Uncaught holds the cells the fault kept until it is dropped — and inspect, reached through a closure per call; the load runs before the graph stands, builds the types' load and freezes it and the symbol table, and lays the agent tier
├── dispatch.rs       pub mod dispatch — Koan, the Language programs run under, and the vocabulary its submodules share
└── dispatch/
    ├── builtins.rs       the builtin table — the lattice's types, Result, Fault and every overload as a builtin node — and the natives the overloads run
    ├── evaluate.rs       the evaluator: what a node is, asking for its parts one at a time, a spread literal, an ascription, an EVAL and the Fault value its EXCEPT block takes, a MATCH, a keyworded call, an application, and finishing under a contract
    ├── lookup.rs         a read: a list, a dict or a string applied to an index, a slice record or a key, and code applied to one or to a slice record naming a path, answering a Result
    ├── select.rs         admission and selection over a candidate list — the one tie rule and first-class elimination the load reads too — a keyworded call's argument record, and the arm a MATCH runs
    ├── check.rs          the overlap check: a user overload taking operands a builtin overload at its key already takes
    ├── memo.rs           Memo — the one memo table of the walk and of tree application, each entry beside what its owner files with it: the walk's, what working it out gathered
    ├── walk.rs           the load's one walk: its driver over bodies and units, the demand stack's components, and its value half — a static type for every value expression and binder, each keyworded use's candidates narrowed and chosen by them, and the return, ascription, view and EVAL checks
    ├── walk/reads.rs     the walk's façade: every read and write of a fact through the store, each unit's frontier gathered, and a memo's hit gathering what its miss did
    ├── walk/level.rs     the facts the walk fixed of a shape on its chain, private to the file: the read doors that gather the unit that fixed each, the named ones that gather nothing, and the write doors
    ├── walk/binders.rs   the binder door: settle_binder and settle_captures decide and write each module binder's giver, holds_module is the one test that a binder holds a module, and carried mints a binder's one carried name
    ├── walk/arms.rs      a MATCH at load: each arm's it, the arms a run can take and the one the load chooses, and the MATCH's static type; under a bare family clause, each arm's it read off the scrutinee's static type
    ├── walk/catching.rs  an EVAL … EXCEPT at load: the EVAL's static type spanned with its block's, the block entered with its it exactly Fault
    ├── walk/types.rs     the walk as the type half's TypeContext, and a unit's declarations, type expressions, registrations and births
    ├── walk/trees.rs     a module-valued expression read as its content tree, a call unfolded into its callee's summary, and what each call the load resolves to one callable passes at its callee's slots
    ├── walk/paths.rs     each path resolved at load, closed or to its class; the crossing rule; member reads under transient pins
    ├── walk/paths/table.rs  PathTables — each chain's path entries, their resolutions, and what the walk read of each class of them
    ├── walk/lookups.rs   the load's side of a read: typed from both ends of the head's static type, and refused where its argument never reads it
    ├── walk/views.rs     the load's half of a view: what each nested module carries, read off the operand's tree, and the types the run's view would intern laid in the root
    ├── walk/units.rs     Units — the units the walk ran, the gathering of each one running and of each memo's miss, and the drafts their records are laid from
    ├── walk/knots.rs     what the data members of a cyclic component are typed as while they are typed, and the refusal of one with no finite type
    ├── walk/wording.rs   how a check's refusal names the types it refuses, and the bound it asks for where a FOR ALL name's says too little
    ├── walk/built.rs     BuiltTrees — the content trees the walk built, and Standing, how long each one kept stands
    ├── walk/seen.rs      ViewReads — what the walk read of the members a view shows
    ├── walk/demand.rs    Demand — which callable bodies the walk has entered, and the components their calls close
    ├── rules.rs          each native's type rule: from what a call's slots hold, the type each argument needs and the call's return interval
    ├── graph.rs          koan's fact domain over the binding graph (GraphDomain): Content, what a binding gives a name; ask, a question asked of names bound to content; apply, a term with a binding written in; the run's instance door and the load's refusals through the graph
    ├── graph/classes.rs  module substitution: what a binding makes a path class's variable, and what a path reads off a module's content tree
    ├── graph/trees.rs    tree application, the one evaluator the walk and the domain call: a content tree with a call or a binding written into its leaves, and the views, retypes and member reads over it built again
    └── graph/modules.rs  module content under a binding of the graph: the class recipes a base's fold laid, read with the contents a binding gives
```

The [lattice](lattice/README.md) crate's tree:

```
lattice/src/
├── lib.rs               the crate root — the import rule and `deny(unsafe_code)` outside the test build, which a sealed component's member-table read alone allows
├── tests.rs             `#[cfg(test)]` crate-wide test scaffolding — installs audit/'s counting global allocator for this crate's test binary, the tally the heap-contract tests bracket, and the property-case share
├── symbols.rs           pub mod symbols — Symbol, a name's 128-bit content digest, plus SymbolInterner (the program's digest→text side table, read only when rendering: the load's table, frozen at its end, and an overlay for names recorded after, resting on an optional StaticTexts tier compiled into the binary), the four classified wrappers, BindKind, the token classifiers and the identity hasher every symbol-keyed table uses; a leaf, so koan's parse and the type lattice rest on it rather than on each other
├── symbols/
│   └── tests.rs            interning laws, including how a static_name! records
├── types.rs             pub mod types — the closed algebra over interned type nodes: the vocabulary, the tiers and the chain over them, the identity recipe, the relations and the unifier, over symbols and the bump tier and nothing else
└── types/
    ├── node.rs           TypeNode — the read view of one interned type, every field by value, generic over how its children are named: a handle outside the lattice, a reference to the child's node inside; the `Scheme` node, the one binder, and its `Group`; Variable, the view of the three variable nodes and their two ends
    ├── stored.rs         StoredNode — one interned type as the table stores it: its digest beside 32 B of Content, each child a reference to its node, the probe flags inline and the cold fields out of line; `view_as`, the one conversion back to a TypeNode, and `Content::transfer`, which re-lays a node in another tier at its own digest and flags
    ├── handle.rs         Handle — the Copy content-digest handle — and the sealed typed handles over it: KType (concrete), Parametric, Scheme and DeclaredType, with DeclaredView, a declared type's group and body read whole; the sealed Naming trait, a node's children named by handle or by reference; the pinned builtin constants, and the name/kind readings off one
    ├── run.rs            Run / Elements — typed views over a node's raw child runs
    ├── typed.rs          the typed relations the rest of koan calls: the order, join and meet over KType; fits, ranking, solving and substitution over parametric types and schemes
    ├── digest.rs         TypeDigest and the one identity recipe: the hand-written tag table, one layer deep, plus the schema and component digests
    ├── tiers.rs          the tiers a type lives in — RootBuilder, grown by the load and frozen at its end into Frozen, which has no intern or record door and holds no cell, so it is Sync, both resting on the generated image below them; Agent, one agent's insert-only tier above it; Branch, a habitat half's DigestTable of nodes, its verdicts and its one link; Own, the Habitat a chain writes through, Halves, a scratch chain's own half beside the region it reads held by value, and the object-safe Tier a chain reads at another brand
    ├── image.rs          pub mod image, doc-hidden — a generated image: the re-exports and `imaged` const constructors a generated file spells the stored layout through
    ├── image/generator.rs  the generator, compiled for tests and under the generator feature: emit, which writes a tier as Rust statics, the digest and text checks, and the compare-or-update every image's freshness test ends in
    ├── image/seed.rs     the generated seed, every fixed handle's node, which koan's builtin image rests on (SEED); regenerated by the_seed_image_is_fresh, never edited
    ├── image/seed_stub.rs  the seed's hand-written stand-in under the bootstrap-image feature: Never and Any alone
    ├── chain.rs          TypeChain — the frozen load, the agent tier, a scratch habitat's region tier and the half it writes, probed longest-lived first, a read by handle following links and caching the hit; the composite doors, generic over the handle, canonical `union_of` reducing its concrete members, the scheme doors `shape_scheme` and `function_scheme`, which bind a group over a plain body and keep every variable, the checked conversion `concrete`, and the signature doors `signature`, `signature_apply` and `signature_meet`
    ├── numbering.rs      group_order — a scheme's group numbered off its body alone, sets deferred and ordered by a key that reads no index, ties settled by a search over one variable per class
    ├── transfer.rs       how a crossing makes another half's handles resolve in a chain: link at a spawned child's birth, merge at every other pin, adopt in a copy, and adopt_from reading a whole chain
    ├── term.rs           Term — the plain-data copy export writes of the type nodes a type reaches, so a type a dying chain interned is minted again, through adopt's transfer, in any chain over the same root
    ├── verdicts.rs       VerdictEntry, a verdict table's entry, and VerdictKey; every table lossless, the load's read-only, a verdict placed by where its types lie
    ├── kind.rs           KKind — the shallow kind a type-accepting slot admits
    ├── record.rs         Record — a Copy view over a region slice of BinderSymbol-keyed fields, backing record types and lambda parameter identity
    ├── shape.rs          DispatchTokenElement / DeferredReturnSurface / Specificity, the readers of a shape's parts (`Shape`), and the element and record-type rebuild helpers
    ├── operators.rs      ReductionMode / FoldDirection — how a run of a signature's operators reduces, which is part of the signature's identity
    ├── schema.rs         SigSchema over symbol-sorted Members tables, the SchemaDraft the signature door canonicalizes, and the channels' canonical orders
    ├── walk.rs           Variance and the two drivers every structural recursion goes through
    ├── walk/unary.rs     the arm table behind `visit` and `rebuild`, walking nodes by reference, the position context, and `visit_free_quantified`
    ├── walk/binary.rs    the pairing table behind `lockstep`: width verdicts, the variance flip, and the rebuild door
    ├── order.rs          is_subtype_of — the order, which never solves — and fits, the relation a question reads, as one Lockstep instance differing at its leaf; satisfied_by
    ├── lattice.rs        join (subsumption-or-union, not a walk) and the meet (the rebuilding Lockstep instance, relating a variable by the rigid rule for the solver)
    ├── unify.rs          admits_with and the Collector: contributions solved to a pair of ends and bound at its least instance; the Interval a solve reports per variable
    ├── substitute.rs     the quantifier, level and head-parameter substitutions, instantiation and erasure, and a type read through intervals (bound_above among them)
    ├── signatures.rs     a signature type as a set of applications: the order between two sets and the meet the signature_meet door interns
    ├── sig_relations.rs  sig_fits and fits_application — *fits* over signature types, solving each unpinned head parameter — with their failure record, the scheme relations admits_shape and admits_function, and shape_specificity
    ├── ranking.rs        priority classes — admit_by_class, the per-class verdict class_at_least the chain records, select_by_class, and judge_by_class's never/always/maybe over static types
    ├── window.rs         RecursiveGroupWindow and seal_group — the open/seal doors and the Tarjan component pass behind them
    └── render.rs         surface-syntax rendering — the one recursion written by hand, over the chain and the symbol interner
```

The [bumpstorage](bumpstorage/README.md) crate's tree:

```
bumpstorage/src/
├── lib.rs               the bump tier: Bump, BumpAllocator (= &Bump), BumpVec, BumpBackedMap / BumpHashTable / BumpBackedSet and bump_table / bump_hash_table / bump_set, LaysRuns for a bump; the workspace's only import of bumpalo / hashbrown / allocator_api2, and `forbid(unsafe_code)`
├── tests.rs             `#[cfg(test)]` the property-case share
├── digest_table.rs      DigestTable — the insert-only table of references to entries homed by a uniformly distributed word, found by a Keyed entry's key or by a word and a test, grown through LaysRuns with no allocator, so a cell's region can host it
├── frozen_table.rs      FrozenTable — a DigestTable's read-only twin, its slots laid once and never written, so it holds no cell
└── components.rs        strongly_connected_components — Tarjan over an index graph, staged in a bump; the walk the type lattice's recursive groups and koan's scope bindings both condense by
```

The [bindgraph](bindgraph/README.md) crate is
[the binding graph](design/binding-graph.md) as a library generic over a fact
domain: bind sites laid from a description of the text, each question's
owner, the calls between bodies, the answers that give names their content, and
the instances that hold a site's answers under a binding. It names nothing of koan, and no koan module imports it.

```
bindgraph/src/
├── lib.rs               the crate root — the three layers (text, graph, bound), `forbid(unsafe_code)`, and the doctest that a path into koan does not compile
├── id.rs                the id newtypes and Site, a body's entry or one of its statements
├── domain.rs            what the embedder supplies — Facts (what the graph keeps), Domain (the content one call reads), Answers, Binding and the Doors an answer asks through, checked against its question's declared asks — and the contracts it keeps
├── text.rs              Text, the builder that describes bodies, site and answered names, questions written as drafts that keep the asks each may make, calls on an arm or a site, AnswersName edges and the contents a frame closes; and Malformed
├── text/asked.rs        a text built as it is asked — Describe, names described when first needed by a Tarjan walk over what each needs, asks answered from declared bounds, and a closed recursion narrowed
├── text/scratch.rs      the scratch text a closed recursion is evaluated in, renumbered apart from the text and holding only what it reads
├── graph.rs             Graph — BindingNode and its handle width, Ask, BindsAfter, PassesName, AnswersName, AnswerBranch, OpenCaller and the accessors over them; Field, one declared ask's place in a handle; bound_at, passed and the afresh oracle
├── graph/lay.rs         Text::finish, step by step — each question's reads, the bases, the site order, each question's and call's owner, where each answered name binds, each node's handle fields, and every refusal
├── graph/needs.rs       the arcs of need between answered names and questions, and the text components where a knot can form
├── graph/grows.rs       the refusal of a recursion that grows — one arc per mention, summary arcs through calls, strongly connected components by an iterative Kosaraju
├── bound.rs             Bound, Handle (an instance's admission in words the caller holds) and Frozen: instance looks the view up and evaluates on a miss, answers reads or replays, freeze lays the frozen part
├── bound/store.rs       where answers and views rest — the content words, the answer and view entries, Resting (a run's answers under a byte budget) and a node's ViewTable
├── bound/evaluate.rs    an evaluation — one node under one view, within one instance call, its demands on an explicit stack, knots found by Tarjan's algorithm, a filed callee's names derived again
├── tests.rs             the toy domain, the reference evaluation, hand-written cases and the laws as property tests
└── tests/               the toy, the harness, the reference, the cases, the laws, the rebuilt cases and the perf counters' test
```

## Design and roadmap

A module's design doc is the `README.md` in its own source directory, linked
from that module's top-of-file comment. The kept modules carry theirs:

- [src/parse/README.md](src/parse/README.md) — the division of labour with
  `sexlex`, the borrowed splice-free AST and its structural cache, and the
  `BUILTIN_SHAPES` table every node is classified against at construction.
- [src/memory/README.md](src/memory/README.md) — the storage tiers, the
  one-place substrate alias layer, the slot array and the knot, and the
  drop-freeness the region discipline rests on.
- [src/values/README.md](src/values/README.md) — the data values: per-kind
  resident structs born through a `Writer`, the one lifetime a value borrows at, the type memo `satisfies` reads, weight and the crossing
  verb, dict key order, and working expressions.
- [src/scope/README.md](src/scope/README.md) — lexical environments: the three
  tiers, eager and deferred mentions and the visibility rule over them, the
  components a knot can tie and the order a body's units run in, the three
  channels and unshadowable builtins, keyworded uses and their candidate lists
  and rankings, write-once slots, and the operator groups a body's statements
  are chained under.
- [src/elaborate/README.md](src/elaborate/README.md) — type expressions
  elaborated into lattice handles through the activation they are read in, and
  why one did not.
- [src/knot/README.md](src/knot/README.md) — functions, modules and circular
  data as values: the knot a component is tied into, what a birth may name, and
  the copy that re-ties a whole knot at its destination.
- [src/knot/module/README.md](src/knot/module/README.md) — modules as values:
  layout order, the views `:|` and `:!` build, the coercion that births a view's
  members, and the binding a `USING … SCOPE` block enters on.
- [src/scheduler/README.md](src/scheduler/README.md) — the deferred-work drain:
  the depth-first ready stack and the root work, what a step may name, the
  placement and use hints, delivery, the continuation and the step bundle, how
  a cell waits, and tail hops.
- [src/program/README.md](src/program/README.md) — a loaded program: the owner
  and its dependent, the program record and the `Language` above it, koan's
  step bundle, the body runner that performs the top level and every
  called body, frames' contracts and tails, and faults and their traces.
- [src/dispatch/README.md](src/dispatch/README.md) — the language koan's
  programs run under: what a node is, the builtin table, selection by priority
  class, tails under a contract, errors, and the overlap check.
- [lattice/README.md](lattice/README.md) — the symbol vocabulary and the type
  lattice as one crate below koan, and its import rule; with
  [lattice/src/symbols/README.md](lattice/src/symbols/README.md) for why a
  symbol's identity is a content digest, why the interner is not a lookup
  authority, and what a symbol's binding class buys, and
  [lattice/src/types/README.md](lattice/src/types/README.md) for the closed
  algebra: its invariants, and an index of its parts — identity, the node
  vocabulary, the relations, solving, and [the laws](lattice/src/types/laws.md)
  with what breaks without each.
- [bumpstorage/README.md](bumpstorage/README.md) — the bump tier as a crate
  below the lattice, the binding graph and koan: the arena, the digest table
  and its frozen twin, the component walk, and its import rule.
- [sexlex/README.md](sexlex/README.md) — the layout half of the parser: what it
  decides, the three things it refuses, and the three indentation regimes.
- [cellgraph/README.md](cellgraph/README.md) — the cell substrate's contract and
  verbs, with [cellgraph/src/graph/README.md](cellgraph/src/graph/README.md) for
  matrix liveness, the sealed tier and pricing, and
  [cellgraph/src/tree/README.md](cellgraph/src/tree/README.md) for tree cells.
- [bindgraph/README.md](bindgraph/README.md) — the binding graph as a
  library: its three layers, the order of bind sites and who owns a
  question, the refusal of a recursion that grows, the domain's contract,
  how an instance is found and made, and the laws.

A design no single module owns sits in [design/](design/README.md):
[gradual typing](design/gradual-typing.md) follows a type from its declaration,
through the load, to a call, [quantified types](design/quantified-types.md)
says where a `FOR ALL` may be written and what stands in for a higher-ranked
type, [modules](design/modules.md) says what a module's types are and when
two are one, [type tiers](design/type-tiers.md) says where a type the run
builds lives and when it is released, [build storage](design/build-storage.md)
says what the load and the build decide and where each rests it, and
[the binding graph](design/binding-graph.md) says which bind site owns each
decision and how one is reached through a call. The directory's
[README](design/README.md#open-cross-cutting-decisions) lists the decisions
that cross several roadmap items and are not yet made.

Future work lives in [roadmap/](roadmap/) — one file per work item, with `Requires:` /
`Unblocks:` cross-links. Its [README](roadmap/README.md) groups work into project
subdirectories — each with its own README naming the project and listing its ready-to-start
items — and derives a "Next items" list, everything with no still-open prerequisite, from
those cross-links (`tools/doclinks.py sync-next`).

The [cellgraph/](cellgraph/README.md) cell substrate carries its design in its
own module READMEs and its open work in a roadmap tree of its own, so it reads as
a standalone library rather than as Koan's internals; work items cross-link
across the trees and `doclinks` gates them as one dependency graph, but each tree
derives its own "Next items" list.

[sexlex/](sexlex/README.md) is the second crate Koan embeds: the layout half of
the parser, with no vocabulary of its own. Unlike cellgraph it carries no
roadmap tree — its README is the whole design statement, and the crate doc on
[sexlex/src/lib.rs](sexlex/src/lib.rs) is the precise form of the five rules
about whitespace, brackets, quotes, adjacency and indentation it rests on.

[lattice/](lattice/README.md) is the third: the symbol vocabulary and the type
lattice, so the lattice's closure — it names nothing of koan — holds by the
crate edge. Koan re-exports its modules under `crate::symbols` and
`crate::type_lattice`, so no koan file outside `lib.rs` names the crate. Like
sexlex it carries no roadmap tree: its open
work stays in koan's.

[bindgraph/](bindgraph/README.md) is the fourth: the binding graph, generic
over a fact domain and naming nothing of koan. Like cellgraph it carries its
open work in [a roadmap tree of its own](bindgraph/roadmap/README.md).

[bumpstorage/](bumpstorage/README.md) is the fifth: the bump tier the lattice,
the binding graph and koan all rest on, so neither of the first two depends on
the other for its storage. Koan re-exports it under `crate::memory`, so no
koan file outside `memory.rs` names the crate. Like sexlex it carries no
roadmap tree.
