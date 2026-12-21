# A recursion with no exit is reported

**Problem.** A callable whose every path calls it again never returns, and its
text shows it. The load says nothing. This prints `start` and then runs for
ever:

```koan
EXPR #(SPIN n :Number) -> Number = #(SPIN (n - 1))
PRINT "start"
PRINT (SPIN 3)
```

**Acceptance criteria.**

- The load reports `SPIN` above, naming the callable and the call that leads
  back to it, before anything is printed.
- Callables that only call each other are reported as one recursion.
- A recursion with an arm that leaves it is not reported, whichever arm a
  binding would take.

**Directions.**

- *Refused or warned of — open.* (1) The load refuses the program. A loop meant
  to run until the process is stopped is then refused too. (2) The load warns
  and the program runs, which needs a warning beside a refusal. Recommended:
  (2), since a program may mean to run for ever.
- *What counts as an exit — open.* An arm that calls nothing in the recursion
  is one. An undecided call is one if any callee it may select leaves the
  recursion. Whether a fault or an `EVAL` is one is not settled.

## Dependencies

**Requires:** none.
