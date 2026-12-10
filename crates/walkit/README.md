# walkit

A Winamp skin engine, as a library. It loads classic (`.wsz`) and modern (`.wal`) skins, runs
their MAKI scripts, lays out their windows, and returns a draw list for each frame.

The engine draws nothing, reads no files, and plays no audio. The host supplies images, fonts,
input, and player state, and draws the commands on whatever renderer it has.

![Winamp's base skin and Winamp Modern drawn by walkit](https://mattijsf.github.io/walkit/winamp-skins.png)

## Quick start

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

## Features

- `truetype`: TrueType text drawn as Windows draws it, for hosts that draw their own letters
  (uses [skrifa](https://crates.io/crates/skrifa)).

## Documentation

- Guide: <https://mattijsf.github.io/walkit/>
- Live web demo: <https://mattijsf.github.io/walkit/demo/>
- API reference: <https://docs.rs/walkit>

Source, Android library, web build, and example apps: <https://github.com/mattijsf/walkit>.

## License

GPL-3.0-or-later.
