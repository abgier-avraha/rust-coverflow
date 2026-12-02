# Command line

Only the desktop build has one. A browser gives a wasm module no arguments and has nowhere
to write a `shot.png`, and on Android the system starts the app.

| Flag | What it does |
| --- | --- |
| `--assets <dir>` | The assets root: the directory holding `assets/`, or the `assets` directory itself. Without it the app probes for one — see [getting started](getting-started.md) |
| `--capture [seconds]` | Save a frame to `shot.png` after N seconds — four if none is given — and report the frame count and worst frame time every five seconds |
| `--popup <name>` | Open a tuning popup at startup, as if its function key had been pressed: `detail` (F4), `outline` (F5) or `layout` (F6) |
| `--console <slug>` | Open on a console other than the first: `gamecube` or `ps2` |
| `--detail` | Open the details on the game the row opens on, as if its case had been clicked |
| `-h` / `--help` | Print the usage, controls included |

The demo shelf is not a flag in that table because it is not something one run chooses: it is
the `demo` Cargo feature, off by default, and `cargo run --features demo` builds the app with
it. See [the demo shelf](getting-started.md#the-demo-shelf).

`--popup`, `--console` and `--detail` are all "as if", and each stands in for a press nobody
is there to make: a capture has no one to click a case, open a panel, or press `Q`. Those
three are the whole of what a screenshot could otherwise not reach.

`--capture` is the one that answers back — the frame rate and the worst frame of the session
go to the console, which is how a build is checked without a human watching it.

---

[← Back to the README](../README.md)