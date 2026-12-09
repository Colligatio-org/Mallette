# Mallette

**English** · [简体中文](README.zh-CN.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [日本語](README.ja.md)

Offline developer toolbox for Windows: JSON, regex, encoding/hashing and timestamps in one native ~1.3 MB executable. Version 1.0.0-rc2, GPL-3.0-or-later.


## Screenshots

Windows 7 (build 7600), taken while testing a 20 MB document:

| | |
| --- | --- |
| ![Importing and formatting a 20 MB JSON](docs/win7-json.jpg) | ![About dialog](docs/win7-about.jpg) |
| Import and format a 20 MB JSON | About: version and license notice |
| ![SHA-256 of the test file](docs/win7-hash.jpg) | ![Timestamp conversion](docs/win7-timestamp.jpg) |
| Hash / Codec: SHA-256 | Timestamp: local and UTC |
| ![Live regex matching](docs/win7-regex.jpg) | |
| Regex: live matching, 98 hits in the visible part | |

## What is in the package

| Path | Description |
| --- | --- |
| `Mallette.exe` | The application. Single file, no installer, no runtime. |
| `README.md` | This document. |
| `README.zh-CN.md` | 简体中文 |
| `README.fr.md` | Français |
| `README.de.md` | Deutsch |
| `README.ja.md` | 日本語 |
| `LICENSE` | GNU General Public License v3, full text. |
| `CHANGELOG.md` | Version history. |
| `source/src/main.rs` | All application code (one file, no module split). |
| `source/Cargo.toml` | Dependencies: `winapi` 0.3 (feature-gated) and `regex` 1. |
| `source/Cargo.lock` | Locked dependency versions. |
| `source/.cargo/config.toml` | Static CRT link flags (`+crt-static`). |
| `source/build.ps1` | Release packaging: build, path remap, zip, SHA-256. |
| `source/build.rs` | Compiles the icon and the version resource with windres. |
| `source/src/mallette.rc` | Icon and VERSIONINFO definitions. |
| `source/src/mallette.ico` | Application icon, several resolutions. |

The `source/` directory is included because the GPL requires that recipients of the binary can also obtain the source.

## Build from source

Requirements: Rust stable and the GNU toolchain for Windows.

```powershell
rustup target add x86_64-pc-windows-gnu
cd <unzip dir>\Mallette-1.0.0-rc2-win64\source
cargo build --release
```

The repository pins Rust 1.77.0 in `rust-toolchain.toml`. Newer toolchains link against Windows 10 APIs and the result will not start on Windows 7, so do not bump it without testing on a real Windows 7 machine.

The icon and the VERSIONINFO block are compiled by `windres`, which ships with GNU binutils. If it is not on your `PATH`, point `WINDRES` at it or add the MinGW `bin` directory; without it the build still succeeds, but the executable gets no icon and no version fields.

Result: `target\release\mallette.exe`. Build through Cargo rather than calling `rustc` directly, otherwise the flags in `.cargo/config.toml` are ignored.

To rebuild a distributable archive:

```powershell
.\build.ps1
```

`build.ps1` passes `--remap-path-prefix=<your profile>=/build` at build time, so the dependency paths embedded in the binary carry no user name, and it refuses to package if that name still appears. Keep that flag out of `.cargo/config.toml`: that file is shipped with the source.

Release profile: `opt-level = "z"`, `lto = true`, `strip = true`, `panic = "abort"`, `codegen-units = 1`.

## Running

Windows 7 x64 and later. Double-click; nothing to install. No .NET, no VC++ redistributable, no WebView2. The binary links only system DLLs and never opens a network connection.

Four workspaces sit behind a tab strip, each keeping its own input, output and extra-parameter state.

| Workspace | What it does |
| --- | --- |
| **JSON** | Format (2-space indent) or minify, with a syntax-coloured code view and a collapsible **Tree** view. |
| **Regex** | Live matching with red highlighting and a match counter, debounced at 150 ms. |
| **Hash / Codec** | Base64, URL, MD5 and SHA-256 — hand-written, no crypto library. |
| **Timestamp** | Unix seconds ⇄ UTC/local date strings. |

Two UI languages, Chinese and English, switchable at runtime from the **Language** menu.

### JSON

Paste or import JSON into *Input*, press **Execute**.

- *Extra* empty → format with 2-space indentation.
- `compact` (or `压缩`) in *Extra* → minify: whitespace outside string literals is removed.
- Switch **Code** → **Tree** to browse the document as a tree, built for inputs up to 100 KB.

Formatting re-indents, it does not validate: malformed input is still re-flowed. Use the Tree view to confirm the structure parses.

### Regex

The roles are inverted here: *Input* holds the pattern, *Extra* holds the test text (or **Import** it).

Matching runs as you type with a 150 ms debounce; hits are painted red and counted in the status bar (`Live matches: N`), capped at 10,000. Press **Execute** to re-run on demand. Compile errors are reported in the status bar, not thrown.

The engine is Rust's [`regex`](https://docs.rs/regex): linear time, no backtracking, so no backreferences or look-around.

### Hash / Codec

*Input* is the text; the operation is selected by a case-insensitive substring match on *Extra*:

| In *Extra* | Operation |
| --- | --- |
| `md5` | MD5 of the input bytes → 32 lowercase hex |
| `sha256` | SHA-256 of the input bytes → 64 lowercase hex |
| `b64d` or `Base64解码` | Base64 decode |
| `urld` or `URL解码` | URL decode |
| `url` | URL encode |
| *(empty)* | Base64 encode (default) |

Input is treated as UTF-8; decoding is lossy because invalid sequences are replaced, so this workspace is for text, not binary payloads.

### Timestamp

*Input* is a number or a date string.

- **Number** → Unix seconds. Outputs `Local: …` and `UTC: …`; put `utc` or `local` in *Extra* to print only one.
- **Date string** (`YYYY-MM-DD HH:MM:SS`, `T` allowed) → Unix seconds, read as UTC if *Extra* contains `utc` or the string ends with `Z`, else as local time.

Milliseconds are not auto-detected. Local time uses the current Windows time-zone bias.

## Menus and shortcuts

| Where | Command | Effect |
| --- | --- | --- |
| File | Exit | Close the window |
| View | Always on Top | Toggle `WS_EX_TOPMOST`; remembered in `Mallette.ini` |
| Language | 中文 / English | Switch UI language |
| Tools | Get Current Timestamp | Fill *Input* with epoch seconds, show UTC and local renderings |
| Help | Instructions | Built-in cheat sheet |
| Help | About | Version, credits, disclaimer |

| Shortcut | Action |
| --- | --- |
| `Ctrl+Alt+L` | Show/hide the window from anywhere (global) |
| `Ctrl+Alt+T` | Toggle always-on-top (global) |
| `Esc` | Hide the window |

`Esc` and `Ctrl+Alt+L` hide the window; only **File → Exit** or the title-bar X ends the process.

## Configuration

`Mallette.ini` next to the executable, created on first run:

```ini
[ui]
topmost=0
```

That is the entire file. Language, window geometry and tab state reset on launch. Delete it to reset.

## Known limitations

- **The output pane is a custom-drawn read-only view** — no selection, no copy. Use **Export**.
- Lines longer than 1,024 bytes are hard-wrapped for display, and exports follow the wrapped view, so a very long minified JSON can gain line breaks.
- **JSON formatting does not validate**; the Tree view is the structural check.
- The Tree parser is minimal: `\uXXXX` escapes are not decoded, and the tree is disabled above 100 KB.
- Regex highlights are capped at 10,000 matches (the counter shows `10000+`).
- Timestamps are seconds only.
- Base64/URL decoding is UTF-8-lossy; binary round-trips are not supported.
- Import reads raw bytes as UTF-8 in 1 MiB chunks: no GBK/UTF-16 detection, no BOM stripping. Export is UTF-8 without BOM.
- No drag-and-drop, no tray icon, no single-instance lock, no recent-file list.
- A single font stack (`Microsoft YaHei` + `Consolas`) is assumed.

## License

Mallette is free software: redistribute and/or modify it under the **GNU General Public License, version 3 or any later version** — full text in [LICENSE](LICENSE).

Distributed in the hope that it is useful, but **WITHOUT ANY WARRANTY**; without even the implied warranty of merchantability or fitness for a particular purpose.

## Credits

Written in Rust with the [winapi](https://crates.io/crates/winapi) bindings and the [regex](https://crates.io/crates/regex) engine. No other third-party code is linked.

© 2026 Colligatio.
