//! Checks a body leaves to no binding: a check that reads a `FOR ALL` name or a value held at a union
//! holds at every binding, or the load refuses the body where the check is written, whether or not
//! the program calls it. Each program here is refused whole or prints what is beside it.

mod modules;

use super::classes::tutorial_snippets;
use super::run;
use crate::dispatch::walk::counted;

/// Programs the load refuses, by a name for each.
const REFUSED: &[(&str, &str)] = &[
    (
        "armmember",
        r##"SIG Aa = #[(VAL one :Number)]
MODULE bb = (LET one = 1)
EXPR #(GET xs :(LIST OF Aa)) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: ((LET d = it.zero) ("ok")), _: "e"}
)
PRINT "start"
PRINT (GET [bb])"##,
    ),
    (
        "armnamed",
        r##"SIG Aa = #[(VAL one :Number)]
MODULE bb = (LET one = 1)
EXPR #(GET xs :(LIST OF Aa)) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: ((LET q = it) (LET d = q.zero) ("ok")), _: "e"}
)
PRINT "start"
PRINT (GET [bb])"##,
    ),
    (
        "armtype",
        r##"SIG Aa = #[(VAL one :Number)]
MODULE bb = (LET one = 1)
EXPR #(GET xs :(LIST OF Aa)) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: ((LET d = it.Zero) ("ok")), _: "e"}
)
PRINT "start"
PRINT (GET [bb])"##,
    ),
    (
        "uniontied",
        r##"EXPR FOR ALL #[Elt Key] #(PAIR x :Elt AND y :Key) -> Str = #("one")
EXPR FOR ALL #[Elt Key] #(PAIR x :(Never | Elt) AND y :Key) -> Str = #("two")
EXPR FOR ALL #[Elt] #(PAIR x :(Never | Elt) AND y :{}) -> Str = #("record")
EXPR #(GO q :(:{} | Str)) -> Str = #(PAIR "t" AND q)
PRINT "start"
PRINT (GO {})"##,
    ),
    (
        "under",
        r##"UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK y :(Number | Shape)) -> Str = #(MATCH y UNDER Shape WITH #{Circle: "c", Square: "s"})
PRINT "start"
PRINT (MK 1)"##,
    ),
    (
        "undername",
        r##"EXPR FOR ALL #[Elt] #(MK m :Elt) -> Str = #(MATCH m UNDER Result WITH #{Ok: "o", Error: "e"})
PRINT "start""##,
    ),
    (
        "undercarrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(MK m :Counter) -> Str = #(MATCH m.zero UNDER Result WITH #{Ok: "o", Error: "e"})
PRINT "start""##,
    ),
    (
        "undermodule",
        r##"EXPR #(MK m :Module) -> Str = #(MATCH m.zero UNDER Result WITH #{Ok: "o", Error: "e"})
PRINT "start""##,
    ),
    (
        "payloadtype",
        r##"EXPR #(MK y :(Number | Str) TO Ty :Type) -> Str = #((NEWTYPE Loc = Ty) (LET b = (Loc y)) (PRINT b) ("ok"))
PRINT "start"
PRINT (MK "a" TO :Number)"##,
    ),
    (
        "payloadvariant",
        r##"UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK y :(Number | Str) TO Ty :Type) -> Str = #((LET v :Ty = y) (LET s = (Shape.Circle v)) (PRINT s) ("ok"))
PRINT "start"
PRINT (MK "a" TO :(Number | Str))"##,
    ),
    (
        "keytype",
        r##"EXPR #(MK y :(Number | (LIST OF Number)) TO Ty :Type) -> Str = #((LET v :Ty = y) (LET d = {v: 1}) (PRINT d) ("ok"))
PRINT "start"
PRINT (MK [1] TO :(Number | (LIST OF Number)))"##,
    ),
    (
        "payloadview",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 1)
LET v = (ints :| Counter)
NEWTYPE Dist = Number
EXPR #(USE m :Counter) -> Dist = #(Dist m.zero)
PRINT "start"
PRINT (USE v)"##,
    ),
    (
        "memberunion",
        r##"SIG Aa = #[(VAL zero :Number)]
SIG Bb = #[(VAL one :Number)]
MODULE bb = (LET one = 1)
EXPR #(MK v :(Aa | Bb)) -> Str = #((LET d = v.zero) ("ok"))
PRINT "start"
PRINT (MK bb)"##,
    ),
    (
        "unseenfield",
        r##"EXPR #(MK m :Module) -> Str = #((LET d = m.zero.a) ("ok"))
MODULE ints = (LET zero = [1])
PRINT "start"
PRINT (MK ints)"##,
    ),
    (
        "memberunionbound",
        r##"SIG Aa = #[(VAL a :Number)]
SIG Bb = #[(VAL one :Number)]
MODULE aa = (LET a = 1)
MODULE bb = (LET one = 1)
NEWTYPE Box = Any
NEWTYPE Rec = :{a :Number}
UNION Shape = #{Circle: Number, Square: Str}
SIG Cc FOR ALL #[Carrier] = #[(VAL c :Carrier)]
MODULE cc = (LET c = 1)
EXPR #(MK v :(Cc | Bb)) -> Str = #((LET d = v.Carrier) ("ok"))
PRINT "start"
PRINT (MK bb)"##,
    ),
    (
        "fieldopaque",
        r##"SIG Aa = #[(VAL a :Number)]
SIG Bb = #[(VAL one :Number)]
MODULE aa = (LET a = 1)
MODULE bb = (LET one = 1)
NEWTYPE Box = Any
NEWTYPE Rec = :{a :Number}
UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK v :Box) -> Str = #((LET d = v.a) ("ok"))
PRINT "start"
PRINT (MK (Box 1))"##,
    ),
    (
        "fieldnumber",
        r##"SIG Aa = #[(VAL a :Number)]
SIG Bb = #[(VAL one :Number)]
MODULE aa = (LET a = 1)
MODULE bb = (LET one = 1)
NEWTYPE Box = Any
NEWTYPE Rec = :{a :Number}
UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK v :Number) -> Str = #((LET d = v.a) ("ok"))
PRINT "start"
PRINT (MK 1)"##,
    ),
    (
        "fieldlist",
        r##"SIG Aa = #[(VAL a :Number)]
SIG Bb = #[(VAL one :Number)]
MODULE aa = (LET a = 1)
MODULE bb = (LET one = 1)
NEWTYPE Box = Any
NEWTYPE Rec = :{a :Number}
UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK v :(LIST OF Number)) -> Str = #((LET d = v.a) ("ok"))
PRINT "start"
PRINT (MK [1])"##,
    ),
    (
        "fieldcarrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(USE m :Counter) -> Str = #((LET d = m.zero.a) ("ok"))
PRINT "start""##,
    ),
    (
        "unseenheld",
        r##"EXPR #(MK m :Module) -> Str = #((LET z = m.zero) (LET d = z.a) ("ok"))
MODULE ints = (LET zero = [1])
PRINT "start"
PRINT (MK ints)"##,
    ),
    (
        "grow",
        r##"EXPR FOR ALL #{Elt: :{size :Any}} #(GROW x :Elt) -> Elt = #(
  LET n :Number = (x.size)
  x)
PRINT "start""##,
    ),
    (
        "bad",
        r##"EXPR FOR ALL #[Elt] #(BAD x :Elt) -> Number = #(x)
PRINT "start""##,
    ),
    (
        "fresh",
        r##"EXPR FOR ALL #{Elt: :{size :Number}} #(FRESH x :Elt) -> Elt = #({size = 1})
PRINT "start""##,
    ),
    (
        "refresh",
        r##"EXPR FOR ALL #{Elt: :{size :Number}, Src: Any} #(REFRESH x :Elt FROM y :Src) -> Elt = #(y)
PRINT "start""##,
    ),
    (
        "asc",
        r##"EXPR FOR ALL #{Elt: :{size :Number}, Src: Any} #(REFRESH x :Elt FROM y :Src) -> Elt = #(y :! Elt)
PRINT "start""##,
    ),
    (
        "calls",
        r##"EXPR FOR ALL #[Elt] #(CALLS f :(FN :{x :Elt} -> Elt)) -> Elt = #(f {x = 1})
PRINT "start""##,
    ),
    (
        "tell",
        r##"EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
PRINT "start""##,
    ),
    (
        "tellunion",
        r##"EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #{Elt: :(Number | Str)} #(TELL x :Elt) -> Str = #(SHOW x)
PRINT "start""##,
    ),
    (
        "use",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
PRINT "start""##,
    ),
    (
        "inner",
        r##"EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(
  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Tee = #(x)
  "ok")
PRINT "start""##,
    ),
    (
        "grab",
        r##"EXPR #(GRAB box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(box.p.z)
PRINT "start""##,
    ),
    (
        "go",
        r##"EXPR #(PICK n :Number) -> :(LIST OF :(Number | Str)) = #([1 "a"])
EXPR #(PICK s :Str) -> :(LIST OF :(Number | Bool)) = #([1 true])
EXPR FOR ALL #{Elt: :(Number | Str)} #(GO x :Elt) -> Str = #(
  LET ys :(LIST OF Str) = (PICK x)
  "done"
)
PRINT "start""##,
    ),
    (
        "twice",
        r##"EXPR #(DOUBLE n :Number) -> Number = #(n * 2)
EXPR FOR ALL #[Item] #(DOUBLE x :Item) -> Item = #(x)
EXPR FOR ALL #{Elt: :(Number | Str)} #(TWICE x :Elt) -> Elt = #(DOUBLE x)
PRINT "start""##,
    ),
    (
        "carrier",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1) (LET last = 2))
EXPR #(GO g :Counter k :((Stack WITH {Carrier = g.Carrier}) & (Third WITH {Carrier = g.Carrier})) n :Number) -> Str = #(
  (LET h :(Counter & Stack) = k)
  (MATCH n WITH #{0: "ok", _: (GO g h (n - 1))})
)
PRINT "start"
PRINT (GO ints ints 2)"##,
    ),
    (
        "hview",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR #(GO g :Counter k :Stack n :Number) -> Str = #(
  (LET h = (k :| (Counter WITH {Carrier = g.Carrier})))
  (MATCH n WITH #{9: ((PRINT h.more) ("more")), _: "skip"})
)
PRINT "start"
PRINT (GO ints ints 0)"##,
    ),
    (
        "lift",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
MODULE ints = ((LET zero = 0) (LET more = 1))
EXPR FOR ALL #[Elt] #(LIFT m :(Counter WITH {Carrier = Elt})) -> :(Stack WITH {Carrier = :(LIST OF Elt)}) = #(
  MODULE up OVER #[m] = ((LET zero = [m.zero]) (LET more = [m.zero m.zero]))
)
EXPR #(AA x :Counter v :(LIST OF x.Carrier) n :Number) -> Str = #(
  (LET y :(Counter & Stack) = (LIFT x))
  (MATCH n WITH #{0: "ok", _: (AA y v (n - 1))})
)
PRINT "start"
PRINT (AA ints [ints.zero] 1)"##,
    ),
    (
        "give",
        r##"EXPR FOR ALL #[Elt] #(GIVE x :Elt) -> Elt = #(
  (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))
)
PRINT "start""##,
    ),
    (
        "half",
        r##"EXPR #(HALF box :{n :(Number | Str)}) -> Number = #(box.n)
PRINT "start""##,
    ),
    (
        "three",
        r##"EXPR #(THREE v :(Number | Str | Bool)) -> Number = #(MATCH v WITH #{Number: (it), Str: (LENGTH it)})
PRINT "start""##,
    ),
    (
        "desc",
        r##"EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(SHOW v)
PRINT "start""##,
    ),
    (
        "narrow",
        r##"EXPR #(WHOLE v :(Number | Str)) -> Number = #(v :! Number)
PRINT "start""##,
    ),
    (
        "cast1",
        r##"EXPR #(CAST y :(Number | Str) TO Ty :Type) -> :(Number | Str) = #(
  (LET v :Ty = y)
  (v)
)
PRINT "start"
PRINT (CAST 1 TO :Number)"##,
    ),
    (
        "far",
        r##"NEWTYPE Distance = Number
PRINT "start"
PRINT (Distance "far")"##,
    ),
    (
        "farunion",
        r##"NEWTYPE Distance = Number
EXPR #(MK v :(Number | Str)) -> Distance = #(Distance v)
PRINT "start""##,
    ),
    (
        "spread",
        r##"LET xs = [..xs 1]
PRINT "start""##,
    ),
    (
        "dictkey",
        r##"PRINT "start"
LET k = [1]
LET d = {k: 1}"##,
    ),
    (
        "wider",
        r##"EXPR #(NEED p :{x :Number y :Number}) -> Number = #(p.y)
EXPR #(HAND v :{x :Number}) -> Number = #(NEED v)
PRINT "start""##,
    ),
    (
        "applies",
        r##"EXPR FOR ALL #[Elt] #(AT xs :Elt) -> Str = #(
  (xs 0)
  "ok")
PRINT "start""##,
    ),
    (
        "appliesmix",
        r##"EXPR FOR ALL #{Elt: :((LIST OF Any) | (FN :{a :Number} -> Any))} #(AT xs :Elt) -> Str = #(
  (xs 0)
  "ok")
PRINT "start""##,
    ),
    (
        "samenames",
        r##"EXPR FOR ALL #[Elem] #(SAME a :Elem AND b :Elem) -> Str = #("same")
EXPR FOR ALL #[Elt Oth] #(TWO x :Elt WITH y :Oth) -> Str = #(SAME x AND y)
PRINT "loaded""##,
    ),
    (
        "samebounds",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = "a")
EXPR FOR ALL #[Elem] #(SAME a :Elem AND b :Elem) -> Str = #("same")
EXPR FOR ALL #{Mod: Counter, Oth: Counter} #(TWO x :Mod WITH y :Oth) -> Str = #(SAME x AND y)
PRINT "loaded""##,
    ),
    (
        "fieldlacks",
        r##"UNION Shape = #{Circle: :{r :Number}, Square: :{s :Number}}
EXPR #(GO v :Shape) -> Number = #((LET q = v.r) (1))
PRINT "loaded""##,
    ),
    (
        "slice",
        r##"EXPR FOR ALL #{Elt: :{from :Number, to :Str}} #(CUT xs :(LIST OF Number) AT x :Elt) -> Str = #(
  (xs x)
  "ok")"##,
    ),
    (
        "bare",
        r##"LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
PRINT (id 7)"##,
    ),
    (
        "bareunion",
        r##"LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
EXPR #(GO v :(Number | :{x :Number})) -> Str = #(
  (LET y = (id v))
  "ok")
PRINT "start""##,
    ),
    (
        "barename",
        r##"LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
EXPR FOR ALL #[Oth] #(GO v :Oth) -> Str = #(
  (LET y = (id v))
  "ok")
PRINT "start""##,
    ),
    (
        "annotatedcycle",
        r##"LET a :(LIST OF Any) = [a]
PRINT "start""##,
    ),
    (
        "annotatedpair",
        r##"LET al :(LIST OF Any) = [ak]
LET ak = [al]
PRINT "start""##,
    ),
    (
        "elementfield",
        r##"EXPR #(GET rs :(LIST OF :{a :Number})) -> Str = #(
  (LET x = (MATCH (rs 0) UNDER Result WITH #{Ok: (it.b), _: 1}))
  "ok")
PRINT "start""##,
    ),
];

/// Programs whose checks hold at every binding, beside what each prints.
const RUNS: &[(&str, &str, &str)] = &[
    (
        "armreads",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(GET xs :(LIST OF Counter)) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: ((LET q = it) (LET d :(q.Carrier) = q.zero) (PRINT d) ("ok")), _: "e"}
)
PRINT (GET [ints])"##,
        "0\nok",
    ),
    (
        "variantunion",
        r##"EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Str = #(
  UNION Chain = #{Link: :{v :Elt}, End: Null}
  LET c = (Chain.Link {v = x})
  LET d :Chain = c
  "ok"
)
PRINT (SUBJECT 5)"##,
        "ok",
    ),
    (
        "laidretyped",
        r##"LET f = (FN :{size :Number} -> Number = #(size))
EXPR FOR ALL #{Elt: :{size :Number}} #(QQ x :Elt) -> Number = #((LET y :{size :Number} = x) (f y))
PRINT (QQ {size = 1})"##,
        "1",
    ),
    (
        "staticpicks",
        r##"EXPR #(TELL x :Number) -> Str = #("number")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #("any")
EXPR #(GO x :(Number | Str)) -> Str = #(TELL x)
PRINT (GO 1)
PRINT (GO "a")
PRINT (TELL 1)"##,
        "any\nany\nnumber",
    ),
    (
        "underfits",
        r##"UNION Shape = #{Circle: Number, Square: Str}
EXPR #(MK y :Shape) -> Str = #(MATCH y UNDER Shape WITH #{Circle: "c", _: "other"})
PRINT (MK (Shape.Circle 1))
PRINT (MK (Shape.Square "s"))"##,
        "c\nother",
    ),
    (
        "growok",
        r##"EXPR FOR ALL #{Elt: :{size :Number}} #(GROW x :Elt) -> Elt = #(
  LET n :Number = (x.size)
  x)
PRINT (GROW {size = 1, w = 2})"##,
        "{size = 1, w = 2}",
    ),
    (
        "wrap",
        r##"EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
PRINT (WRAP 1)"##,
        "[1]",
    ),
    (
        "refreshok",
        r##"EXPR FOR ALL #{Elt: :{size :Number}, Src: Any} #(REFRESH x :Elt FROM y :Src) -> Elt = #(
  MATCH y WITH #{Elt: (it), _: (x)})
PRINT (REFRESH {size = 5} FROM {size = 6})
PRINT (REFRESH {size = 5} FROM 7)"##,
        "{size = 6}\n{size = 5}",
    ),
    (
        "tellnum",
        r##"EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #{Elt: Number} #(TELL x :Elt) -> Str = #(SHOW x)
PRINT (TELL 1)"##,
        "number",
    ),
    (
        "tellboth",
        r##"EXPR #(SHOW n :(Number | Str)) -> Str = #("both")
EXPR FOR ALL #{Elt: :(Number | Str)} #(TELL x :Elt) -> Str = #(SHOW x)
PRINT (TELL 1)"##,
        "both",
    ),
    (
        "usepin",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :(Counter WITH {Carrier = Number})) -> Number = #(NEEDS m.zero)
EXPR #(SAME m :Counter) -> Counter = #(m)
MODULE ints = (LET zero = 0)
PRINT (USE ints)
PRINT (USE (SAME ints))"##,
        "0\n0",
    ),
    (
        "usebound",
        r##"SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
MODULE ints = (LET zero = 0)
PRINT (USE ints)"##,
        "0",
    ),
    (
        "innerok",
        r##"EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(
  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Elt = #(y)
  "ok")
PRINT (OUTER 1)"##,
        "ok",
    ),
    (
        "halfok",
        r##"EXPR #(HALF box :{n :(Number | Str)}) -> Number = #(
  MATCH box.n WITH #{
    Number: (it)
    Str: (LENGTH it)
  })
PRINT (HALF {n = "two"})"##,
        "3",
    ),
    (
        "descok",
        r##"EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(
  MATCH v WITH #{Number: (SHOW it), Str: (SHOW it)})
PRINT (DESCRIBE "a")"##,
        "string",
    ),
    (
        "kind",
        r##"EXPR #(KIND n :Number) -> Str = #("number")
EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Str = #("anything")
EXPR #(GO v :(Number | Str)) -> Str = #(KIND v)
PRINT (GO 1)"##,
        "anything",
    ),
    (
        "cast2",
        r##"EXPR #(CAST y :(Number | Str) TO Ty :Type) -> :(Number | Str) = #(
  (LET v :Ty = y)
  (v)
)
PRINT (CAST 1 TO :(Number | Str))"##,
        "1",
    ),
    (
        "appliesok",
        r##"EXPR FOR ALL #{Elt: :((LIST OF Any) | (LIST OF Number))} #(AT xs :Elt) -> Str = #(
  (xs 0)
  "ok")
PRINT (AT [1])"##,
        "ok",
    ),
    (
        "fwd",
        r##"EXPR FOR ALL #[Elt] #(IDN x :Elt) -> Elt = #(x)
EXPR FOR ALL #[Elt] #(FWD x :Elt) -> Elt = #(IDN x)
PRINT (FWD 1)"##,
        "1",
    ),
    (
        "fwdlist",
        r##"EXPR FOR ALL #[Elt] #(FST xs :(LIST OF Elt)) -> Str = #("l")
EXPR FOR ALL #[Elt] #(FWD x :Elt) -> Str = #(FST [x])
PRINT (FWD 1)"##,
        "l",
    ),
    (
        "fwdmod",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(TAKE m :Counter) -> Str = #("m")
EXPR FOR ALL #[Elt] #(FWD m :(Counter WITH {Carrier = Elt})) -> Str = #(TAKE m)
MODULE ints = (LET zero = 0)
PRINT (FWD ints)"##,
        "m",
    ),
    (
        "fwdouter",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(TAKE m :Counter) -> Str = #("m")
EXPR FOR ALL #{Outer: Counter} #(FWD m :Outer) -> Str = #(TAKE m)
MODULE ints = (LET zero = 0)
PRINT (FWD ints)"##,
        "m",
    ),
    (
        "outerpath",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #{Outer: Counter} #(ZERO m :Outer) -> m.Carrier = #(m.zero)
MODULE ints = (LET zero = 0)
PRINT (ZERO ints)"##,
        "0",
    ),
    (
        "viewpath",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(GO m :Counter) -> Str = #(
  LET v = (m :| Counter)
  LET x :(v.Carrier) = v.zero
  "ok")
MODULE ints = (LET zero = 0)
PRINT (GO ints)"##,
        "ok",
    ),
    (
        "nestcall",
        r##"EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Elt = #(
  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Elt = #(y)
  INNER x)
PRINT (OUTER 1)"##,
        "1",
    ),
    (
        "matchelt",
        r##"EXPR FOR ALL #[Elt] #(SAME x :Elt) -> Elt = #(MATCH x WITH #{Elt: (it)})
PRINT (SAME 1)"##,
        "1",
    ),
    (
        "bools",
        r##"EXPR #(FLIP b :Bool) -> Str = #(MATCH b WITH #{true: "f", false: "t"})
PRINT (FLIP true)"##,
        "f",
    ),
    (
        "recur",
        r##"NEWTYPE Cons = :{h :Number t :(Cons | Null)}
EXPR #(SUM l :(Cons | Null)) -> Number = #(
  MATCH l WITH #{Cons: (it.h + (SUM it.t)), Null: 0})
PRINT (SUM (Cons {h = 1, t = (Cons {h = 2, t = null})}))"##,
        "3",
    ),
    (
        "usecall",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :(Counter WITH {Carrier = Number})) -> Number = #(NEEDS m.zero)
EXPR #(SAME m :Counter) -> Counter = #(m)
MODULE ints = (LET zero = 0)
LET c = (SAME ints)
PRINT (USE c)
EXPR #(GO u :Number) -> Number = #(
  LET d = (SAME ints)
  USE d)
PRINT (GO 1)"##,
        "0\n0",
    ),
    (
        "evalit",
        r##"EXPR #(TWICE n :Number) -> Number = #(EVAL #($n + 1) -> Number)
PRINT (TWICE 1)"##,
        "2",
    ),
    (
        "samename",
        r##"EXPR FOR ALL #[Elem] #(SAME a :Elem AND b :Elem) -> Str = #("same")
EXPR FOR ALL #[Elt] #(TWO x :Elt) -> Str = #(SAME x AND x)
PRINT (TWO 1)"##,
        "same",
    ),
    (
        "alone",
        r##"EXPR FOR ALL #[Elt] #(RESULT f :(FN :{x :Number} -> Elt)) -> Str = #("result")
EXPR FOR ALL #{Outer: :(FN :{x :Number} -> Number)} #(WRAP g :Outer) -> Str = #(RESULT g)
PRINT (WRAP (FN :{x :Number} -> Number = #(x * 2)))"##,
        "result",
    ),
    (
        "modread",
        r##"MODULE bound = (LET zero = 0)
EXPR #(ZERO m :Module) -> Str = #(PRINT m.zero)
PRINT (ZERO bound)"##,
        "0\n0",
    ),
    (
        "chosen",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #[Tee] #(CHOOSE y :Tee GIVING k :Counter) -> Counter = #(k)
LET f = (FN :{m :Counter} -> Str = #(
  (LET r0 = (CHOOSE m.zero GIVING m))
  (LET x :(r0.Carrier) = r0.zero)
  "done"))
PRINT (f {m = ints})"##,
        "done",
    ),
    (
        "odd",
        r##"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE odd = ((LET Carrier = Str) (LET zero = 0))
EXPR FOR ALL #[Tee] #(CHOOSE y :Tee GIVING k :Counter) -> Counter = #(k)
LET f = (FN :{m :Counter} -> Str = #(
  (LET r0 = (CHOOSE m.zero GIVING m))
  (LET x :(r0.Carrier) = r0.zero)
  (PRINT x)
  "done"))
PRINT (f {m = odd})"##,
        "0\ndone",
    ),
    (
        "fieldboth",
        r##"EXPR #(GO v :(:{x :Number} | :{x :Str, y :Number})) -> :(Number | Str) = #(v.x)
PRINT (GO {x = 4})
PRINT (GO {x = "a", y = 1})"##,
        "4\na",
    ),
    (
        "newtypecycle",
        r##"NEWTYPE Node = :(LIST OF Any)
LET al :(LIST OF Any) = [ak]
LET ak = (Node [al])
PRINT ak"##,
        "@0 = Node([[@0]])",
    ),
    (
        "offeredkey",
        r##"EXPR #(SHOW n :Number) -> Str = #("done")
EXPR #(RUN code :(Expression NEEDING #[(SHOW _)])) -> Str = #(EVAL code -> Str)
PRINT (RUN #(\(SHOW 0)))"##,
        "done",
    ),
];

#[test]
fn a_check_a_binding_could_fail_refuses_the_load() {
    for (name, source) in REFUSED.iter().chain(modules::REFUSED) {
        let printed = run(source);
        assert!(printed.starts_with("load: "), "{name}: {printed}");
    }
}

#[test]
fn a_check_that_holds_at_every_binding_loads() {
    for (name, source, printed) in RUNS.iter().chain(modules::RUNS) {
        assert_eq!(run(source), *printed, "{name}");
    }
}

/// However a body reaches the module its parameter is given, a value or type member the module has
/// is read, and one it lacks is refused, naming it, before the program prints anything.
#[test]
fn a_read_off_a_parameters_module_is_settled_before_the_run() {
    let reads = |body: &str, read: &str| {
        run(&format!(
            "MODULE bb = ((LET one = 1) (LET Kind = Number))\n\
             EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
             EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{{b :Elt}} = #({{b = x}})\n\
             EXPR FOR ALL #[Elt] #(LL x :Elt) -> :(LIST OF Elt) = #([x])\n\
             EXPR #(GET m :Module) -> Str = #(\n  {}\n)\nPRINT \"start\"\nPRINT (GET bb)",
            body.replace("READ", read)
        ))
    };
    for (body, module) in modules::REACHED {
        let held = reads(body, &format!("PRINT {module}.one"));
        assert_eq!(held, "start\n1\n1", "{body}");
        let held = reads(body, &format!("PRINT :({module}.Kind)"));
        assert_eq!(held, "start\nNumber\nNumber", "{body}");
        for (read, name) in [("{}.zero", "zero"), (":({}.Zero)", "Zero")] {
            let printed = reads(body, &format!("PRINT {}", read.replace("{}", module)));
            assert!(printed.starts_with("load: "), "{body}: {printed}");
            let named = format!(" has no member {name}");
            assert!(printed.contains(&named), "{body}: {printed}");
        }
    }
}

/// A read some value of the static type may lack refuses the load, whether or not anything calls
/// the body, and a field every value has is read. Only a read off a `:Module` parameter's own
/// module waits for the call.
#[test]
fn a_read_some_value_lacks_is_refused_where_it_is_written() {
    let prelude = "MODULE bb = (LET one = 1)\n\
                   SIG Counter FOR ALL #[Carrier] = #[(VAL one :Carrier)]\n\
                   SIG Counted FOR ALL #{Carrier: Number} = #[(VAL one :Carrier)]\n\
                   EXPR FOR ALL #[Elt] #(TAKES y :Elt) -> Str = #(\"ok\")\n";
    for (head, bind, argument) in modules::SOURCES {
        let program = |route: &str, held: &str, read: &str| {
            let body = route.replace("HELD", held).replace("READ", read);
            format!("{prelude}{head} -> Str = #(\n  {bind}{body}\n)\nPRINT \"start\"")
        };
        for (held, field) in modules::HELD {
            let given = *held == "x" && head.contains(":Module");
            for (route, spelled) in modules::HELD_AT {
                // An element of a list is no one module, so its read never waits.
                let waits = given && !route.contains("[HELD]");
                for read in [format!("{spelled}.zz"), format!(":({spelled}.Zz)")] {
                    let source = program(route, held, &format!("PRINT {read}"));
                    let called = format!("{source}\nPRINT (GO {argument})");
                    let printed = run(if waits { &called } else { &source });
                    assert!(printed.starts_with("load: "), "{source}\n{printed}");
                    if waits {
                        assert_eq!(run(&source), "start", "{source}");
                    }
                }
                if let Some(field) = field {
                    let source = program(route, held, &format!("TAKES {spelled}.{field}"));
                    let called = format!("{source}\nPRINT (GO {argument})");
                    assert_eq!(run(&called), "start\nok", "{source}");
                }
            }
        }
    }
}

/// A read off the carrier of a module is judged by the bound its signature declares, however the
/// body holds the module: one the bound allows runs, in place or in quoted code, and any other
/// refuses the load, called or not.
#[test]
fn a_read_off_a_carrier_is_judged_by_its_bound() {
    let prelude = "SIG Has = #[(VAL n :Number)]\n\
                   MODULE aa = (LET n = 1)\n\
                   NEWTYPE Pt = :{n :Number}";
    for (group, value, allowed) in modules::CARRIERS {
        for (bind, held) in modules::MODULE_HELD_AT {
            let program = |body: &str| {
                format!(
                    "{prelude}\nSIG Counter FOR ALL {group} = #[(VAL v :Car)]\n\
                     MODULE ints = (LET v = {value})\n\
                     EXPR #(GO m :Counter) -> Str = #(\n  {bind}\n  {body})\nPRINT \"start\""
                )
            };
            // A seal shows a value's fields, and no member of a module it hides.
            let sealed = bind.contains(":|") && *value == "aa";
            let refused = [
                Some(format!("{held}.v.zz")),
                Some(format!(":({held}.v.Zz)")),
                (sealed || !allowed).then(|| format!("{held}.v.n")),
            ];
            for read in refused.iter().flatten() {
                let source = program(&format!("(PRINT {read})\n  (\"ok\")"));
                let printed = run(&source);
                assert!(printed.starts_with("load: "), "{source}\n{printed}");
            }
            if *allowed && !sealed {
                let quoted = format!("(EVAL #((PRINT ${held}.v.n) (\"ok\")) -> Str)");
                for body in [format!("(PRINT {held}.v.n)\n  (\"ok\")"), quoted] {
                    let source = format!("{}\nPRINT (GO ints)", program(&body));
                    assert_eq!(run(&source), "start\n1\nok", "{source}");
                }
            }
        }
    }
}

/// A read off a module held at a `FOR ALL` name is judged by the name's bound, however the body
/// holds the module: one the bound allows runs, and any other refuses the load, called or not.
#[test]
fn a_read_off_a_module_at_a_name_is_judged_by_its_bound() {
    let prelude = "SIG Has = #[(VAL n :Number)]\nMODULE aa = (LET n = 1)\n\
                   EXPR FOR ALL #[Same] #(ID x :Same) -> Same = #(x)";
    let ways = modules::MODULE_HELD_AT.iter().chain(&[("", "(ID m)")]);
    for (outer, value, allowed, lacking) in modules::NAME_BOUNDS {
        // A seal hides the module's type, which the name's bound no longer shows.
        for (bind, held) in ways.clone().filter(|(bind, _)| !bind.contains(":|")) {
            let program = |returned: &str, body: &str| {
                format!(
                    "{prelude}\nSIG Counter{outer}\nMODULE ints = (LET v = {value})\n\
                     EXPR FOR ALL #{{Elt: Counter}} #(GO m :Elt) -> {returned} = #(\n  \
                     {bind}\n  {body})\nPRINT \"start\""
                )
            };
            for read in [lacking, "zz", "v.zz"] {
                let source = program("Str", &format!("(PRINT {held}.{read})\n  (\"ok\")"));
                let printed = run(&source);
                assert!(printed.starts_with("load: "), "{source}\n{printed}");
            }
            if let Some(read) = allowed {
                let source = program("Number", &format!("({held}.{read})"));
                let source = format!("{source}\nPRINT (GO ints)");
                assert_eq!(run(&source), "start\n1", "{source}");
            }
        }
    }
}

/// A module at a name or a carrier may declare quantified a member its bound declares at a function
/// type. A read of one is refused at load or runs, whatever module the call gives: it never faults.
#[test]
fn a_member_a_module_may_quantify_never_faults() {
    let quantified = "(FN FOR ALL #[Same] :{x :Same} -> Same = #(x))";
    for function in [quantified, "(FN :{x :Number} -> Number = #(x))"] {
        let prelude = format!(
            "SIG Has = #[(VAL f :(FN :{{x :Number}} -> Number))]\n\
             SIG Mid FOR ALL #{{Md: Has}} = #[(VAL k :Md)]\n\
             SIG Boxed FOR ALL #{{Md: Has}} = #[(VAL k :{{b :Md}})]\n\
             SIG Pinned FOR ALL #{{Car: :(FN :{{x :Number}} -> Number)}} = #[(VAL f :Car)]\n\
             MODULE one = (LET f = {function})\nMODULE mid = (LET k = one)\n\
             MODULE boxed = (LET k = {{b = one}})"
        );
        for (signature, given, read) in [
            ("Has", "one", "f"),
            ("Mid", "mid", "k.f"),
            ("Boxed", "boxed", "k.b.f"),
            ("Pinned", "one", "f"),
        ] {
            for head in [
                format!("EXPR #(GO m :{signature})"),
                format!("EXPR FOR ALL #{{Elt: {signature}}} #(GO m :Elt)"),
            ] {
                for (bind, held) in [("", "m"), ("(LET q = m) ", "q")] {
                    for body in [
                        format!("({held}.{read} {{x = 3}})"),
                        format!(
                            "(LET g :(FN :{{x :Number}} -> Number) = {held}.{read}) (g {{x = 3}})"
                        ),
                    ] {
                        let source = format!(
                            "{prelude}\n{head} -> Number = #({bind}{body})\n\
                             PRINT \"start\"\nPRINT (GO {given})"
                        );
                        let printed = run(&source);
                        assert!(
                            printed == "start\n3" || printed.starts_with("load: "),
                            "{source}\n{printed}"
                        );
                    }
                }
            }
        }
    }
}

/// The bound judges a read off a carrier two members deep as it does one off the module itself,
/// whichever way the outer signature declares the inner module.
#[test]
fn a_read_two_members_deep_is_judged_by_its_bound() {
    let prelude = "SIG Has = #[(VAL n :Number)]\n\
                   MODULE aa = (LET n = 1)\n\
                   NEWTYPE Pt = :{n :Number}";
    for (group, value, allowed) in modules::CARRIERS {
        for (outer, member) in modules::MEMBER_DECLARED {
            let (held, inner) = match *member {
                "k" => ("leaf", ""),
                _ => ("{f = leaf}", ".f"),
            };
            for (bind, module) in modules::MODULE_HELD_AT {
                // A seal shows no member of a module it hides.
                if bind.contains(":|") {
                    continue;
                }
                let program = |body: &str| {
                    format!(
                        "{prelude}\nSIG Leaf FOR ALL {group} = #[(VAL c :Car)]\n\
                         SIG Counter{outer}\nMODULE leaf = (LET c = {value})\n\
                         MODULE mid = (LET k = {held})\n\
                         EXPR #(GO m :Counter) -> Str = #(\n  {bind}\n  {body})\nPRINT \"start\""
                    )
                };
                let read = format!("{module}.k{inner}.c");
                let refused = [
                    Some(format!("{read}.zz")),
                    Some(format!(":({read}.Zz)")),
                    (!allowed).then(|| format!("{read}.n")),
                ];
                for read in refused.iter().flatten() {
                    let source = program(&format!("(PRINT {read})\n  (\"ok\")"));
                    let printed = run(&source);
                    assert!(printed.starts_with("load: "), "{source}\n{printed}");
                }
                if *allowed {
                    let body = format!("(PRINT {read}.n)\n  (\"ok\")");
                    let source = format!("{}\nPRINT (GO mid)", program(&body));
                    assert_eq!(run(&source), "start\n1\nok", "{source}");
                }
            }
        }
    }
}

#[test]
fn a_type_that_constructs_nothing_is_refused_as_a_head() {
    let printed = run("LET b = (Number 1)");
    assert!(printed.ends_with("Number is not callable"), "{printed}");
}

/// The load settles every check that reads `FOR ALL` names alone: it lays none for a binding.
#[test]
fn no_check_over_names_alone_waits_for_a_binding() {
    let snippets = tutorial_snippets();
    let sources = (REFUSED
        .iter()
        .chain(modules::REFUSED)
        .map(|(_, source)| *source))
    .chain(
        RUNS.iter()
            .chain(modules::RUNS)
            .map(|(_, source, _)| *source),
    )
    .chain(snippets.iter().map(|(_, source)| source.as_str()));
    for source in sources {
        let (_, counts) = counted(|| run(source));
        assert_eq!(counts.decided_by_names, 0, "{source}");
    }
}

/// A refusal names the value as the program types it, and offers a `MATCH` only where one helps.
#[test]
fn a_refusal_names_what_the_program_wrote() {
    let printed = run(
        "LET f = (FN :{size :Number} -> Number = #(size))\nLET y :{size :Any} = {size = 1}\n\
         PRINT (f y)",
    );
    assert!(
        printed.contains("this argument is :{size :Any}, "),
        "{printed}"
    );
    let printed = run("SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         EXPR FOR ALL #[Elt] #(GET xs :(LIST OF (Counter WITH {Carrier = Elt}))) -> Str = #(\n  \
         MATCH (xs 0) UNDER Result WITH #{Ok: ((LET d = it.more) (\"ok\")), _: \"e\"}\n)");
    assert!(printed.ends_with(" has no member more"), "{printed}");
    let printed = run(
        "MODULE bb = (LET one = 1)\nEXPR #(GET m :Module BY r :{m :Module} n :Number) -> Str = #(\n  \
         (LET d = (MATCH n WITH #{0: m, _: r.m}).zero)\n  (\"ok\")\n)\nPRINT (GET bb BY {m = bb} 0)",
    );
    assert!(
        printed.contains(": Module declares no member zero; "),
        "{printed}"
    );
}
