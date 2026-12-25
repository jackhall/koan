//! Programs whose checks read a module's members, for the laws of [`super`]: a module's own
//! carrier, a member's path, a module rebuilt over another's members, and one held at a binder.

/// Programs the load refuses, by a name for each.
pub(super) const REFUSED: &[(&str, &str)] = &[
    (
        "readoffaletofamoduleboundedname",
        r##"MODULE one = (LET c = 2)
EXPR FOR ALL #{Elt: Module} #(GO m :Elt) -> Str = #(
  (LET q = m)
  (PRINT q.c)
  ("ok"))
PRINT "start"
PRINT (GO one)"##,
    ),
    (
        "typememberlackingthrougharecord",
        r##"SIG Leaf FOR ALL #[Car] = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL r :{a :Md})]
SIG Top = #[(VAL t :Mid)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET r = {a = leaf})
MODULE top = (LET t = mid)
EXPR FOR ALL #{Elt: Mid} #(GO m :Elt) -> Str = #(
  (PRINT :(m.r.a.Zz))
  ("ok"))
PRINT "start""##,
    ),
    (
        "carrierboundedbyarecordoramodule",
        r##"SIG Has = #[(VAL n :Number)]
NEWTYPE Pt = :{n :Number}
MODULE one = (LET n = 1)
SIG Uu FOR ALL #{Car: :(:{n :Number} | Has)} = #[(VAL v :Car)]
MODULE hr = (LET v = {n = 1})
EXPR #(GO m :Uu) -> Str = #(
  (PRINT m.v.n)
  ("ok"))
PRINT "start""##,
    ),
    (
        "matchofarecordandaparametersmodule",
        r##"SIG Has = #[(VAL n :Number)]
NEWTYPE Pt = :{n :Number}
MODULE one = (LET n = 1)
EXPR #(GO m :Module) -> Str = #(
  (LET w = (MATCH 1 WITH #{0: {n = 2}, _: m}))
  (PRINT w.n)
  ("ok"))
PRINT "start""##,
    ),
    (
        "matchofanewtypeandaparametersmodule",
        r##"SIG Has = #[(VAL n :Number)]
NEWTYPE Pt = :{n :Number}
MODULE one = (LET n = 1)
EXPR #(GO m :Module) -> Str = #(
  (LET w = (MATCH 1 WITH #{0: (Pt {n = 2}), _: m}))
  (PRINT w.n)
  ("ok"))
PRINT "start""##,
    ),
    (
        "typeoftwomodulesmembers",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid AT n :Mid) -> Str = #(
  (LET y :(m.k.Car) = n.k.c)
  ("ok"))
PRINT "start""##,
    ),
    (
        "memberofamemberoutsideitsbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Str = #(
  (m.k.c))
PRINT "start""##,
    ),
    (
        "typememberlackingtwodeep",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR FOR ALL #{Elt: Mid} #(GO m :Elt) -> Str = #(
  (PRINT :(m.k.Zz))
  ("ok"))
PRINT "start""##,
    ),
    (
        "typememberlackingthreedeep",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
SIG Top FOR ALL #{Tp: Mid} = #[(VAL j :Tp)]
MODULE top = (LET j = mid)
EXPR #(GO m :Top) -> Str = #(
  (PRINT :(m.j.k.Zz))
  ("ok"))
PRINT "start""##,
    ),
    (
        "matchofarecordandamodule",
        r##"SIG Has = #[(VAL n :Number)]
MODULE aa = (LET n = 1)
NEWTYPE Pt = :{n :Number}
SIG Ab FOR ALL #{Car: Has} = #[(VAL v :Car)]
MODULE one = (LET v = aa)
EXPR #(GO m :Ab) -> Str = #(
  (LET w = (MATCH 1 WITH #{0: {n = 2}, _: m.v}))
  (PRINT w.n)
  ("ok"))
PRINT "start"
PRINT (GO one)"##,
    ),
    (
        "fieldofamademodulesrecord",
        r##"EXPR FOR ALL #{Elt: Number} #(LL x :Elt) -> Str = #(
  (MODULE mm OVER #[x] = (LET q = {a = x}))
  (PRINT mm.q.a.zz)
  ("ok"))
PRINT "start""##,
    ),
    (
        "memberofamademodulesrecord",
        r##"EXPR FOR ALL #{Elt: Number} #(LL x :Elt) -> Str = #(
  (MODULE mm OVER #[x] = (LET q = {a = x}))
  (PRINT :(mm.q.a.Zz))
  ("ok"))
PRINT "start""##,
    ),
    (
        "fieldofagivenmodulesmember",
        r##"MODULE cc = (LET one = 1)
EXPR #(LL m :Module) -> Str = #(
  (MODULE mm OVER #[m] = (LET q = m.one))
  (PRINT mm.q.zz)
  ("ok"))
PRINT "start"
PRINT (LL cc)"##,
    ),
    (
        "fieldnocandidatehas",
        r##"EXPR #(PICK n :Number) -> :{a :Number, one :Number} = #({a = n, one = 1})
EXPR #(PICK n :Str) -> :{a :Str} = #({a = n})
EXPR #(GO Elt :Type x :Elt) -> Str = #(
  (LET d = (PICK x))
  (PRINT d.zz)
  ("ok")
)
PRINT "start""##,
    ),
    (
        "membernocandidatehas",
        r##"EXPR #(PICK n :Number) -> :{a :Number, one :Number} = #({a = n, one = 1})
EXPR #(PICK n :Str) -> :{a :Str} = #({a = n})
EXPR #(GO Elt :Type x :Elt) -> Str = #(
  (LET d = (PICK x))
  (PRINT :(d.Zz))
  ("ok")
)
PRINT "start""##,
    ),
    (
        "fieldofalist",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR #(GET m :Module) -> Str = #(
  PRINT [m].zero
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "fieldofalistmade",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR #(GET m :Module) -> Str = #(
  (LET d = (LL m))
  (PRINT d.zero)
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "fieldofalistlisted",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR #(GET m :Module) -> Str = #(
  MATCH ([(LL m)] 0) UNDER Result WITH #{Ok: (PRINT it.zero), _: "e"}
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "fieldofarecordlisted",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR #(GET m :Module) -> Str = #(
  MATCH ([{a = m}] 0) UNDER Result WITH #{Ok: (PRINT it.zero), _: "e"}
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "fieldofalistofanyelement",
        r##"EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(GET x :Elt) -> Str = #(
  MATCH ([(LL x)] 0) UNDER Result WITH #{Ok: (PRINT it.zero), _: "e"}
)
PRINT "start"
PRINT (GET 5)"##,
    ),
    (
        "modulenested",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (MATCH ([[m]] 0) UNDER Result WITH #{Ok: (MATCH (it 0) UNDER Result WITH #{Ok: (PRINT it.zero), _: "e"}), _: "e"})
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleboxed",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (MATCH ([m] 0) UNDER Result WITH #{Ok: (PRINT (BOX it).b.zero), _: "e"})
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulecapturedelement",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (MATCH ([m] 0) UNDER Result WITH #{Ok: ((LET d = it) (LET f = (FN :{n :Number} -> Str = #(PRINT d.zero))) (f {n = 1})), _: "e"})
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleboxlisted",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (MATCH ([(BOX m)] 0) UNDER Result WITH #{Ok: ((LET Kt = :(it.b.Zero)) ("ok")), _: "e"})
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulerecordtype",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (LET r = {m = m}) (LET Kt = :(r.m.Zero)) ("ok")
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulerebuilt",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH (Result.Ok ([m] 0)) UNDER Result WITH #{
    Ok: (MATCH it UNDER Result WITH #{Ok: ((PRINT it.zero) ("ok")), _: "e"})
    _: "e"
  })
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulerebuiltrecord",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{
    Ok: (
      (LET r = (Result.Ok {m = it}))
      (MATCH r UNDER Result WITH #{Ok: ((PRINT it.m.zero) ("ok")), _: "e"}))
    _: "e"
  })
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleheldinbody",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{
    Ok: (
      (LET d = it)
      (MODULE mm OVER #[d] = (LET q = d))
      (PRINT mm.q.zero)
      ("ok"))
    _: "e"
  })
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleheldinbodytype",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{
    Ok: (
      (LET d = it)
      (MODULE mm OVER #[d] = (LET q = d))
      (LET Kt = :(mm.q.Zero))
      ("ok"))
    _: "e"
  })
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulerecordlisted",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH ([{m = m}] 0) UNDER Result WITH #{
    Ok: ((PRINT :(it.m.Zero)) ("ok"))
    _: "e"
  })
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulelisted",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{Ok: ((PRINT it.zero) ("ok")), _: "e"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulelistedhad",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{Ok: ((PRINT it.one) ("ok")), _: "e"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulelistedtype",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  MATCH ([m] 0) UNDER Result WITH #{Ok: ((LET Kt = :(it.Zero)) ("ok")), _: "e"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduledict",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  (LET xs = {"k": m})
  (MATCH (xs "k") UNDER Result WITH #{Ok: ((LET q = it) (PRINT q.one)), _: "e"})
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "typeofnumber",
        r##"LET q = 1
EXPR #(GET b :Number) -> Str = #(
  LET Kt = :(b.Kind)
  "ok"
)
PRINT "start"
PRINT (GET 1)"##,
    ),
    (
        "typeofrecord",
        r##"EXPR #(GET b :{k :Number}) -> Str = #(
  LET Kt = :(b.Kind)
  "ok"
)
PRINT "start"
PRINT (GET {k = 1})"##,
    ),
    (
        "typeoflist",
        r##"LET q = 1
EXPR #(GET b :(LIST OF Number)) -> Str = #(
  LET Kt = :(b.Kind)
  "ok"
)
PRINT "start"
PRINT (GET [1])"##,
    ),
    (
        "typeofnewtype",
        r##"NEWTYPE Dist = Number
EXPR #(GET b :Dist) -> Str = #(
  LET Kt = :(b.Kind)
  "ok"
)
PRINT "start"
PRINT (GET (Dist 1))"##,
    ),
    (
        "typeofwrapped",
        r##"SIG One FOR ALL #[Car] = #[(VAL one :Car)]
NEWTYPE Wrap = One
MODULE bb = (LET one = 1)
EXPR #(GET b :Wrap) -> Str = #(
  LET Kt = :(b.Car)
  "ok"
)
PRINT "start"
PRINT (GET (Wrap bb))"##,
    ),
    (
        "typeofunion",
        r##"EXPR #(GET b :(Number | Str)) -> Str = #(
  LET Kt = :(b.Kind)
  "ok"
)
PRINT "start"
PRINT (GET 1)"##,
    ),
    (
        "typeofany",
        r##"EXPR #(GET b :{p :Any}) -> Str = #(
  LET Kt = :(b.p.Kind)
  "ok"
)
PRINT "start"
PRINT (GET {p = 1})"##,
    ),
    (
        "modulefield",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET r :{m :Module}) -> Str = #(
  LET d = r.m.zero
  "ok"
)
PRINT "start"
PRINT (GET {m = bb})"##,
    ),
    (
        "modulehad",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET r :{m :Module}) -> Str = #(
  LET d = r.m.one
  "ok"
)
PRINT "start"
PRINT (GET {m = bb})"##,
    ),
    (
        "moduleguard",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET x :(Module | Number)) -> Str = #(
  MATCH x WITH #{:Module: ((PRINT it.zero) ("module")), _: "number"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleguardself",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  MATCH m WITH #{:Module: ((PRINT it.one) ("module")), _: "other"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleguardtype",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET x :(Module | Number)) -> Str = #(
  MATCH x WITH #{:Module: ((LET Kt = :(it.Zero)) ("module")), _: "number"})
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "modulelet",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET r :{m :Module}) -> Str = #(
  (LET d :Module = r.m)
  (PRINT d.one)
)
PRINT "start"
PRINT (GET {m = bb})"##,
    ),
    (
        "modulelist",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET xs :(LIST OF Module)) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: ((LET d = it.zero) ("ok")), _: "e"}
)
PRINT "start"
PRINT (GET [bb])"##,
    ),
    (
        "moduletype",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET r :{m :Module}) -> Str = #(
  LET d = r.m.Zero
  "ok"
)
PRINT "start"
PRINT (GET {m = bb})"##,
    ),
    (
        "moduleunion",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :(Module | :{one :Number})) -> Str = #(
  (LET d = m.one)
  ("ok")
)
PRINT "start"
PRINT (GET bb)"##,
    ),
    (
        "moduleval",
        r##"SIG Holder = #[(VAL m :Module)]
MODULE bb = (LET one = 1)
MODULE hh = (LET m = bb)
EXPR #(GET h :Holder) -> Str = #(
  (LET d = h.m.zero)
  ("ok")
)
PRINT "start"
PRINT (GET hh)"##,
    ),
    (
        "members_of_two_fields_modules",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE nums = ((LET zero = 0) (LET more = 1))
MODULE strs = ((LET zero = "a") (LET more = "b"))
EXPR #(GO r :{a :(Counter & Stack), b :(Counter & Stack)}) -> Str = #(
  LET u :(r.a.Carrier) = r.b.zero
  "bad"
)
PRINT (GO {a = nums, b = strs})"##,
    ),
    (
        "two_modules_of_one_bound",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE wide = (LET zero :(Number | Str) = 0)
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Outer: Counter} #(TWO m :Outer AND k :Outer) -> Str = #(
  (LET z :(k.Carrier) = m.zero)
  "bad"
)
PRINT (TWO wide AND ints)"##,
    ),
    (
        "members_of_two_modules",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE unis = (LET zero :(Number | Str) = "s")
EXPR FOR ALL #{Outer: Counter} #(KEEP m :Outer n :Outer) -> m.Carrier = #((LET z :(m.Carrier) = n.zero) (z))
EXPR FOR ALL #{Outer: Counter} #(VIA l :(LIST OF Outer) m :Outer n :Outer) -> Str = #((LET z = (KEEP m n)) ("ok"))
LET l :(LIST OF Counter) = [ints unis]
PRINT (VIA l ints unis)
PRINT (KEEP ints unis)"##,
    ),
    (
        "alias_of_a_meet_in_an_arm",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
SIG Eater FOR ALL #[Carrier] = #[(VAL zero :Carrier) (EXPR #(EAT _ :Carrier) -> Str)]
MODULE eats = ((LET zero = 0) (LET more = "s") (EXPR #(EAT x :(Number | Str)) -> Str = #("ate")))
EXPR #(GO k :(Eater & Stack) n :Number) -> Str = #(
  (LET h = k)
  (MATCH n WITH #{
    0: ("zero"),
    _: ((LET t :(h.Carrier) = h.zero) ("read"))
  })
)
PRINT (GO eats 0)
PRINT (GO eats 1)"##,
    ),
    (
        "meet_no_module_fits",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
SIG Eater FOR ALL #[Carrier] = #[(VAL zero :Carrier) (EXPR #(EAT _ :Carrier) -> Str)]
MODULE eats = ((LET zero = 0) (LET more = "s") (EXPR #(EAT x :(Number | Str)) -> Str = #("ate")))
EXPR #(GO k :(Eater & Stack) n :Number) -> Str = #(
  (LET h = k)
  (MATCH n WITH #{
    0: ("zero"),
    _: ((LET t :(k.Carrier) = k.zero) ("read"))
  })
)
PRINT (GO eats 0)
PRINT (GO eats 1)"##,
    ),
    (
        "alias_at_another_s_carrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE unis = (LET zero :(Number | Str) = "s")
EXPR #(KIND x :(LIST OF Number)) -> Str = #("numbers")
EXPR #(KIND x :(LIST OF (Number | Str))) -> Str = #("either")
EXPR FOR ALL #[Elt] #(KIND x :(LIST OF Elt)) -> Str = #("list")
EXPR #(GO g :Counter k :((Counter WITH {Carrier = g.Carrier}) & Stack)) -> Str = #(
  (LET h = k)
  (LET t :(LIST OF h.Carrier) = [h.zero])
  (KIND t)
)
PRINT (GO unis unis)"##,
    ),
    (
        "alias_at_another_s_carrier_apart",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = (LET zero = 0)
MODULE unis = (LET zero :(Number | Str) = "s")
MODULE narrow = ((LET zero = 0) (LET more = 1))
MODULE mixed = ((LET zero = 0) (LET more = "s"))
EXPR #(KIND x :(LIST OF Number)) -> Str = #("numbers")
EXPR #(KIND x :(LIST OF (Number | Str))) -> Str = #("either")
EXPR FOR ALL #[Elt] #(KIND x :(LIST OF Elt)) -> Str = #("list")
EXPR #(GO g :Counter k :((Counter WITH {Carrier = g.Carrier}) & Stack)) -> Str = #(
  (LET h = k)
  (LET t :(LIST OF h.Carrier) = [h.zero])
  (KIND t)
)
PRINT (GO unis mixed)
PRINT (GO ints narrow)
PRINT (GO ints mixed)"##,
    ),
    (
        "other_member_at_the_carrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = (LET zero = 0)
MODULE narrow = ((LET zero = 0) (LET more = 1))
MODULE mixed = ((LET zero = 0) (LET more = "s"))
EXPR #(GO g :Counter k :((Counter WITH {Carrier = g.Carrier}) & Stack)) -> Str = #(
  (LET h = k)
  (LET t :(h.Carrier) = k.more)
  ("x")
)
PRINT (GO ints narrow)
PRINT (GO ints mixed)"##,
    ),
    (
        "closure_at_a_type_parameter",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = "s")
EXPR #(NAME x :Number) -> Str = #("number")
EXPR #(NAME x :Str) -> Str = #("str")
EXPR FOR ALL #[Elt] #(NAME x :Elt) -> Str = #("other")
EXPR #(MK d :Counter Want :Type) -> :(FN :{} -> Str) = #(
  (LET z = d.zero)
  (FN :{} -> Str = #((LET y :Want = z) (NAME y))))
LET f = (MK ints Number)
PRINT (f {})
LET g = (MK strs Number)
PRINT (g {})"##,
    ),
    (
        "rebuilt_without_a_member",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(GO x :Counter) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (TAKE y)
)
PRINT (GO ints)"##,
    ),
    (
        "rebuilt_with_a_member_apart",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL next :(FN :{x :Carrier} -> Carrier))]
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Wide: Counter} #(GO x :Wide) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET next = (FN :{x :Number} -> Number = #(x)))))
  (LET h :Stack = y)
  "bad"
)
PRINT (GO ints)"##,
    ),
    (
        "rebuilt_beside_its_source",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #{Wide: Counter} #(PAIR x :Wide y :Wide) -> Str = #("pair")
MODULE ints = (LET zero = 0)
EXPR #(GO x :Counter) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (PAIR x y)
)
PRINT (GO ints)"##,
    ),
    (
        "opaque_added_to",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 4) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
LET c = (ints :| Counter)
EXPR #(USE m :Counter) -> Number = #(m.zero + 1)
PRINT "start"
PRINT (USE c)"##,
    ),
    (
        "opaque_returned",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 4) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
LET c = (ints :| Counter)
EXPR #(USE m :Counter) -> Number = #(m.zero)
PRINT "start"
PRINT (USE c)"##,
    ),
    (
        "opaque_taken",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 4) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
LET c = (ints :| Counter)
EXPR #(DOUBLE n :Number) -> Number = #(n + n)
EXPR #(USE m :Counter) -> Number = #(DOUBLE m.zero)
PRINT "start"
PRINT (USE c)"##,
    ),
    (
        "opaque_annotated",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 4) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
LET c = (ints :| Counter)
EXPR #(USE m :Counter) -> Number = #((LET n :Number = m.zero) (n))
PRINT "start"
PRINT (USE c)"##,
    ),
    (
        "opaque_applied",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 4)
LET c = (ints :| Counter)
LET dbl = (FN :{n :Number} -> Number = #(n + n))
EXPR #(USE m :Counter) -> Number = #(dbl {n = m.zero})
PRINT "start"
PRINT (USE ints)
PRINT (USE c)"##,
    ),
];

/// Programs whose checks hold at every binding, beside what each prints.
pub(super) const RUNS: &[(&str, &str, &str)] = &[
    (
        "typememberthrougharecord",
        r##"SIG Leaf FOR ALL #[Car] = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL r :{a :Md})]
SIG Top = #[(VAL t :Mid)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET r = {a = leaf})
MODULE top = (LET t = mid)
EXPR #(GO m :Top) -> Str = #(
  (PRINT :(m.t.r.a.Car))
  (LET y :(m.t.r.a.Car) = m.t.r.a.c)
  ("ok"))
PRINT "start"
PRINT (GO top)"##,
        "start\nNumber\nok",
    ),
    (
        "typememberthrougharecordofaname",
        r##"SIG Leaf FOR ALL #[Car] = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL r :{a :Md})]
SIG Top = #[(VAL t :Mid)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET r = {a = leaf})
MODULE top = (LET t = mid)
EXPR FOR ALL #{Elt: Top} #(GO m :Elt) -> Str = #(
  (LET q = m)
  (PRINT :(q.t.r.a.Car))
  (LET y :(q.t.r.a.Car) = q.t.r.a.c)
  ("ok"))
PRINT "start"
PRINT (GO top)"##,
        "start\nNumber\nok",
    ),
    (
        "memberthreedeepdeclared",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
MODULE top = (LET j = mid)
SIG Mid = #[(VAL k :Leaf)]
SIG Top FOR ALL #{Tp: Mid} = #[(VAL j :Tp)]
EXPR #(GO m :Top) -> Number = #(m.j.k.c)
PRINT "start"
PRINT (GO top)"##,
        "start\n2",
    ),
    (
        "memberofamemberinbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Number = #(
  (m.k.c))
PRINT "start"
PRINT (GO mid)"##,
        "start\n2",
    ),
    (
        "memberofamemberannotatedinbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Number = #(
  (LET y :Number = m.k.c)
  (y))
PRINT "start"
PRINT (GO mid)"##,
        "start\n2",
    ),
    (
        "memberofamemberaddedinbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Number = #(
  (m.k.c + 0))
PRINT "start"
PRINT (GO mid)"##,
        "start\n2",
    ),
    (
        "memberofaletmemberinbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Number = #(
  (LET d = m.k)
  (d.c))
PRINT "start"
PRINT (GO mid)"##,
        "start\n2",
    ),
    (
        "memberofamemberatitstypeinbound",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Number = #(
  (LET d = m.k)
  (LET y :(d.Car) = m.k.c)
  (y))
PRINT "start"
PRINT (GO mid)"##,
        "start\n2",
    ),
    (
        "memberthreedeep",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
SIG Top FOR ALL #{Tp: Mid} = #[(VAL j :Tp)]
MODULE top = (LET j = mid)
EXPR #(GO m :Top) -> Number = #(
  (LET y :(m.j.k.Car) = m.j.k.c)
  (y))
PRINT "start"
PRINT (GO top)"##,
        "start\n2",
    ),
    (
        "typemembertwodeep",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Str = #(
  (PRINT :(m.k.Car))
  ("ok"))
PRINT "start"
PRINT (GO mid)"##,
        "start\nNumber\nok",
    ),
    (
        "typememberofaletmember",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
EXPR #(GO m :Mid) -> Str = #(
  (LET d = m.k)
  (PRINT :(d.Car))
  ("ok"))
PRINT "start"
PRINT (GO mid)"##,
        "start\nNumber\nok",
    ),
    (
        "typememberthreedeep",
        r##"SIG Leaf FOR ALL #{Car: Number} = #[(VAL c :Car)]
SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]
MODULE leaf = (LET c = 2)
MODULE mid = (LET k = leaf)
SIG Top FOR ALL #{Tp: Mid} = #[(VAL j :Tp)]
MODULE top = (LET j = mid)
EXPR #(GO m :Top) -> Str = #(
  (PRINT :(m.j.k.Car))
  ("ok"))
PRINT "start"
PRINT (GO top)"##,
        "start\nNumber\nok",
    ),
    (
        "carrierinaquote",
        r##"SIG Ab FOR ALL #[Car] = #[(VAL v :Car)]
MODULE one = (LET v = {n = 1})
EXPR #(GO m :Ab) -> Number = #(EVAL #($m.v.n) -> Number)
PRINT "start"
PRINT (GO one)"##,
        "start\n1",
    ),
    (
        "letofacarrierinaquote",
        r##"SIG Ab FOR ALL #[Car] = #[(VAL v :Car)]
MODULE one = (LET v = {n = 1})
EXPR #(GO m :Ab) -> Number = #((LET d = m.v) (EVAL #($d.n) -> Number))
PRINT "start"
PRINT (GO one)"##,
        "start\n1",
    ),
    (
        "heldcarrierinaquote",
        r##"SIG Ab FOR ALL #[Car] = #[(VAL v :Car)]
MODULE one = (LET v = {n = 1})
EXPR #(GO m :Ab) -> Number = #((LET w = {a = m}) (EVAL #($w.a.v.n) -> Number))
PRINT "start"
PRINT (GO one)"##,
        "start\n1",
    ),
    (
        "matchofmodules",
        r##"SIG Has = #[(VAL n :Number)]
MODULE aa = (LET n = 1)
NEWTYPE Pt = :{n :Number}
SIG Ab FOR ALL #{Car: Has} = #[(VAL v :Car)]
MODULE one = (LET v = aa)
EXPR #(GO m :Ab) -> Str = #(
  (LET w = (MATCH 1 WITH #{0: aa, _: m.v}))
  (PRINT w.n)
  ("ok"))
PRINT "start"
PRINT (GO one)"##,
        "start\n1\nok",
    ),
    (
        "fieldofamemberinaquote",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL r :{a :Carrier})]
MODULE ints = (LET r = {a = 1})
EXPR #(GO m :Counter) -> Str = #(EVAL #((LET z = $m.r.a) ("ok")) -> Str)
PRINT "start"
PRINT (GO ints)"##,
        "start\nok",
    ),
    (
        "fieldofamodulesmemberinaquote",
        r##"MODULE ints = (LET r = {a = 1})
EXPR #(GO m :Module) -> Str = #(EVAL #((LET z = $m.r.a) ("ok")) -> Str)
PRINT "start"
PRINT (GO ints)"##,
        "start\nok",
    ),
    (
        "fieldacarriersrecordboundhas",
        r##"SIG Has = #[(VAL zero :Number)]
MODULE aa = (LET zero = 1)
SIG Counter FOR ALL #{Carrier: :{n :Number}} = #[(VAL one :Carrier)]
MODULE ints = (LET one = {n = 1})
EXPR #(GO m :Counter) -> Number = #(m.one.n)
PRINT (GO ints)"##,
        "1",
    ),
    (
        "fieldofamadecarriersrecord",
        r##"SIG Has = #[(VAL zero :Number)]
MODULE aa = (LET zero = 1)
SIG Counter FOR ALL #{Carrier: :{n :Number}} = #[(VAL one :Carrier)]
MODULE ints = (LET one = {n = 1})
EXPR #(GO m :Counter) -> Number = #((MODULE mm OVER #[m] = (LET q = m.one)) (mm.q.n))
PRINT (GO ints)"##,
        "1",
    ),
    (
        "memberacarrierssignaturehas",
        r##"SIG Has = #[(VAL zero :Number)]
MODULE aa = (LET zero = 1)
SIG Counter FOR ALL #{Carrier: Has} = #[(VAL one :Carrier)]
MODULE ints = (LET one = aa)
EXPR #(GO m :Counter) -> Number = #(m.one.zero)
PRINT (GO ints)"##,
        "1",
    ),
    (
        "fieldeverymemberofacarriersunionhas",
        r##"SIG Has = #[(VAL zero :Number)]
MODULE aa = (LET zero = 1)
SIG Counter FOR ALL #{Carrier: :(:{n :Number} | :{n :Number, k :Str})} = #[(VAL one :Carrier)]
MODULE ints = (LET one = {n = 1})
EXPR #(GO m :Counter) -> Number = #(m.one.n)
PRINT (GO ints)"##,
        "1",
    ),
    (
        "fieldtheselectedcandidatehas",
        r##"EXPR #(PICK n :Number) -> :{a :Number, one :Number} = #({a = n, one = 1})
EXPR #(PICK n :Str) -> :{a :Str} = #({a = n})
EXPR #(GO Elt :Type x :Elt) -> Str = #(
  (LET d = (PICK x))
  (PRINT d.one)
  ("ok")
)
PRINT "start"
PRINT (GO Number 5)"##,
        "start\n1\nok",
    ),
    (
        "listofamadelist",
        r##"EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(GET x :Elt) -> Str = #(
  MATCH ([(LL x)] 0) UNDER Result WITH #{Ok: ("ok"), _: "e"}
)
PRINT (GET 5)"##,
        "ok",
    ),
    (
        "modulerecordkind",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{b :Elt} = #({b = x})
EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt) ELSE y :Elt) -> Elt = #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), _: (y)})
EXPR #(GET m :Module) -> Str = #(
  (LET r = {m = m}) (LET Kt = :(r.m.Kind)) (PRINT r.m.one)
)
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulevariant",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  MATCH (Result.Ok m) UNDER Result WITH #{Ok: (PRINT it.one), _: "e"})
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulebody",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  (MODULE mm OVER #[m] = (LET q = m))
  (LET Kt = :(mm.q.Kind))
  (PRINT mm.q.one))
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulevariantrecord",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  (LET r = (Result.Ok {m = m}))
  (MATCH r UNDER Result WITH #{Ok: ((LET Kt = :(it.m.Kind)) (PRINT it.m.one)), _: "e"}))
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "moduleopenbody",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #[Elt] #(WRAP c :Counter extra :Elt) -> Type = #(
  (MODULE inner OVER #[c extra] = ((LET Tag = c.Carrier) (LET base = c.zero) (LET more = extra)))
  (LET Typed = :(inner.Tag))
  (Typed)
)
PRINT (WRAP ints "a")"##,
        "Number",
    ),
    (
        "moduleinrecord",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  (LET r = {m = m})
  (PRINT r.m.one)
)
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulethroughcall",
        r##"MODULE bb = (LET one = 1)
EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
EXPR #(GET m :Module) -> Str = #((LET d = (ID m)) (LET r = {m = d}) (PRINT r.m.one))
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulepassed",
        r##"MODULE bb = ((LET one = 1) (LET Kind = Number))
EXPR #(GET m :Module) -> Str = #(
  (LET f = (FN :{n :Number} -> Str = #((LET Kt = :(m.Kind)) (LET d = m) (PRINT d.one))))
  (f {n = 1})
)
EXPR #(PASS m :Module) -> Str = #(GET m)
PRINT "start"
PRINT (PASS bb)
PRINT (EVAL #(PRINT $bb.one) -> Str)"##,
        "start\n1\n1\n1\n1",
    ),
    (
        "moduleparam",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  (LET d = m)
  (PRINT d.one)
)
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "modulecaptured",
        r##"MODULE bb = (LET one = 1)
EXPR #(GET m :Module) -> Str = #(
  (LET f = (FN :{n :Number} -> Str = #(PRINT m.one)))
  (f {n = 1})
)
PRINT "start"
PRINT (GET bb)"##,
        "start\n1\n1",
    ),
    (
        "moduleknown",
        r##"MODULE bb = (LET one = 1)
LET r = {m = bb}
PRINT "start"
PRINT r.m.one"##,
        "start\n1",
    ),
    (
        "moduleletknown",
        r##"MODULE bb = (LET one = 1)
LET d :Module = bb
PRINT "start"
PRINT d.one"##,
        "start\n1",
    ),
    (
        "modulesigned",
        r##"SIG One = #[(VAL one :Number)]
MODULE bb = (LET one = 1)
EXPR #(GET r :{m :Module}) -> Number = #(
  MATCH r.m WITH #{
    :One: (it.one)
    _: 0
  }
)
PRINT "start"
PRINT (GET {m = bb})"##,
        "start\n1",
    ),
    (
        "moduletypes",
        r##"MODULE bb = (LET Zero = Number)
EXPR #(GET m :Module) -> Type = #(m.Zero)
EXPR #(GOT m :Module) -> Str = #((LET d = m) (LET Kt = :(d.Zero)) ("ok"))
PRINT "start"
PRINT (GET bb)
PRINT (GOT bb)"##,
        "start\nNumber\nok",
    ),
    (
        "newtype_over_name",
        r##"EXPR FOR ALL #[Elt] #(OPEN x :Elt) -> Elt = #(
  NEWTYPE Box = :{v :Elt}
  LET b = (Box {v = x})
  b.v)
PRINT (OPEN 3)"##,
        "3",
    ),
    (
        "newtype_field_type",
        r##"EXPR FOR ALL #[Elt] #(OPEN x :Elt) -> Str = #(
  NEWTYPE Box = :{v :Elt}
  LET n :(Box.v) = x
  "ok")
PRINT (OPEN 3)"##,
        "ok",
    ),
    (
        "union_over_name",
        r##"EXPR FOR ALL #[Elt] #(OPEN x :Elt) -> :(Elt | Number) = #(
  UNION Chain = #{Link: Elt, End: Null}
  LET c = (Chain.Link x)
  MATCH c UNDER Chain WITH #{Link: (it), End: (0)})
PRINT (OPEN 3)"##,
        "3",
    ),
    (
        "name_met_with_its_bound",
        r##"EXPR FOR ALL #{Elt: Number} #(WRAP x :Elt) -> Str = #(
  LET s :(Elt & Number) = x
  "ok")
PRINT (WRAP 1)"##,
        "ok",
    ),
    (
        "kept_member_wrapped",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR FOR ALL #[Elt] #(KEEP x :(Counter WITH {Carrier = Elt})) -> :{it :Counter} = #({it = x})
EXPR #(GO x :Stack) -> Str = #(SHOW (WRAP (KEEP x).it.zero))
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "kept_member_listed",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR FOR ALL #[Elt] #(KEEP x :(Counter WITH {Carrier = Elt})) -> :{it :Counter} = #({it = x})
EXPR #(GO x :Stack) -> Str = #(SHOW [(KEEP x).it.zero])
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "wide_kept_as_counter",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR FOR ALL #[Elt] #(KEEP4 x :(Counter WITH {Carrier = Elt})) -> :{it :Counter} = #({it = x})
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(SHOW (WRAP (KEEP4 x).it.zero))
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "wide_kept_at_its_carrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR #(KEEP x :Stack) -> :((Counter WITH {Carrier = x.Carrier}) & Stack) = #(x)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(SHOW (WRAP (KEEP x).zero))
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "wide_kept_in_a_record",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR #(KEEPB x :Stack) -> :{it :Counter} = #({it = x})
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(SHOW (WRAP (KEEPB x).it.zero))
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "wide_kept_at_a_meet",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
EXPR #(KEEPD x :Stack) -> :(Counter & Stack) = #(x)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(SHOW (WRAP (KEEPD x).zero))
PRINT (GO ints)"##,
        "nums",
    ),
    (
        "closure_over_a_record_field",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE base = (LET zero = 41)
EXPR #(GO m :Counter) -> Str = #(
  (LET r = {a = m})
  (LET f = (FN :{} -> Str = #(
    (LET x :(r.a.Carrier) = r.a.zero)
    ("f"))))
  (f {}))
PRINT (GO base)"##,
        "f",
    ),
    (
        "made_module_in_a_module",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(MKM c :Counter) -> Counter = #(MODULE m OVER #[c] = (LET zero = c.zero))
EXPR #(GO d :Counter) -> Str = #(
  (LET e = (MKM d))
  (MODULE r OVER #[e] = (LET inner = e))
  (LET t :(r.inner.Carrier) = r.inner.zero)
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "renamed_member",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(GO d :Counter) -> Str = #(
  (LET e = d)
  (MODULE r OVER #[e] = (LET inner = e))
  (LET i = r.inner)
  (LET t :(i.Carrier) = i.zero)
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "matched_module_in_a_newtype",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
NEWTYPE Hop = :{it :Counter}
EXPR #(GO d :Counter) -> Str = #(
  (LET r = (Hop {it = (MATCH 1 WITH #{0: d, _: d})}))
  (LET i = r.it)
  (LET t :(r.it.Carrier) = i.zero)
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "closure_over_a_made_module",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(MKM c :Counter) -> Counter = #(MODULE m OVER #[c] = (LET zero = c.zero))
EXPR #(GO d :Counter) -> Str = #(
  (LET r = {it = ((MKM d) :! Counter)})
  (LET f = (FN :{x :Number} -> Str = #((LET t :(r.it.Carrier) = r.it.zero) ("a"))))
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "one_module_of_a_bound",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE wide = (LET zero :(Number | Str) = 0)
EXPR FOR ALL #{Outer: Counter} #(ONE m :Outer) -> Str = #(
  (LET z :(m.Carrier) = m.zero)
  "good"
)
PRINT (ONE wide)"##,
        "good",
    ),
    (
        "list_of_one_name",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO x :Tee) -> Tee = #(LAST [x x] AND x)
PRINT (GO 1)"##,
        "1",
    ),
    (
        "list_beside_its_element",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO xs :(LIST OF Tee) x :Tee) -> Tee = #(LAST xs AND x)
PRINT (GO [2] 1)"##,
        "1",
    ),
    (
        "member_held_twice",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(GO m :Counter) -> Str = #((LET x :(m.Carrier) = m.zero) (LET y = (LAST [x x] AND x)) ("ok"))
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "member_read_twice",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(GO m :Counter) -> Str = #((LET y = (LAST [m.zero] AND m.zero)) ("ok"))
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "declared_carrier",
        r##"SIG Counter = #[(LET Carrier = Number) (VAL zero :Carrier)]
MODULE ints = ((LET Carrier = Number) (LET zero = 0))
EXPR #(WRAP m :Counter) -> Number = #(
  LET z :(m.Carrier) = m.zero
  z
)
PRINT (WRAP ints)"##,
        "0",
    ),
    (
        "declared_carrier_of_a_bound",
        r##"SIG Counter = #[(LET Carrier = Number) (VAL zero :Carrier)]
MODULE ints = ((LET Carrier = Number) (LET zero = 0))
EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> Number = #(
  LET z :(m.Carrier) = m.zero
  z
)
PRINT (WRAP ints)"##,
        "0",
    ),
    (
        "module_in_a_bound_s_field",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Elt: :{a :Counter}} #(GO r :Elt) -> Str = #(
  LET n :(r.a.Carrier) = r.a.zero
  "ok"
)
PRINT (GO {a = ints})"##,
        "ok",
    ),
    (
        "viewed_module_in_a_module",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(WRAP p :Counter) -> Counter = #(
  (MODULE built OVER #[p] = (LET zero = p.zero))
  (built :| Counter)
)
EXPR #(GO m :Counter) -> Str = #(
  (MODULE box OVER #[m] = (LET inner = (WRAP m)))
  (LET z :(box.inner.Carrier) = box.inner.zero)
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "list_solved_wider",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO xs :(LIST OF Tee) x :Tee y :Tee) -> Tee = #(LAST [x] AND y)
LET a :(LIST OF (Number | Str)) = [1 "b"]
PRINT (GO a 1 "s")"##,
        "s",
    ),
    (
        "two_lists_solved_wider",
        r##"EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)
EXPR FOR ALL #[Tee] #(GO xs :(LIST OF Tee) x :Tee y :Tee) -> Str = #((LET z = [x]) (LET w = [y]) (SAME z AND w) ("ok"))
LET a :(LIST OF (Number | Str)) = [1 "b"]
PRINT (GO a 1 "s")"##,
        "ok",
    ),
    (
        "list_of_two_names",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO xs :(LIST OF Tee) x :Tee y :Tee) -> Tee = #(LAST [x y] AND y)
LET a :(LIST OF (Number | Str)) = [1 "b"]
PRINT (GO a 1 "s")"##,
        "s",
    ),
    (
        "list_beside_a_union_list",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO xs :(LIST OF Tee) x :Tee) -> Tee = #(LAST [x] AND x)
LET a :(LIST OF (Number | Str)) = [1 "b"]
PRINT (GO a 1)"##,
        "1",
    ),
    (
        "list_held_first",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR FOR ALL #[Tee] #(GO x :Tee) -> Tee = #((LET xs = [x]) (LAST xs AND x))
PRINT (GO 1)"##,
        "1",
    ),
    (
        "union_listed",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
LET a :(Number | Str) = 1
EXPR #(GO a :(Number | Str)) -> :(Number | Str) = #(LAST [a] AND a)
PRINT (GO 1)"##,
        "1",
    ),
    (
        "two_unions_listed",
        r##"EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)
EXPR #(GO a :(Number | Str) b :(Number | Str)) -> :(Number | Str) = #(LAST [a] AND b)
PRINT (GO 1 "s")"##,
        "s",
    ),
    (
        "return_at_a_member_path",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Outer: Counter} #(KEEP m :Outer) -> m.Carrier = #((LET z :(m.Carrier) = m.zero) (m.zero))
PRINT (KEEP ints)"##,
        "0",
    ),
    (
        "function_at_a_member_path",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Outer: Counter} #(KEEP m :Outer) -> m.Carrier = #((LET f = (FN :{x :(m.Carrier)} -> (m.Carrier) = #(x))) (f {x = m.zero}))
PRINT (KEEP ints)"##,
        "0",
    ),
    (
        "closure_over_a_renamed_member",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(MKM c :Counter) -> Counter = #(MODULE m OVER #[c] = (LET zero = c.zero))
EXPR #(GO d :Counter) -> Str = #(
  (LET e = (MKM d))
  (MODULE r OVER #[e] = (LET inner = e))
  (LET i = r.inner)
  (LET f = (FN :{x :Number} -> Str = #((LET t :(i.Carrier) = i.zero) ("a"))))
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "arm_over_a_made_module",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(MKM c :Counter) -> Counter = #(MODULE m OVER #[c] = (LET zero = c.zero))
EXPR #(MKN c :Counter) -> Outer = #(MODULE q OVER #[c] = (LET inner = (MKM c)))
EXPR #(GO d :Counter) -> Str = #(
  (LET r = (MKN d))
  (MATCH 0 WITH #{0: ((LET t :(r.inner.Carrier) = r.inner.zero) ("a")), _: ("other")})
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "closure_over_a_matched_module",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
NEWTYPE Hop = :{it :Counter}
EXPR #(GO d :Counter) -> Str = #(
  (LET r = (Hop {it = (MATCH 1 WITH #{0: d, _: d})}))
  (LET i = r.it)
  (LET f = (FN :{x :Number} -> Str = #((LET t :(i.Carrier) = i.zero) ("a"))))
  ("ok")
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "quantified_member_of_a_call",
        r##"MODULE lib = (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))
SIG Lib = #[(VAL pick :(FN FOR ALL #[Elt] :{x :Elt} -> Elt))]
EXPR #(ID m :Lib) -> Lib = #(m)
PRINT ((ID lib).pick {x = 1})"##,
        "1",
    ),
    (
        "quantified_member_of_a_call_in_a_body",
        r##"MODULE lib = (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))
SIG Lib = #[(VAL pick :(FN FOR ALL #[Elt] :{x :Elt} -> Elt))]
EXPR #(ID m :Lib) -> Lib = #(m)
EXPR #(GO m :Lib) -> Number = #((ID m).pick {x = 1})
PRINT (GO lib)"##,
        "1",
    ),
    (
        "member_held_then_returned",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Outer: Counter} #(KEEP m :Outer) -> m.Carrier = #((LET z :(m.Carrier) = m.zero) (z))
PRINT (KEEP ints)"##,
        "0",
    ),
    (
        "function_over_a_member_path",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(GO u :Counter) -> Str = #((LET take = (FN :{x :(u.Carrier)} -> (u.Carrier) = #(x))) (LET y = (take {x = u.zero})) ("ok"))
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "rebuilt_over_a_meet",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]
MODULE both = ((LET zero = 0) (LET last = "s"))
LET Bound = :(Counter & Third)
EXPR FOR ALL #{Wide: Bound} #(GO k :Wide) -> Str = #(
  (MODULE next OVER #[k] = ((LET zero = [k.zero]) (LET last = k.last)))
  (LET h :(Counter & Third) = next)
  "ok"
)
PRINT (GO both)"##,
        "ok",
    ),
    (
        "rebuilt_and_annotated",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))
  (LET h :Stack = y)
  "ok"
)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "rebuilt_and_taken",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
EXPR #(GO x :Stack) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))
  (TAKE y)
)
PRINT (GO ints)"##,
        "took",
    ),
    (
        "rebuilt_from_one_member",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
EXPR #(GO x :Stack) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.zero])))
  (TAKE y)
)
PRINT (GO ints)"##,
        "took",
    ),
    (
        "rebuilt_and_taken_narrower",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Counter} #(TAKE x :Wide) -> Str = #("took")
EXPR #(GO x :Stack) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))
  (TAKE y)
)
PRINT (GO ints)"##,
        "took",
    ),
    (
        "rebuilt_from_a_wider_meet",
        r##"SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE trio = ((LET zero = 0) (LET more = 1) (LET last = "s"))
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
EXPR #(GO x :(Stack & Third)) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))
  (TAKE y)
)
PRINT (GO trio)"##,
        "took",
    ),
    (
        "rebuilt_over_a_name",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))
  (TAKE y)
)
PRINT (GO ints)"##,
        "took",
    ),
    (
        "copied_over_a_name",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #{Wide: Stack} #(TAKE x :Wide) -> Str = #("took")
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide) -> Str = #(
  (MODULE y OVER #[x] = ((LET zero = x.zero) (LET more = x.more)))
  (TAKE y)
)
PRINT (GO ints)"##,
        "took",
    ),
    (
        "copied_and_annotated",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE both = ((LET zero = 0) (LET last = "s"))
EXPR FOR ALL #{Wide: Counter} #(GO k :Wide) -> Str = #(
  (MODULE next OVER #[k] = (LET zero = k.zero))
  (LET h :Counter = next)
  "ok"
)
PRINT (GO both)"##,
        "ok",
    ),
    (
        "listed_and_annotated",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE both = ((LET zero = 0) (LET last = "s"))
EXPR FOR ALL #{Wide: Counter} #(GO k :Wide) -> Str = #(
  (MODULE next OVER #[k] = (LET zero = [k.zero]))
  (LET h :Counter = next)
  "ok"
)
PRINT (GO both)"##,
        "ok",
    ),
    (
        "unused_module_over_a_name",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE both = ((LET zero = 0) (LET last = "s"))
EXPR FOR ALL #{Wide: Counter} #(GO k :Wide) -> Str = #(
  (MODULE next OVER #[k] = (LET other = k.zero))
  (LET h :(LIST OF Any) = [k.zero])
  "ok"
)
PRINT (GO both)"##,
        "ok",
    ),
    (
        "rebuilt_over_a_value",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE both = ((LET zero = 0) (LET last = "s"))
EXPR FOR ALL #{Wide: Counter} #(GO k :Wide) -> Str = #(
  (LET z = k.zero)
  (MODULE next OVER #[z] = (LET zero = z))
  (LET h :Counter = next)
  "ok"
)
PRINT (GO both)"##,
        "ok",
    ),
    (
        "opaque_shown",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 4)
LET c = (ints :| Counter)
EXPR FOR ALL #[Other] #(SHOW o :Other) -> Str = #("other")
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(USE m :Counter) -> Str = #(SHOW m.zero)
PRINT "start"
PRINT (USE ints)
PRINT (USE c)"##,
        "start\nnumber\nother",
    ),
    (
        "opaque_unused",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 4)
LET dbl = (FN :{n :Number} -> Number = #(n + n))
EXPR #(USE m :Counter) -> Number = #(dbl {n = m.zero})
PRINT "start"
PRINT (USE ints)"##,
        "start\n8",
    ),
    (
        "carried_module_in_an_arm",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Wide: Stack} #(ID x :Wide) -> Wide = #(x)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (MATCH n WITH #{0: "z", _: ((ID y) ("ok"))})
)
PRINT (GO ints 2)"##,
        "ok",
    ),
    (
        "carried_module_recursing",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (MATCH n WITH #{0: "z", _: (GO y (n - 1))})
)
PRINT (GO ints 2)"##,
        "z",
    ),
    (
        "carried_module_held_in_an_arm",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Wide: Stack} #(ID x :Wide) -> Wide = #(x)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (MATCH n WITH #{0: "z", _: ((LET q = (ID y)) (PRINT q.zero))})
  ("ok")
)
PRINT (GO ints 2)"##,
        "[0]\nok",
    ),
    (
        "carried_module_returned",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Wide = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (MATCH n WITH #{0: x, _: ((LET r = (GO y (n - 1))) (PRINT r.zero) (x))})
)
PRINT ((GO ints 2).zero)"##,
        "[[0]]\n[0]\n0",
    ),
    (
        "carried_module_at_an_unbounded_name",
        r##"SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #[Any2] #(ID x :Any2) -> Any2 = #(x)
EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Str = #(
  (MODULE y OVER #[x] = (LET zero = [x.zero]))
  (MATCH n WITH #{0: "z", _: ((ID y) ("ok"))})
)
PRINT (GO ints 2)"##,
        "ok",
    ),
];

/// Each way a body reaches the module its `:Module` parameter `m` is given, `READ` standing for
/// what it does with the module and the second text for how it spells the module there.
pub(super) const REACHED: &[(&str, &str)] = &[
    ("READ", "m"),
    ("(LET d = m)\n  (READ)", "d"),
    ("(LET d :Module = m)\n  (READ)", "d"),
    ("(LET d = (ID m))\n  (READ)", "d"),
    ("(LET r = {m = m})\n  (READ)", "r.m"),
    ("(LET r = {m = m})\n  (LET d = r.m)\n  (READ)", "d"),
    (
        "(LET a = m)\n  (LET r = {m = a})\n  (LET d = r.m)\n  (READ)",
        "d",
    ),
    ("(LET d = (MATCH 1 WITH #{0: m, _: m}))\n  (READ)", "d"),
    (
        "(LET d = (MATCH 1 WITH #{0: {m = m}, _: {m = m}}))\n  (READ)",
        "d.m",
    ),
    ("(LET b = (BOX m))\n  (READ)", "b.b"),
    ("(MODULE mm OVER #[m] = (LET q = m))\n  (READ)", "mm.q"),
    (
        "(MODULE mm OVER #[m] = (LET q = {m = m}))\n  (READ)",
        "mm.q.m",
    ),
    ("MATCH m WITH #{1: \"e\", _: (READ)}", "it"),
    (
        "MATCH (Result.Ok m) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it",
    ),
    (
        "MATCH (Result.Ok (ID m)) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it",
    ),
    (
        "MATCH (Result.Ok {m = m}) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it.m",
    ),
    (
        "MATCH (Result.Ok m) UNDER Result WITH #{Ok: ((LET d = it) (READ)), _: \"e\"}",
        "d",
    ),
    (
        "MATCH ((LL m) 0) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it",
    ),
    (
        "MATCH (Result.Ok m) UNDER Result WITH #{\n    \
         Ok: ((LET f = (FN :{n :Number} -> Str = #(READ))) (f {n = 1}))\n    _: \"e\"\n  }",
        "it",
    ),
];

/// Each head of a body binding a value `x`, the statement binding it where the head does not, and
/// an argument.
pub(super) const SOURCES: &[(&str, &str, &str)] = &[
    ("EXPR FOR ALL #[Elt] #(GO x :Elt)", "", "5"),
    ("EXPR FOR ALL #{Elt: Number} #(GO x :Elt)", "", "5"),
    ("EXPR #(GO x :Module)", "", "bb"),
    ("EXPR #(GO x :(LIST OF Number))", "", "[1]"),
    ("EXPR #(GO x :(Number | Str))", "", "1"),
    ("EXPR #(GO m :Counter)", "(LET x = m.one)\n  ", "bb"),
    ("EXPR #(GO m :Counted)", "(LET x = m.one)\n  ", "bb"),
];

/// Each way a body holds that `x`, by the field the value has, if any: none has a field or member
/// `zz`.
pub(super) const HELD: &[(&str, Option<&str>)] = &[
    ("x", None),
    ("(MATCH 1 WITH #{0: [x], _: x})", None),
    ("(MATCH 1 WITH #{0: {a = x}, _: x})", None),
    ("[x]", None),
    ("[[x]]", None),
    ("{1: x}", None),
    ("{a = x}", Some("a")),
    ("(Result.Ok x)", None),
    ("(Result.Ok [x])", None),
    ("(MATCH 1 WITH #{0: [x], _: [x x]})", None),
    ("(MATCH 1 WITH #{0: {a = x}, _: {a = x, b = 1}})", Some("a")),
];

/// Each way a body reaches such a value, `HELD`, before what it does with it, `READ`, and how it
/// spells the value there.
pub(super) const HELD_AT: &[(&str, &str)] = &[
    ("(LET d = HELD)\n  (READ)", "d"),
    ("(LET r = {f = HELD})\n  (READ)", "r.f"),
    ("(MODULE mm OVER #[x] = (LET q = HELD))\n  (READ)", "mm.q"),
    (
        "(MODULE mm OVER #[x] = (LET q = HELD))\n  (LET d = mm.q)\n  (READ)",
        "d",
    ),
    (
        "MATCH ([HELD] 0) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it",
    ),
    (
        "MATCH (Result.Ok HELD) UNDER Result WITH #{Ok: (READ), _: \"e\"}",
        "it",
    ),
];

/// The head parameter of a signature declaring `v :Car`, a value of a module under it, and whether
/// the bound allows a read of `v.n`.
pub(super) const CARRIERS: &[(&str, &str, bool)] = &[
    ("#[Car]", "{n = 1}", false),
    ("#{Car: Number}", "1", false),
    ("#{Car: :{n :Number}}", "{n = 1}", true),
    ("#{Car: Has}", "aa", true),
    ("#{Car: Pt}", "(Pt {n = 1})", true),
    ("#{Car: :(:{n :Number} | Pt)}", "{n = 1}", true),
    ("#{Car: :(:{n :Number} | Number)}", "{n = 1}", false),
];

/// How a body holds the module `m` its parameter is given: what it binds, and the module read.
pub(super) const MODULE_HELD_AT: &[(&str, &str)] = &[
    ("(LET w = m)", "m"),
    ("(LET w = m)", "w"),
    ("(LET w = {a = m})", "w.a"),
    ("(LET w = (m :! Counter))", "w"),
    ("(LET w = (m :| Counter))", "w"),
    ("(LET w = (MATCH 1 WITH #{0: m, _: m}))", "w"),
    ("(MODULE mm OVER #[m] = (LET q = m))", "mm.q"),
];

/// How the signature `Counter` declares its member `k`, holding a module under `Leaf`, and what it
/// holds it in.
pub(super) const MEMBER_DECLARED: &[(&str, &str)] = &[
    (" = #[(VAL k :Leaf)]", "k"),
    (" FOR ALL #{Md: Leaf} = #[(VAL k :Md)]", "k"),
    (" = #[(VAL k :{f :Leaf})]", "k.f"),
];

/// How the signature `Counter` declares its member `v`, a value of a module under it, the read its
/// declaration allows, if any, and one it does not.
pub(super) const NAME_BOUNDS: &[(&str, &str, Option<&str>, &str)] = &[
    (" = #[(VAL v :Number)]", "1", Some("v"), "v.n"),
    (" = #[(VAL v :{n :Number})]", "{n = 1}", Some("v.n"), "v.zz"),
    (" = #[(VAL v :Has)]", "aa", Some("v.n"), "v.zz"),
    (
        " FOR ALL #{Car: Number} = #[(VAL v :Car)]",
        "1",
        Some("v"),
        "v.n",
    ),
    (
        " FOR ALL #{Car: :{n :Number}} = #[(VAL v :Car)]",
        "{n = 1}",
        Some("v.n"),
        "v.zz",
    ),
    (
        " FOR ALL #{Car: Has} = #[(VAL v :Car)]",
        "aa",
        Some("v.n"),
        "v.zz",
    ),
    (" FOR ALL #[Car] = #[(VAL v :Car)]", "1", None, "v.n"),
];
