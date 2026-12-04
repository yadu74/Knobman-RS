# KnobMan-RS

A native Rust rewrite of **JKnobMan 1.3.2** (g200kg's Java knob-image creator for
VST/plugin GUIs), focused on interactive preview speed and batch throughput.

- Layer-based knob renderer: 16 primitives, effects (masks, shadows, highlight,
  textures), animation curves, dynamic text, bezier shapes
- Full `.knob` compatibility: PNG-embedded profiles (1.3.x), legacy `KM` binary
  wrapper, plain/UTF-16 INI — read **and** write
- Exports: vertical/horizontal PNG strips, TGA, APNG, animated GIF, per-frame files
- GUI (egui): non-blocking parallel preview, layer stack with thumbnails,
  parameter panels, curve editor, shape editor with SVG import/export,
  color pipette, palette, magnifier, floating test knob, undo/redo,
  i18n (original JKnobMan language files), configurable shortcuts, recent files
- Headless CLI for batch rendering

Rendering is a faithful port of the MIT-licensed recovered JKnobMan source
(<https://github.com/g200kg/KnobMan>): verified pixel-exact against the original
jar on 31/38 reference samples, near-exact (≤5/255, sub-pixel AA) on the rest.
See `ROADMAP.md` and `tests/parity_jar.py`.

## Build

```sh
cargo build --release
```

Requires a Rust toolchain (stable). Linux: `fontconfig` (`fc-match`) is used for
font resolution; system fonts are rasterized with fontdue.

### Windows

The codebase is cross-platform; Windows-specific paths are cfg-gated:

- fonts: logical families resolve like OpenJDK-on-Windows (SansSerif→Arial,
  Serif→Times New Roman, Monospaced→Courier New) via fontdb; CJK UI fallback
  loads from `%WINDIR%\Fonts` (YaHei / Yu Gothic / Meiryo / Malgun)
- config: `%APPDATA%\knobman-rs\knobman-rs.ini`
- GUI builds with `windows_subsystem = "windows"` (no console window);
  native Windows builds embed `crates/app/icon.ico` via winres

Native build (recommended): install Rust (MSVC toolchain) + Visual Studio
Build Tools (C++ workload), then `cargo build --release`. Ship
`knobman-gui.exe` + `knobman.exe` together with the `resources/` folder
(language & shortcut files are looked up next to the exe).

Cross-build from Linux (no icon embed):

```sh
rustup target add x86_64-pc-windows-gnu
# mingw-w64 gcc needed as linker (Fedora: mingw64-gcc, Debian: gcc-mingw-w64-x86-64)
cargo build --release --target x86_64-pc-windows-gnu
```

CI (`.github/workflows/ci.yml`) builds both OSes and uploads the Windows
binaries + resources as an artifact.

## Run

```sh
./target/release/knobman-gui [file.knob]          # GUI editor
./target/release/knobman-gui file.knob --shot out.png   # screenshot self-test

./target/release/knobman file.knob out.png --render          # full strip
./target/release/knobman file.knob out.png --frames 5        # preview strip
./target/release/knobman file.knob out.png --render --apng   # animated PNG
./target/release/knobman file.knob out.gif --render --gif    # animated GIF
./target/release/knobman file.knob f00.png --render --split  # frame files
```

GUI shortcuts follow `resources/Shortcuts/default.ini` (JKnobMan format);
language follows `resources/Lang/*.ini`. User config (recent files, language,
zoom) lives in `~/.config/knobman-rs.ini` (Linux) or
`%APPDATA%\knobman-rs\knobman-rs.ini` (Windows).

## Layout

| Path | Contents |
|---|---|
| `crates/core` | rendering engine, `.knob` IO, exports, shape/SVG model |
| `crates/cli` | `knobman` headless renderer + debug probes |
| `crates/app` | `knobman-gui` egui editor |
| `resources/` | JKnobMan language & shortcut files (UTF-8 converted) |
| `tests/parity.py` | parity vs embedded thumbnails (secondary signal) |
| `tests/parity_jar.py` + `tests/Probe.java` | authoritative parity: runs the original jar headlessly |
| `ROADMAP.md` | milestone status, parity report, deviations |

## Parity testing

```sh
python3 tests/parity_jar.py [samples-dir] [jar] [knobman-bin]
```

Defaults expect the original distribution at `../JKnobMan132-jar/`
(`JKnobMan.jar` + `Samples/`). The Java probe needs a JDK/JRE with
`jdk.compiler` (single-file source launch); no GUI is created.

The reference Java source is not vendored; fetch it if needed:

```sh
git clone --depth 1 https://github.com/g200kg/KnobMan.git reference-java
```

## License & attribution

KnobMan-RS code: MIT.
Ported rendering math and resource files derive from JKnobMan
Copyright (c) 2012-2020 g200kg, MIT license (recovered source repository).
JKnobMan itself is freeware; this project is an independent rewrite.
