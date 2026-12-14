# DoorMoji Studio

DoorMoji Studio is the companion app of DoorMoji, a 5-inch door display. Use it to send text, pixel art, emotes,
images and animated GIFs to the display over Bluetooth LE. It is an Android app. It is a loose part of the Oxide
family and uses the design of OxideFPV.

The text follows ASD-STE100 (Simplified Technical English).

<p>
  <img src="docs/app-text.png" width="160" alt="Screen page, Text mode">
  <img src="docs/app-pixel.png" width="160" alt="Screen page, Pixel mode">
  <img src="docs/app-layers.png" width="160" alt="Screen page, Layers mode">
  <img src="docs/app-sequence.png" width="160" alt="Sequence page">
  <img src="docs/app-settings.png" width="160" alt="Settings page">
</p>

The screenshots come from the desktop test bench
(`DOORMOJI_VIEW=sequence DOORMOJI_SHOT=docs/app-sequence.png cargo run --features desktop`).

## Function

The app has three pages. The bottom navigation selects them.

### Screen

Make one screen and send it. The preview at the top shows the 800 × 480 screen of the display as the display shows
it. It stays at its place while you edit below it. Select one of four modes below the preview:

| Mode | Function |
| --- | --- |
| Text | Text with a size from 24 to 400 pixels, a text colour and a background colour. A long text can scroll in one line. **Quick texts** gives the last 20 texts that you sent (with their size and colours) and frequent texts. |
| Pixel | A pixel editor on the preview: 16 colours, pen, fill, erase, **Undo**. Grids: 16 × 16, 32 × 32, 20 × 12, 40 × 24. **Start from an emote**: 132 built-in pixel emotes in 11 groups (Moods, Retro games, Sci-fi, 80s & 90s, Party & seasons, Food & drinks, Flags, Pop culture, Animals, Weather, Signs). Tap a group to show its emotes. All are original designs; the flags show the national flags. |
| Image | PNG, JPEG, WebP, BMP and GIF (with animation). **Fit** shows the full image. **Fill** fills the screen and cuts two edges. |
| Layers | Text, emotes and your drawing as layers on one screen. Tap a layer to select it. Drag a layer to move it. Drag its corner, or use **Size**, to change its size. The app makes one image from the layers. |

- **Effects** (below the editor of each mode; tap the header to open it) puts up to two animations above the screen. **First effect** and
  **Second effect**: Snow, Fireworks, Sparkle or Fairy lights, each with its **Amount** (how many particles, 1 to 10).
  **Combinations** sets both: Christmas (snow and fairy lights) or New Year (fireworks and sparkle). The display
  cannot draw more than two effects at a good frame rate. The display draws the effect live; the preview shows the same particles
  (`src/effects.rs` and `main/effect.c` of the firmware are the same simulation). An old firmware cannot show
  effects: the app then tells you to update the firmware.
- **Send to DoorMoji** sends the screen in the preview. The bar at the top shows the progress.
- **Add to sequence** adds the screen in the preview to the end of the sequence.
- **Clear**, **Remove** and **Delete** ask for a second tap ("Confirm?").

### Sequence

Screens one after the other: in order or random, with a time and a transition for each screen (Cut, Fade, Slide,
Flip clock, Flip disc, Dissolve, Blinds).

- The preview plays the sequence with the transitions and the animations: Previous, Play or Pause, Next, Stop and
  Full screen. Turn the phone for a larger picture. Back closes the full screen.
- **Real times in the preview** uses the times of the screens. Without it, each screen stays 2 s at most.
- **Presets** keeps sequences on the phone.
- **Saved screens** (below the effects on the Screen page) keeps a Text, Pixel or Layers screen with its effects.
  **Load** opens it again in its editor, so that you can change it. Images are not kept there: add the image to a
  sequence and save the sequence.
- **Edit** (in the row of a screen) opens the screen in its editor on the Screen page. **Update screen** puts the
  changed screen back into the sequence. **Cancel** keeps the old screen.
- **Send sequence** sends the sequence to the display. The display keeps it and plays it, also after a power
  cycle. The bar at the top shows the progress of each screen. An old firmware cannot play sequences: the app
  then tells you to update the firmware.

### Settings

- **Display**: the name of the display (1 to 24 characters), the brightness and a new PIN.
- **Quick statuses**: the six buttons of the touch menu. Select a button, give it a label, then push **Save the
  Screen page here**. **Back to the built-in one** restores the button.
- **Connection**: **Connect automatically**. The app connects again after a lost link, and connects to the known
  display at start. On the desktop, the address of the simulator.
- **Appearance**: the theme (Dark, Bright, Glass) and the language (English, Deutsch).
- **PIN** sets the PIN of the Settings page of the touch menu and of the web page of the display: 4 to 8 digits.
  The old PIN is not necessary, because only a paired phone can send it. The display keeps the PIN after a power
  cycle.

The app makes a large image smaller until it fits in the memory of the display (3 MB) and in one message (1 MB).
It does not enlarge small images: the display does that by whole numbers, so the pixels stay sharp.

### First connection

1. Switch on the DoorMoji.
2. In the first 2 minutes, push **Connect** in the app.
3. Android asks for a code. The DoorMoji shows the code. Type it.

After this, the phone connects without a code. A new phone can pair only in the first 2 minutes after power-on, or
when no phone is paired.

## Structure

The protocol, the image conversion, the link and the interface (egui) are plain Rust. They build and run on the
computer. Only `src/android/` and `android/` are specific to Android, and `src/web.rs` and `web/` to the browser.

| Path | Content |
| --- | --- |
| `src/proto.rs` | The protocol (`PROTOCOL.md` of the DoorMoji firmware) |
| `src/media.rs` | Image files to an indexed image: scale, crop, palette (exact colours or NeuQuant) |
| `src/scene.rs` | The layers of the Compose tab and the image made from them |
| `src/sequence.rs` | Sequences: the format of the presets, the order and the transitions |
| `src/effects.rs` | The effects (snow, fireworks, sparkle, fairy lights): the same particles as `main/effect.c` of the firmware |
| `src/emotes.rs` | The built-in emotes and the 16 colours of the pixel editor |
| `src/link.rs` | The link state; TCP to the simulator |
| `src/store.rs` | Settings, history and presets: files, or the local storage of the browser |
| `src/ui/` | The interface: `mod.rs` (state, bar, navigation, Settings), `screen.rs` (Screen page), `sequence_page.rs` (Sequence page). `theme.rs` holds the design tokens and widgets of OxideFPV. |
| `src/android/` | JNI, EGL and the render loop (from OxideFPV) |
| `src/bin/desktop.rs` | The desktop test bench |
| `src/web.rs`, `web/`, `web.sh` | The browser version: the display serves it at `/studio/`. The link is HTTP (`POST /api/frame`). |
| `android/` | The Java part: activity, Bluetooth LE (`Ble.java`), manifest, resources |
| `tests/simulator.rs` | End-to-end test with the DoorMoji simulator |

## Test on the computer

You do not need a phone or a display. The DoorMoji firmware project has a simulator that runs the firmware code in
a window.

1. Run the tests:

   ```sh
   cargo test
   ```

2. Build and start the simulator (in the DoorMoji firmware project):

   ```sh
   cmake -S sim -B sim/build && cmake --build sim/build -j
   sim/build/doormoji-sim
   ```

3. Start the desktop test bench:

   ```sh
   cargo run --features desktop
   ```

4. Push **Connect**. The test bench connects to `127.0.0.1:7777`.

To send an image, drop the file on the window, or type its path in the **Image** tab.

### End-to-end test

The simulator must run. Then:

```sh
DOORMOJI_SIM=127.0.0.1:7777 cargo test --test simulator -- --nocapture
```

Without `DOORMOJI_SIM`, this test does nothing.

### Android emulator

The emulator has no Bluetooth link to a DoorMoji.

1. Install the app on the emulator: `./build.sh --emulator --install`.
The Android app has no simulator link. Use the emulator to test the interface and the keyboard only. To test the
link, use the desktop test bench.

## Build the APK

The build uses no Gradle. `build.sh` calls cargo, javac, d8, aapt2, zipalign and apksigner.

You need:

- Rust with rustup and the Android targets:

  ```sh
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  ```

- The Android SDK with build-tools, the platform 34 and the NDK:

  ```sh
  sdkmanager "platforms;android-34" "build-tools;34.0.0" "ndk;27.2.12479018"
  ```

- JDK 17.

Then:

```sh
./build.sh                    # release APK, arm64-v8a and armeabi-v7a: target/apk/DoorMojiStudio.apk
./build.sh --debug --install  # arm64 debug APK to a connected phone
./build.sh --emulator         # x86_64, for the emulator
adb logcat -s doormoji        # the log of the Rust code
```

`ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` and `ANDROID_PLATFORM` select other installations.

GitHub Actions ([.github/workflows/apk.yml](.github/workflows/apk.yml)) builds the release APK for each push to
`main` and each pull request. The APK is an artifact of the run. A tag `v*` also makes a release with the APK. For a
stable signature, set the secrets `DOORMOJI_KEYSTORE_B64` (`base64 -w0 release.keystore`), `DOORMOJI_KEYSTORE_PASS`,
`DOORMOJI_KEY_ALIAS` and `DOORMOJI_KEY_PASS`. Without them, a push fails; a pull request uses a new debug key.

## Build the browser version

The display serves DoorMoji Studio at `http://<display>/studio/` from its flash partition `studio`. The browser
version is the same interface, with WebGL and the link over HTTP. It uses the login of the web page of the display.

```sh
./web.sh /home/work/esp-idf/Projects/2026/DoorMoji/studio-web   # then `idf.py flash` in the firmware project
```

`web.sh` needs the Rust target `wasm32-unknown-unknown` (Arch Linux: package `rust-wasm`) and `wasm-bindgen-cli` in
the version of `wasm-bindgen` in `Cargo.lock` (`cargo install wasm-bindgen-cli --version 0.2.130 --locked`).

To test it on the computer, start the simulator with the image of the partition:
`sim/build/doormoji-sim --studio build/studio.bin`, log in on `http://127.0.0.1:8780`, then open
`http://127.0.0.1:8780/studio/`.

## Known limits

- The APK was not built yet on the development computer: it has no NDK and no rustup. The Android Rust code passes
  `cargo clippy` on the computer, and the Java code compiles against `android-34`.
- The Bluetooth code was not tested with a display yet.
- A screen has two effects at most: the display cannot draw more at a good frame rate. One effect at amount 6 gives
  20 (snow) to 28 (fireworks, sparkle, fairy lights) frames per second.
- The app does not keep the pixel drawings after it closes.
- The browser version keeps the settings, the history and the presets in the local storage of the browser (about
  5 MB for each address of the display). A preset with many images can be too large: the app then tells it. It
  loads images on the interface thread, so a large GIF stops the interface for a short time.

## Licence

Apache-2.0 OR GPL-3.0-only, as OxideFPV. The B612 fonts: SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).
