rust-coverflow - Windows prototype
==================================

WHAT THIS IS
  A Bevy prototype: twelve GameCube games in a 3D coverflow, presented the way
  the concept art does it.

  Each case is generated procedurally - a square-cornered plastic shell, and a
  wrap-around printed sleeve carrying the front, spine and back in one texture
  and covering the whole face. The sleeve wraps continuously around the case, so
  the spine and back artwork are there to see when a case is turned.

  The cases either side of the selected one are slightly out of focus, and the
  debug readout (F3) is in monospace.

  It opens on the middle of the library, so you start with cases either side of
  the selection - seven of the twelve in a 16:9 window, the selection and three
  either side, which is what the concept art shows.

  The row fills the window: widen it, or press F11 for fullscreen, and more of
  the library comes into view.

  The row sits on an arc that curves away from the viewer, on a mirror floor
  that reflects every case, in front of a glowing blue backdrop. The selected
  case stands a little in front of the row, so turning it cannot cut into its
  neighbours, and it wears an outline in the accent blue - drawn round the
  case's own silhouette, so it follows the case as you turn and tilt it, and
  fading outwards from the case rather than being painted on the front of the
  artwork. The interface along the top and bottom - platform badge, position
  in the library, game title with its details, and the four action buttons with
  their icons - is drawn but NOT wired up yet: the buttons light up when you
  hover them or move the focus onto them with Tab or the d-pad, but pressing one
  only flashes - nothing is connected behind it.

HOW TO RUN
  Double-click rust-coverflow.exe

  Windows SmartScreen may warn because the exe is unsigned:
    click "More info", then "Run anyway".

  Keep the assets folder next to the exe - that is where it looks first.

CONTROLS
  Right arrow / D    next game - hold it down and it starts repeating, speeding up
  Left  arrow / A    previous game, the same way
  Mouse wheel        scroll through the library, one game per notch
  Left mouse + drag  turn the selected case - drag sideways to swing its spine
                     and back into view, up and down to tilt it (up leans it
                     forward, the top of the cover towards you). The turn is kept
                     until you move to another game.
  Right stick        the same thing on a gamepad, to the same limits - but pushing
                     it up leans the case back, the other way from the mouse, and
                     deliberately so
  D-pad / left stick next and previous game, repeating while held (in the action
                     row, the d-pad moves between the buttons instead)
  Tab / Shift+Tab    move between the action buttons
  Enter / Space      press the focused button (it flashes; nothing is wired up)
  F11                fullscreen
  F3                 toggle the debug overlay

  rust-coverflow.exe --capture 3
                     optional: save a frame to shot.png and print the frame
                     rate once a second (used to check a build remotely)
  rust-coverflow.exe --help
                     list the options, including --assets <dir> to point at a
                     different assets folder

DEBUG OVERLAY (top-right corner)
  FPS          smoothed frames per second
  Frame time   smoothed milliseconds per frame
  Entities     live ECS entity count
  Present      the window's present mode - "Fifo" means vsync is on
  Window       framebuffer size in pixels

  Vsync is ON, so FPS should sit at your monitor's refresh rate. Everything is
  measured at ~95 frames/s on the RTX 3080 test machine.

LAYOUT
  rust-coverflow.exe
  assets/textures/gamecube/<game>/wrap.jpg   that game's printed sleeve, laid
                                             flat as back | spine | front
  assets/textures/gamecube/<game>/wrap.uv    which part of it each face uses
  assets/shaders/wave_backdrop.wgsl          the wave behind the row
  assets/textures/input/<family>/<style>/    the hotkey prompts the action row
                                             draws beside each action: the
                                             keyboard's Alt keycaps and each
                                             pad's Default buttons
  README.txt                                 this file

  There is one folder per game, twelve in all. The folder names are in the
  GAMES list in the source; keep the assets folder next to the exe and
  everything is found automatically.

  assets/fonts/Poppins-Regular.ttf, Poppins-Bold.ttf
                                        the menu typeface, with its licence
                                        (OFL.txt). Poppins is SIL Open Font
                                        License, so it ships with the build
                                        rather than being downloaded.

ABOUT THE ARTWORK
  The twelve sleeves are real scans of American GameCube box art, used here for
  TESTING ONLY. They are third-party copyrighted material. They are in the
  repository on purpose, so that a clone runs and a demo has something to show,
  but this folder is not for distribution: replace them with your own scans, or a
  properly licensed source, before distributing anything.

Rebuild with: ./scripts/package-windows.sh
