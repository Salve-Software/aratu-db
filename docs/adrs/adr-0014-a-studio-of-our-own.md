# ADR-0014: A Studio of our own

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

ADR-0013 let an app speak the protocol of the Studio of `react-native-salve-db`, and had no page of its own. The rows showed, but
in the colors and with the name of another library. Whoever makes an app with Aratu had to have Node to start it. And the page
knew only what SQLite knows: a `bool` was `0` or `1`, and a deleted row looked like the others.

## Decision

**The Studio is a program of this repository**, `aratu-db-studio`, which `cargo install` brings. The page is inside of it.

**It looks like Aratu:** the colors, the claw and the letters of its brand, by day and by night, as the examples do. While no app
is there the claw waits, and it snaps when one connects.

**The messages stay as they are.** An app with aratu-db 0.1.1 opens in it, and the published Studio opens an app of today. What is
new is only added: an app tells what a column is declared as and which ones it fills in, so that a `bool` is a round box and a
form knows what it may leave out.

**Nobody else gets in.**

- The program listens on this computer alone. `--phone` lets the apps of the network in, and the page still opens here only.
- Any site may open a WebSocket to `localhost`. A browser says in `Origin` which page it is, and in `Host` by which name it came.
  So another page gets no socket, and neither does one that calls this computer by a name, as each site can let its own name lead
  to `127.0.0.1`. An app has no `Origin`, and may use a name.

**Two threads for each connection, and no async runtime.** One reads and one sends, so that a page that reads slowly holds up no
other. Somebody has a few of them open, not thousands. With `tungstenite` the program is made of 34 crates.

**The browser gets the files as they are written.** There is no build step, for which each contributor and `cargo install` would
need Node. Preact and htm are one file of 13 KB in `page/library/`. Rows and cells keep their place on the page while others
change, so somebody can type into one while the app writes.

**The page reads by SQL**, with the command that runs what is written by hand. So it has an order, a search and the number of rows
also with an app from before.

## Alternatives Considered

- **A theme for the published Studio.** Its name, its versions and Node would stay, and a `bool` would still be a number.
- **React with a bundler**, as that one has. The files that it builds would have to be in the repository, next to what they are
  made from, as `cargo install` does not run it.
- **No library for the page.** Drawing a table again takes the focus and the half-written text away from a cell. To keep them is
  most of what Preact does.
- **An app made with Aratu.** A grid whose cells can be written into would first have to be made there. And Aratu has no sockets
  on Linux.
- **`axum` and `tokio`.** They bring 69 crates.
- **A page that the app sends itself.** A phone would open a port, and nobody would know its address.

## Consequences

- There are two pages for one protocol, in two repositories. A message for both has to be written twice.
- The port is the same, so one of them runs at a time. The second says so.
- 3,000 lines of JavaScript and CSS are in a repository of Rust. Their tests need Node 22 and Chrome, and are left out without
  them.
- The page uses what browsers have had since 2024, as `light-dark()` and `popover`. An older one shows it without its colors.
- The drawings of the claw are in the example and in the page.

## Prior Art

- [The brand of Aratu](https://github.com/Salve-Software/aratu/tree/main/assets), with its colors and its letters.
- [WebSocket security](https://cheatsheetseries.owasp.org/cheatsheets/WebSocket_Security_Cheat_Sheet.html), as OWASP describes it:
  the `Origin` is checked at every handshake.
- [`server.allowedHosts`](https://vite.dev/config/server-options) of Vite, which lets the same names in: `localhost` and
  addresses.
- [htm](https://github.com/developit/htm), which writes components without a build step.

## References

- `crates/aratu-db-studio/`, and `crates/aratu-db-studio-client/` in the app
- `scripts/test_studio.mjs`, which uses the page with a real app
- `scripts/test_salve_studio.mjs`, which opens an app in the published Studio
- ADR-0013, of which the rest stays: the client, its protocol, and nothing of it in a release
