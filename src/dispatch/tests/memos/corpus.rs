//! The programs the cold law holds beside the tutorial's and the caching fixtures', each named for
//! what it once caught or what it makes hit. Each is laid out whole, so it loads as it stands after
//! its prelude.
//!
//! A cold load works out each entry at each read, so the corpus leaves out the programs whose reads
//! grow exponentially then: a module body nested over a parameter past the first, a chain of `LET`s
//! each holding the last twice, and a view chain past four.

/// A signature over one hidden type, and a module fitting it.
const COUNTER: &str = r#"SIG Counter FOR ALL #[Carrier] = #[
  (VAL zero :Carrier)
  (VAL succ :(FN :{x :Carrier} -> Carrier))
]
MODULE ints = (
  (LET zero = 0)
  (LET succ = (FN :{x :Number} -> Number = #(x + 1)))
)
"#;

/// Two signatures of one member: one hiding its type, one declaring it `Any`.
const ZEROED: &str = "SIG Zeroed = #[(VAL zero :Any)]
SIG Ord FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
";

/// Overloads deciding by the types of the members two modules built at run hold.
const SAMPLED: &str = r#"SIG Sampled FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(BOTH a :Number b :Number) -> Str = #("two numbers")
EXPR #(BOTH a :Number b :Str) -> Str = #("number, string")
EXPR #(BOTH a :Str b :Number) -> Str = #("string, number")
EXPR FOR ALL #[Left Right] #(BOTH a :Left b :Right) -> Str = #("others")
"#;

/// `MAKE`, a recursion handing back its module parameter.
const MAKE: &str = r#"NEWTYPE Link = :{next :(Link | Null)}
LET chain = (Link {next = (Link {next = null})})
EXPR #(MAKE m :Counter link :Link) -> Counter = #(
  MATCH link.next WITH #{Link: (MAKE m it), Null: (MAKE m it)}
)
EXPR #(MAKE m :Counter end :Null) -> Counter = #(m)
"#;

/// Overloads of `PICK`, and of `BOTH … AND …`, deciding by a member's type.
const PICK: &str = r#"EXPR #(PICK x :Number) -> Str = #("n")
EXPR #(PICK x :Str) -> Number = #(1)
EXPR FOR ALL #[Other] #(PICK x :Other) -> Str = #("other")
EXPR #(BOTH x :Number AND y :Number) -> Str = #("nn")
EXPR FOR ALL #[Other] #(BOTH x :Other AND y :Str) -> Number = #(1)
EXPR FOR ALL #[Left Right] #(BOTH x :Left AND y :Right) -> Str = #("others")
"#;

/// Each program, by name: its preludes, then its own text.
const PROGRAMS: &[(&str, &[&str], &str)] = &[
    // A hit on a binder's tree once gathered the whole unit its miss ran in.
    (
        "a later statement reads a tree an earlier one built",
        &[COUNTER],
        r#"EXPR #(CARRIER m :Counter) -> Number = #(
  LET v = (m :| Counter)
  7
)
EXPR #(PASSER m :Counter) -> Number = #(
  LET w = (m :| Counter)
  CARRIER m
)
PRINT (PASSER (EVAL #($ints) -> Counter))
"#,
    ),
    // A miss gathers its own unit by tag, which a hit in a later unit reads whole.
    (
        "a callable reads its enclosers' statement decisions",
        &[COUNTER, MAKE, PICK],
        r#"EXPR #(USE n :Number) -> (Str | Number) = #(
  LET r = (MAKE ints chain)
  LET g = (FN :{u :Number} -> (Str | Number) = #(PICK r.zero))
  g {u = 1}
)
PRINT (USE 1)
"#,
    ),
    (
        "a callable leaving its frame reads its encloser's statement",
        &[COUNTER, MAKE, PICK],
        r#"EXPR #(MAKE_G n :Number) -> :(FN :{u :Number} -> (Str | Number)) = #(
  LET r = (MAKE ints chain)
  FN :{u :Number} -> (Str | Number) = #(PICK r.zero)
)
LET g = (MAKE_G 1)
PRINT (g {u = 1})
"#,
    ),
    (
        "a callable bound to a module built at run",
        &[COUNTER, MAKE, PICK],
        r#"EXPR #(USE n :Number) -> (Str | Number) = #(
  LET r = (MAKE ints chain)
  MODULE h OVER #[n] = (
    (LET zero = n)
    (LET succ = (FN :{x :Number} -> Number = #(x)))
  )
  LET g = (FN :{p :Counter} -> (Str | Number) = #(BOTH r.zero AND p.zero))
  g {p = h}
)
PRINT (USE 1)
"#,
    ),
    (
        "a closure over a statement-bound name beside its parameter",
        &[COUNTER, MAKE, PICK],
        r#"EXPR #(USE n :Number) -> (Str | Number) = #(
  LET r = (MAKE ints chain)
  LET g = (FN :{k :Counter} -> (Str | Number) = #(BOTH r.zero AND k.zero))
  g {k = ints}
)
PRINT (USE 1)
"#,
    ),
    (
        "a path through a module a quote's code captures",
        &[],
        r#"SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Shaped) -> Str = #(
  EVAL #(
    (LET r1 = ($p :! $Shaped))
    (LET f = (FN :{x :Number} -> Str = #(
      (LET kept :($Shaped WITH {Shape = r1.Shape}) = r1)
      ("done")
    )))
    (f {x = 1})
  ) -> Str
)
MODULE ma = (LET s = 1)
PRINT (GO ma)
"#,
    ),
    // A binder read before its unit sets its type is no module binder yet, which is an answer too.
    (
        "a callable read before the binders it captures are typed",
        &[SAMPLED],
        r#"EXPR #(USE left :Expression right :Expression) -> Str = #(
  LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample)))
  LET second = (EVAL right -> Sampled)
  LET first = ((EVAL left -> Sampled).sample)
  PRINT "between"
  go {k = 1}
)
PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable capturing a member of a part held in place",
        &[SAMPLED],
        r#"EXPR #(USE left :Expression right :Expression) -> Str = #(
  LET first = ((EVAL left -> Sampled).sample)
  LET second = (EVAL right -> Sampled)
  LET go = (FN :{n :Number} -> Str = #(BOTH first (second.sample)))
  PRINT "between"
  go {n = 1}
)
PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in a callable capturing a member of a part held in place",
        &[SAMPLED],
        r#"EXPR #(USE left :Expression right :Expression) -> Str = #(
  LET first = ((EVAL left -> Sampled).sample)
  LET second = (EVAL right -> Sampled)
  LET go = (FN :{n :Number} -> Str = #(
    LET inner = (FN :{m :Number} -> Str = #(BOTH first (second.sample)))
    PRINT "outer"
    inner {m = n}
  ))
  PRINT "between"
  go {n = 1}
)
PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable building the module it reads beside a capture",
        &[SAMPLED],
        r#"EXPR #(USE left :Expression right :Expression) -> Str = #(
  LET built = (EVAL left -> Sampled)
  LET first = (built.sample)
  LET go = (FN :{code :Expression} -> Str = #(
    PRINT "called"
    LET second = (EVAL code -> Sampled)
    PRINT "between"
    BOTH first (second.sample)
  ))
  go {code = right}
)
PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in an arm capturing a part held outside it",
        &[SAMPLED],
        r#"EXPR #(USE n :Number left :Expression right :Expression) -> Str = #(
  LET first = ((EVAL left -> Sampled).sample)
  MATCH n WITH #{
    0: (
      (LET second = (EVAL right -> Sampled))
      (LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample))))
      (PRINT "in arm")
      (go {k = 1})
    ),
    Number: ("other")
  }
)
PRINT (USE 0 #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in an arm capturing two members alone",
        &[SAMPLED],
        r#"EXPR #(USE n :Number left :Expression right :Expression) -> Str = #(
  LET built = (EVAL left -> Sampled)
  LET first = (built.sample)
  MATCH n WITH #{
    0: (
      (LET other = (EVAL right -> Sampled))
      (LET second = (other.sample))
      (LET go = (FN :{k :Number} -> Str = #(BOTH first second)))
      (PRINT "in arm")
      (go {k = 1})
    ),
    Number: ("other")
  }
)
PRINT (USE 0 #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in an arm of an arm capturing a part each holds",
        &[SAMPLED],
        r#"EXPR #(USE n :Number left :Expression right :Expression) -> Str = #(
  MATCH n WITH #{
    0: (
      (LET first = ((EVAL left -> Sampled).sample))
      (MATCH n WITH #{
        0: (
          (LET second = (EVAL right -> Sampled))
          (LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample))))
          (go {k = 1})
        ),
        Number: ("inner other")
      })
    ),
    Number: ("other")
  }
)
PRINT (USE 0 #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in a tail recursion capturing a part held in place",
        &[SAMPLED],
        r#"EXPR #(TURN n :Number code :Expression other :Expression) -> Str = #(
  LET first = ((EVAL code -> Sampled).sample)
  LET second = (EVAL other -> Sampled)
  LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample)))
  PRINT (go {k = n})
  MATCH n WITH #{0: ("done"), Number: (TURN (n - 1) other code)}
)
PRINT (TURN 3 #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in a module body in a callable capturing a part held in place",
        &[SAMPLED],
        r#"EXPR #(USE left :Expression right :Expression) -> Str = #(
  MODULE pair OVER #[left right] = (
    (LET first = ((EVAL left -> Sampled).sample))
    (LET second = (EVAL right -> Sampled))
    (LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample))))
    (LET c = (go {k = 1}))
  )
  PRINT "between"
  pair.c
)
PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = "hi")))
"#,
    ),
    (
        "a callable in a module body at the top level capturing a part held in place",
        &[SAMPLED],
        r#"LET left = #(MODULE made = (LET sample = 1))
LET right = #(MODULE made = (LET sample = "hi"))
MODULE pair = (
  (LET first = ((EVAL left -> Sampled).sample))
  (LET second = (EVAL right -> Sampled))
  (LET go = (FN :{k :Number} -> Str = #(BOTH first (second.sample))))
  (LET c = (go {k = 1}))
)
PRINT "between"
PRINT (pair.c)
"#,
    ),
    (
        "a callable reading a module its encloser retyped",
        &[],
        r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
MODULE ints = (LET zero = 0)
EXPR #(HELD g :(Counter WITH {Carrier = Number})) -> Number = #(
  LET m = (g :! Counter)
  LET f = (FN :{} -> Number = #(ECHO m))
  f {}
)
EXPR #(TWICE g :(Counter WITH {Carrier = Number})) -> Number = #(
  PRINT (HELD g)
  HELD g
)
PRINT (TWICE ints)
"#,
    ),
    (
        "a callable reading a nested module its encloser retyped",
        &[],
        r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
MODULE ints = (LET zero = 0)
SIG Outer = #[(VAL inner :(Counter WITH {Carrier = Number}))]
MODULE outer = (LET inner = ints)
EXPR #(GO g :Outer) -> Number = #(
  LET o = (g :! Outer)
  LET f = (FN :{} -> Number = #(ECHO o.inner))
  f {}
)
PRINT (GO outer)
"#,
    ),
    (
        "a closure, a quote and a knot each leaving the frame it views in",
        &[COUNTER],
        r#"EXPR #(MKCLOSURE m :Counter) -> :(FN :{x :Number} -> Number) = #(
  LET v = (m :| Counter)
  FN :{x :Number} -> Number = #(
    LET w = [v.zero]
    1
  )
)
EXPR #(MKQUOTE m :Counter) -> :Code = #(
  LET v = (m :| Counter)
  (#((LET w = [$v.zero]) (2)))
)
EXPR #(MKTIED m :Counter) -> :(FN :{x :Number} -> Number) = #(
  LET v = (m :| Counter)
  LET even = (FN :{x :Number} -> Number = #(
    LET w = [v.zero]
    odd {x = x}
  ))
  LET odd = (FN :{x :Number} -> Number = #(3))
  even
)
LET run = (FN :{n :Number} -> :(LIST OF Number) = #(
  LET f = (MKCLOSURE ints)
  LET q = (MKQUOTE ints)
  LET g = (MKTIED ints)
  LET again = (MKCLOSURE ints)
  [(f {x = 0}), (EVAL q -> Number), (g {x = 0})]
))
PRINT (run {n = 0})
"#,
    ),
    // A tree holding a leaf no binder names is kept by its digest, and a closed building re-stamped
    // by what it is re-stamped to.
    (
        "two statements view a binder annotated over a part held in place",
        &[ZEROED],
        r#"EXPR #(CHECK code :Expression) -> Str = #(
  LET held :Zeroed = (EVAL code -> Zeroed)
  LET first = (held :| Ord)
  LET second = (held :| Ord)
  PRINT "between"
  "done"
)
PRINT (CHECK #(MODULE made = (LET zero = 0)))
"#,
    ),
    (
        "two statements view a member of a module body over a capture",
        &[ZEROED],
        r#"EXPR #(CHECK code :Expression) -> Str = #(
  LET held = (EVAL code -> Zeroed)
  MODULE outer OVER #[held] = (LET inner :Zeroed = held)
  LET first = (outer.inner :| Ord)
  LET second = (outer.inner :| Ord)
  "done"
)
PRINT (CHECK #(MODULE made = (LET zero = 0)))
"#,
    ),
    (
        "two statements view a field holding a part held in place",
        &[ZEROED],
        r#"EXPR #(CHECK code :Expression) -> Str = #(
  LET r :(:{m :Zeroed}) = {m = (EVAL code -> Zeroed)}
  LET first = (r.m :| Ord)
  LET second = (r.m :| Ord)
  "done"
)
PRINT (CHECK #(MODULE made = (LET zero = 0)))
"#,
    ),
    (
        "two statements re-stamp one closed record",
        &[COUNTER],
        r#"LET r = {a = ints, b = {c = ints, d = 1}}
LET s :(:{b :(:{c :Counter})}) = r
LET t :(:{b :(:{c :Counter})}) = r
LET first = (s.b.c :| Counter)
LET second = (t.b.c :| Counter)
PRINT "done"
"#,
    ),
    (
        "two statements re-stamp one record over a parameter",
        &[COUNTER],
        r#"EXPR #(CHECK m :Counter) -> Str = #(
  LET r = {a = m, b = {c = m}}
  LET s :(:{b :(:{c :Counter})}) = r
  LET t :(:{b :(:{c :Counter})}) = r
  LET first = (s.b.c :| Counter)
  LET second = (t.b.c :| Counter)
  "done"
)
PRINT (CHECK (EVAL #($ints) -> Counter))
"#,
    ),
    (
        "two statements read a surfaced member",
        &[COUNTER],
        r#"EXPR #(CHECK m :Counter) -> Str = #(
  USING (m :! Counter) SCOPE (
    LET a = zero
    LET b = zero
    PRINT "in"
  )
  "done"
)
PRINT (CHECK (EVAL #($ints) -> Counter))
"#,
    ),
    (
        "two statements view a field beside one no binder names",
        &[COUNTER],
        r#"EXPR #(CHECK m :Counter code :Expression) -> Str = #(
  LET r = {m = m, n = (EVAL code -> Number)}
  LET first = (r.m :| Counter)
  LET second = (r.m :| Counter)
  "done"
)
PRINT (CHECK (EVAL #($ints) -> Counter) #(1 + 1))
"#,
    ),
    (
        "two statements view a field of a re-stamped record beside one no binder names",
        &[COUNTER],
        r#"EXPR #(CHECK m :Counter code :Expression) -> Str = #(
  LET r = {m = m, n = (EVAL code -> Number)}
  LET s :(:{m :Counter n :Number}) = r
  LET first = (s.m :| Counter)
  LET second = (s.m :| Counter)
  "done"
)
PRINT (CHECK (EVAL #($ints) -> Counter) #(1 + 1))
"#,
    ),
    // Each reads one entry from two units, which the programs above read from one alone.
    (
        "a statement reads a view the fourth over a parameter twice",
        &[COUNTER],
        r#"EXPR #(CHECK m :Counter) -> Str = #(
  LET v1 = (m :| Counter)
  LET v2 = (v1 :| Counter)
  LET v3 = (v2 :| Counter)
  LET v4 = (v3 :| Counter)
  LET first = v4.zero
  LET second = v4.zero
  "done"
)
PRINT (CHECK (EVAL #($ints) -> Counter))
"#,
    ),
    (
        "two statements read a view over a closed module",
        &[COUNTER],
        r#"LET v = (ints :| Counter)
LET first = v.zero
LET second = v.zero
PRINT (v.zero)
"#,
    ),
    (
        "two annotations spell a path through a module name",
        &[],
        r#"MODULE outer = (
  MODULE inner = (LET Elt = Str)
)
LET x :(outer.inner.Elt) = "s"
LET y :(outer.inner.Elt) = x
PRINT y
"#,
    ),
    (
        "a callable spells a path through a member of a module it captures",
        &[COUNTER],
        r#"LET outer = (FN :{m :Counter} -> Str = #(
  MODULE box OVER #[m] = (LET v = (m :| Counter))
  LET x :(box.v.Carrier) = box.v.zero
  LET inner = (FN :{k :Number} -> (box.v.Carrier) = #(
    LET q = box
    LET z = x
    z
  ))
  "done"
))
PRINT (outer {m = ints})
"#,
    ),
    (
        "two statements name the type of one value of a class",
        &[COUNTER],
        r#"LET g = (FN :{m :Counter} -> Number = #(
  LET v = (m :| Counter)
  LET z :(LIST OF (v.Carrier)) = [v.zero]
  LET one :(LIST OF (TYPE OF z)) = [z]
  LET two :(LIST OF (TYPE OF z)) = [z]
  1
))
PRINT (g {m = ints})
"#,
    ),
    (
        "a path through a record's field types two uses",
        &[COUNTER],
        r#"EXPR FOR ALL #[Elt] #(NAMED y :Elt) -> Str = #("other")
EXPR #(NAMED y :Number) -> Str = #("number")
LET h = (FN :{m :Counter} -> :{a :Counter} = #({a = m}))
LET g = (FN :{m :Counter} -> Str = #(
  LET r = (h {m = m})
  LET x :(r.a.Carrier) = r.a.zero
  LET first = (NAMED x)
  NAMED x
))
PRINT (g {m = ints})
"#,
    ),
];

/// Each program beside its name, its preludes ahead of it.
pub(super) fn programs() -> Vec<(String, String)> {
    (PROGRAMS.iter())
        .map(|(name, preludes, source)| {
            let source = preludes.concat() + source;
            (name.to_string(), source)
        })
        .collect()
}
