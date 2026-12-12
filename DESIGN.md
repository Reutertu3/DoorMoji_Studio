# DESIGN.md — DoorMoji Studio

DoorMoji Studio uses the design of OxideFPV, and through it the design of OxideGroundControl (OGC). The `DESIGN.md`
of OxideFPV and of OGC are the source of the palette, the type scale (B612), the radii, the three themes and the
touch sizes. This file gives only the changes for DoorMoji Studio. The tokens are in `src/ui/theme.rs`.

The text follows ASD-STE100 (Simplified Technical English).

## Direction

- An editor for one small screen: the preview of the display is the centre of the interface.
- The default theme is Dark. There is no video below the interface, so Glass has no function. It stays as an
  option for the family.
- No idle movement. The only continuous movements are the content of the display (scrolling text, animation) and
  the progress of a send.
- The phone is in portrait or landscape. The layout is one column.

## Tokens

The tokens of OxideFPV stay: `CONTROL_HEIGHT` 40, `ICON_BUTTON` 40, `BAR_HEIGHT` 48, `EDGE` 12, spacing, radii,
type scale, palettes. New tokens:

| Token | Value | Usage |
| --- | --- | --- |
| `SETTINGS_WIDTH` | 440 | The settings panel, centred below the bar. |
| `PREVIEW_MAX` | 720 | The maximum width of the preview and of the editor column. |
| `SWATCH` | 36 | A colour of the pixel editor. With 4 of spacing, a finger has 40. |
| `HANDLE` | 40 | The touch area of the resize handle of a layer (Compose). The handle shows as a 16 square. |
| `LABEL_COLUMN` | 128 | The label keyline of the rows (Size, Colours, Tool). |

The OSD tokens and `RAIL_WIDTH` of OxideFPV are not used.

## Layout

- **Bar**, `BAR_HEIGHT` 48, at the top. Left: the state annunciator (OFFLINE, SEARCHING, CONNECTING, PAIRING,
  CONNECTED, SENDING n %) and the name of the display as a caption. Right: Settings (menu symbol) and **Connect**
  (primary) or **Disconnect**.
- **Preview**: the 800 × 480 screen at the full column width, 5 : 3. It shows the content as the display does:
  text in B612 Bold, indexed images enlarged by whole numbers. In the Pixel tab, the preview is the drawing area
  with a light grid (white at 7 %). In the Compose tab, the preview shows the layers: a tap selects one, a drag
  moves it, a drag of the handle at its bottom right corner changes its size. The selected layer has a 2 outline in
  `command`. In the Sequence tab, the preview shows the selected screen, or plays the sequence with the transitions
  and the animations. The player controls and a progress bar are below the Order row.
- **Sequence full screen**: black, the screen as large as the window allows (5 : 3), the player controls below it.
  Back or **Close** goes back to the tab.
- **Tabs**: `theme::segmented` below the preview: Text, Pixel, Emotes, Image, Compose, Sequence. On a phone they use two
  lines.
- **Editor**: below the tabs. Rows with the label on `LABEL_COLUMN`.
- **Send area** at the bottom, full width: the last result (✔ in `engaged`, ⚠ in `warning`), the primary button
  **Send to DoorMoji**, and a caption when there is no connection.
- **Settings panel**: `theme::panel()`, `SETTINGS_WIDTH`, centred below the bar. Sections: Display (brightness),
  Connection (link, simulator address), Appearance (theme), About. Close at the top right. Back closes it.

## States

A state never uses colour alone: the annunciator has a word, a result has ✔ or ⚠ and a sentence.

| State | Colour |
| --- | --- |
| OFFLINE | `muted` |
| SEARCHING, CONNECTING, PAIRING | `caution` |
| CONNECTED | `engaged` |
| SENDING n % | `command` |

## The display

The display shows only content, with no interface. It has two of its own screens, in the colours of the Dark
theme:

- **Waiting**: "DoorMoji / Open DoorMoji Studio" in B612 Bold 56, `text` (#F7EDDC) on #10100C.
- **Pairing code**: the code in B612 Bold 56 in a panel (`surface` #272720, border `command` #F29C72, 3 px, radius
  8), above the content.
