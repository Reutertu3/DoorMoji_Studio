# Sequences on the DoorMoji

This document gave the plan to play sequences on the display. The firmware has it now: `PROTOCOL.md` of the
firmware is the specification of the frames. The sections below stay as the record of the plan; "Changes from the
plan" gives where the firmware is different.

The text follows ASD-STE100 (Simplified Technical English).

## Function

A sequence is a list of 1 to 64 screens. Each screen is a TEXT or an IMAGE payload, as in `PROTOCOL.md`. The
display shows the screens in order, or in a random order. Each screen has:

- A hold time: the time on the screen after the transition, 0.5 s to 24 h.
- A transition: the animation from the screen before to this screen.
- A transition time: 0 to 5000 ms.

In random order, the display never shows the same screen two times one after the other. An animated IMAGE plays
during its hold time.

## Status

| Part | Status |
| --- | --- |
| DoorMoji Studio: sequence builder, preview with transitions, presets, text history | Done |
| Format of a sequence (below) | Done: `src/sequence.rs`. The preset files use it. |
| Transitions, reference implementation | Done: `sequence::transition` in `src/sequence.rs` |
| Protocol frames SEQ_BEGIN, SEQ_STEP, SEQ_END | Done: `PROTOCOL.md` of the firmware, `Sequence::frames`, tests |
| Firmware: storage, playback, transitions | Done: `main/seq.c`, `main/player.c` |
| Simulator and tests | Done: `sim/test.c`, `sim/content_test.c`, `tests/simulator.rs` |
| DoorMoji Studio: send a sequence | `src/link.rs` sends a queue of frames (`begin_frames`, `take_outbox`). To do: the Send button of the Sequence page and a call of `take_outbox` in the interface loop. |

## Format of a sequence

All numbers are little endian. A preset file (`presets/<name>.dmseq` in the data folder of the app) holds exactly
these bytes.

| Offset | Size | Content |
| --- | --- | --- |
| 0 | 1 | Version: 1 |
| 1 | 1 | Flags. Bit 0: random order. |
| 2 | 2 | Step count *n*, 1 to 64 |
| 4 | 1 | Name length *m*, 0 to 64 |
| 5 | *m* | Name, UTF-8 |
| 5 + *m* | | *n* steps, one after the other |

One step:

| Offset | Size | Content |
| --- | --- | --- |
| 0 | 1 | Type: 0x01 TEXT or 0x02 IMAGE |
| 1 | 1 | Transition (table below) |
| 2 | 2 | Transition time in ms, 0 to 5000 |
| 4 | 4 | Hold time in ms, 500 to 86 400 000 |
| 8 | 4 | Payload length *L*, maximum 1 048 576 |
| 12 | *L* | The TEXT or IMAGE payload, as in `PROTOCOL.md` |

The transition of step 0 applies when the sequence starts again after the last step (in order) or when step 0
comes after another step (random).

## Transitions

`sequence::transition(kind, from, to, t)` in `src/sequence.rs` is the reference. Port it to C with the same
values. `t` goes from 0 to 1 in the transition time. At `t` = 0 the picture is the old screen, at `t` = 1 it is the
new screen.

| Code | Name | Effect | Values |
| --- | --- | --- | --- |
| 0 | Cut | The new screen at once. | |
| 1 | Fade | Cross-fade. | |
| 2 | Slide | The new screen pushes the old screen out to the left. | |
| 3 | Flip clock | 8 cards, split at the middle. The top half of each card falls down as the flap of a split-flap clock. The cards start one after the other. | 8 cards; card *i* starts at *t* = 0.3 *i* / 8 and flips in 0.7; a black line at the split and between the cards |
| 4 | Flip disc | 16 × 16 pixel discs turn about their vertical axis, in a wave from left to right. | Disc delay 0.6 × column / columns + (hash % 100) / 1000; flip time 0.3; black behind the discs |
| 5 | Dissolve | 16 × 16 pixel blocks change in a random order. | Block changes when hash(block) < *t* × 2³² |
| 6 | Blinds | 12 horizontal slats show the new screen from their top edge. | 40-pixel slats |

`hash` is the integer hash in `src/sequence.rs` (two multiplications and three shifts). The firmware can use another
random source: the order of the blocks does not have to be the same as in the app.

### Cost on the display

The panel reads the frame buffers from PSRAM all the time. `content.c` gives the limit: each changed pixel costs
PSRAM bandwidth three times. Thus the cost of a transition is the area that changes in each frame:

| Transition | Area that changes per frame | Note |
| --- | --- | --- |
| Cut | Full screen, one time | As now |
| Fade | Full screen | Most expensive. Use 8 to 12 steps, not one step per frame. |
| Slide | Full screen | A row copy (`memcpy`), no calculation per pixel |
| Flip clock | The flaps that move: about ¼ of the screen | Rows are scaled copies: one source row per target row |
| Flip disc | The discs that turn: a band of about ⅓ of the screen | |
| Dissolve | The blocks that change in this frame | Small area: use dirty rectangles |
| Blinds | One new row per slat per frame | Small area |

Start with 20 frames per second for transitions. Measure on the board with the panel clock of `config.h`. If the
picture shifts, lower the frame rate of the expensive transitions first.

## Changes from the plan

- SEQ_BEGIN erases only the header sector and the first data sector. Each SEQ_STEP erases the sectors that it
  needs. Thus no frame waits for the erase of 8 MB.
- The "active" flag is in the header sector of the partition, not in NVS. A TEXT or IMAGE clears it without an
  erase (a flash write can change bits from 1 to 0).
- The firmware reads the full sequence back from flash at SEQ_END and at power-on and compares the CRC-32.
- The parser accepts a frame of 1 048 576 + 14 bytes: a SEQ_STEP with a full payload.
- A transition uses three full-screen buffers (old picture, new picture, the picture on the screen): LVGL takes the
  old and the new picture with `lv_snapshot_take`. If the memory is not sufficient, the step shows with a cut.
- A fade changes the picture in 10 steps. The other transitions draw 20 pictures per second and change only the
  areas that move.
- The web API does not have the sequence types.

## Protocol (proposal)

A sequence can be larger than one frame (1 MB). Thus the app sends it in more than one frame. Each frame gets a
RESULT, as now.

| Type | Name | Direction |
| --- | --- | --- |
| 0x05 | SEQ_BEGIN | App → display |
| 0x06 | SEQ_STEP | App → display |
| 0x07 | SEQ_END | App → display |

### SEQ_BEGIN (0x05)

| Offset | Size | Content |
| --- | --- | --- |
| 0 | 4 | Total length of the sequence data (the format above) |
| 4 | 5 + *m* | The header of the sequence: version, flags, step count, name length, name |

The display erases the sequence partition and keeps the header. RESULT: OK, SIZE (too large for the partition),
FORMAT (version or count not correct).

### SEQ_STEP (0x06)

| Offset | Size | Content |
| --- | --- | --- |
| 0 | 2 | Step index, 0 to *n* − 1 |
| 2 | 12 + *L* | The step, as in the format above |

The steps come in order. The display checks the payload with the TEXT or IMAGE parser (`dm_text_parse`,
`dm_image_decode` without the frames). It writes the step to the partition. RESULT: OK, FORMAT (wrong index, wrong
payload, no SEQ_BEGIN before), SIZE.

### SEQ_END (0x07)

| Offset | Size | Content |
| --- | --- | --- |
| 0 | 4 | CRC-32 of the full sequence data |

The display compares the CRC, marks the sequence as valid and starts it. RESULT: OK, CRC, FORMAT (steps missing).

### Rules

- A TEXT or IMAGE frame stops the sequence and shows that content, as now. The sequence stays in the partition, but
  the display does not play it after power-on.
- A quick status of the touch menu also stops the sequence.
- A SEQ_BEGIN stops the playback before the display erases the partition.
- If the link breaks before SEQ_END, the display keeps the content or the sequence that it showed before.
- An old firmware answers FORMAT to type 0x05. The app then tells the user to update the firmware.
- Web API: `POST /api/send?type=5`, `6` and `7` can carry the same payloads. This is optional.

## Firmware work

### Storage

- New partition `sequence`, type data, subtype 0x41, size 0x800000 (8 MB). The 16 MB flash has space for it after
  `content`.
- First sector: a header with magic, length, CRC-32 and a "valid" flag. The sequence data starts at the second
  sector.
- Keep in NVS which content is active: the last TEXT or IMAGE (`content`), or the sequence. At power-on, play the
  sequence only when it is active and valid.
- Flash writes stop the PSRAM cache for a short time. `CONFIG_SPIRAM_XIP_FROM_PSRAM` is set, thus the panel DMA
  continues (see `sdkconfig.defaults`). Write in pieces of 4 KB.

### Playback

- A new module, for example `main/sequence.c`. It reads one step at a time from the partition. It does not keep the
  full sequence in RAM.
- Memory: the canvas (750 KB), a second 800 × 480 RGB565 buffer for the new screen (750 KB), the decoded IMAGE of
  the new step (maximum 3 MB), and the receive buffer (maximum 1 MB). This fits in the 8 MB PSRAM together with the
  two frame buffers (1.5 MB).
- Order of work at the end of the hold time:
  1. Read the next step. Decode it (IMAGE) or make its font (TEXT).
  2. Draw its first picture into the second buffer.
  3. Run the transition from the canvas to the second buffer, into the canvas. Use an `lv_timer`.
  4. Free the data of the old step. Continue as `content_apply` does now: animation timer for an IMAGE, the label
     for a TEXT.
- TEXT steps: the transition needs the text as pixels. Enable `CONFIG_LV_USE_SNAPSHOT` and use
  `lv_snapshot_take_to_buf` on the label, or draw the text with `lv_draw_label` into the second buffer.
- Random order: xorshift32 as in `sequence::next`, seeded from `esp_random()`. Never the same step two times one
  after the other.
- Screen off (`content_sleep`): pause the timers and the hold time.
- Status for the menu and the web page: "Sequence: name, step i of n".

### Simulator and tests

- `sim/`: the same `sequence.c` with a file in place of the partition.
- `sim/test.c`: the parsers of the three frames (good data, cut data, wrong index, wrong CRC), and the random order
  (no repeat).
- `tests/simulator.rs` in DoorMoji Studio: send a sequence of three steps and check the three RESULTs plus OK for
  SEQ_END.

## DoorMoji Studio work after the firmware

- `src/proto.rs`: `SEQ_BEGIN`, `SEQ_STEP`, `SEQ_END` and functions that make the frames from a `Sequence`. Tests.
- `src/link.rs`: a queue of frames. The app sends the next frame after the RESULT OK of the frame before. It stops
  at the first error. The bar shows the progress over all frames.
- `src/ui/mod.rs`: the Send button of the Sequence tab sends the sequence. FORMAT for SEQ_BEGIN gives the message
  "Update the DoorMoji firmware to play sequences."
- `README.md` and this document: change the status.
