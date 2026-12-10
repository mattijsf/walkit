# walkit

A Winamp skin engine, as a library. It loads classic (`.wsz`) and modern (`.wal`) skins, runs
their MAKI scripts, lays out their windows, and returns a draw list for each frame.

The engine draws nothing, reads no files, and plays no audio. The host supplies images, fonts,
input, and player state, and draws the commands on whatever renderer it has. Written in Rust,
with bindings for the web (wasm) and Android. Skin engine of [Andamp](https://andamp.nl).

Read the **[Guide & API reference](https://mattijsf.github.io/walkit/)** · Try the **[Live Web Demo](https://mattijsf.github.io/walkit/demo/)** (Winamp Modern, classic, or drop any `.wal` / `.wsz`)

![Winamp's base skin and Winamp Modern drawn by walkit](docs/public/winamp-skins.png)

## Quick start

Add the crate from [crates.io](https://crates.io/crates/walkit):

```bash
cargo add walkit
```

```rust
let mut rt = SkinRuntime::new(
    Box::new(LayeredFiles::new(Box::new(skin_files), Box::new(base_files))),
    Box::new(host), // implements SkinHost
    Box::new(FakePlayer::new(clock.clone())),
    SkinSetup::default(),
    clock,
);
rt.set_viewport(1080, 1920);
rt.load();

if rt.tick() {
    for (rect, commands) in rt.draw_windows() {
        // draw DrawCmd::Image, Fill, Text, Clip, Pixels, ...
    }
}
```

See the [Rust guide](https://mattijsf.github.io/walkit/rust/) for a complete host implementation
and [docs.rs](https://docs.rs/walkit) for the API reference.

## Targets and examples

[`examples/`](examples/) has a small runnable app for each target:

| Target | Package / build | Example |
| --- | --- | --- |
| Rust | [`crates/walkit`](crates/walkit) ([crates.io](https://crates.io/crates/walkit)) | [macOS SwiftUI app](examples/macos) |
| Web (wasm) | [`web/`](web/README.md) (`tools/web-build.sh`) | [Web page](examples/web) ([live demo](https://mattijsf.github.io/walkit/demo/)) |
| Android | [`android/`](android/README.md) (`nl.mattix.walkit:walkit` AAR) | [Android app](examples/android) |

To try the web example locally (needs `rustup target add wasm32-unknown-unknown`):

```bash
tools/web-pack.sh examples/web/walkit-web
python3 -m http.server -d examples 8000
# open http://127.0.0.1:8000/web/
```

For rendering skin screenshots from the command line without writing a host, see
[walkit-cli](https://github.com/mattijsf/walkit-cli).

## Building and testing

```bash
cargo build --release
tools/gate.sh            # formatting, clippy, tests
tools/web-build.sh       # wasm modules into web/dist/
```

Changes to the engine are checked against recorded execution traces; see
[ENGINEERING.md](ENGINEERING.md).

## Documentation

Guide and API reference: <https://mattijsf.github.io/walkit/> (sources in `docs/`).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
