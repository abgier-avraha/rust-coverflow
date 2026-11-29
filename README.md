# rust-coverflow

A cross-platform 3D emulation launcher with a realistic coverflow interface.

**Current state: prototype 5.** Twelve American GameCube releases in a
coverflow, built to match `concept-art/1.png`. Every case carries its own
scanned sleeve, and the selected case can be turned by hand to read its spine
and back.

Each case is generated procedurally in code (see `src/gamecube.rs`): a
square-cornered moulded plastic shell with chamfered faces, and a **wrap-around
printed sleeve** carrying front, spine and back in a single texture and covering
the whole face. Nothing else is modelled into the case and nothing sits on top of
it — the pocket, lip, plastic border, grip relief and shrink-wrap film the
earlier prototypes carried all read as clutter at coverflow distance, and have
gone.

Around them: a **fanned arc** on a **mirror floor** that reflects every case, a
**glowing blue backdrop**, a low camera with bloom and a slight depth of field,
and a HUD with the platform badge, library position, game title, details and
actions.

No emulator integration and no database yet, and the actions are decoration.

## Build & run

**This project is built for Windows and tested there.** `.cargo/config.toml`
makes `x86_64-pc-windows-gnu` the default target, so plain `cargo build` and
`cargo run` produce and launch a Windows `.exe`:

```bash
cargo run --release
# builds target/x86_64-pc-windows-gnu/release/rust-coverflow.exe, then runs it
```

`cargo run` works from WSL because WSL's binfmt interop executes the `.exe` on
the Windows host: the window opens on your desktop and Bevy's console output is
piped back into the terminal.

One-time setup on a fresh machine:

```bash
rustup target add x86_64-pc-windows-gnu
```

No Windows SDK, MSVC toolchain or `sudo` is required — the mingw-w64 toolchain
already on the machine does the linking.

The first build compiles the whole Bevy tree and takes a few minutes; later
builds take seconds.

### Stack size

`.cargo/config.toml` passes the linker `--stack 16777216`, reserving 16 MiB of
main-thread stack rather than mingw's 2 MiB default.

A startup frame here runs winit → wgpu → the Vulkan loader → the GPU driver. It
is deep enough that 2 MiB is not always enough, and when it is not the process
dies with nothing but `thread 'main' has overflowed its stack` on stderr, before
any logging or panic handling has been installed — which makes it look like a
crash in your own code. The flag costs address space only, none of it committed
until the stack grows into it. Check what a build actually got with:

```bash
python3 scripts/pe_stack.py target/x86_64-pc-windows-gnu/release/rust-coverflow.exe
```

> Note: running an exe that lives on a WSL share can execute a **stale** copy if
> Windows has it cached. If a rebuild seems to have had no effect, copy the exe
> to a new path before running it.

### Running the exe outside WSL

The binary is self-contained — `x86_64-w64-mingw32-objdump -p` shows it imports
only Windows system DLLs (no `libgcc_s_seh-1.dll` / `libwinpthread-1.dll`) — so
it can be copied anywhere and double-clicked. Copying it off the WSL filesystem
first avoids the slow `\\wsl.localhost\...` round-trip:

```
\\wsl.localhost\Ubuntu\home\rgba\projects\rust-coverflow\target\x86_64-pc-windows-gnu\release\rust-coverflow.exe
```


## Packaging a runnable folder

`scripts/package-windows.sh` builds, assembles `dist/rust-coverflow-win/` (exe
plus `assets/` plus a readme), and copies it to a native Windows folder:

```bash
./scripts/package-windows.sh
# dist/rust-coverflow-win/  and  C:\Users\<you>\Downloads\rust-coverflow-win\
```

Set `RC_WINDOWS_DEST` to change the destination, or to an empty string to keep
the result in `./dist` only.

## Where the app looks for assets

Bevy resolves `assets/` against the executable's own directory by default, which
is why an exe run straight out of `target/<triple>/release/` finds nothing. At
startup the app probes, in order:

1. `--assets <dir>`
2. the executable's directory (the packaged layout)
3. its ancestors, up to five levels (the `target/<triple>/release` dev layout)
4. `CARGO_MANIFEST_DIR` (set by `cargo run`)
5. the working directory

The first candidate that actually contains the first game's sleeve wins, and it
is handed to Bevy through `BEVY_ASSET_ROOT`. The chosen directory is logged, and
a `\\wsl.localhost\...` root is called out explicitly, because Windows reads
those shares slowly.

## The case model

`src/gamecube.rs` builds the case procedurally — no modelling tool needed, and
every dimension is a constant at the top of the file. Real GameCube inserts are
135 x 190 mm in a 14 mm shell, which in world units (1.0 = 10 cm) is
`1.35 x 1.90 x 0.14`.

* **Shell** — a rounded-rectangle profile lofted in Z, with the corner radius
  set to zero and the front and back faces chamfered, so it is a plain box with a
  bevelled edge. Both faces are flat, with nothing moulded into them.
* **Artwork** — one wrap-around sleeve mesh holding all three printed faces,
  inset by the chamfer and nothing more, so the sleeve covers the whole face and
  no plastic shows around it. The front and back are plain grids: the artwork is
  mapped straight across the face, so the whole image is used and nothing is
  cropped or squeezed into the corners — which is why the case is squared off,
  since a rounded corner would cut the artwork off. The spine is a strip that
  follows the case's left-hand profile out over the chamfers, so the sleeve reads
  as continuous around the opening edge. A short sidecar, `wrap.uv`, says where
  each panel starts in the texture, so the renderer does not hard-code any pixel
  offsets.

Geometry is covered by unit tests (winding direction, inset-independent point
counts, the sleeve reaching the edge of the face with the plastic behind it flat,
the spine wrapping the chamfers, and every mesh having consistent attributes).

## Presentation

The look follows `concept-art/1.png`:

* **Arc** — cases sit on a circle around the viewer, each turned to face them
  (`case_layout`). The sideways offset and the turn both stop at
  `ARC_MAX_ANGLE`; past that a case only recedes, so a long library never wraps
  around behind the camera. `case_layout` is pure, so this is unit-tested.
* **Composition** — the row is sized so that a case occupies the same band of the
  frame as it does in the concept art, and the cases are set to `CASE_SCALE`,
  nine tenths of a real case, because that is what it takes: measured off
  `concept-art/1.png`, its hero case stands 360 px of 941 tall, or 38.3% of the
  frame, where a full-size case at this camera distance came out at 42.7%. At
  nine tenths it stands 38.4%, with its floor line at 57.6% against the concept
  art's 58.7%, and the tops of the cases at 20.4% against the concept art's own
  20.4% — the band is shorter than it was, and what it gives up is the gap the
  title card and the action row live in.
* **Selection stands forward** — the selected case sits `SELECT_FORWARD` (0.45 m)
  in front of the arc, which reads as a coverflow selection standing proud of the
  row. What keeps a case turned by hand from cutting into its neighbour, though,
  is the arc's own width: at `ARC_RADIUS` the first neighbour's centre is 1.59 m
  out against 1.19 m of combined half widths, so the two separate on the X axis
  at any angle. A case turned by hand sweeps a circle around its centre, and
  *tilting* it makes that circle much bigger — 1.04 m at the full
  `DRAG_PITCH_LIMIT`, against 0.68 m for a case merely turned — which is why the
  sweep test
  (`a_turned_case_never_cuts_into_its_neighbours`) sweeps the tilt as well as the
  turn, and asserts the clearance rather than just the absence of a collision.
  It used to sweep the turn alone, and passed while a tilted case was going
  straight through its neighbour.
* **How many cases fit** — the fan is laid out in world units, and both a case's
  size in pixels and the spacing between cases come from the camera's field of
  view rather than from the window, so a wider window reveals more of the same
  fan at the same sizes. `visible_cases` reports **7 of the 12** in a 16:9 window
  — the selection and three either side — and 5 in a 4:3 one. Seven is what
  concept-art/1.png shows, and the spacing is why: its cases sit 0.18 of the
  frame width apart, so a fourth neighbour would fall off the edge of the drawing
  as well. The startup log prints the count for the window you actually have, and
  a test holds both ends. The fan's own limit (`ARC_MAX_ANGLE`, 7.5 steps out)
  deliberately falls *outside* the window's edge, so it never caps the count from
  inside the frame — for a while it did, at 1.15 rad, and pinned the row at seven
  cases whatever the window did.
* **Mirror floor** — every case has a second, mirrored copy sitting under a
  translucent dark sheet (`reflect_in_floor`, `spawn_case`). The copies are
  flipped in Y, which is why the case materials are double sided, and they
  neither cast nor receive shadows. Mirroring is applied to the orientation too,
  not just the position: in the rotation's Y-X-Z angles the yaw is left alone
  while the tilt and roll are negated, so a case leaning back in the floor leans
  forward, and one turned sideways stays turned that way. This is far cheaper and
  more predictable than screen-space reflections, and it needs no environment
  map.
  The copies carry the fade in their own vertex colours — 0.80 of the case where
  the two meet, down to nothing at the far end of the reflection — and are blended
  with their *front* faces culled. Culling is what makes the blend legal: a blend
  does not write depth, so without it the far side of the mirrored box comes
  through the near side and the row reads as cases turned inside out. That was
  tried and taken back out once, and then again as alpha-to-coverage, which is
  opaque and keeps its depth but has only as many levels of alpha as the frame has
  MSAA samples, so a ramp through it steps down in visible bands. Culling the front
  faces leaves the blend one surface to draw. Each reflection material also carries
  a small `depth_bias`: Bevy sorts the transparent phase by the entity's
  translation rather than by anything the mesh carries, and a case's sleeve and
  shell are children of the same parent, so they tie — and the reflection flickered
  until that tie was broken. Because the floor is a copy of geometry it reflects
  the cases and nothing else: the wave behind them does not appear in it.
* **Backdrop** — the wave, in `assets/shaders/wave_backdrop.wgsl`: seven ribbons,
  each a sine line lit on one side of itself and fading away on the other, in the
  spirit of the PS5's. They are summed over a deep blue field and one broad
  atmospheric glow, and it is those two, not any ribbon, that set how dark the
  frame's dark corners are and how much light reaches its lower half. It is painted
  in *screen* space, from the viewport Bevy
  hands the shader, onto a sphere the camera sits inside — so it is a flat sheet
  of light behind the interface rather than something draped over geometry, it
  does not slide sideways as the row moves, and it resizes with the window
  without being told. It is the first custom material in the project, and it had
  to turn culling off to exist at all: every face of that sphere we can see is a
  back face. No HDR environment asset required.
* **Lighting** — cool blue ambient, a warm key with cascades, a blue rim from
  behind to catch the case edges. The camera sits low, is HDR, and carries
  `Bloom::NATURAL`. The artwork is lit like printed paper — a low reflectance and
  a rough surface — and the ambient is kept low and *nearly neutral*, because
  ambient light multiplies the albedo: a saturated blue ambient and the blue rim
  were filtering the sleeves, and the selected case measured as carrying only 19%
  of its own scan's chroma, reading warm grey where the scan is vivid orange.
  With the tint taken out of the ambient (0.72/0.78/0.94 at 40), the reflectances
  lowered (0.12 at roughness 0.68) and the selection's emissive lift halved, the
  same measurement gives 56% of the chroma and 94% of the brightness.
* **Outline around the selection** — the selected case wears a stroke in the
  interface's accent blue, and it is a real outline rather than a glow: the
  shell's own mesh, grown by `OUTLINE_METRES` — 0.016 m, two and a half pixels at
  the distance the selection stands at — and drawn with its *front* faces culled,
  so the only part of the grown shell that survives is the rim poking out past
  the case. The grow is worked out one axis at a time, because a case is
  1.35 x 1.90 x 0.14 m and a single multiplier would lay centimetres of outline
  across the front and back of it and millimetres along the edges. This is also
  why the outline follows the case's silhouette as it is turned and tilted
  rather than being painted on the front of the artwork: it is the case's own
  shape, seen from wherever the viewer is. It is thin, and it fades outward, both
  on purpose: four pixels of saturated accent round a case reads as a line drawn
  on the picture rather than as light catching its edge, and a stroke that lays
  down the same amount of itself from the case all the way to its outer edge reads
  as a band lying on the artwork. So the outline is drawn as four shells at once,
  each reaching a different distance out — a quarter, a half, three quarters and
  all of `OUTLINE_METRES` — each blended over whatever is behind it. Every layer
  spans the whole way from the case's silhouette out to its own edge, so the bands
  they leave are heaviest against the case and lightest at the outside: 0.82 of
  the accent where the stroke starts, 0.18 where it lets go. Four bands across a
  stroke two and a half pixels wide is a step every half pixel, and half a pixel
  of step reads as a fade, for the same reason an anti-aliased edge does. None of
  this makes the outline thicker — the outermost layer reaches exactly
  `OUTLINE_METRES` — so the stroke is still 36% narrower than the four pixels it
  was.

  Measured along the case's left edge, going outwards from the case, the blue
  reads 135, 124, 110, 89, 73, 67 and then the space beyond it at 62: a stroke that
  starts heavy against the case and dissolves into the space by its outer edge,
  across the same seven columns the stroke has ever taken. The flat stroke this
  replaced read 68, 168, 102 over the same span — darkest against the case,
  brightest through the middle of the band, which is what a band looks like. The
  halo before that ramped 140, 145, 149, 151, 135 and washed into the artwork.
  `OUTLINE_GAIN` is how far past 1.0 the accent burns, which is what the bloom
  pass picks up, and each layer's `fade` is how much of that reaches the screen.
* **Background** — one lit sphere behind the row. Measured over the top of the
  frame its luminance is a median of 46 against the concept art's 52, where it
  used to be 24: the cases were floating in a room half as lit as the one they
  were drawn in, and the glow that is supposed to silhouette the case edges was
  underexposed.
* **Depth of field** — the camera also carries a `DepthOfField` focused on the
  selected case, so the cases either side fall slightly soft. Measured against
  the same frame with the effect switched off, the selection keeps all of its
  detail while its neighbours lose 20-35% of theirs. The aperture is a strength
  knob rather than a physical one — the scene is metre-scale, so a real f-stop
  would show nothing at all; the comment in `setup` explains it.
* **Interface** — set in Poppins (see below) in the blue-white the concept art
  measures, with the top of the screen a touch brighter than the bottom, and the
  panels barely visible so it reads as light on the backdrop rather than as a row
  of boxes. F3 drops a debug readout in underneath, in monospace.
* **HUD** — the platform's own logo top-left, one file per console under
  `assets/textures/platforms/`, with the key that changes console either side of
  it: `Q` and `E` on the keyboard, the two shoulder buttons on a pad, drawn from
  the same prompt set the action row uses. Each console's badge keeps its own
  file's proportions — the GameCube's is a mark and a wordmark set together in a
  near-square block, the PlayStation 2's is one long wordmark, and they are not
  the same shape — but all of them are centred in a box of *one* size, so the
  prompts either side do not move when the console changes. A console with no
  artwork of its own gets its name in the menu typeface instead.
  Each badge names a *working copy* of its artwork, at twice the size it is drawn
  (`scripts/prepare_badges.py`, from the masters beside them): a texture several
  times its box has no mip chain to be sampled from, so it is resampled from full
  resolution every frame and comes out hard-edged. Then `n / 12` top-right and a
  centred title
  card with the game title, its genre/players/year (the `meta` field of each
  `Game`) and the four actions in a row beneath it. Every dynamic piece goes
  through the `HudPart` enum, so one system updates all of it.
* **Margins and rhythm** — one margin, `HUD_MARGIN` (30 px), for the counter, the
  controls hint and the debug popup, and one text inset, `HUD_TEXT_INSET`, which
  is that margin plus the badge's own `BADGE_PADDING`: the badge's row and the
  counter are both placed from it, which is what puts them on the same line. The
  card is anchored 8% of the way up from the bottom edge rather
  than on that margin, because concept-art/1.png puts its action row at 0.89 to
  0.93 of the frame height: this card is 0.16 of the frame tall, so that lands
  the row at 0.88 to 0.92 and the title at about 0.76, with the cases' floor line
  at 0.58 and a fifth of the frame clear between the two. The controls hint is
  back in the bottom-left corner, where it is clear of a row that now sits higher
  and across the middle.
* **The title card sits on a scrim** — a vertical gradient, transparent at the
  top and dark at the bottom, behind the whole bottom block. The reflection of
  the selected case runs straight through that block, and measured over the
  brightest part of it the meta line fell to 1.99:1 — unreadable — with the
  controls hint at 2.03:1. With the scrim, and the two dimmest inks lifted, the
  worst case over each element's own row is 5.70:1 (title), 4.98:1 (meta),
  5.43:1 (hint), so every one of them clears AA against whatever game happens to
  be selected. The action labels sit on that same scrim now that their fills are
  gone: they measured 7.53:1 while they had fills of their own, and the fill was
  most of what that number was worth. The title and the meta line also carry a
  stroke of their own, in the scrim's colour: this card sits over the reflection
  of the selected case, and a dark rim round the letters is what keeps them apart
  from it where the reflection is brightest. The scrim's ramp starts at zero alpha
  on purpose: a hard top edge would show as a seam across the floor.
* **Text fades with the row** — `update_hud` still swaps the strings in one
  frame, but `HudFade` starts the card at zero and brings it back over 0.16 s, so
  the words arrive with the cases instead of ahead of them. Each element keeps
  its own colour in `HudInk`, so the fade restores that rather than guessing.
* **Action row** — Play, Details, Settings and Add to Favorites are bare
  icon-and-label pairs divided by a hairline rule, with no fill and no rounded
  box behind them: that is how concept-art/1.png draws them, and a pill around
  each one read as four buttons floating over the artwork rather than as part of
  the interface. All four are one size — 140 x 26 px, an 18 px icon inside the
  22 px box its outline needs, a 7 px gap and a 13 px label, packed to the left —
  so the icons land at an even spacing instead of drifting with the length of
  each label, and the rules *between* the items are 1 x 20 px. The pitch is the
  concept art's own: 0.122 of the frame width, which is 156 px at 1280 and is
  what 140 + 7.5 + 1 + 7.5 comes to, so the row spans 0.26 to 0.74 of the frame
  against the concept art's measured 0.25 to 0.73. None of those widths is a
  guess: 13 px Poppins renders the longest label, "Add to Favorites", at
  104.9 px, which leaves room for it after the 6 px of padding, the 22 px icon
  box and the 7 px gap.
* **Action states** — they are real `Button`s, and one system
  (`apply_action_row`) decides what all four look like, so they cannot drift
  apart. With no fill to change, a state shows in the ink and in the outline
  drawn round the label and the icon: nothing at all at rest, a pale ring under
  the pointer, the focus ring's own colour when the keyboard or a pad owns the
  row — the only cue a player with a pad and no pointer gets — and the accent
  blue while it is pressed. The labels get that stroke the only way Bevy 0.15 can
  give them one, which is eight copies of the same words pushed out around them
  behind the fill; that is why one 13 px label is nine text nodes. The icons get
  theirs from `icon_outline_texture`, the same shape grown by `ICON_OUTLINE_PX`
  with the icon drawn on top of it, and the grown shape is drawn small enough
  inside its texture that it reaches the edge and no further. At rest all four are
  the same colour. concept-art/1.png paints its first action in the accent, and
  that is the one thing about this row that has been left off: four bare labels
  read as one row, and a single coloured one reads as the selected item of four
  rather than as the one that happens to be first. Every action also carries a hotkey prompt to the left
  of its icon — a keycap or a pad button out of `assets/textures/input`, swapped
  for whichever device was last touched (`prompts`) — and each presses its own action
  rather than the focused one, because that is what a prompt beside a label promises.
  Space, I, S and F are the keyboard's four: Space for Play, because it is the key that
  brings a game forward in the first place, so it is the key that starts one too. The
  pads' are their face buttons, and only three of them are the row's — the bottom one
  is left to the detail view, which is where it brings a game forward and then plays
  it. Those three are X, Y and B on an Xbox pad and square, triangle and circle in the
  same places on a PlayStation one, so one row of prompts reads correctly on both. The
  keyboard's are drawn untinted —
  `Alt` is a dark keycap with a bright legend on it, and tinting would eat the
  letter — while the pads' are monochrome line art and take the item's own ink. The
  four items are one width with their contents centred, so each has the same space
  on its right as on its left and the rules sit halfway between two boxes: measured
  on a frame, the rules come out 186 px apart and 7.5 px from each box either side.
  Tab and Shift+Tab walk
  the row and engage it, Enter or Space flashes the focused action, and on a pad
  d-pad down engages the row so left and right move between the actions instead
  of scrolling the library. The state table is pure (`item_look`) and tested: no
  two states come out alike, pressing wins over everything, and every ink clears
  AA against the scrim it sits on — 8.7:1 for the accent blue, and better for the
  whites.
  Bevy 0.15 cannot change the pointer icon (`CursorOptions` gained an icon field
  in 0.16), so the hover cue is the ink and the rule rather than a hand cursor.
* **Icons** — a play triangle, an info mark, a four-toothed gear and a star,
  drawn procedurally into 32 px masks (`icon_texture`) the way the backdrop is
  drawn, so they need no image assets and no glyphs the font might not carry.
  They are 32 px rather than 64 because they are shown at 18: at 64 the
  downscale threw away the four-sample anti-aliasing, and eight gear teeth came
  out four pixels apart, which reads as a knobbly ring. A smooth sampler
  (`smooth_sampler`) replaces Bevy's default nearest filter, and a test checks
  all four fill a similar area and keep their corners clear, because four icons
  drawn from four different bits of maths is exactly the sort of thing that
  silently comes out as a blob.

### Menu typeface

The HUD is set in **Poppins**, in `assets/fonts/`. It is a geometric sans whose
circular letterforms sit closest to the GameCube's rounded UI type among the
free families that ship separate regular and bold weights — Quicksand is the
nearer match in style, but it only ships as a variable font, which Bevy would
render at a single weight. Both files are SIL Open Font License, so they are
committed beside their licence text rather than fetched, and
`scripts/package-windows.sh` copies them out with the sleeves. To use another
typeface, drop a TTF or OTF into `assets/fonts/` and point `FONT_REGULAR` /
`FONT_BOLD` at it.

Text is not the only thing that moves smoothly: a case eases towards wherever
the drag or the stick puts it (`SETTLE_RATE`, raised to `DRAG_SETTLE_RATE` while
the mouse button is held), so the turn glides instead of snapping onto every
input event.

### Scrolling

Arrow keys, A/D, the d-pad and the left stick each move one case per push, and
all four repeat if they are held: nothing for the first third of a second, so a
tap is exactly one case (`SCROLL_DELAY`), and then a rate that climbs from 7 to
26 steps a second over the next second (`SCROLL_START_RATE`, `SCROLL_MAX_RATE`,
`SCROLL_RAMP`). Two seconds of holding crosses a twelve-case library more than
twice over, which is the point of it — crossing it a case at a time is eleven
presses. The leftover fraction of a step is carried from frame to frame rather
than rounded off, so the ramp is smooth at any frame rate, and turning round
restarts the delay instead of spending the other direction's half-step.

The mouse wheel scrolls the library as well: one case per notch, up going back
through it, the way a wheel up behaves in every list anyone has used. It keeps
the fraction of a notch too, so a touchpad's smaller deltas add up rather than
being thrown away one at a time, and no single frame can cross more than three
cases however hard the wheel is spun (`WHEEL_MAX_STEPS`), with nothing left
banked up after a flick that hit that cap.

Both are pure functions of their own state (`held_scroll_steps`, `wheel_steps`),
so the ramp and the notch are tested without a keyboard or a wheel to hand —
including that a tap moves nothing at all through the repeat, because the arrow
key's own press is what moves that one case.

The debug overlay is the one exception to the typeface: it sets no `font` at
all, which selects the monospace FiraMono that Bevy compiles into the binary, so
its columns of numbers line up the way the padding in `format_debug_text`
assumes.

### Measuring the interface

`scripts/measure_hud.py` reports where an image's interface elements are: it
looks in the margins for pixels that are both bright *and* edged, then prints
each element's bounding box, its size, how many text lines it holds and its
colour — as fractions of the frame as well as in pixels.

Run it on `concept-art/1.png` and on a screenshot, and the fractions are
directly comparable whatever the two sizes, which is how this HUD was set: the
badge — the console's logo now, where it used to be its name in text — occupies
x 0.034-0.165, y 0.062-0.110 of the frame against the concept art's 0.04-0.16,
0.05-0.10, the title came down from 40 px to 28 px to match a title
block measured at 259x28 px of a 1280x720 frame, and the counter dropped to 6-9%
down the frame where the concept art puts it.

It is a blunt tool with one real limitation worth knowing before trusting a
number: the cases themselves reach into the margins and are both bright and
detailed, so on a screenshot it reports the coverflow along with the interface,
and on the concept art it also picks up the backdrop's own ribbons of light. Read
the numbers with that in mind and it still beats guessing.

### Measuring the row

`scripts/measure_coverflow.py` does the same for the 3D half of the frame: the
top of the tallest case, the floor line it stands on, how much of the frame's
width the row occupies, and how wide the selection is — again as fractions, so a
1672x941 concept art and a 1280x720 screenshot compare directly.

The floor line is found as the steepest drop in the middle column's brightness
after the case's peak, which is the boundary between the case and its dimmer
reflection; the row's extent comes from how much brighter each column's case band
is than the empty backdrop above it, which is far steadier than looking for
edges — the artwork is full of edges and the thin end of the row is not.

What it deliberately does not do is count the cases. Packed in a coverflow their
edges touch and their far ends sit within a few pixels of each other, so the
count comes from `visible_cases` — logged at startup and pinned by a test —
rather than from the pixels.

### Measuring the backdrop

`scripts/measure_backdrop.py` reads the light behind the cases: the strip across
the top of the frame, which is above the tops of the cases and so is backdrop and
nothing else bar the badge and the counter, and then the frame as a whole. It
prints each region's median luminance, its 90th percentile and its brightest 1%,
and the same three cuts of its **chroma** — how far a pixel's brightest channel
sits above its dimmest, which is what "vibrant" means as a number.

Two numbers are worth reading, and they pull against each other. The **frame's
median luminance** says how much light the backdrop puts behind the row: too little
and the cases float in an unlit room, too much and the backdrop stops reading as a
backdrop at all. The **chroma's 90th percentile** says how coloured that light is —
it is a ribbon's own colour rather than its peak, and unlike the luminance it does
not rise just because the ribbons were made brighter.

| | concept art | generated sky | the wave |
|---|---|---|---|
| top 18%, median | 45.5 | 37 | **57.3** |
| frame, median | 71.2 | 53 | **66.2** |
| frame, brightest 1% | 212.4 | 209 | **223.1** |
| top 18%, p90 chroma | 95.0 | — | **75.0** |
| frame, median chroma | 49.0 | — | **71.0** |
| frame, p90 chroma | 94.0 | — | **99.0** |

The strip across the top was the number the wave was first tuned on, held to the
concept's own sky at 45. That turned out to be the wrong number to hold. The
concept's sky occupies the strip at the top of *its* frame and nothing else, while
the wave's field is behind every dark pixel in the frame — so matching it there left
the frame as a whole at 58 against the concept's 71, and the backdrop read as night
next to the artwork drawn on it. The field and the glow are now tuned until the
frame's median lands near the concept's, which puts the top strip above the
concept's sky deliberately, 57.3 against 45.5. It is a backdrop and not a sky, and
it is worth more light than the patch of sky it resembles.

That leaves three dials. The deep blue **field** is what every dark corner of the
frame is made of, so it, and not any ribbon, is what decides how dark the dark parts
are. The **glow** is where the light across the lower half comes from — it covers
more of the frame than all the ribbons together — and it is spread widely enough to
reach the sides and the top rather than pooling on the floor. The third is how much
red and green each of those carries: squeezing those out is the one lever that
raises vibrancy without brightening, and it is what the chroma rows are there to
hold. When they were added the ribbons carried a good deal of both alongside their
blue, and the additive stack summed the off-colours until the backdrop read muted
beside the concept art's: a ribbon's own chroma measured 54 then and 75 now, and the
frame's median chroma went 51 to 71. That it passes the concept's own 49 is not a
mistake — the ribbons are the most saturated thing either frame has, and the
concept's is a photographic sky.

## Box art

The scans are **third-party copyrighted material**, used only as a test asset.
They **are committed**, deliberately: a clone has nothing to render without them,
and the web demo has nothing to serve. Replace them with your own scans, or a
properly licensed source, before distributing anything.

The platform logos in `assets/textures/platforms/` are the same kind of thing: they
are the consoles' own marks, committed so that the badge has something to draw, and
used only to say whose games are on the shelf. They are not covered by the project's
own licence — see the note in that folder — and a build that would rather not carry
them can drop the files and give the console no badge, which draws its name instead.
`scripts/prepare_badges.py` writes the badge-sized copies the app loads, from the
masters beside them.

```bash
./scripts/fetch_test_art.sh        # downloads and composes all twelve sleeves
```

It needs Pillow and numpy, once:

```bash
python3 -m venv .venv && .venv/bin/pip install Pillow numpy
```

The source is the set of Internet Archive "…-gc-hiresscans" items, whose scans
are of a **case flattened with its front, spine and back lying side by side** in
one image. That layout is recognisable without being told: a flattened case is
(135 + 14 + 135) mm across by 190 mm tall, so 1.50:1, and the scans measure
1.50–1.52. `scripts/prepare_test_art.py` cuts each one at those proportions and
writes, per game:

```
assets/textures/gamecube/<slug>/wrap.jpg   the sleeve laid flat: back | spine | front
assets/textures/gamecube/<slug>/wrap.uv    which part of it each face uses
```

Twelve 2400 x 1600 JPEGs come to about 28 MB, against roughly 180 MB for the
same scans as PNG. JPEG needs Bevy's `jpeg` feature, enabled in `Cargo.toml`.

**Which wide panel is the back** is decided by the barcode, since a barcode is
printed on a back cover and nowhere else. Bars read as rows with a strong
horizontal gradient *inside a 40%-wide window* but almost no vertical gradient,
because every row repeats the same bars. That finds a barcode on all twelve
scans, in the bottom fifth of the panel, which also shows the scans are stored
the right way up. On a scan too poor to show a barcode, the fallback is fine
detail: a back cover is dense with screenshots, bullets and legal text where a
front is one big illustration. Every run prints which panel won and how:

```
sonic-adventure-dx  6505x4293  1.515 (1.4% out)  2424x1600  back is left  by barcode
                    barcode  17/2   at 0.95
```

If a game still comes out with its back on the front, add its slug to `FLIP` at
the top of `prepare_test_art.py` and re-run — nothing is re-downloaded, and the
`wrap.uv` sidecar can also be nudged by hand, since it is read at runtime.

The library in `GAMES` follows the artwork rather than the other way round: these
are the twelve American releases whose flattened-case scans are actually
available. To use different games, add scans plus slugs there; the folder name
is the link between the two.

The GameCube's are not the only ones. `scripts/fetch_test_art.sh` takes a console
name — `gamecube` or `ps2` — and fetches that console's items from the same
uploader's sets, which store a case the same way: flattened, front, spine and back
side by side in one `…Box.jpg`. Twelve PlayStation 2 sleeves are committed under
`assets/textures/ps2/`, and the split needed no new code at all, because a
PlayStation 2 case is a DVD case and those scans come out at the same 1.5:1 with
the same panel widths the GameCube's do. Each console carries its own case
measurements in `library.rs`, so a console whose case is a different shape is a
number there rather than a new mesh — though a case that differs in *shape*, rather
than in size, wants the mesh built from those numbers.

Before distributing anything, replace this with your own scans or a properly
licensed source, and review the provider terms (see `TODO.md`, Phase 4).

## Controls

| Key | Action |
| --- | --- |
| `→` / `D` | Scroll right (next game). Held down it starts repeating after a third of a second and speeds up from there |
| `←` / `A` | Scroll left (previous game), the same way |
| Mouse wheel | Scroll through the library, one game per notch. Up goes back through it |
| Left mouse + drag | Turn the selected case: sideways to swing its spine and back into view, up and down to tilt it. Dragging up leans the case **forward** — the top towards the viewer — which is deliberately the other way up from the stick. The turn is kept until another case is selected, and is clamped to half a turn each way |
| Right stick | Turn the selected case, to the same limits as the drag. Turning and tilting run at the **same rate**, and pushing up leans the case back |
| D-pad left/right | Scroll (one step per press, repeating while held) — or move between the actions while the row has the focus |
| `Tab` / `Shift+Tab` | Move between the actions, and give the row the focus |
| `Enter` | Press the focused action (a flash: nothing is wired up yet) |
| `Space` / `I` / `S` / `F` | Play, Details, Settings, Add to Favorites: each action's own hotkey, whatever has the focus |
| Left click on a case | Bring that game forward: the row shifts it into the middle **first**, and the details open once it has arrived there, the case taking the left half of the frame with the game's own screen beside it. It then drifts on its own: a slight lean up and down and a slighter turn left and right, on two slow rates that do not line up with one another, until the hand turns it again |
| `Space` / `Enter` / pad bottom button | The same for the case already in the middle — the button a PlayStation player reads as X. It waits for the row to have that case in the middle, exactly as a click does, so the move forward always starts from where the case is standing |
| `Space` / `Enter` / pad bottom button, details open | Play. The button flashes and the log says what would have started: nothing is wired to an emulator yet |
| `Esc` / right click / pad right button | Shut the details, unwinding the same animation |
| Pad face buttons | The row's three, in the order the prompts draw them: left (X / square) Details, top (Y / triangle) Settings, right (B / circle) Add to Favorites. The bottom one belongs to the detail view |
| Left stick | Scroll (one step per push past the deadzone, then repeating and speeding up while it is held) |
| D-pad down / up | Take the focus into the action row / hand it back to the library |
| `Q` / `E` | Back / forward through the consoles, wrapping at either end. The prompts either side of the platform badge name the two for whichever device is in your hands, and **a click on one of them does the same thing**; both vanish while a game is brought forward, because nothing switches consoles then. The row rises and fades as its floor reflections fade out, there is a short pause with nothing on screen — where the library is swapped — and then the next console's row comes down and its reflections fade in. Each console keeps its place, so switching away and back returns to the game you were on |
| L1 / R1 | The same two on a pad: Bevy's `GamepadButton::LeftTrigger` and `RightTrigger`, which each family draws its own shoulder button for — `LB`, `L1`, `L` |
| `F11` | Toggle borderless fullscreen |
| `F3` | Toggle the debug overlay (hidden to begin with) |
| `F4` | Toggle the overlay for the **brought-forward case** — where it stands and how big it is. Opening it brings the case forward if it was not already |
| `F5` | Toggle the **outline** popup: the stroke round the selected case |
| `F6` | Toggle the **layout** popup: the arc's step and radius, and the size of a case |
| `--capture [secs]` | CLI flag: save a frame to `shot.png` (next to the exe) and print the frame count and the worst frame time every five seconds |
| `--popup <name>` | CLI flag: open a tuning popup at startup — `detail`, `outline` or `layout` — so a capture can show one |
| `--console <slug>` | CLI flag: open on another console — `gamecube`, `ps2` — so a capture can show one, which there is otherwise no way to reach without pressing `Q` |
| `--assets <dir>` | CLI flag: use a different assets root |
| `--help` | CLI flag: print usage |

The app opens on the **first game** in the library. Opening in the middle is the
shape the row is designed to look like — cases either side of the selection, the
way the concept art shows them — but the row takes that shape as soon as it is
scrolled at all, and a list that opens somewhere in its middle is one you have to
read to find the start of. `Selection`'s `Default` is where that is set, and
switching consoles returns each one to where it was left.

## Debug overlay & vsync

The overlay sits in the top-right corner and shows live values:

| Line | Meaning |
| --- | --- |
| `FPS` | Smoothed frames per second |
| `Frame time` | Smoothed milliseconds per frame |
| `Worst` | The worst frame time since the app started (the first frame, which carries the startup, is left out) — the number that says whether an animation is even. A smoothed frame rate hides a single slow frame, and one slow frame in fifty is exactly what makes an animation look skippy |
| `Entities` | Live ECS entity count (catches entity leaks) |
| `Present` | The window's `PresentMode` — `Fifo` means vsync is on |
| `Window` | Physical framebuffer size |

Vsync is on: the window is created with `PresentMode::Fifo`, which hard-caps
presentation to the display refresh rate. An FPS reading that settles at ~60
(or 144, …) is therefore the cap working, not a performance ceiling. Switch to
`PresentMode::AutoNoVsync` in `main.rs` for uncapped frames while profiling.

## Tuning popups

Three panels of live knobs, each opened by its own function key and closed by pressing
that key again or by `Esc`. Up/down walk the rows; left/right (or `-`/`=`) move the number
on the row they are on, and the `-`, `+` and **Copy** buttons do the same with the pointer.

| Key | Popup | What it moves |
| --- | --- | --- |
| `F4` | `DETAIL CASE` | The brought-forward case: its centre across the frame, how far above the floor line it stands, how far forward it is, how much of the frame's height it fills, an extra size multiplier, its turn, and the margin it keeps from the frame's left edge |
| `F5` | `OUTLINE` | The stroke round the selected case: its thickness, the accent's gain, the fade of each layer, and the two stroke widths that are baked in at startup |
| `F6` | `LAYOUT` | The row: the size of a case, the step between cases, the arc's radius, and how far the selection comes forward |

The `DETAIL CASE` panel sits on the right, below the counter, because the case fills the
left half of the frame: a panel across its middle would be a panel across the thing the
knobs are being used to look at. The other two sit at the top left, where the eye already
reads the interface.

While a popup is open it owns the arrow keys and the pointer: the arrows walk its rows
rather than scrolling the library (`A`/`D`, the wheel and a pad still scroll), and a click
on a button is a click on the button rather than on the case behind it. `F4` is the one
that also brings the artwork forward as it opens — there is nothing to tune while the view
is shut. Closing a popup leaves the numbers where they were, so the pose can be looked at
with the panel out of the way and then carried on being tuned.

**Copy** puts the numbers on the clipboard as the constants they came from, written as
Rust so they can be pasted straight back:

```rust
pub(crate) const CASE_SCALE: f32 = 0.63;
…
pub(crate) const DETAIL_CENTRE: f32 = 0.25;
pub(crate) const DETAIL_LIFT: f32 = 0.00;
pub(crate) const DETAIL_DISTANCE: f32 = 1.30;
pub(crate) const DETAIL_HEIGHT: f32 = 0.76;
pub(crate) const DETAIL_SCALE: f32 = 0.88;
pub(crate) const DETAIL_YAW: f32 = 0.200;
pub(crate) const DETAIL_EDGE: f32 = 0.03;
```

Windows ships `clip.exe`, so the clipboard needs no crate; anywhere else — or if that
fails — the config is written to `coverflow-config.txt` beside the executable, and the log
carries it either way. Arriving at a pose worth keeping means: tune with `F4`, copy, paste
the `DETAIL_*` lines over the ones in `theme.rs`, and the app is then built with those
numbers — `detail_pose` and `detail_pose_in` are the same function at the shipped values
and at the popup's, so nothing about the arrangement changes on the way in.

## Web demo

The same app built for the browser, published to GitHub Pages:

**https://abgier-avraha.github.io/rust-coverflow/**

`scripts/build-wasm.sh` does the whole job — the wasm build, the JavaScript that starts it, and the
artwork — into `web/dist/`, which is a folder that can be served as it stands:

```bash
rustup target add wasm32-unknown-unknown            # one-time
scripts/build-wasm.sh
python3 -m http.server --directory web/dist 8080    # then http://localhost:8080/
```

`.github/workflows/pages.yml` runs that script on every push to `main` and publishes what it makes,
so the URL above is whatever `main` is. The one-time setup is **Settings → Pages → Build and
deployment → Source: GitHub Actions**.

Four things about the web build are worth knowing, because none of them are obvious:

* **`getrandom` has to be told about the browser**, and asks for it in two places: the `wasm_js`
  feature in `Cargo.toml` and a matching `--cfg` in `.cargo/config.toml`. Nothing in the app uses it
  directly — it is in the graph under `ahash` and `uuid` — but the web build will not compile until
  both are there.
* **The command line is left out.** A browser has no arguments to give a wasm module and nowhere to
  write a `shot.png`, so `Args`' parser, its usage text and the asset-root hunt are all
  `#[cfg(not(target_arch = "wasm32"))]` and the web app starts from `Args::default()`.
* **The assets are fetched from beside the page.** Bevy's wasm reader joins `assets/…` onto the
  page's own URL rather than onto an origin, which is what lets the demo work from a project
  subpath like `/rust-coverflow/` — and why the assets sit next to `index.html` in the output.
* **Do not strip the wasm in `cargo`.** Stripping everything takes the `target_features` custom
  section with it, and `wasm-bindgen` reads that to decide which wasm features to enable; it warns,
  and then cannot be sure the module will instantiate. `strip = "debuginfo"` keeps it, and
  `wasm-opt` — when it is on the PATH — is what takes the symbols off afterwards, which is the step
  `wasm-bindgen` says to use instead. That sequence is 74 MB → 45 MB → smaller again.

It is a heavy first load: about 45 MB of artwork and a wasm of the same order, because the whole
library ships with it. The artwork is the easier half of that if it ever matters.

And one thing the web build does not have: the sleeve panel boundaries come from `wrap.uv` sidecars
that the app reads with `std::fs`, which a browser has no equivalent of. There it falls back to the
even split in `WrapUv::FALLBACK`, so a spine may be a percent or two off what the desktop draws.

## Test / lint

Tests run natively on Linux, because a Windows `.exe` cannot serve as a test
harness from WSL:

```bash
cargo test-host   # 77 tests: geometry, coverflow layout and how much of it fits,
                  #            how much of it the camera can see, the action row's
                  #            four states and its focus order, the scrim, the
                  #            icons, drag and stick maths, frame-rate
                  #            independence, asset lookup, the wave's shader, which
                  #            family a pad is, that all twenty prompts exist, and
                  #            the brought-forward pose's own knobs
cargo lint        # clippy against the Windows target: clean of everything but the
                  # systems with more than seven parameters, which Bevy's own
                  # systems run into as soon as they need the window, the camera
                  # and the input at once
cargo fmt
```

## Layout of the code

The modules this describes:

`src/main.rs` — the app:

- `setup` builds the case meshes — one sleeve mesh per game, because each
  game's panel boundaries are baked into its UVs — plus one material set per
  case, lighting, a floor to catch shadows, the camera, the HUD and the debug
  overlay.
- `scroll_input` moves the `Selection` resource, using the pure `stepped_index`
  helper (clamped, unit-tested).
- `rotate_selected_case` turns the selected case from cursor movement while the
  left button is held, folding it into the `CoverRotation` resource. `drag_by`
  and `rotation` are pure and unit-tested, clamps included.
- `gamepad_input` reads the first connected pad: the d-pad and left stick scroll
  the library, the right stick turns the selected case. Its deadzone and
  rescaling live in the pure `stick_axis` / `stick_direction`.
- `layout_cases` smooths each case towards its target transform, supplied by the
  pure `case_layout` helper (unit-tested), adding the hand-turned rotation on top
  for the selected case. The easing goes through the pure `smoothing_factor`,
  which is frame-rate independent by construction.
- `update_hud` shows the current title and index.
- `toggle_debug_overlay` / `update_debug_overlay` drive the F3 overlay, formatting
  its text through the pure, unit-tested `format_debug_text`.
- `load_art` loads a texture with anisotropic filtering and mipmaps;
  `sleeve_asset` / `sleeve_uv_path` are the single place that knows a game's slug
  becomes a folder name.

`src/backdrop.rs` — the wave's material: `WAVE_SHADER`, the path Bevy resolves at
runtime, and the culling it has to turn off because the camera sits inside the
sphere. Everything about how it looks is in the shader itself.

`src/prompts.rs` — which device the row's hotkey prompts are drawn for, and where
each prompt lives in `assets/textures/input`. `classify_pad` reads a pad's family
out of its vendor ID and name, `prompt_path` is the whole of the icon set's
layout, and both are pure and tested; `track_input_device` follows whatever was
last touched, and `update_prompts`, `update_play_prompt` and
`update_platform_prompts` repaint the three sets of prompts when it changes — one
system each, because two queries over the same node in one system need filters
that make the whole thing unreadable.

`src/gamecube.rs` — the procedural case geometry (see above), plus `CaseMeshes`,
which builds the shell mesh once and one sleeve mesh per game.

Tunable knobs: the constants at the top of both files — `GAMES`, `ARC_STEP`,
`ARC_RADIUS`, `ARC_MAX_ANGLE`, `ARC_RECEDE`, `SCALE_FALLOFF`, the `DRAG_*`
sensitivities, `SETTLE_RATE` / `DRAG_SETTLE_RATE` and the `STICK_*` values in
`main.rs`, plus the `DepthOfField` on the camera; `CASE_W/H/D`, `CORNER_R`,
`EDGE_BEVEL`, `ART_INSET` and the panel grid resolution in `gamecube.rs`; and, for
the backdrop, the seven ribbons' speed, frequency, height, width and colour at the
bottom of `wave_backdrop.wgsl`.

## Toolchain

The toolchain is pinned to `1.100.0` in `rust-toolchain.toml` (project-scoped;
it does not change your global default). System `stable` on this machine was
1.84.1, which predates edition 2024 and therefore cannot build current crates
from crates.io.

Dependencies are resolved with Cargo's MSRV-aware resolver (`resolver = "3"`).

## Platform prerequisites

**Windows (the target platform):** Windows 10/11 x64 with DX12 or Vulkan
drivers. A normal gaming PC needs nothing extra — the exe is self-contained.

**Native Linux runs (not the main workflow):** a windowing backend and GPU
driver are required, which is why the Linux-only attempts were fiddly:

- **X11**: `libxkbcommon-x11-0` must be installed, otherwise winit panics at
  startup (`Library libxkbcommon-x11.so could not be loaded`).
- **Wayland**: works without that package; the `wayland` feature is enabled.
- **GPU**: install a Vulkan driver (`mesa-vulkan-drivers`). The GL fallback is
  flaky on software Mesa (`llvmpipe`), and SwiftShader has no present support.

## Roadmap

See [`TODO.md`](TODO.md).
