# Performance

Performance decides between two designs. When the faster one costs clarity, it wins all the same, and an ADR explains why.

## The UI thread

A frame has 8.33 ms at 120 Hz, and an app needs all of them. What this crate does there has to follow the size of a change, and
never the number of rows that a table or a list has:

- **No SQL, no JSON, no struct is made of a row there.** All of it is done on the thread of the database.
- **The first rows of a live query are waited for**, for a frame at most.
- **What a signal is set to is moved, not cloned.**

## The thread of the database

- **A statement is prepared once.** Its SQL depends on what is asked for, and never on a value.
- **A list of rows is found by an index, and a page by its key.** A development build warns about the rest.
- **Rows that did not change are not sent.**
- **Nothing is allocated for each row** but the row itself.

## No claim without a measurement

"Faster" and "no cost" only exist with a number. Each published number has a device, an OS, a build, a date and a command, and
is in `docs/benchmarks/`.

- **`--release`**, which builds like the release of an app, on a computer that does nothing else. Three runs, and the middle one
  of each number.
- **Against SQL by hand.** `cargo run --release -p aratu-db-bench` runs both in turns.
- **At a small size and at one that is ten times larger.** A cost that grows with the size of the table only shows at the larger.
- **Numbers that are worse are published too.**
- **What an app does not use is not in it.** `python3 -B scripts/size.py` tells how much larger an app gets by each feature.
- **An optimization needs a before and an after.** Without both it is a guess.

## A cost does not grow unseen

Each pull request is compared with the commit that it began from, in instructions, which do not depend on what else the
computer does:

```sh
python3 -B scripts/cost.py develop           # every case, in about two minutes
python3 -B scripts/cost.py develop page      # those with this word in their name
python3 -B scripts/cost.py --twice           # one program against itself, which shows the noise
```

It fails if one case takes 3% more, or all of them together 1%. Find out why before anything else. If the work is worth it, a
commit says so in its body: `Costs: a page is read by its key`.

## Before optimizing

1. Measure a real case, and not a loop that was made for it.
2. Find the part that dominates.
3. Change one thing, and measure again. Both numbers go into the commit or the ADR.
