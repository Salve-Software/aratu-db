# Decision records

Decisions about the architecture are in `docs/adrs/`, in English.

## When to write one

When the decision outlives the task, and a future developer would ask "why this way?":

- a choice between libraries or approaches, with a real trade-off
- a performance technique that makes the code less obvious
- something that was measured and rejected
- the reversal of an earlier decision

A task that had no alternatives needs none.

## Format

- `docs/adrs/adr-NNNN-short-title.md`, with the next number.
- Status, date and version, and then Context, Decision, Alternatives Considered, Consequences, Prior Art and References.

## How to write one

- **Be concrete:** numbers instead of adjectives, with the device and the command.
- **Say what was rejected, and why.** This is the part that people come back to.
- **Say what it costs.** Every decision has a cost.
- **Say where an idea came from**, with a link that you opened. No source is better than an invented one.
- **Status:** `Accepted`, or `Proposed` while it is discussed. A later decision marks the old one `Superseded by ADR-NNNN`.
  Nothing is deleted.
