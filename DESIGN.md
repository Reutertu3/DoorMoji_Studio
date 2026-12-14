# DESIGN.md — DoorMoji Studio

DoorMoji Studio uses the design of OxideFPV, and through it the design of OxideGroundControl (OGC). The `DESIGN.md`
of OxideFPV and of OGC are the source of the palette, the type scale (B612), the radii, the three themes and the
touch sizes. This file gives only the changes for DoorMoji Studio. The tokens are in `src/ui/theme.rs`.

The text follows ASD-STE100 (Simplified Technical English).

## Direction

- An editor for one small screen: the preview of the display is the centre of the interface. It keeps its place
  while the editor below it scrolls.
- One idea per page. The bottom navigation has three pages: **Screen** (make one screen and send it),
  **Sequence** (screens one after the other) and **Settings**.
- The action is always at the same place: the action bar above the navigation. Send uses the content that the
  preview shows. Nothing is sent from a page or a mode that is not visible.
- Labels go above their controls (`theme::field`). A phone has no width for a label column.
- A destructive action without undo asks for a second tap ("Confirm?" on the confirm fill, 4 s), as the vehicle
  commands of OGC. The pixel editor has Undo.
- The default theme is Dark. There is no video below the interface, so Glass has no function. It stays as an
  option for the family.
- No idle movement. The only continuous movements are the content of the display (scrolling text, animation,
  sequence preview) and the progress of a send.
- Portrait and landscape. From `WIDE_LAYOUT` the stage is a column at the left of the editor.

## Tokens

The tokens of OxideFPV stay: `CONTROL_HEIGHT` 40, `ICON_BUTTON` 40, `BAR_HEIGHT` 48, `EDGE` 12, spacing, radii,
type scale, palettes. New tokens:

| Token | Value | Usage |
| --- | --- | --- |
| `NAV_HEIGHT` | 56 | The bottom navigation: a 16 icon and a caption for each page. |
| `WIDE_LAYOUT` | 760 | From this content width, the stage is a column (55 %, maximum `PREVIEW_MAX` + 2 `EDGE`) at the left. |
| `PAGE_MAX` | 560 | The maximum width of an editor column and of the Settings page. |
| `PREVIEW_MAX` | 720 | The maximum width of the preview. |
| `STAGE_SHARE` | 0.45 | Above the editor, the stage takes this part of the free height at most. Thus the editor keeps room when the soft keyboard is open. |
| `SWATCH` | 36 | A colour of the pixel editor. With 4 of spacing, a finger has 40. |
| `EMOTE_TILE` | 64 | An emote in a gallery, 4 apart. |
| `HANDLE` | 40 | The touch area of the resize handle of a layer. The handle shows as a 16 square. |
| `THUMB` | 96 × 58 | The thumbnail of a screen in the sequence list (5 : 3). |
| `CONFIRM_TIME` | 4 s | The time of the confirm step of a destructive button. |
| `confirm_fill()` | #F0B24A | The fill of a button in its confirm step, with black text, in all themes (OGC). |

The OSD tokens and `RAIL_WIDTH` of OxideFPV are not used.

## Components

| Component | Notes |
| --- | --- |
| Icon (`theme::paint_icon`) | 16 × 16, 2 pt lines or filled shapes in the text colour: Close, Plus, Undo, Trash, Up, Down, Play, Pause, Previous, Next, Stop, Expand, Screen, Sequence, Settings. |
| Icon button (`theme::icon_button`) | `ICON_BUTTON` square, raised fill, control stroke. The name is the tooltip and the accessible name. Disabled: the icon in `muted` at 50 %. |
| Tool button (`theme::tool_button`) | `CONTROL_HEIGHT`, an icon before the label ("+ Text"). |
| Tabs (`theme::tabs`) | Equal parts over the full width, one row. Selected: command fill. For modes and for two or three options. |
| Segmented (`theme::segmented`) | Parts of 72 minimum that wrap. For tools and grids. |
| Field (`theme::field`) | The label as a caption in `muted` 4 above the control. |
| Group (`theme::group`) | A frame with a `hairline` stroke, the control radius and a margin of 3. The heading is strong text at the top. For the parts of a page that belong together: the two effects, the parts of Settings. |
| Navigation item (`theme::nav_item`) | Icon 18 below the top edge, caption 40 below it, `muted`. Selected: `command`, and a 3 rust line at the top edge. |
| Card (sequence screen) | 1 hairline frame, `radius_control`, padding 8. Selected: 2 `command` frame. |
| Progress bar | 8 high, `RADIUS_CONTROL`, with a caption below it. |

## Layout

- **Bar**, `BAR_HEIGHT` 48, at the top. Left: the state annunciator (OFFLINE, SEARCHING, CONNECTING, PAIRING,
  CONNECTED, SENDING n %) and the name of the display as a caption ("No display" when offline). Right: **Connect**
  (primary) or **Disconnect**.
- **Navigation**, `NAV_HEIGHT` 56, at the bottom: Screen, Sequence, Settings. Back goes to Screen.
- **Action bar**, above the navigation, `EDGE` padding: one status line (the last result with ✔ in `engaged` or ⚠
  in `warning`, a notice such as "Added as screen 3 of the sequence.", or "Connect to a DoorMoji to send."), then
  the buttons.
  - Screen: **Add to sequence** and the primary **Send to DoorMoji** in the rest of the width.
  - Sequence: the primary **Send sequence** in the full width.
- **Stage**: the preview, 5 : 3, at the full width (`PREVIEW_MAX` at most, and small enough that the controls below
  it fit in a wide window; above the editor, `STAGE_SHARE` of the free height at most). It shows the content as the display does: text in B612 Bold, indexed images enlarged
  by whole numbers.
- **Screen page**: the stage, then the modes as `theme::tabs`: Text, Pixel, Image, Layers. The editor of the mode
  scrolls below.
  - Text: the text field; Quick texts (the sent texts with their style, then the presets); Style (size, text
    colour, background, scroll in one line). "Clear the sent texts" confirms.
  - Pixel: the preview is the drawing area with a light grid (white at 7 %). Tools (Pen, Fill, Erase) with Undo and
    Clear (confirms) at the right; the 16 colours; Start from an emote (the gallery: the groups as `theme::segmented` chips, then the emotes of one group; an emote replaces the canvas);
    Canvas (grid, "Use the pen colour as background").
  - Image: Choose an image (Android) or a path and Load (desktop, also drop a file); the result; Placement (Fit or
    Fill, background).
  - Layers: the preview is the canvas. "+ Text", "+ Emote" (opens the gallery), "+ Drawing" (the Pixel canvas).
    A tap selects a layer, a drag moves it, a drag of the handle at its bottom right corner changes its size. The
    selected layer has a 2 outline in `command`. Selected layer: its text, size and colour; To front; Delete.
    Screen: background; "Remove all layers" confirms.
- **Sequence page**: the stage plays the sequence, with the transitions and the animations. Below it the transport:
  Previous, Play or Pause (in `command`), Next, Stop, Full screen; the progress bar and its caption ("Screen 2 of
  5", "Flip clock to screen 3", "3 screens · stopped"). The editor: Screens (cards: thumbnail, number and name,
  "Show for", then the transition and its time, Up, Down and Remove, which confirms); Playback (order, real times
  in the preview); Presets (save as, Load, Delete, which confirms).
- **Sequence full screen**: black, the screen as large as the window allows (5 : 3), the transport below it with
  Close in place of Full screen. Back also closes it.
- **Settings page**: one column of `PAGE_MAX`. Sections: Display (brightness, new PIN), Connection (link,
  simulator address), Appearance (theme), About.
- **Empty states** say what to do: "Type a text below", "Choose an image below", "No screens yet" with a button to
  the Screen page.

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
