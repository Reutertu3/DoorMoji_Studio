<div align="center">

# DoorMoji Studio

**The companion app of the [DoorMoji](https://github.com/Reutertu3/DoorMoji) door display.**

Make text, pixel art, images and animations on your phone. Send them to the display over Bluetooth LE.

[![Release](https://img.shields.io/github/v/release/Reutertu3/DoorMoji_Studio)](https://github.com/Reutertu3/DoorMoji_Studio/releases)
[![APK](https://github.com/Reutertu3/DoorMoji_Studio/actions/workflows/apk.yml/badge.svg)](https://github.com/Reutertu3/DoorMoji_Studio/actions/workflows/apk.yml)
[![Licence](https://img.shields.io/badge/licence-Apache%202.0%20%2F%20GPL%203.0-blue)](#licence)

[![DoorMoji: the display and DoorMoji Studio](https://raw.githubusercontent.com/Reutertu3/DoorMoji/main/docs/reel.webp)](https://github.com/Reutertu3/DoorMoji/releases/download/v0.2.0/doormoji-reel.mp4)

*The first 20 seconds of the reel. Click it to see the full reel (85 s).*

</div>

## Contents

- [Features](#features)
- [Get started](#get-started)
- [Screen page](#screen-page)
- [Sequence page](#sequence-page)
- [Settings page](#settings-page)
- [Browser version](#browser-version)
- [Test on the computer](#test-on-the-computer)
- [Build the APK](#build-the-apk)
- [Project structure](#project-structure)
- [Known limits](#known-limits)
- [Licence](#licence)

## Features

| | |
| :--- | :--- |
| 🔤 **Text** | 24 to 400 px, text colour and background colour. A long text can scroll. |
| 👾 **Pixel editor** | 16 colours, 4 grids, and 132 built-in emotes in 11 groups. |
| 🖼️ **Images** | PNG, JPEG, WebP, BMP and animated GIF. |
| 🧩 **Layers** | Text, emotes and drawings on one screen. |
| ❄️ **Effects** | Snow, fireworks, sparkle and fairy lights. Two effects on one screen. |
| 🎞️ **Sequences** | Screens one after the other, with 7 transitions. Edit a screen in the sequence. |
| ⭐ **Quick statuses** | Put your own screens on the six buttons of the display. |
| 🎨 **Screen colours** | Correct the colours of the panel: saturation, contrast, gamma, RGB gain. |
| 🔄 **Auto-connect** | The app connects again automatically after a lost link. |
| 🌐 **Languages** | English and German. |

<table>
  <tr>
    <td><img src="docs/app-text.png" alt="Text"></td>
    <td><img src="docs/app-effect.png" alt="Effects"></td>
    <td><img src="docs/app-pixel.png" alt="Pixel editor"></td>
    <td><img src="docs/app-layers.png" alt="Layers"></td>
    <td><img src="docs/app-sequence.png" alt="Sequence"></td>
    <td><img src="docs/app-settings.png" alt="Settings"></td>
  </tr>
  <tr>
    <td align="center">Text</td><td align="center">Effects</td><td align="center">Pixel</td>
    <td align="center">Layers</td><td align="center">Sequence</td><td align="center">Settings</td>
  </tr>
</table>

## Get started

1. Download `DoorMojiStudio-vX.Y.Z.apk` from the [releases](https://github.com/Reutertu3/DoorMoji_Studio/releases).
2. Install it on your Android phone.
3. Switch on the DoorMoji.
4. In the first 2 minutes, push **Connect** in the app.
5. Type the code that the display shows.
6. Type a text and push **Send**.

After the first connection, the phone connects without a code.

> [!NOTE]
> A new phone can pair only in the first 2 minutes after power-on, or when no phone is paired.
> To pair one more phone, use **Allow a new phone** on the Settings page of the display.

## Screen page

The preview at the top shows the screen as the display shows it. Select a mode below the preview:

| Mode | Function |
| :--- | :--- |
| **Text** | A text with a size, a text colour and a background colour. **Quick texts** has your last 20 texts. |
| **Pixel** | Draw on the preview with pen, fill and erase. **Start from an emote** opens the 132 emotes. |
| **Image** | Open an image file. **Fit** shows the full image. **Fill** fills the screen. |
| **Layers** | Put text, emotes and your drawing on one screen. Drag a layer to move it. Drag its corner to change its size. |

**Effects** is below the editor of each mode. It has two groups, **First effect** and **Second effect**. Each group
has the effect and its amount (1 little, 10 much). **Combinations** sets the two effects together, for example
Christmas.

| Button | Function |
| :--- | :--- |
| **Send** | Sends the screen to the display. |
| **Add to sequence** | Adds the screen to the end of the sequence. |
| **Saved screens** | Keeps a screen with its effects. **Load** opens it again. |

> [!TIP]
> **Clear**, **Remove** and **Delete** need a second tap. Thus you cannot delete a thing by accident.

## Sequence page

A sequence shows screens one after the other, in order or in random order.

- Each screen has a time and a transition: Cut, Fade, Slide, Flip clock, Flip disc, Dissolve or Blinds.
- The preview plays the sequence with the transitions. Turn the phone for a larger picture.
- **Edit** opens a screen in its editor. **Update screen** puts it back. **Cancel** keeps the old screen.
- **Presets** keeps sequences on the phone.
- **Send sequence** sends the sequence. The display plays it, also after a power cycle.

## Settings page

| Group | Function |
| :--- | :--- |
| **Display** | The name of the display (1 to 24 characters), the brightness, a new PIN. |
| **Screen colours** | Saturation, contrast, gamma and the gain of red, green and blue. The display shows each change when you release the slider. **Reset** sets all values to 100 %. |
| **Quick statuses** | The six buttons of the display. Select a button, type a label, push **Save the Screen page here**. |
| **Connection** | **Connect automatically**. On the computer: the address of the simulator. |
| **Appearance** | The theme (Dark, Bright, Glass) and the language (English, Deutsch). |

- **Back to the built-in one** restores a quick status.
- The old PIN is not necessary to set a new PIN, because only a paired phone can send it.

> [!NOTE]
> The app makes a large image smaller until it fits into the memory of the display (3 MB) and into one message
> (1 MB). It does not enlarge small images. The display enlarges them by whole numbers, so the pixels stay sharp.

## Browser version

The display can serve the same app at `http://<display>/studio/`. The browser version uses HTTP in place of
Bluetooth, and the login of the web page of the display.

```sh
./web.sh /path/to/DoorMoji/studio-web   # then idf.py flash in the firmware project
```

<details>
<summary><b>Requirements</b></summary>

- The Rust target `wasm32-unknown-unknown` (Arch Linux: package `rust-wasm`).
- `wasm-bindgen-cli` with the version of `wasm-bindgen` in `Cargo.lock`:

  ```sh
  cargo install wasm-bindgen-cli --version 0.2.130 --locked
  ```

To test it on the computer:

1. Start the simulator: `sim/build/doormoji-sim --studio build/studio.bin`.
2. Log in on `http://127.0.0.1:8780`.
3. Open `http://127.0.0.1:8780/studio/`.

</details>

## Test on the computer

You do not need a phone or a display. The [DoorMoji](https://github.com/Reutertu3/DoorMoji) firmware project has a
simulator.

1. Run the tests:

   ```sh
   cargo test
   ```

2. Start the simulator in the firmware project:

   ```sh
   cmake -S sim -B sim/build && cmake --build sim/build -j
   sim/build/doormoji-sim
   ```

3. Start the desktop test bench and push **Connect**:

   ```sh
   cargo run --features desktop
   ```

To send an image, drop the file on the window.

<details>
<summary><b>End-to-end test</b></summary>

The simulator must run.

```sh
DOORMOJI_SIM=127.0.0.1:7777 cargo test --test simulator -- --nocapture
```

Without `DOORMOJI_SIM`, this test does nothing.

</details>

<details>
<summary><b>Screenshots</b></summary>

The test bench can open a view, save a screenshot and stop:

```sh
DOORMOJI_VIEW=sequence DOORMOJI_SHOT=docs/app-sequence.png cargo run --features desktop
```

The views are `text`, `effect`, `pixel`, `image`, `layers`, `emotes`, `sequence` and `settings`.
`DOORMOJI_SIZE=1100x700` sets a different window size.

</details>

<details>
<summary><b>Android emulator</b></summary>

The emulator has no Bluetooth, and the Android app has no simulator link. Use the emulator only to test the
interface and the keyboard:

```sh
./build.sh --emulator --install
```

</details>

## Build the APK

Each [release](https://github.com/Reutertu3/DoorMoji_Studio/releases) has the APK. The build uses no Gradle:
`build.sh` calls cargo, javac, d8, aapt2, zipalign and apksigner.

```sh
./build.sh                    # release APK, arm64-v8a and armeabi-v7a
./build.sh --debug --install  # arm64 debug APK to a connected phone
adb logcat -s doormoji        # the log of the Rust code
```

<details>
<summary><b>Requirements</b></summary>

- Rust with rustup and the Android targets:

  ```sh
  rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
  ```

- The Android SDK with build-tools, platform 34 and the NDK:

  ```sh
  sdkmanager "platforms;android-34" "build-tools;34.0.0" "ndk;27.2.12479018"
  ```

- JDK 17.

`ANDROID_HOME`, `ANDROID_NDK_HOME`, `JAVA_HOME` and `ANDROID_PLATFORM` select different installations.

</details>

<details>
<summary><b>GitHub Actions</b></summary>

[apk.yml](.github/workflows/apk.yml) builds the APK for each push to `main` and each pull request. A tag `v*` also
makes a release.

For a stable signature, set these secrets:

| Secret | Value |
| :--- | :--- |
| `DOORMOJI_KEYSTORE_B64` | `base64 -w0 release.keystore` |
| `DOORMOJI_KEYSTORE_PASS` | The password of the keystore |
| `DOORMOJI_KEY_ALIAS` | The alias of the key |
| `DOORMOJI_KEY_PASS` | The password of the key |

Without the secrets, a push fails. A pull request uses a new debug key.

</details>

## Project structure

The interface (egui), the protocol and the image conversion are plain Rust. They run on the computer.
Only `src/android/` and `android/` are for Android. Only `src/web.rs` and `web/` are for the browser.

<details>
<summary><b>Files</b></summary>

| Path | Content |
| :--- | :--- |
| `src/proto.rs` | The protocol (`PROTOCOL.md` of the firmware) |
| `src/media.rs` | Image files to an indexed image |
| `src/scene.rs` | The layers and the image made from them |
| `src/sequence.rs` | Sequences, presets and transitions |
| `src/effects.rs` | The effects. The same simulation as `main/effect.c` of the firmware. |
| `src/emotes.rs` | The built-in emotes and the 16 colours |
| `src/link.rs` | The link state |
| `src/store.rs` | Settings, history and presets |
| `src/i18n.rs`, `src/i18n_de.rs` | The translation into German |
| `src/ui/` | The interface. `theme.rs` has the design tokens and the widgets ([DESIGN.md](DESIGN.md)). |
| `src/android/`, `android/` | JNI, render loop, Bluetooth LE, keyboard |
| `src/web.rs`, `web/`, `web.sh` | The browser version |
| `src/bin/desktop.rs` | The desktop test bench |
| `tests/simulator.rs` | The end-to-end test |

</details>

## Known limits

- A screen has two effects at most. With more effects, the display is too slow.
- The browser version keeps its data in the local storage of the browser (about 5 MB). A preset with many images
  can be too large. The app then shows a message.
- The browser version loads images on the interface thread. A large GIF stops the interface for a short time.

## Licence

- The app: Apache-2.0 OR GPL-3.0-only, as OxideFPV ([LICENSE-APACHE](LICENSE-APACHE), [LICENSE-GPL](LICENSE-GPL)).
- The B612 fonts: SIL Open Font License 1.1 (`assets/fonts/OFL.txt`).

DoorMoji Studio is a part of the Oxide family and uses the design of OxideFPV. The documentation follows ASD-STE100.
