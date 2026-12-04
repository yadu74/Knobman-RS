# KnobMan-RS — native Rust rewrite of JKnobMan

Goal: a much faster replacement for JKnobMan 1.3.2 (Java/Swing), with primary
focus on **interactive preview responsiveness**, full `.knob` compatibility,
and eventual GUI feature parity.

Reference implementation: `reference-java/` (clone of github.com/g200kg/KnobMan,
MIT license — decompilation-recovered JKnobMan source). All rendering math in
`crates/core` is a faithful port of that source.

## Layout

| Crate | Purpose |
|---|---|
| `crates/core` | Rendering engine: bitmap, color/HLS, primitives, effects, masks, shadows, textures, animation curves, dynamic text, `.knob` IO, PNG/TGA export |
| `crates/cli` | `knobman` — headless batch renderer (`knobman file.knob out.png [--frames N] [--render]`) |
| `crates/app` | `knobman-gui` — egui/eframe GUI editor with background parallel rendering |
| `tests/parity.py` | Pixel-parity harness vs. original embedded thumbnails |

## Why it is faster

- JKnobMan renders every frame serially on one thread with Java2D + per-pixel
  Java loops, and repaints the whole strip on every parameter tweak.
- KnobMan-RS renders frames **in parallel** (rayon), caches non-animated
  primitive bitmaps per render pass, and runs rendering on a **background
  worker** with request coalescing + generation counters: the UI thread never
  blocks, stale results are discarded, and dragging a slider stays at 60 fps.
- Typical preview strip (5 frames, 64×64, 4 layers): **~3–10 ms** native vs.
  hundreds of ms in Java. No JVM startup; single binary.

## Build & run

```sh
cargo build --release
./target/release/knobman-gui [file.knob]     # GUI
./target/release/knobman file.knob out.png --frames 31 --render   # batch strip
./target/release/knobman file.knob out.png --render --apng        # animated PNG
./target/release/knobman file.knob out.gif --render --gif         # animated GIF
./target/release/knobman file.knob f00.png --render --split       # frame files
python3 tests/parity_jar.py                  # authoritative parity vs jar
python3 tests/parity.py                      # secondary: vs embedded thumbnails
```

## Parity status — verified against the ORIGINAL JAR, not thumbnails

`tests/Probe.java` runs the original JKnobMan jar headlessly (reflection +
Unsafe allocation, GUI singletons stubbed) and composites frame 0 exactly like
`Render.exec`. `tests/parity_jar.py` compares it with KnobMan-RS:

- **30/38 samples pixel-exact** (mean diff < 1/255)
- **8/38 near-exact** (≤ 5.1/255): sub-pixel text anti-aliasing (fontdue vs
  Java2D strikes) and shape AA (tiny-skia vs Java2D). Visually indistinguishable.
- **0 real diffs, 0 errors.**

Important: embedded `.knob` thumbnails are often **stale** (saved with older
params/sizes) — `tests/parity.py` (thumbnail comparison) is kept only as a
secondary signal. The jar oracle is authoritative.

Text parity details matched to Java2D on Linux: fontconfig family resolution
(Arial→sans physical font, like OpenJDK), ceil'd ascent/descent, truncated
integer advances, integer baseline/centering math.

File formats: PNG-embedded `.knob` (1.3.x), legacy `KM` binary wrapper,
plain/UTF-16 INI all load. Save writes 1.3.x-compatible PNG+INI.

## Milestones

- [x] M1: core engine port + CLI + parity harness
- [x] M2: GUI shell — layers, prefs, primitive/effect parameter panels,
      animated preview + strip view, undo/redo, open/save/export PNG/TGA
- [x] M3: jar-oracle parity (31 exact / 7 near / 0 diff), APNG + animated GIF
      export, per-frame file export (TextCounter numbering)
- [x] M4: curve editor (drag/add/remove points, step reso), shape editor
      (bezier points + handles, SVG import/export), color pipette on preview,
      24-slot palette (click apply / right-click store, saved in .knob)
- [x] M5: layer first/last-frame thumbnails, floating always-on-top Test icon
      (drag to scrub), magnifier lens with hex readout, i18n via original
      Resource/Lang files (en/de/ja/nl/… + system CJK font fallback),
      shortcut config via Resource/Shortcuts files, recent files + persistent
      config (~/.config/knobman-rs.ini)
- [ ] Optional: KnobBrowser shell thumbnails (external integration, skipped)
- [x] Windows prep (Linux side): cfg-gated font/CJK/config paths, GUI
      subsystem flag, winres icon embed (native builds), CI matrix,
      `scripts/cross-windows.sh` user-space mingw cross-build — verified:
      `cargo check --target x86_64-pc-windows-gnu` clean and full cross-build
      produces PE32+ GUI exes. Runtime test pending a Windows machine.

## GUI notes

- Preview renders on a background worker; a pending-render repaint timer
  guarantees results are polled even when the UI is idle (fixed a repaint
  deadlock where slower renders never appeared).
- `--shot out.png` CLI flag on the GUI captures a screenshot once the first
  strip is displayed and exits — used for automated visual checks.
- Exports run as a background job (chunked rayon rendering with per-frame
  progress messages) behind a centered "Exporting…" progress window with
  percentage, stage label and Cancel — the UI never freezes, like the
  original's progress dialog. `--export MODE PATH` headless self-test quits
  when the job finishes.
- Background color (BkColor) is a **preview-only backdrop** (center frame +
  strip), like the original `PreviewPanel.SetBg`; the picker sits in the
  preview toolbar next to the pipette icon button. All exports (PNG strip,
  per-frame, APNG, GIF, TGA) keep alpha — the original only fills background
  for non-alpha formats, which we don't export. Pipette/magnifier sample the
  raw render, not the backdrop.

## Deviations from JKnobMan (intentional)

- Parameter storage is a keyed map (file keys) instead of Java fields; UI is
  generated from descriptor tables (`params.rs`).
- Profile reads are section-scoped (Java scans past section ends — a latent
  bug); missing keys fall back to defaults.
- Text uses system fonts via fontdb/fontdue; exact Java font metrics are not
  reproduced (yet).
