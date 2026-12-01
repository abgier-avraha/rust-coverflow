# Controls

| Input | Action |
| --- | --- |
| `→` / `D`, `←` / `A` | Next / previous game. A tap moves one; held, it repeats: nothing for a third of a second, then a rate that climbs |
| Mouse wheel | Through the library, one game per notch |
| Left click on a case | Bring it forward: the row shifts it to the middle first, then the detail view opens |
| Left drag on the selected case | Turn it: sideways to swing its spine and back into view, up and down to tilt it. Up leans the case forward, and the turn is kept until another case is selected |
| `Tab` / `Shift+Tab` | Move between the four actions, and give the row the focus |
| `Enter` / `Space` | Press the focused action, or bring the case in the middle forward |
| `Space` / `I` / `S` / `F` | Play, Details, Settings, Add to Favorites — each action's own hotkey, whatever has the focus |
| `Esc` / `Shift` / right click | Close the detail view |
| `Q` / `E`, `L1` / `R1` | Back / forward through the consoles, wrapping at the ends. Each console keeps its place, and the prompts either side of the badge are clickable |
| D-pad / left stick | Scroll, one step per push, repeating while held. D-pad down takes the focus into the action row |
| Right stick | Turn the selected case, to the same limits as the drag — but pushing it up leans the case back, deliberately the other way up. Flick it and let go and the case carries on and slows to a stop, as a thrown one does |
| Pad face buttons | The row's three, in the order the prompts draw them: left Details, top Settings, right Add to Favorites. The bottom one belongs to the detail view |
| `F3` | The debug overlay |
| Three quick taps | The debug overlay, on a phone: `F3`'s panel for a device with no keyboard. A drag is not a tap, which is what keeps turning a case from opening it |
| `F4` / `F5` / `F6` | The detail-case, outline and row tuning popups, each with a **Copy** button that puts the numbers on the clipboard as Rust |
| `F11` | Borderless fullscreen |

The row opens on the first game in the library rather than in the middle of it: it takes
that shape as soon as it is scrolled at all, and a list that opens somewhere in its middle
is one you have to read to find the start of.

Scrolling is capped at 40 games a second whatever the input — a key held down, the wheel
spun hard, or a stick held over all move at that ceiling, so none of them can cross the
library faster than the eye can follow.

The flags for a capture, a popup or another console at startup — what a screenshot run
needs — are on [the command line](command-line.md) page.

---

[← Back to the README](../README.md)