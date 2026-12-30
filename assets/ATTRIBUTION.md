# Icon attribution

The microphone glyph is `ic_fluent_mic_24_filled` from **Fluent UI System Icons**
(<https://github.com/microsoft/fluentui-system-icons>), MIT licensed, (c) Microsoft
Corporation. `source_mic.svg` is that glyph, unchanged, so the raster files can be
re-made without hunting for it.

The tiles, gradients and the rendered files (`icon-live.png`, `icon-idle.png`,
`icon-think.png`, the `-32` copies and `loudkey.ico`) are derived from that glyph and
are covered by this repository's Apache-2.0 licence.

`loudkey.ico` holds 16 / 24 / 32 / 48 / 64 / 128 / 256 px frames. The three state images
are used by the tray icon and the window: green while it hears you, grey otherwise.
To change the look, render `source_mic.svg` on a transparent background at 256 px,
recolor, and rebuild the `.ico` (any image editor, or Pillow's `append_images`).
