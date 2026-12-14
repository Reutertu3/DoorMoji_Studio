# CLAUDE.md — DoorMoji Studio

Instructions for AI coding agents that work on DoorMoji Studio. The text follows ASD-STE100 (Simplified Technical
English).

## Before you change the code

1. Read [README.md](README.md).
2. Before UI work, read [DESIGN.md](DESIGN.md) and the `DESIGN.md` of OxideFPV. Use the tokens of
   `src/ui/theme.rs`. Add a missing value to DESIGN.md and to `theme.rs` in the same change.
3. Before protocol work, read `PROTOCOL.md` of the DoorMoji firmware
   (`/home/work/esp-idf/Projects/2026/DoorMoji`).

## Rules

- Write all documentation in ASD-STE100 style.
- Format with `cargo fmt` (120 columns). Keep `cargo clippy --all-targets --features desktop` free of warnings.
- Platform-neutral code (`src/` without `src/android/`) must build and test on the computer.
- A protocol change has four parts: `src/proto.rs`, `main/proto.c` of the firmware, the tests of the two, and
  `PROTOCOL.md`. Do them in one change.
- Add a test for each protocol, parser or conversion change.
- `src/effects.rs` follows `main/effect.c` of the firmware. Change the two together; the checksum test in
  `src/effects.rs` and in `sim/test.c` must have the same value.
- Do not use `unwrap` on data from Bluetooth, the network or a file.
- Write comments only for intent that the code cannot show.
- Each JNI function in `src/android/mod.rs` has a `native` declaration in `Native.java`. Each static method of
  `Native.java` that Rust calls keeps its name and signature.
- Code from OxideFPV is allowed (same author, same licences).

## Build and test

```sh
cargo test && cargo clippy --all-targets --features desktop
cargo run --features desktop                 # desktop test bench (needs the simulator)
DOORMOJI_SIM=127.0.0.1:7777 cargo test --test simulator   # end-to-end, simulator must run
./build.sh --debug --install                 # arm64 debug APK to a connected phone
adb logcat -s doormoji                       # the log of the Rust code
```

The simulator is in the firmware project: `sim/build/doormoji-sim`. Add `SDL_VIDEODRIVER=offscreen` to run it
without a window.

The computer has no Android target for Rust. To check `src/android/` there, copy the crate, move the Android
dependencies to `[target.'cfg(unix)'.dependencies]`, remove the `cfg` of `mod android` and run `cargo clippy`.
