rust-coverflow - Windows prototype
==================================

WHAT THIS IS
  A Bevy prototype: twelve GameCube games in a 3D coverflow. The case is
  generated procedurally - moulded plastic shell with rounded corners, printed
  front/spine/back artwork, a moulded grip relief running down the opening
  (right) edge, and a warped transparent shrink-wrap film over the whole thing.

HOW TO RUN
  Double-click rust-coverflow.exe

  Windows SmartScreen may warn because the exe is unsigned:
    click "More info", then "Run anyway".

  Keep the assets folder next to the exe - that is where it looks first.

CONTROLS
  Right arrow / D    next game
  Left  arrow / A    previous game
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
  assets/textures/gamecube/cover.png    the box art scan
  assets/textures/gamecube/spine.png    derived spine placeholder
  README.txt                            this file

ABOUT THE ARTWORK
  The box art is a real high-resolution sleeve scan, used here for LOCAL TESTING
  ONLY. It is third-party copyrighted material and is deliberately not part of
  the source repository. Replace it with your own scans, or a properly licensed
  source, before distributing anything.

Rebuild with: ./scripts/package-windows.sh
