# App icon prompts

One icon per look, and one per button style in Native. Wisp shows the icon for the look that's on
(src-tauri/src/app_icon.rs). The installed icon is the Wisp look's, since 2026-12-23.

## Rules (from Apple's app icon guidance and icon-design writing)

- One idea, few shapes: the straw-hat ghost, its scarf, the cloud puff and the sparkle. Nothing else.
- The silhouette is the identity and never changes between icons: only colours, the rim and the
  tile's surface do. It has to read as a shadow and at small sizes.
- A plain dark face behind the character (one soft glow at most) keeps the eye on it in every style.
- Crisp edges, no fine detail, no text, no scenery.

## The base

`design/icons/wisp-reference.png` is the Wisp look's icon (chosen 2026-12-14) at 1024x1024 on
Apple's grid. Attach it to every generation and generate every icon from it, never from another
generated one, so nothing drifts. Paste the base prompt with one style filled in.

Base prompt:

```
Edit the attached app icon. Keep the character exactly as it is: the same straw hat, the same round cream face with its two eyes, the same scarf, the same cloud puff and the same four-pointed sparkle, each with the same outline, size, angle and position. Keep the rounded-square tile exactly where it is, with the same plain white margin around it, at 1024x1024. Add, remove or reshape nothing: no extra accessories, characters, text, letters or scenery. Keep the same soft, clean illustration style with crisp edges. Change only the colours, the rim and the tile, as follows: [STYLE]
```

## Styles

Wisp: no prompt. It is the reference itself.

Azure:
```
The tile's face is deep indigo fading to midnight navy at the bottom, with a soft pale-cyan moonlight glow behind the character instead of the warm one, and the rim is cool moonlit silver instead of gold. The character is lit by moonlight: the hat is pale silvery straw with cool blue shading, the scarf is soft lavender, the cloud puff is pale icy blue, and the sparkle is bright cyan with a soft glow. The face stays cream-white with dark eyes.
```

Native (the same frame for all eleven; fill in the three blanks from the table):
```
The thin gold rim becomes a wide chunky game-interface bevel made of [MATERIAL], stepped like pixel art: lighter along the top and left edges, darker along the bottom and right, like a pressable block button. Inside it, the face of the tile is a dark recessed panel of [FACE], with the same soft warm glow behind the character. Keep any texture on the bevel faint. The character keeps its own colours exactly (straw hat, cream face, dark eyes, red scarf, cream cloud puff), and the sparkle is [SPARKLE].
```

| Style | [MATERIAL] | [FACE] | [SPARKLE] |
|---|---|---|---|
| Moss | mossy green stone (about #4F8A35) with faint darker speckles | deep forest green (about #1E3319) | red |
| Oak | honey oak wood (about #B07A3E) with faint grain lines | dark walnut brown (about #2B1A0F) | red |
| Birch | pale birch wood (about #D2B67E) with a few short dark bark dashes | dark warm grey-brown (about #2E281F) | red |
| Cherry | cherry-blossom pink wood (about #E29AB3) with faint grain lines | deep plum (about #3A1A27) | red |
| Sandstone | warm sand-tan stone (about #D4A35C) in faint horizontal bands | dark umber (about #33240F) | red |
| Snow | packed snow and pale blue ice (about #9FD0E8) with frost speckles | deep night blue (about #14233A) | red |
| Copper | polished orange copper (about #D2733A) with a tiny rivet in each corner | dark burnt brown (about #321B10) | red |
| Verdigris | teal-green oxidised copper (about #3A9F87) with faint patina streaks | deep teal (about #0F2C27) | red |
| Amethyst | violet crystal (about #8A58CC) with a few faint facets | deep purple (about #231536) | red |
| Crimson | deep red brick (about #A3322A) with faint mortar lines | dark oxblood (about #2A0D0B) | warm gold |
| Deepslate | dark blue-grey slate (about #4A5262) with faint chiselled cracks | near-black slate (about #15181D) | red |

Classic: no prompt. It keeps the plain ghost, which was the installed icon before (`classic.webp`).

## When they come back

Each is checked against the reference: the character's outline must line up with it, and the icon
must still read at 32 pixels. Then the surround is cut away, the tile squared to Apple's grid
(824-pixel tile, 100-pixel margin at 1024) and saved at 512 pixels as WebP (quality 90, about 20 KB)
in `src-tauri/icons/looks/` (`azure.webp`, `native-<style>.webp`).

The installed icon (every file in `src-tauri/icons/`, and `looks/wisp.webp`) is made from
`design/icons/wisp-app-icon.png`: the reference, its rim carried out to the exact tile macOS 26 and
later cut icons to. `pnpm tauri icon design/icons/wisp-app-icon.png --output <folder>` makes the .png
and .ico files; copy over the ones the folder here already has, but not its `icon.icns`. macOS puts
that one's small sizes on a dark tile of its own and breaks the rim, so `icon.icns` is made with
`iconutil` from 256 pixels and up only (`icon_128x128@2x`, `256x256`, `256x256@2x`, `512x512` and
`512x512@2x`), which macOS scales down cleanly.
