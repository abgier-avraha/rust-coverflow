# TODO — Cross-Platform 3D Emulation Launcher

> Working title: **rust-coverflow**
> Vision: a cross-platform emulation launcher with a realistic, fully-3D game
> library and a premium physical-collection coverflow interface.
> Leading tech candidate: **Bevy (Rust)** — prototype first, commit later.

This is the master task list. Work top-to-bottom; Phase 0 gates everything.
Keep renderer, emulator integration, metadata and persistence **separate** so
none of them can lock the others in.

---

## Working agreement (decided)

- **Target platform: Windows.** Every build produces a
  `x86_64-pc-windows-gnu` binary. That triple is the default target in
  `.cargo/config.toml`, and `cargo run` launches the exe on the Windows host via
  WSL binfmt interop. Testing happens on Windows, not inside WSL.
- **Vsync on.** The window is created with `PresentMode::Fifo`.
- **Keep debugging visible.** The F3 overlay shows FPS, frame time, entity count
  and the active present mode — extend it rather than adding ad-hoc logging.
- **Tests run on the host.** `cargo test-host` executes the pure logic tests on
  Linux, since a Windows test binary cannot run as a harness from WSL.
- **Ship a packaged folder, never a bare exe.** The executable looks for
  `assets/` next to itself, so `scripts/package-windows.sh` assembles the exe,
  its artwork and a readme into one folder, and copies it to a native Windows
  path rather than leaving it on the slow `\\wsl.localhost\...` share.

---

## How to use this list

- `- [ ]` todo · `- [x]` done · `- [~]` in progress · `- [!]` blocked
- `(B)` = blocker for the phases that follow it
- `(S/M/L/XL)` = rough effort (hours / day / days / week+)
- `(decision)` = only resolvable by a product/tech call, not by coding
- Each phase ends with an **Exit criteria** line — do not advance until met.

---

## Demo path — ahead of the phases below

These are ahead of the queue because they are what turns the prototype into
something that can be shown to somebody. None of them is a decision waiting on a
product call; each is known work on code that already exists. The phases below
keep their order — this is the thing that makes them worth doing.

- [x] **(L)** A moving background, like the PS5/PSP XMB wave.
      Done as a custom material — `src/backdrop.rs` and
      `assets/shaders/wave_backdrop.wgsl` — on the sphere that was already there:
      seven sine ribbons, lit on one side of themselves and fading away on the
      other, painted in *screen* space so the sheet of light is flat behind the
      interface and does not slide sideways as the row moves. They are summed over
      a deep blue field and one broad atmospheric glow, and it is those two, not
      any ribbon, that set how dark the frame's corners are.
      Measured with `scripts/measure_backdrop.py`, which reports the median
      luminance, the 90th percentile and the brightest 1% of the top strip and of
      the frame as a whole, and the same three cuts of their chroma. The frame's
      median is 66 against the concept art's 71 and the generated sky's 53, and the
      bright 1% is 223 against 212. The top strip reads 57 where the concept's sky
      reads 45, deliberately: that strip was the number the wave was first tuned
      to, and holding it there is what left the frame dark, because the concept's
      sky covers the top of *its* frame and nothing else while this field is behind
      every dark pixel in ours. Chroma was the other half of it — a ribbon's own
      chroma 54 -> 75 against the concept's 95, by taking the red and green out of
      hues that were carrying a good deal of both and summing into a wash.
      Left for later: the palette should follow the console's accent, which needs
      more than one console to follow (see the demo path above).
- [x] **(M)** Switch consoles with Q/E and L1/R1, with a transition between them.
      Done. `library.rs` has a `Console` — a slug, a name, the sleeve folder, the
      badge art, the case's measurements and the library itself — with the GameCube
      and the PlayStation 2 in `CONSOLES`, and `CurrentConsole` is the resource the
      whole app reads through: how many cases there are, where the sleeves live,
      what the case is shaped like. Q/E and L1/R1 (`GamepadButton::LeftTrigger` and
      `RightTrigger`) step through them, wrapping at both ends, and each console
      keeps its own selection: `RememberedSelection` writes the index on the way out
      and reads it back on the way in, so a console returns to the game you were on,
      clamped to the library it actually has. A console being shown for the first
      time starts on the first game in its list.
      The **selection moves at the swap, not at the keypress**. `switch_input` changes
      only which console is current; `switch_console` records the index against the
      console being left and restores the next one's index when it builds the row, at
      the hold. The row on screen is laid out *around* the selection, so moving it
      earlier slid the outgoing row sideways to the new console's offsets as it left —
      the visible left-and-right shifting during a switch between consoles whose
      selections differed. The lift could not hide that, since both happen in the same
      hundred milliseconds.
      The transition has three parts: the row on screen travels `CONSOLE_SWITCH_LIFT`
      straight up and out of the frame, then it holds for `CONSOLE_SWITCH_HOLD` with
      nothing on screen — which is where the library is swapped — and then the new row
      comes down that same distance, with the HUD's card held hidden through the first
      two. Each of the two moves takes `CONSOLE_SWITCH_SECONDS`, which is close to
      0.3 s: nearly three times slower than the first cut, and as slow as it can be
      while the row still clears the frame in time.
      `CONSOLE_SWITCH_LIFT` is not a round number on purpose: the row has to *clear*
      the frame, or the swap shows as the cases jumping sideways, since the two
      consoles' selections sit at different places in their arcs. Measured, a case
      covers 0.383 of the frame height at 1.9 m, so the frame is 4.96 m tall at the
      row's depth and its foot is 2.91 m below the top edge — the lift is that plus a
      margin.
      **The cases themselves do not fade, deliberately, for now.** A fade needs
      alpha, and the case materials are opaque for a reason: blending a closed box
      draws its far faces through its near ones. Alpha-to-coverage was tried — the
      one mode that keeps the depth write — and it replaced the *selected* case's
      artwork with a white slab, which is Bevy's placeholder for a texture it has
      not got: A2C breaks a textured `StandardMaterial` here. So the fade covers what
      can take it (the reflections, which already blend, and the outline's layers)
      and the cases leave by moving. The next attempt wants a material of our own
      rather than `StandardMaterial`: one that samples the sleeve and blends in a
      pass of its own, so the box keeps its depth and the artwork keeps its alpha.
      **And nothing is loaded during a switch.** `setup` asks for every console's
      sleeves and badges up front, holding the handles in `Preloaded` to keep them
      alive; without that a switch decoded and uploaded thirteen megabytes of scans
      mid-transition, which is what the stutter was. The row is *rebuilt* rather than
      than pre-built and toggled, which was the plan at first and turned out to be
      the expensive way round: building it once per console at startup needs a
      console id on every case and a filter in each of the six systems that pick a
      case out by index, and rebuilding needs neither — only `setup` and
      `switch_console` know which console is on screen. It costs a few milliseconds
      and a handful of orphaned assets per switch.
      **One thing to fix**: on the test machine a console switch fires about six
      seconds after startup with nobody near the keyboard, and the log that records
      it shows why — `gilrs` logs "No mapping found for UUID
      00000000-0000-0000-0000-000000000000" and falls back to a default mapping,
      under which that pad's triggers read as pressed. A switch per pad
      initialising is harmless but wrong, and the guard wants to be either a short
      settle after a pad is seen or a check that the pad is one we recognise.
      This is the first thing that needs a *console* above the game list: a
      `Console` resource with a name, an accent, a logo and a library of its own,
      with `GAMES`, `CASE_COUNT` and `SLEEVE_DIR` read through it rather than
      being one flat array of GameCube titles.
      The transition is the point of the item. The current row drops out of the
      frame and fades, the next one rises into it and fades in, and the badge,
      title and artwork travel with it — one direction for both, so it reads as a
      shelf being swapped rather than two rows crossing. `HudFade` already eases
      the card; this is the same idea applied to the whole row, which is why the
      cases' positions want to come from a single `row_offset` the transition can
      add to.
      Note that L1 and R1 are `GamepadButton::LeftTrigger` and `RightTrigger` in
      Bevy: the d-pad, the left stick and the south button are already spoken for.
      Approach settled while looking at the code: spawn *both* consoles' rows at
      startup and switch by visibility, rather than despawning and rebuilding. The
      meshes, materials and reflections are all built from the console's own data
      anyway, so the row for a console can be built once and hidden; switching then
      moves the incoming row down into place and the outgoing one out of frame,
      which is the transition, and it costs no asset churn per switch. What that
      needs is a console id on each case, because six systems currently pick a case
      out by index alone and each of them would otherwise match the other console's
      row too: `update_hud`, `track_case_outline`, `rotate_selected_case`,
      `layout_cases`, the hover/press test and the reflection pair.
- [x] **(S)** Platform logos, in place of the platform name.
      Done as the logo *instead of* the name: `assets/textures/platforms/gc.png` is
      the console's whole lockup — the cube mark, `NINTENDO` and `GAMECUBE` already
      set together the way the branding has them — so the badge draws one image
      rather than a logo beside a typed name. It sits at `HUD_TEXT_INSET`, which is
      what used to put the badge's two text lines on the counter's line, and it is
      sized by `BADGE_LOGO_WIDTH`/`BADGE_LOGO_HEIGHT`: measured on a frame, the
      badge occupies x 0.034-0.165, y 0.062-0.110 against the concept art's
      0.04-0.16, 0.05-0.10. The wordmark's own lines come out at 12 and 13 px of cap
      height where the text they replace was 12 and 25 px, because the mark stands
      the full height of the badge — that is the lockup's own proportion, not a
      choice. A test holds the box to the file's aspect ratio, read out of the PNG
      header, so the logo cannot be drawn stretched.
      The file is named for the console, so the second console's logo is a file and
      a line rather than a rewrite of the badge — see the console item above.
      **Found while doing this, and not yet dealt with**: Bevy 0.15 loads an image at
      a single mip level, so the mipmaps and anisotropic filtering `load_art` asks
      for do nothing and a texture drawn smaller than it ships is resampled from full
      resolution every frame. That is what made the badges look stepped; they now
      load working copies at twice their box (`scripts/prepare_badges.py`), and a
      test holds every badge to that range. The **sleeves are the same case**: 1600 px
      tall, drawn at a few hundred, so they alias the same way — softened and hidden
      by the depth of field and by the reflections being transparent, but not fixed.
      The fix is either to write `wrap.jpg` smaller (`TARGET_HEIGHT` in
      `prepare_test_art.py`) or to build mip chains by hand.
- [x] **(M)** Clicking a case: shift it central, or flip the selection round.
      A click on a case that is *not* the selection shifts it to the middle — the
      same outcome as scrolling to it, and it should use the same easing so the
      row does not lurch. A click on the case that *is* the selection turns it a
      full 360 degrees, smoothly, horizontally, and brings it forward to take the
      left half of the frame, stopping at the frame's edge rather than crossing
      it, leaving the right half for the game's details.
      The flip is a second animation on top of `CoverRotation` rather than more
      drag: it has a duration, it is uninterruptible, and it ends where it
      started, so it cannot simply be folded into the hand-turned yaw.
      `concept-art/3.png` is the reference for how the brought-forward case and
      whatever sits to its right are arranged. What the right half holds is not
      settled yet — read it off the concept art.
      Done as `src/detail.rs`, with the concept art followed for the right half: the
      title, the meta line under it, the description and a Play button, in a pane of
      glass from 49% of the frame's width to 95%. The case turns once as it comes
      forward — it has to be a whole number of turns, since half of one would leave it
      showing its back — and stands on the floor line the row's cases stand on, so its
      reflection still meets its own foot. It is clamped by width as well as height, so
      at any aspect ratio it neither crosses the middle of the frame nor reaches its
      left edge. A click on any case does both halves at once: the row shifts it to the
      middle and the details open, from the row's own target pose (`RowPose`) rather
      than from the eased transform, which turned out to be carrying the previous
      frame's turn and made the case look as though it spun more than once.
      Everything else fades — the other cases and their reflections, the title card,
      the counter, the action row and its trim — leaving the badge, the backdrop and
      the selected case's glow. Space opens a game and then plays it, which is why the
      row's Play carries Space rather than P: one key, one meaning, on both screens.
      The flip is its own animation rather than more `CoverRotation`, as the note above
      intended, and the hand-turned yaw is kept and comes back on the way out.

- [x] **(M)** The brought-forward case turns by hand, like the one in the row.
      A drag, or the right stick, turns it where it stands — the same `CoverRotation`
      and the same limits as the row's — and its floor reflection turns with it. The
      turn is kept when the view shuts.
      Done as `rotate_selected_case`, which no longer stands down for the detail view,
      and `layout_detail_case`, whose pose is built on top of `CoverRotation`. The turn
      is the row's own, so it is the same one the case wore when it was picked up, and
      it comes back with it.
- [x] **(M)** Step through the library from the detail view.
      Left/right and A/D, the wheel, the d-pad and the stick move to the next game
      without shutting the view, and the change is a swipe rather than a cut: the game
      coming in slides in from the side it is coming from and fades up while the one
      going out slides the other way and fades out, both moving at once. The panel's
      words change with them.
      Done as `DetailSlide` and `track_detail_slide`. The game leaving is kept in the
      resource rather than inferred, because the moment the row steps it is no longer
      the selection: it exists only as an animation. A second step while a swipe is
      running replaces it rather than queueing — the game that was arriving becomes the
      one leaving — which is what makes walking quickly through the library continuous.
- [x] **(S)** Make `cargo lint` say what the README says it says.
      The README has claimed clippy is "clean of everything but the systems with more than
      seven parameters" since before that was true: it also carried four long-standing nits —
      a doc comment with nothing to document, a `Default` written out by hand where it could be
      derived, a loop that counted to a length it then indexed, and a `chunks_exact` where
      `as_chunks` says the same in one call. Fixed rather than re-described, so that the next
      warning to appear is one somebody has just written rather than one of these. The seven
      left are all `too_many_arguments` on Bevy systems, which is what the README claims.
- [x] **(M)** A web demo, on GitHub Pages.
      `https://abgier-avraha.github.io/rust-coverflow/`, built by `scripts/build-wasm.sh` and
      published by `.github/workflows/pages.yml` on every push to `main`. The demo is built in the
      workflow rather than committed: it is the app, 45 MB of artwork and a wasm of the same order,
      and none of that belongs in git's history. The one-time setup is a repository setting:
      Pages -> Build and deployment -> Source: GitHub Actions.
      What it took, none of it guessable: the `wasm32-unknown-unknown` target; a `wasm-bindgen` CLI
      whose version matches the one the build resolves, read out of `Cargo.lock` and checked rather
      than assumed; `getrandom` told about the browser in a feature *and* a `--cfg`, as its own error
      insists; the command line gated out of the web build, since a browser has no arguments and no
      `shot.png` to write; the `webgl2` feature, without which a browser that has no WebGPU draws
      nothing; and the trap that stripping the wasm in cargo removes the `target_features` section
      wasm-bindgen reads to decide which wasm features to enable, so the strip is `debuginfo` and
      `wasm-opt` takes the symbols off afterwards — 74 MB, 45 MB, smaller again.
- [x] **(S)** The boxarts flashed white while switching games in the enlarged view.
      The glow round the selection follows the selection, so during a swipe it is on the *arriving*
      case — and an outline layer's light is its emissive, which material alpha does not scale (the
      same thing `fade_row` carries a note about). So the glow arrived at full brightness around a
      case that was still transparent, which reads as a white box with the artwork fading in over
      it: the model opaque, the texture fading in on it, exactly as it was reported. `fade_detail`
      now scales the layers' emissive by the same number the arriving case's own materials fade on.
- [x] **(S)** The glow round an outlined game was banded rather than smooth.
      `OUTLINE_METRES` is a world width, so the stroke is two and a half pixels across at the row's
      distance and eleven where the details put a case: four layers over eleven pixels is a ring
      every two and a half of them, which is what the banding was. The layers are now worked out by
      `outline_layers` from the *total* the stack should show — equal steps from
      `OUTLINE_INNER_ALPHA` at the case down to a twelfth of it at the stroke's edge — with each
      layer carrying the alpha that takes the total there from what the layers inside it already put
      down. Twelve layers, a step of seven per cent of the accent rather than twenty. Measured
      across the glow in a capture of the enlarged view, the ramp climbs from the backdrop to the
      case's silhouette over fifteen pixels in steps of two to nine: a gradient.
- [x] **(S)** The move forward should start fast and slow into place.
      It was a smoothstep — slow off the mark, quick through the middle, slow again — which is the
      shape of something being *placed* rather than picked up. `detail::ease` is now an ease-out,
      `1 - (1 - t)²`: a quarter of the way through the time, nearly half the ground is covered, and
      the last tenth of the time covers about one per cent of it.
      Turned the other way up while the view is shutting, because the same curve read backwards is
      an ease-*in*: `DetailView::along` is the one number every part of the opening reads now — the
      case's position and size, the slerp, and every fade — so the row leaves quickly and comes
      back quickly, and the case settles at either end rather than snapping. The test that pinned
      the old shape ("the move should start slowly") is replaced by one asserting the opposite, for
      both directions.
- [x] **(S)** The move forward was not smooth: the case seemed to hang, and then rush.
      Two causes, both in the code. The move was a straight line through the world between two
      poses 4.8 m and 1.3 m from the camera, and the case is a good deal larger on screen at one
      end than the other: interpolating position and scale linearly leaves almost no visible
      change in the first third of the move and more than twice as much of it in the second half.
      Position and size are now interpolated in what the camera sees — the share of the frame the
      case covers, and where its middle sits on it, both over its distance — which leaves both
      ends exactly where they were and makes the growth even. `blend_detail_pose` is pure, and its
      test measures the two halves *and* separately asserts that a world-space line would still
      show the problem it fixes.
      The other cause was at the start: the blend begins from `RowPose`, the row's *target*, so a
      key pressed while the row was still sliding began the move from a pose the case had not
      reached — a one-frame jump. The keys now go through the same arrival wait the clicks do, so
      every way in starts from where the case is standing.
      Not addressed, and not fixable from here: the frame pacing (the ~1 Hz 33 ms frames in my
      runs look like capture-mode log writes over the WSL pipe, which says nothing about a normal
      run) and the first-open glyph atlas work, which would need a profile on the machine that
      stutters.
- [x] **(S)** A click on a boxart shifts the row to it first, and enlarges it after.
      The case used to be pulled forward from wherever it was standing, which read as the
      click dragging it out of the row rather than as the row handing it over. Now the click
      moves the selection and leaves the view waiting: `DetailView::pending` holds the case,
      and `open_pending_detail` — after `layout_cases`, so it measures this frame — opens the
      view once the case is within `DETAIL_ARRIVE_METRES` of the place the row is aiming for.
      A fiftieth of a metre is a few pixels at the row's distance, and at `SETTLE_RATE` a case
      three along takes about half a second to get there. A console switch drops the pending
      click rather than opening the same index on the console arriving, and the keys still
      open what is selected where it stands, which is the difference between the two gestures:
      a key is the middle case's own, a click can be on any case at all.
- [x] **(S)** No flip on the way forward, and a slight idle sway instead.
      The whole-turn flourish is gone: the case travels forward, turns to its pose and stops.
      What it does instead, while it is forward and the hand is off it, is drift — a lean up
      and down of `IDLE_PITCH` (two and a half degrees) and a turn left and right of
      `IDLE_YAW` (half that), at two rates near the golden ratio of one another so the pair
      does not come round again on any beat the eye can find. The phase is *held* while the
      case is being turned rather than reset, so a drag in the middle of a sway carries on
      from where it stopped instead of jumping.
      Sized by what it looks like rather than by the angle: at a metre and a third, a rotation
      of a degree moves the case's top edge by about a pixel, so the first amplitudes tried
      were invisible even to a measurement. From two captures at the sway's opposite extremes
      the top edge now leans 14 px and 19 px — five pixels of movement, which is what "very
      slightly" looks like on something that close.
- [x] **(S)** The prompts should not move when the console changes, and a click on one
      should switch.
      The vertical half of the same lesson: the box the badge is centred in is one *size*
      rather than one width, because the two logos are 168x37 and 167x31 and the prompts are
      centred in a row as tall as the taller of the box and themselves — so a box that fitted
      each logo stepped them one pixel sideways and six up and down. Measured from two
      1280x720 captures, GameCube and PS2, they now sit at identical pixels: Q at x 49..70,
      y 52..73, and E at x 273..294, in both.
      Both prompts are buttons, and a click on one does what the key it draws does:
      `PlatformStep::step` is the one sign that the key, the pad's button and the click all
      read. A click on a prompt is claimed by the prompt rather than falling through to the
      scene, through the same `PointerOn` the row's items already use. `--console <slug>` came
      with this, to reach the other console for those captures: nothing else can press Q.
- [x] **(S)** The console switch's hotkeys, either side of the platform badge.
      `Q` and `E`, and the shoulder buttons on a pad, drawn as prompts from the same set the
      action row uses: one either side of the logo, gone while a game is brought forward,
      because nothing switches consoles then and a prompt for something that does nothing is
      worse than no prompt. The badge is centred in a box of one width so the prompts do not
      move when the console changes — the two logos are 168x37 and 167x31, and each keeps its
      own shape inside it — and the box is as wide as the widest badge, worked out from the
      badges rather than written down. Done as `PlatformStep`, `platform_prompt_path` and
      `PlatformPrompt` in `prompts`, with `spawn_badge` laying the three out and `switch_input`
      reading its keys from the same table the prompts draw from, so the key a prompt names
      and the key that answers it cannot drift apart.
- [x] **(S)** The brought-forward case is taller than the frame at 16:9.
      A capture with the F4 overlay (`--popup detail --capture 5`) shows the sleeve's top
      cut off: the floor line lands at about 65% of the frame's height, and a case standing
      on it asked for `DETAIL_HEIGHT` of the frame — 0.76 — reaches above the top edge. The
      pose should keep what it can: either give up the height it cannot have, or bring the
      floor line down. Worth a capture at a second aspect ratio first — a 4:3 window has
      more room above the line, so this may be a 16:9 shape only.
      Done by the shipped pose itself, tuned with that overlay: `DETAIL_DISTANCE` 3.4 → 1.30
      brings the case to a metre and a third from the camera, which puts the floor line it
      stands on at 84% of the frame's height rather than 63%, and `DETAIL_SCALE` 0.88 takes
      the last of it off. A 1280x720 capture now puts its top at 15% of the height, with the
      foot at 88% — the trade being that the floor reflection, which had 35% of the frame,
      now has 12% of it and is more sliver than mirror.
- [x] **(M)** An overlay for the brought-forward case, and a copy button for it.
      `F4` opens a panel of live knobs for the artwork that is forward — where it stands
      across the frame and above the floor line, how far in front of the camera it is,
      how much of the frame's height it fills, a size multiplier, its turn and the margin
      it keeps from the left edge — every one of them moving the case as it is nudged.
      Opening the overlay brings the case forward, because the knobs are for it; while it
      is open it has the arrows (`A`/`D` still scroll) and the pointer. Done as
      `Popup::Detail` in the popups' own family: `detail_pose_in` and
      `detail_visible_width_in` take the numbers from `Tuning`, and `detail_pose` is those
      at the shipped values, so the tests that pin the arrangement down are still testing
      what the app is built with. **Copy** hands the pose back as the `DETAIL_*` constants
      they came from, ready to paste into `theme.rs`.
      The layout popup moved to `F6` to give `F4` to this: `F5` is still the outline.
- [x] **(S)** A click brings a game forward; a drag turns the case.
      The two share the left button, so they have to be told apart: the press is
      remembered where it happened and the release compared with it, and only a release
      within `CLICK_SLOP` pixels of the press counts as a click. A drag anywhere —
      including one that starts on the case in the middle — turns the case and opens
      nothing, and the same rule holds once the details are open, where a drag turns the
      case rather than playing it.
- [x] **(M)** Hotkeys on the action row, and the right prompt for the device.
      Done as `src/prompts.rs`: P, I, S and F on the keyboard, the four face
      buttons on a pad, each drawn as a prompt to the left of its icon out of
      `assets/textures/input`. The device follows whatever was last used —
      `track_input_device`, off key, click, wheel, mouse-move or anything at
      all from a pad — and a pad's family comes from its vendor *and product* IDs,
      since a DualSense and a DualShock 4 share a vendor, with the pad's name as
      the fallback, because Windows reports "HID-compliant game controller" for
      anything it has no driver for.
      The style is the `Alt` set on the keyboard, left untinted, and the
      monochrome `_White` prompts on the pads, tinted with the item's own ink.
      Only twenty files of the 1601 are used; the rest are committed but unread.
      The pad's bottom button now presses Play rather than confirming the row,
      which is what the prompt beside the label promises.
- [x] **(S)** Even spacing in the action row.
      Contents are centred in their boxes and the rules land halfway between two
      boxes, so an item has the same space on its right as on its left: measured
      on a frame, the rules are 186 px apart and 7.5 px from each box either side.
      The boxes went from 140 px to 170 to hold the prompt — the widest label,
      "Add to Favorites", measures 104.9 px, so an item is 104.9 + 22 + 18 + two
      7 px gaps = 158.9 px — which widens the pitch from the concept art's 0.122
      of the frame to 0.145.
- [ ] **(L)** A WebAssembly demo, served from GitHub Pages.
      Bevy builds for `wasm32` (the `webgl2` feature and the `wasm-bindgen`
      tooling), so this is a build target, a CI job and a Pages deployment. The
      blocker that was here is gone: the sleeves are committed now, deliberately
      (see the note in `.gitignore`), so a clone and a Pages build both have
      artwork to render. What is left is the call on whether third-party scans may
      be *served* publicly, since they are committed for local evaluation, and two
      things that are not build flags: `locate_asset_root` walks up from the
      executable to find `assets/`, which has no meaning in a browser, so the web
      build wants a path rather than a search; and `assets/textures/input` is 1601
      files, of which the interface reads twenty, which is worth trimming before it
      is served.
- [~] **(M)** PS2 as the second console, with test art.
      **The art is in.** `scripts/fetch_test_art.sh` now takes a console name and
      fetches either the GameCube's twelve items or the PlayStation 2's, both from
      the same uploader's "…-hiresscans" sets, which store a case flattened as
      front | spine | back in one `…Box.jpg`. Twelve PS2 sleeves are committed under
      `assets/textures/ps2/`, and the split needed no new code: a PS2 case is a DVD
      case, so those scans come out at the same 1.5:1 and the same panel widths the
      GameCube's do. Five of the twelve put their barcode near the top, which
      `prepare_test_art.py` flags as possibly upside down — checked by eye, all five
      are upright, so that warning is a false alarm for this batch rather than
      something to act on.
      **Left**: the per-console accent — the wave's palette and the outline's colour
      — which is `theme.rs`'s one accent shared by everything at the moment, and
      wants to become a field on `Console`. Everything else here has landed: the
      console entry, the library, the badge fallback and the case measurements.
      The first console that is not the GameCube, and so the first real test of
      the console layer above. It needs an entry in the console list, a sleeve
      folder under `assets/textures/` using the same `wrap.jpg` + `wrap.uv`
      convention, its art committed the way the GameCube's is — `.gitignore` holds
      a note about that now rather than an ignore rule — a logo for the badge, and
      an accent colour for the glow and the wave. The test art can be
      fetched the way the GameCube's is: `scripts/fetch_test_art.sh` and
      `scripts/prepare_test_art.py` are the pattern to follow.

---

## Phase 0 — Lock the decisions (BLOCKS EVERYTHING)

The brief lists five unresolved questions. Resolve these before writing much
code, or accept that throwaway spikes may be needed to answer them.

- [ ] **(decision) (B) (M)** Rendering technology: **Bevy vs bgfx vs Filament**
  - [ ] Write a one-page comparison: Rust integration, PBR quality, shader
        control, console/mobile story, build complexity, community/longevity
  - [ ] Spike: minimum budget for a "hello triangle + PBR sphere" in each
  - [ ] Decide (default recommendation: **Bevy**)
- [ ] **(decision) (B) (S)** Language/role split: all-Rust app, or Bevy as a
      rendering component inside another host (C++/Swift/Kotlin)?
      Default recommendation: **all-Rust app using Bevy as framework**
- [ ] **(decision) (B) (M)** Target platforms, in priority order:
      - [ ] Desktop (required): Windows, Linux, macOS — yes
      - [ ] Steam Deck / handhelds (Linux) — yes?
      - [ ] Android handhelds / RetroArch devices
      - [ ] iOS / Android phones & tablets
      - [ ] Homebrew consoles (Xbox dev mode, Switch homebrew, PS homebrew)
      - [ ] Commercial consoles (PS/Xbox/Nintendo) — SDK-gated, see Phase 9
- [ ] **(decision) (S)** Visual ambition: how physically realistic?
      Pick a target band (stylised-but-solid / realistic / near-photoreal)
- [ ] **(decision) (S)** Distribution & licensing model:
      open-source vs commercial, and the consequences for Phase 4 API terms
- [ ] **(S)** Record the answers here and mirror them in `docs/decisions/`
      as ADRs (see Phase 1)

**Exit criteria:** all five decisions written down with a one-line rationale.

---

## Phase 1 — Project scaffolding & repo setup

- [x] **(B) (S)** Initialise git repo (`git init`) + `.gitignore` for Rust
- [x] **(S)** `cargo init` a single binary crate (`rust-coverflow`) — prototype first
- [ ] **(S)** Convert to a **Cargo workspace** mirroring the architecture
      (deferred until the prototype has proven the renderer choice):
      ```
      crates/
        app/             # binary: wiring, main loop, winit/app bootstrap
        presentation/    # 3D rendering, coverflow, UI, animations
        core/            # game library, search, collections, settings
        metadata/        # provider clients + artwork caching
        emulator/        # RetroArch + standalone adapters
        platform/        # filesystem, controllers, process launching
        persistence/     # SQLite (sqlx/rusqlite)
      ```
- [x] **(S)** Add `rust-toolchain.toml`; pin the toolchain (1.100.0, project-scoped)
- [x] **(M)** Add **Bevy** as a dependency (0.15.3) and confirm the MSRV is
      satisfied by the pinned toolchain
- [ ] **(S)** `cargo fmt`, `cargo clippy` config; CI hook to run both
- [ ] **(S)** `docs/decisions/` with ADR template + first ADRs from Phase 0
- [ ] **(M)** CI pipeline (GitHub Actions): build + test + clippy on
      Linux/Windows/macOS
- [ ] **(S)** `README.md`, `LICENSE`, `CONTRIBUTING.md`, issue templates
- [ ] **(S)** Logging/tracing baseline (e.g. `tracing` + `tracing-subscriber`)
- [ ] **(S)** Error-handling convention (`thiserror` for libs, `anyhow` at edges)

**Exit criteria:** `cargo run` opens an empty Bevy window; CI is green on 3 OSes.

---

## Phase 2 — Rendering prototype (the stated milestone)

Goal: prove visual quality and Bevy viability **before** building the launcher.
Target: the 7-step milestone from the brief, end to end.

### 2a. Camera, lighting & scene foundation
- [ ] **(M)** Scene: camera with sensible FOV/focus distance for a coverflow
- [ ] **(M)** Lighting rig — key + fill + rim, plus environment/IBL so PBR
      and reflections read correctly
- [ ] **(M)** Real-time shadows (directional/spot) tuned for case-scale objects
- [ ] **(M)** Post-processing pass (bloom/tone-mapping/AA) for premium feel

### 2b. The case model (milestone step 1)

Adapted to **GameCube** rather than PS2 at the user's request, and honed against
`concept-art/2.png`: the artwork fills the face with a thin 2.5 mm border, and
the sleeve wraps continuously over the spine (see `src/gamecube.rs`).

- [x] **(M)** **Create one realistic game case** as actual geometry (not flat
      art with fake perspective)
- [x] **(M)** Model: **front + spine + rear** faces, real **case thickness**,
      **rounded edges/bevels**
- [x] **(M)** Separate meshes/materials for **plastic shell** vs **printed
      insert**
- [x] **(M)** Opening relief modelled, then **removed on review**: the thumb
      scallop and grip ridge read as damage at coverflow distance, and the
      plastic border and pocket around the front read as a picture frame around
      the artwork. The sleeve now covers the whole flat face and both faces are
      bare, with a test to keep them that way
- [~] **(M)** Artwork maps: `front`, `spine` and `back` now arrive as a single
      **wrap-around sleeve**; the **normal / roughness / AO** maps are still
      missing (the sleeve is diffuse only)
- [x] **(S)** Generate the mesh **in code** (no glTF needed) and load it
- [x] **(S)** Establish UV conventions so artwork can be swapped at runtime

### 2c. Dynamic artwork (milestone step 2)
- [x] **(M)** Load front/spine/rear textures **at runtime from disk/cache**
- [x] **(M)** Handle aspect-fit, correct orientation per face (the back cover is
      mirrored so it reads correctly from behind)
- [x] **(M)** **Twelve per-game sleeves**, one American release each, from
      flattened-case scans split into back | spine | front. Which wide panel is
      the back is decided by the barcode on it, with fine-detail density as the
      fallback, and every run prints the evidence (see README, "Box art")
- [ ] **(S)** Confirm by eye that no game landed front-to-back; if one did, add
      its slug to `FLIP` in `scripts/prepare_test_art.py` and re-run — nothing is
      re-downloaded
- [~] **(S)** Missing-art handling: a clear startup warning, but the panels
      still render blank — a visible placeholder texture is still to do

### 2d. PBR + reflections + shadows (milestone step 4)
- [x] **(M)** PBR materials tuned: plastic sheen and a matte printed cover. The
      glossy transparent film and the grip relief are **gone on review** — a
      translucent sheet over the artwork read as a wrapper nobody asked for, so
      the case is now just shell and sleeve
- [ ] **(M)** Reflections (IBL-based, optional screen-space) on the shell —
      **next step**: without an environment map the plastic only catches direct
      highlights, which is why it reads slightly flat
- [x] **(S)** Depth of field on the camera, focused on the selection, so the
      cases either side soften (measured: 20-35% less fine detail, selection
      unchanged)
- [x] **(S)** Debug overlay in monospace (Bevy's built-in FiraMono), so its
      columns of numbers line up, and hidden until F3 is pressed
- [x] **(M)** Lighting no longer washes out the middle of the row: a lower
      ambient, a paper-like sleeve material, a gentler emissive lift on the
      selection, and the point light that sat in front of the row (added for the
      film and the grip relief, both since removed) is gone. Measured against the
      source scan, the selected panel went from 1.52x to 1.28x its brightness
- [x] **(M)** The row fills the window: the fan's spacing and the camera's field
      of view decide how many cases fit, so the count follows the window width —
      6 at 4:3, all 12 at 16:9 — with `visible_cases` reporting it at startup and
      a test holding both ends. The old limit on the fan (1.15 rad) was what
      pinned it at seven whatever the window size
- [x] **(S)** F11 toggles borderless fullscreen, remembering the windowed size
- [x] **(S)** `scripts/measure_hud.py`, which reports an interface's element boxes
      as fractions of the frame so a screenshot and the concept art can be
      compared directly
- [x] **(S)** `scripts/measure_coverflow.py`, which does the same for the row
      itself: the case band, the floor line, how much of the width it fills and
      how wide the selection is
- [x] **(M)** The coverflow is smaller, matching concept-art/1.png: the concept's
      hero case stands 360 px of 941, or 38.3% of the frame, where a full-size
      case at this camera distance came out at 42.7%. Cases are therefore set to
      `CASE_SCALE` (nine tenths of a real one) and the camera sits where the row
      lands — its floor line 57.6% down the frame against the concept art's 58.7%,
      the tops of the cases at 20.4% against its own 20.4%. That is what gives the
      title card and the action row room underneath instead of crowding them
- [x] **(M)** The mouse drag tilts the other way up from the right stick, on
      purpose: dragging up leans the case forward, the top towards the viewer,
      while pushing the stick up leans it back. `dragging_up_leans_the_case_forward`
      asks the rotation where the case's own up axis ends up rather than trusting
      a sign
- [x] **(M)** The selected case stands `SELECT_FORWARD` in front of the arc — and
      the arc is now wide enough that a case turned *and tilted* by hand cannot
      reach its neighbour at all: 1.59 m between centres against 1.19 m of
      combined half widths, so the X axis separates them at any angle. The sweep
      test used to sweep the turn alone, and passed while a tilted case was going
      straight through the case beside it
- [x] **(M)** The row is spread wider (arc radius 4.6 -> 9.0 -> 10.0 m, step 0.20
      -> 0.14 -> 0.16) so it reaches the edges of the frame, and shows 7 of the 12
      cases in 16:9 — the selection and three either side — which is the count the
      concept art's 0.18 spacing gives, instead of eleven
- [x] **(M)** The action row is bare icon-and-label pairs with a hairline rule
      between them: no fill, no rounded box ("bubbles"), one 140 x 26 px size for
      all four, an 18 px icon and a 13 px label on a 156 px pitch, which is the
      concept art's own 0.122 of the frame width. The widths come from the shipped
      font: "Add to Favorites" at 13 px Poppins measures 104.9 px
- [x] **(M)** An outline round the selected case rather than a halo: the shell's
      own mesh grown by 0.016 m with its front faces culled, so what shows is the
      rim poking past the case — a stroke that follows the case's silhouette from
      wherever the viewer is, and so follows the case as it is turned and tilted.
      Grown one axis at a time, because a single multiplier would lay centimetres
      of outline across the front of a case and millimetres along its edges. Thin,
      and fading outwards rather than lying flat: four shells at once, reaching a
      quarter, a half, three quarters and all of the width, each blended over what
      is behind it, so the stroke is 0.82 of the accent against the case and 0.18
      by the time it reaches its outer edge — and no thicker for it, because the
      outermost layer still reaches exactly the width asked for. Measured outwards
      from the case along its left edge: 135, 124, 110, 89, 73, 67 and then the
      space beyond at 62, where the flat stroke this replaced read 68, 168, 102 —
      darkest against the case and brightest through the middle, which is what a
      band looks like
- [x] **(M)** The same stroke on text and icons: a dark rim round the title and
      the meta line, and the accent colour round the focused action's label and
      icon. Bevy 0.15 has no text stroke, so a label is nine text nodes — the fill
      and eight copies pushed out round it — and an icon's is the same shape grown
      by two pixels in its own texture, with the icon drawn on top
- [x] **(M)** The mouse wheel scrolls the library, one case per notch, keeping the
      fraction of a notch so a touchpad's smaller deltas add up, and capped at
      three cases a frame
- [x] **(M)** Held scrolling: arrows, A/D, the d-pad and the left stick all repeat
      after a third of a second and climb from 7 to 26 steps a second, so two
      seconds crosses a twelve-case library twice over. Pure state machine
      (`held_scroll_steps`), so the delay, the ramp and the carry are all tested
- [x] **(S)** The four action buttons share one size, one icon slot and one gap,
      with procedurally drawn play / details / settings / star icons
- [x] **(M)** The artwork keeps its colour: 19% of the source scan's chroma had
      survived the lighting, because a saturated blue ambient multiplies the
      albedo and a saturated blue rim does the same to the edges. The ambient is
      now nearly neutral, the sleeves' reflectance and roughness are lower (0.12
      at 0.68) and the selection's grey emissive lift is halved — measured, 56% of
      the chroma and 94% of the brightness now come through
- [x] **(M)** The backdrop is lit like the concept art's: median luminance over
      the top of the frame 24 -> 46 against the concept's 52, with the glow
      band's peak at 132 against its 136. That generated sky has since been
      replaced by the wave shader — see the demo path, which carries the wave's
      own numbers
- [x] **(M)** A scrim behind the title card. The selected case's reflection runs
      through that block, and the meta line measured 1.99:1 against it — with a
      transparent-to-dark gradient behind it, and the two dimmest inks lifted,
      the worst case is 4.98:1 (meta) and 5.43:1 (controls hint), both clear of AA
- [x] **(M)** Hover, focus and press states for the action row: real `Button`s
      with `Interaction`, a rule under the item for the focus ring that a player
      with a pad and no pointer needs, Tab/Shift+Tab focus order, Enter/Space
      press flash, and d-pad down/up to move the focus in and out of the row. One
      pure `item_look` decides all four states, and a test holds that no two of
      them come out alike and that every ink clears AA against the scrim — the
      row has no fills left to carry a state, which is the point of the rule
- [x] **(S)** The controls hint is back in the bottom-left corner. It used to run
      through the Play action and was moved onto its own line above the row to
      clear it; the row's own move up the frame leaves that corner clear again, at
      the interface's 30 px margin and 12 px, against the labels' 13
- [x] **(S)** Icons drawn at 32 px instead of 64 (they are shown at 18), a
      four-toothed gear and a fatter info mark so the shapes survive the
      downscale, and a smooth sampler instead of Bevy's default nearest filter
- [x] **(S)** One 30 px margin for the whole interface, instead of 22/26/30/38
      depending on which corner you looked at
- [x] **(S)** The title card fades in over 0.16 s after a selection change, so the
      text stops snapping in ahead of the row's glide
- [x] **(M)** Confirm shadows land correctly on the "shelf" plane
- [x] **(M)** Custom shader hook (per brief: extend a Bevy material) — the
      backdrop's wave is one: a `Material` with `AsBindGroup` in
      `src/backdrop.rs`, in `assets/shaders/wave_backdrop.wgsl`, reading Bevy's
      own view bindings for the viewport it paints into and the clock it drifts
      on. It proves the pipeline is open, and it had to turn culling off in
      `specialize`, since the camera sits inside the sphere it is painted on.

### 2e. Validation
- [x] **(M)** Perf check: **93-96 frames/s with 12 cases on the RTX 3080 test
      machine** (measured with `--capture`, which logs the real frame count)
- [ ] **(S)** Document friction points / limitations found in the renderer
      into `docs/decisions/` (feeds back into Phase 0 decision)
- [x] **(S)** Screenshot baseline: `rust-coverflow --capture 3` writes
      `shot.png`, used to check renders without a human at the keyboard

**Exit criteria:** one photogenic PS2 case with real geometry, swappable
front/spine/rear art, PBR + reflections + shadows, running at target FPS.

---

## Phase 3 — Coverflow interface

Honed against `concept-art/1.png`: a fanned arc on a mirror floor, in front of a
generated glow, with the full title card.

- [x] **(M)** Layout: **selected game faces forward**; neighbours rotated in
      perspective with progressive scaling + depth separation — now on a
      **circular arc** that recedes past `ARC_MAX_ANGLE`
- [x] **(L)** Smooth transitions/animations: frame-rate independent exponential
      smoothing of position, rotation and scale
- [x] **(M)** **12-game coverflow** (milestone step 3); a local DB still to come
- [x] **(M)** Keyboard navigation (milestone step 6)
- [x] **(M)** Gamepad/controller navigation (milestone step 6): the d-pad and
      left stick scroll (one step per push, centre slop removed by the pure
      `stick_axis`), and both repeat while held through the same `held_scroll_steps`
      as the arrow keys — same delay, same ramp — while the right stick turns the
      selected case. The pad drives the action row too: the d-pad's down and up
      move the focus in and out of it, the four face buttons are the four actions,
      and the south button presses Play, which is what the prompt beside it
      promises
- [x] **(M)** Selection animations (milestone step 5): pull-forward, scale,
      tilt and an emissive lift on the selected sleeve
- [x] **(M)** **Turn the selected case by hand** (`CoverRotation`,
      `rotate_selected_case`, `gamepad_input`): hold the left mouse button and
      drag, or push the right stick, to swing the spine and back into view and to
      tilt. Both inputs share `turn_by`, clamped to half a turn each way, kept
      until another case is selected, and mirrored in the floor reflection.
      Eased through the pure `smoothing_factor` rather than snapped, so the turn
      is smooth and frame-rate independent
- [x] **(M)** Depth/ordering correctness (z-sorting, override materials)
- [x] **(S)** Environment: **mirror floor** — a mirrored copy of every case, no
      SSR needed, under a translucent sheet that has since gone: the copies carry
      the fade in their own vertex colours now, 0.80 of the case where the two meet
      down to nothing at the far end of the reflection, and they are blended with
      their *front* faces culled. Culling is what makes the blend legal — a blend
      does not write depth, so the far side of the mirrored box would otherwise
      come through its near side and the row would read as cases turned inside out —
      and each reflection material also carries a small `depth_bias`, because Bevy
      sorts the transparent phase by the entity's translation, which a case's
      sleeve and its shell share, so the two tied and the reflection flickered
      until that was broken. The floor is a copy of geometry, so it reflects the
      cases and nothing else: the wave behind them does not appear in it. Also the
      **wave backdrop** (see the demo path) and bloom
- [x] **(S)** On-screen UI/HUD: badge, library position, title card with genre /
      players / year, and a row of four actions, now interactive: real `Button`s
      with hover, press and a rule for the focus ring, Tab order, and the pad's
      d-pad in and out of the row. Set in Poppins (`assets/fonts/`, OFL) in regular
      and bold weights, standing in for the GameCube's own rounded UI type
- [ ] **(S)** Alternative layouts scaffold (configurable view modes):
      - [ ] Straight shelving
      - [ ] Grid / wall
      - [x] Curved carousel
- [ ] **(M)** Input abstraction so keyboard/gamepad/touch share one intent path
- [x] **(S)** Give the HUD real icons: the four actions load their own files from
      `assets/textures/icons/`, drawn as SVG and rasterised to a 32 px PNG by
      `scripts/rasterise_icons.py` (it wants `svglib`, `reportlab` and `rlPyCairo`
      in the venv), and a test holds that every icon has both its source and its
      PNG on disk. The procedural shapes they replaced are kept in `library.rs`,
      because the tests that check each is a different bit of geometry still use
      them

**Exit criteria:** a controller/keyboard-driven 20-case coverflow with smooth,
premium-feeling animations and at least one alternative layout scaffolded.

---

## Phase 4 — Metadata & artwork pipeline

- [ ] **(B) (M)** **Licensing/legal review (do this early):** ScreenScraper,
      IGDB, TheGamesDB terms — attribution, rate limits, non-commercial vs
      commercial redistribution rights
- [ ] **(M)** Define the provider abstraction (one trait, N backends)
- [ ] **(L)** **ScreenScraper** client: scans, cartridge art, disc art,
      screenshots (retro-first priority)
- [ ] **(L)** **IGDB** client: general metadata, covers, screenshots
      (Twitch OAuth flow, rate limiting)
- [ ] **(M)** **TheGamesDB** client: metadata + artwork fallback
- [ ] **(M)** Retrieval priority resolver:
      1. ScreenScraper → 2. IGDB → 3. TheGamesDB → 4. user-provided
- [ ] **(M)** Artwork **cache**: content-addressed local store + index
- [ ] **(M)** Aggressive rate-limiting, retry/backoff, offline behaviour
- [ ] **(S)** User-provided artwork override path (per-game + per-collection)
- [ ] **(S)** Credential/config storage for API keys (keyring/env)
- [ ] **(M)** Normalise provider schemas into one internal `GameMetadata` type
- [ ] **(S)** Attribution/credits surface in the UI (required by some terms)

**Exit criteria:** a scanned ROM folder resolves to cached art + metadata
through at least ScreenScraper + IGDB, with correct attribution and fallbacks.

---

## Phase 5 — Core game library

- [ ] **(M)** ROM/ISO scanner: per-platform extensions + folder conventions
- [ ] **(M)** Compressed-image title ids without a full decompress: follow the
      container's table — RVZ groups, CISO blocks, CHD hunks — and decode only the
      chunks the title id lives in (the disc header, or the `SYSTEM.CNF` sectors).
      `Platform::extensions` and `scanner.rs` carry matching TODO notes
- [ ] **(M)** ROM identification (hash / dat-file / name heuristics)
- [ ] **(M)** `Game` domain model + platform enum (PS1, PS2, SNES, MD, GB, …)
- [ ] **(M)** Platform → **case geometry** mapping (which case model to use)
- [ ] **(M)** Search + filtering (by title, platform, genre, year, played)
- [ ] **(M)** Collections: favourites, custom collections, recently played
- [ ] **(M)** Settings model (paths, emulators, theme, controller mapping)
- [ ] **(S)** Library change watching (rescan on file add/remove)
- [ ] **(S)** Play statistics / last-played timestamps
- [ ] **(M)** Library → ECS bridge: spawn one 3D case entity per game with
      components for artwork, platform, transform and selection state

**Exit criteria:** a scanned library renders as a navigable, searchable set of
entities backed by a single consistent domain model.

---

## Phase 6 — Emulator integration

- [ ] **(M)** Emulator adapter trait (launch, args, env, exit detection)
- [ ] **(M)** **RetroArch** adapter (cores, per-core args, netplay later)
- [ ] **(M)** Standalone emulator adapters (per-platform: PCSX2, DuckStation,
      Dolphin, … as chosen)
- [ ] **(M)** Configurable emulator paths + per-platform associations
- [ ] **(M)** **Per-game launch arguments** override
- [ ] **(M)** Launch lifecycle: suspend renderer → launch → restore on exit
- [ ] **(S)** Process management: spawn, monitor, kill, capture errors
- [ ] **(S)** Emulator discovery/scan for common install locations
- [ ] **(S)** Core/emulator config validation UI feedback
- [ ] **(M)** Controller passthrough considerations (SDL/evdev ownership)

**Exit criteria:** selecting a game in the 3D UI launches the correct
emulator/core with correct args and cleanly returns to the launcher.

---

## Phase 7 — Platform integration & persistence

- [ ] **(M)** Filesystem abstraction (per-OS data dirs, permissions, sandbox)
- [ ] **(M)** Controller/input platform layer (gamepad hotplug, remapping)
- [ ] **(M)** Application-launch abstraction (child process per OS)
- [ ] **(M)** **SQLite** persistence layer (`sqlx` or `rusqlite`; migrations)
- [ ] **(M)** Schema: games, platforms, collections, artwork refs, settings,
      emulator configs, play stats
- [ ] **(M)** Migrations + versioning + corruption-safe writes
- [ ] **(S)** Import/export of library + settings (backup/portability)
- [ ] **(S)** Cache GC / size management for artwork

**Exit criteria:** library + settings survive restart; paths/DB behave
correctly on all three desktop OSes.

---

## Phase 8 — Mobile targets (Android / iOS)

- [ ] **(M)** Build Bevy app for **Android** (AndroidManifest, NDK, gradle, JNI)
- [ ] **(M)** Build Bevy app for **iOS** (Xcode project, signing, provisioning)
- [ ] **(M)** Touch input: coverflow swipe/tap gestures mapped to shared intents
- [ ] **(M)** **Sandboxing & lifecycle**: app backgrounding, asset access,
      scoped storage (Android) / app container (iOS)
- [ ] **(M)** Mobile emulator integration options (in-app cores vs external
      apps vs app-store constraints — research)
- [ ] **(M)** Mobile performance budget (lower-res cases, LOD, fewer lights)
- [ ] **(S)** Responsive layout for phone/tablet aspect ratios & safe areas
- [ ] **(S)** App store policy review (emulation legality per store/region)

**Exit criteria:** coverflow runs on at least one Android device + one iOS
device with touch navigation and acceptable frame rate.

---

## Phase 9 — Console targets (exploratory / SDK-gated)

> Do **not** design the architecture assuming one binary runs everywhere.
> Treat consoles as separate ports. Check licensing & legal status first.

- [ ] **(decision) (M)** Determine which console classes are actually in scope:
      homebrew vs official SDK vs Steam Deck/handheld Linux
- [ ] **(M)** Investigate Bevy's per-console support (official vs community
      forks vs custom backend needed)
- [ ] **(M)** Evaluate SDK access requirements + manufacturer approval process
- [ ] **(S)** Steam Deck / Linux handheld validation (often free of the above)
- [ ] **(M)** Homebrew console feasibility (input, rendering backend, storage)
- [ ] **(S)** Document porting requirements per console in an ADR

**Exit criteria:** a written go/no-go per console class with effort estimates.

---

## Phase 10 — Distribution, polish & release

- [ ] **(M)** Packaging: Windows installer, Linux AppImage/Flatpak, macOS `.app`
- [ ] **(M)** Code signing / notarisation (Windows + macOS)
- [ ] **(M)** Auto-update mechanism (or documented manual path)
- [ ] **(M)** First-run experience: library setup wizard, emulator detection
- [ ] **(M)** Theming + accessibility (contrast, font scale, reduced motion)
- [ ] **(M)** Performance pass on low-end hardware
- [ ] **(S)** Crash reporting + privacy policy (if commercial/telemetry)
- [ ] **(S)** Documentation: user guide + contributor guide
- [ ] **(M)** Licensing compliance: attribution screen, provider terms honoured

**Exit criteria:** installable, signed builds for the in-scope platforms, with
a first-run flow that gets a new user to a playable game.

---

## Cross-cutting / continuous

- [ ] Tests: unit (domain, metadata mapping) + render smoke tests
- [ ] Benchmarks: frame time, load time, artwork fetch throughput
- [ ] Keep metadata / emulator / persistence **independent of the renderer**
- [ ] Proxy/abstraction so the renderer is swappable if Phase 0 is revisited

---

## Open questions & risk register

| # | Question | Blocks | Status |
|---|----------|--------|--------|
| 1 | Renderer: Bevy vs bgfx vs Filament | Phase 1+ | open |
| 2 | Language/role: all-Rust vs Bevy-as-component | Phase 1+ | open |
| 3 | Console targets scope | Phases 8–9 | open |
| 4 | Visual realism band | Phase 2 | open |
| 5 | Open-source vs commercial | Phase 4 licensing, Phase 10 | open |

| Risk | Impact | Mitigation |
|------|--------|-----------|
| Provider API terms forbid redistribution | High | Legal review in Phase 4 before caching art |
| Bevy console support insufficient | High | Keep renderer abstracted; consider bgfx/Filament backend |
| 3D case perf on mobile/handhelds | Medium | LOD, baked lighting, fewer lights |
| Emulator lifecycle quirks per OS | Medium | Thin adapter layer + robust process handling |
| Scope creep (6 platforms at once) | High | Ship desktop prototype first, then expand |

---

## Recommended first sprint (fastest path to "wow")

1. Phase 1 scaffolding + Bevy window.
2. Phase 2b: **one real PS2 case** with front/spine/rear + bevels.
3. Phase 2c + 2d: dynamic art, PBR, reflections, shadows.
4. Phase 3: 20-game coverflow with keyboard + gamepad navigation.
5. Phase 5 minimal + Phase 7 SQLite: load games/metadata from a local DB.

This is exactly the brief's milestone, and it de-risks Phase 0's renderer
decision with real evidence.
