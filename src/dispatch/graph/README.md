# The fact domain over the binding graph

Koan's **fact domain** over [the binding graph](../../../design/binding-graph.md):
what a name is bound to, how a question is asked of names bound to content,
how a term over names is applied to a binding, and which names a term
mentions. It is the embedder's half of [the crate's contract](../../../bindgraph/README.md#the-domains-contract);
[the build](../../build/README.md#the-binding-graphs-text) describes the program
to the graph as it types it, and this module answers over it
([`graph.rs`](../graph.rs)).

## Names and content

A name of the graph is one of the variables the types a question or a term
names are written over: a site name's lexical level, or a derived name — an
answered name, or a binder's carried name — or a path class's variable. What a
parameter declared at a bare `FOR ALL` name or at a union carries is a carried
name too, and a union parameter is judged at its declared union in every call.
A module binder's **content name** is no variable: a question reads it only
through a view's carrier or a tree's identity over the binder.

A binding gives a name a `Content`: a type, the type a module carries, or a
module's digest beside its bare signature and sealing. A type may still be
written over a caller's names left open, each named by its address in its
base, never by a lexical level, since two bodies number their names alike. An
answered name no answer gives content is its rigid, named by its address too.

**A name with no content has two bounds**, each a type or a module's signature
written over earlier names, and the domain answers from them where one answer
holds for every content between
([bounds](../../../design/binding-graph.md#every-name-has-two-bounds)).

## The domain

- **Ask.** `ask` writes each content into the question's positions and asks
  the closed door, or [the rigid answer](../../scope/rigid.rs) where a
  position stays open. Each position whose content holds an open variable or
  a rigid is freshened apart from every other, so no judgement relates two.
  Whether a path's type member is declared is asked through module
  substitution instead: yes where it resolves the path's class, no where the
  module the binding gives declares no such member. Each derived name and path
  class is a name the crate answers, once under a view however many sites read
  it.
- **Apply.** `apply` writes a binding into a term, each name it leaves open
  written as its open variable, and gives nothing where a derived name's rule
  cannot compute over the content. It reduces one rule, the term's own: any
  other name the term reads is handed its content by the crate. A module a
  call passes by its content tree is applied by tree application, giving the
  callee's carried and content names what a frame binds its parameter to.
  Where the binding leaves the tree open but gives its one leaf, read through
  no member, a carried type alone, the carried name gets that type retyped as
  the run retypes it. Where the carried type does not fit the parameter's
  declared type, nothing passes: the call is refused where it is judged.
- **Arrives.** A content arrives at a holder only where a run binding the
  holder at its site would bind exactly it, by the name's kind: a type name a
  concrete type, a carried name the type a module carries, a content name a
  module; never a rigid or a type still open.
- **Union, meet and order** are the crate's join, meet and lying-under of
  contents, the lattice's on types. A module's content or a scheme lies only
  under itself and `Any`, and over itself and `Never`, so two different ones
  meet at `Never` and join at `Any`. **An end** reads a type through its
  variables at one end.
- **Rigid** is what a term writes for a name known by its bounds alone: a site
  name's open variable or an answered name's rigid, each between those bounds.
- **Mentions** are the variables a term or an ask is written over, read off it
  and never listed by a rule.

Two closed functions read a module binder's content under a binding, each over
the laid facts and the binding's content alone, and the load reads each with
names left open: **module substitution** ([`classes.rs`](classes.rs)), what a
binding makes a path class's variable and what a path reads off a module's
content tree, through the module the class's recipe tree shows: a leaf's by the
type its binder carries, a retype's by its restamp target over what its source
shows, a closed tree's by its signature, and a retype to a meet leaving a head
parameter open by none where its source shows none, or shows a type that leaves
one open itself; and **tree application**
([`trees.rs`](trees.rs)), a content tree with a call or a binding written into
its leaves and the views, retypes, member reads, record values and variants over
it built again, and a `MATCH` arm's `it` reduced where it can tell the arm the
run takes, by the run's own choice of arm: to the content the run binds `it` to,
or, where the run takes another arm, to nothing that passes. Applying a binding
to a tree works out each view and each restamp in it once. Module substitution
leaves a class unanswered where its type is not each pin written on its module,
and the run refuses the path. One door, `Classes::class_outcome`, gives a class
its type or says why it has none (`Unread`): the signature that declares no such
member, the module the class was read off, or the class its paths fall in with
the binding written in. The run words its fault by that answer
(`Rebinds::unread`), never by a search of its own. Tree application is one
evaluator, `Applying`: the walk calls it over the records it is writing,
with nothing bound, and the domain over the laid ones, under what an instance
binds.
[`modules.rs`](modules.rs) hands both what a question asked under a binding
reads: the class recipes the graph holds, every path of a class with the binder
it is rooted at, an alias's application stripped of its pins, and the contents the binding gives the names those read. All
the paths of a class are one type in a run, so whichever root the binding binds
answers it. Every function here is closed over its inputs and types no
statement.

A frame closing a type of a record reads each name the type is written over
through the crate, under what its slots bind (`rebound_under`), and leaves a
name its binding says nothing of as it stands. Where that name is written over
names an earlier node answers, the crate is given them first, all of one node's
under one view, so the node is evaluated once. A carried name it closes itself.
Where it binds the binder to a module, the name is the type that module
carries: the binder's ends never close to another type, and reading them would
read the ends of every module it is built from. Any other carried name is the
one type its two ends close to, else the type its binder's value carries, else
itself between the ends written over.

## The run's door and the load's refusals

An `EVAL` makes its code's instances through one door: the names its entry
binds, converted to the graph's contents, handed to the base's instances, which
find each filed by view or make it. The load makes every other instance, and
reports the first refusal one of them answers, worded under that instance's
binding and placed at the call that entered it
([refusal](../../build/README.md#refusal)).

## Laws

[The rigid answer is every binding's](tests.rs): a rigid answer holds under
every binding within the names' bounds. The instance laws over the graph are the
dispatch suite's ([properties](../../build/README.md#properties)).
