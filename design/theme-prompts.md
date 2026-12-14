# Wisp theme art: prompts

Four looks, picked in Settings, Appearance:

| Look | What it is | Art status |
|---|---|---|
| Classic | The current dashboard. | Done. Its startup stays as it is. |
| Wisp | The moonlit shrine: banner, parchment, lanterns. | Built. Needs: startup layers, parts sheet 2, icons (optional). |
| Azure | Wisp's world in cold moonlight: blue night, lavender petals, spirit flames. Own sidebar and buttons. | Needs everything below. |
| Native | Voxel materials, your own world turning slowly behind the app, button styles you pick. | Needs everything below. |

## Read first

**How to run these.** Use one chat per prompt in ChatGPT (or Gemini), and attach the files named under "Attach". If a sheet comes back with a fake checkerboard instead of real transparency, reply with: "Same image, but a real transparent background (alpha), no checkerboard, no backdrop colour."

**Rules for every prompt.** These are already written into each one; they're here so you can check what comes back.

- **Real transparency.** Every sheet needs a real transparent background, every part separate with empty space around it, seen straight on, and no baked-in drop shadows. I add shadows and glow in code so they can animate.
- **No text** unless the prompt asks for it.
- **Mojang's usage guidelines.** These matter for the sign-in approval:
  - "Minecraft" is never the main title on a screen.
  - No Minecraft logo, and no lettering in its stone style.
  - No creeper.
  - Nothing copied from the game's files: no textures, GUI, font or splash text.
  - No layout that copies the official launcher or the title screen.
  - Voxel looks and blocky materials are fine. Those are a genre, not Mojang's brand.
- **Animation is built in code.** Startup animations are made from layered stills moved in code, not from generated video. That keeps them crisp, a few hundred KB, skippable, and not "AI video" looking. Each startup section below gives a storyboard (what I build) and a layer sheet (what you generate).

**What to send back.** Drop the PNGs in the project folder like last time. Name them however you like; I'll cut them up.

---

## 1. Wisp

### 1.1 Wisp startup: storyboard (I build this)

About 2.6 seconds on a cold start. Skipped by any click or key, and a plain fade with reduced motion.

1. **0.0s.** Dark ink screen. A paper lantern on a cord swings down into the middle, unlit, and settles.
2. **0.4s.** It lights: the flame flickers on and warm light blooms outward. The blurred shrine scene appears where the light reaches.
3. **0.8s.** The ghost floats up beside the lantern, blinks once, and takes the cord.
4. **1.1s.** The letters W, I, S, P drop in one at a time like blocks being placed. Each lands with a small bounce and a dust puff. The moon rises behind them, the torii fades up behind S and P, and the red sparkle lands on the I.
5. **1.9s.** Petals drift across. The camera pushes forward into the scene as the wordmark flies to its spot at the top left, and the banner unrolls (that part exists already).
6. **2.6s.** Home.

### 1.2 Wisp startup: layer sheet

Attach: `Wisp Voxel Logo Collection.png`, `Moonlit Cherry Blossom Shrine.png`

```text
Using the attached "WISP" voxel wordmark (top left of the logo sheet) as the exact reference, redraw it as separate pieces for animation, in exactly the same pixel-art style, colours, outline and lighting. One PNG, 3:2, real transparent background (true alpha, no checkerboard), every piece separate with clear empty space around it, nothing overlapping, no text other than the letters, no drop shadows.

Pieces, in two rows:
Row 1: the letter W alone, the letter I alone (without its sparkle), the letter S alone, the letter P alone. Each letter complete and whole, including the parts that were hidden behind the moon, torii or leaves in the original. Same size as in the original wordmark, all sitting on one baseline.
Row 2: the pale moon disc alone (with its pixel cloud wisps separate beside it), the red torii gate alone, the red four-point sparkle alone, three red maple leaves (each separate), one small pink cherry-blossom cluster, three small cream pixel cloud puffs of different sizes.
Row 3: a small dust puff in warm cream and tan pixel art, drawn as 4 frames left to right: a tight little puff, then larger, then larger and breaking up, then nearly gone. All 4 frames the same canvas size.

Keep everything flat-lit from the upper left like the original. Palette only from the original: cream, toasted tan, dark brown outline, red, pink, pale moon gold.
```

### 1.3 Wisp parts sheet 2 (the controls still in Classic dress)

These cover text fields, search, checkboxes, radio buttons, sliders, progress, scrollbars, card frames and avatars.

Attach: `Shrine-Themed Pixel Art UI Assets.png`, `Moonlit Cherry Blossom Shrine.png`

```text
A second sprite sheet of game-interface parts for the same cozy shrine-themed launcher, matching the attached UI parts sheet exactly: same fine pixel-art style (each art pixel about 6 px), same dark walnut wood, cream parchment, ember red (#e5484d), warm amber (#f0a04b) and brass, same flat light from above. One PNG, 3:2, real transparent background (true alpha, no checkerboard), every part separate with clear empty space around it, straight-on view, no perspective, no drop shadows, no text, no icons on the parts.

1. Text field frame: a long recessed slot carved into dark walnut, about 8:1, pixel-stepped corners, a thin amber inner edge line, the inside dark and plain so it can stretch.
2. The same text field frame in a "focused" state: identical, but the inner edge line glowing warm amber.
3. Checkbox, empty: a small square dark wood frame (1:1) with a recessed dark centre.
4. Checkbox, ticked: the same frame with a bold ember-red brush-stroke tick painted across it.
5. Radio, off: a small round dark wood ring with a dark centre.
6. Radio, on: the same ring with a small glowing amber bead in the centre.
7. Slider track: a thin twisted cream-and-red rope, straight, about 20:1, plain repeating twist so it can tile.
8. Slider handle: a small round wooden bead with brass bands, seen from the front, 1:1.
9. Progress bar frame: a long thin dark wood rail with a recessed channel, about 14:1, pixel-stepped ends, empty channel.
10. Progress fill: a short seamless strip of glowing amber light with faint pixel sparks, about 6:1, tileable left to right.
11. Scrollbar thumb: a short vertical bamboo segment, about 1:4, with a node ring near each end; the middle plain so it can stretch.
12. Card frame corners: four small separate corner ornaments in thin brass with a tiny rivet (top left, top right, bottom left, bottom right), for the corners of dark cards.
13. Avatar frame: a round dark wood ring with a thin brass inner ring, 1:1, empty transparent centre.
14. Keyboard key cap: a small square cream paper key with a slightly darker bottom edge, 1:1, blank.
15. Tooltip tail: a small cream parchment triangle pointer, pointing down.
```

### 1.4 Wisp icon set (optional, but the biggest "instantly ours" win)

The current icons are thin line icons and look foreign next to the pixel art.

Attach: `Shrine-Themed Pixel Art UI Assets.png`

```text
A set of 24 matching pixel-art interface icons for a cozy shrine-themed game launcher, in the same pixel style as the attached sheet. Each icon drawn on a 16x16 pixel grid, scaled up 8x with crisp nearest-neighbour pixels (each icon 128x128 px), arranged in a 6x4 grid with generous empty space between them. Real transparent background (true alpha). Cream (#f4eee4) icons with a 1-pixel dark brown outline (#2a1d14) and a single ember red (#e5484d) or amber (#f0a04b) accent pixel cluster where noted. No text, no backgrounds behind icons.

Icons, in order:
1 home (a small torii gate), 2 instances (a wooden crate), 3 worlds (a small globe of pixel land and sea), 4 discover (a compass, red needle), 5 journal (a bound book with a ribbon, red ribbon), 6 friends (two small round ghosts), 7 settings (a gear), 8 search (magnifying glass), 9 notifications (a small wind chime, red paper strip), 10 play (a solid triangle), 11 download (arrow into a tray), 12 folder, 13 trash (small bin), 14 plus, 15 close (X), 16 chevron right, 17 cloud sync (a cloud with circular arrows), 18 server (a stacked server box with a red light), 19 skin (a small blocky figure outline), 20 screenshot (a camera), 21 mods (a jigsaw piece), 22 lantern (amber glow pixels), 23 link (two chain links), 24 more (three dots).
```

---

## 2. Azure

Wisp's own shrine in cold moonlight. The same world, a different hour and mood, with its own sidebar (a narrow hanging paper strip, icons only) and its own buttons (torn paper with a ribbon). The reference you sent sets the colour and vibe only. Its "MINECRAFT" title, edition picker and version picker don't carry over.

**Palette:**

| Role | Colour |
|---|---|
| Deep night | #0b1030 |
| Indigo | #161f4a |
| Slate blue | #2a3566 |
| Moon silver | #e3e9f6 |
| Spirit cyan | #7fd3ff |
| Lavender petals | #b9a3e3 |
| Lantern amber (the one warm note) | #f0b15a |

### 2.1 Azure: final mockup

Attach: your Azure reference image, plus a screenshot of the current Wisp Home (scene, banner and Play) so the layout carries over.

```text
A polished desktop app screenshot, 16:10, of "Wisp", a cozy fan-made game launcher, in its "Azure" theme. Use the first attached image for colour and mood only, and the second for the layout of the home screen.

The whole window is a moonlit pixel-art shrine scene at night: a voxel torii gate on stone steps, glowing paper lanterns, lavender cherry blossoms drifting, small cyan spirit flames (hitodama) floating near the lanterns, a large pale pixel moon (round, no face) in a deep indigo sky with soft blocky clouds. A small round white ghost with a woven straw hat and a lavender scarf sits on a mossy stone at the lower left, a little cyan flame hovering beside it.

Left edge: a narrow vertical sidebar shaped like a long hanging paper strip, hung from a cord with a knot at the top and a silver-blue tassel at the bottom, icons only (home, instances, worlds, discover, journal, friends, settings), drawn as small cream line icons. The current page's icon sits on a small torn moon-white paper tag that sticks out to the right of the strip.

Top left: the word "Wisp" in pale silver-blue voxel letters with a small cyan sparkle. Top right: a slim frosted search pill, a bell, and an account pill with a small blocky avatar.

Right half, vertically centred: small spaced capitals "CONTINUE YOUR WORLD" with thin lines either side, then a world name "Lantern Hollow" in a large elegant thin serif with wide letter spacing, then a quiet line "Survival · 26.3 · Played 2 h ago". Below it a wide torn-paper "Play" button in moon-white paper with ragged ends and a thin indigo ribbon trailing off one end into a curling swoosh, a cyan spirit flame following the ribbon's tip. Under the button two small frosted pills: the instance name with a chevron, and a friend "Juniper is hosting · Join".

Bottom: a row of four small frosted-indigo world cards labelled "Jump back in".

Palette: deep night #0b1030, indigo #161f4a, slate blue #2a3566, moon silver #e3e9f6, spirit cyan #7fd3ff, lavender #b9a3e3, with warm lantern amber #f0b15a only in the lanterns. Panels are frosted indigo glass with a fine silver hairline. Calm, elegant, cinematic, professional app UI, crisp readable text.

Do not write the word "Minecraft" anywhere. No edition or version dropdowns next to Play. No creeper. No logo other than "Wisp".
```

### 2.2 Azure scene (the background art)

This must keep the Wisp scene's layout exactly, so the ghost, lantern flicker and parallax line up without new code.

Attach: `Moonlit Cherry Blossom Shrine.png`

```text
Recolour and relight the attached pixel-art shrine scene into a cold moonlit blue night, keeping the composition, every object, its position, size and outline exactly the same. Same 16:9 framing and resolution.

Changes only: the sky becomes deep indigo (#0b1030 to #161f4a) with pale blue blocky clouds; the moon becomes pale silver-white (#e3e9f6) with a cool halo; cherry blossoms become lavender (#b9a3e3); stone becomes blue-grey slate; the torii keeps its red but deeper and cooler, lit by moonlight; foliage becomes deep teal-blue. Lantern windows stay warm amber (#f0b15a) as the only warm light. Add three or four small cyan spirit flames (#7fd3ff) floating near the lanterns and steps. Remove the ghost from the stone (I place it separately), leaving the stone empty.

No text, no UI, no logo, no characters.
```

### 2.3 Azure wordmark

Attach: `Wisp Voxel Logo Collection.png`

```text
Recolour the attached "WISP" voxel wordmark (top left of the sheet) for a cold moonlit theme, keeping the exact same letter shapes, pixel grid, pieces and layout. One PNG, real transparent background (true alpha).

Letter faces: pale moon silver (#e3e9f6) with a faint lavender shade at the bottom of each stroke. Letter sides (the 3D depth): deep indigo (#1b2350). Outline: near-black blue (#0b0f26). The moon behind: pale silver with a cool halo. The torii: deep cool red. The four-point sparkle on the I: spirit cyan (#7fd3ff). Maple leaves become lavender cherry petals. Cloud puffs: pale blue-grey.

Also, as a second separate item on the same sheet, the same Azure wordmark exploded into separate pieces exactly like this: the letters W, I, S, P each alone and complete; the moon alone; the torii alone; the sparkle alone; three petals; three cloud puffs. Everything separate with clear space between.
```

### 2.4 Azure parts sheet

Attach: `Shrine-Themed Pixel Art UI Assets.png`, your Azure reference image

```text
A sprite sheet of game-interface parts for the "Azure" moonlit theme of a cozy launcher, in the same fine pixel-art style as the first attached sheet (each art pixel about 6 px) and the colours and mood of the second attached image. One PNG, 3:2, real transparent background (true alpha), every part separate with clear empty space, straight-on view, flat cool light from above, no drop shadows, no text, no icons on the parts.

Palette: deep night #0b1030, indigo #161f4a, slate blue #2a3566, moon silver #e3e9f6, spirit cyan #7fd3ff, lavender #b9a3e3, silver metal, and warm amber #f0b15a only where noted.

1. Torn-paper button blank: moon-white paper, wide (about 4:1), both short ends ragged and torn in small pixel steps, faint blue-grey fibres, the middle plain so it can stretch.
2. Ribbon tail: a thin indigo ribbon that trails off to the right and curls into a loose swoosh, separate, so it can attach to the end of the paper button.
3. Secondary button blank: deep indigo lacquer plank, about 4:1, pixel-stepped corners, a thin silver trim line just inside the edge, plain middle.
4. Sidebar strip, in five separate pieces, all the same width (narrow, about 1:6 for the middle):
   a) a top knot: a silver-blue cord tied in a decorative knot with the cord rising above it;
   b) the strip's top end: moon-white paper, straight top edge;
   c) a seamless middle section of the same paper, plain, so it can repeat vertically;
   d) the strip's bottom end, cut to a shallow point;
   e) a silver-blue tassel hanging from a short cord.
5. Active tab tag: a small torn moon-white paper tag, about 2:1, with a punched hole and a short loop of indigo string on the left end.
6. Menu cloth panel: square, deep indigo woven fabric with a narrow stitched trim of silver-blue and lavender running round all four edges, pixel-stepped corners, plain even weave in the middle.
7. Toggle track: a short horizontal slot carved into dark slate stone (about 2.2:1), rounded pixel ends, inner shadow, empty.
8. Spirit flame, unlit: a small dim blue-grey ember in the shape of a teardrop flame, 1:1.3.
9. Spirit flame, lit: the same flame bright cyan (#7fd3ff) with a white core.
10. Divider cord: a thin twisted indigo-and-silver rope, straight, with a small knot in the middle, about 10:1.
11. Scroll rods: a long top rod of dark indigo lacquered wood with silver end caps and a cord rising in a shallow triangle from both ends (about 7:1), and the matching bottom rod with no cord (about 10:1).
12. Count seal: a small square lavender-violet hanko seal blank with slightly uneven ink edges and pixel-stepped corners, empty middle.
```

### 2.5 Azure ghost and poses

Attach: `Chibi Ghost with Straw Hat and Scarf.png`, `Warm Pixel Ghost Adventures.png`

```text
Recolour the attached ghost and its eight poses for a cold moonlit theme, keeping every pose, shape, size and outline exactly the same. One PNG for the eight poses (same 4x2 grid as the second attachment) and one PNG for the single ghost (same as the first attachment). Real transparent backgrounds (true alpha).

Changes only: the red scarf becomes lavender-violet (#9a84d6 with darker #6c5aa8 folds); the straw hat becomes a cooler moonlit straw (pale tan with blue-grey shading); the ghost's body stays white but with cool blue-grey shading instead of warm; props keep their colours but cooler (the lantern still glows warm amber). In each pose add one small cyan spirit flame (#7fd3ff) floating near the ghost.
```

### 2.6 Azure startup: storyboard and layers

Storyboard (I build it, about 2.6s):

1. **0.0s.** Deep indigo dark. Three cyan spirit flames drift in from the edges, flickering.
2. **0.6s.** They circle each other and speed up. As they pass the centre, they leave the letters W, I, S, P behind, materialising in a cold shimmer of moonlight and fine sparkles.
3. **1.3s.** The moon rises behind the letters with its halo, lavender petals start falling, and the torii fades up.
4. **1.9s.** The flames scatter into the scene, the wordmark flies to its spot at the top left, and the paper sidebar strip drops in on its cord and swings to rest.
5. **2.6s.** Home.

Layers: the exploded Azure wordmark from 2.3, plus this sheet. Attach your Azure reference image.

```text
A small sprite sheet for an animation, pixel art matching the attached image's colours and mood. One PNG, real transparent background (true alpha), all frames the same canvas size, separate with clear space, no text.

Row 1: a cyan spirit flame (hitodama, a teardrop flame with a white core and a short trailing tail), 6 frames of a looping flicker, left to right.
Row 2: a soft round moon halo glow in pale blue, alone (to sit behind the moon).
Row 3: five lavender cherry petals, each a different angle, separate.
Row 4: a burst of tiny white-cyan sparkles, 4 frames: appearing, full, fading, gone.
```

### 2.7 Azure sidebar (replaces the strip pieces in 2.4)

The first strip didn't work: its middle piece had its own top and bottom edges (a line at every repeat), a moon-white column was the brightest thing on a night screen, and Wisp's warm icons fought the paper.

Attach: `Azure Moonlit Pixel UI Sheet.png`

```text
A sprite sheet of sidebar parts for the "Azure" moonlit theme of a cozy game launcher, in the same fine pixel-art style and colours as the attached sheet (each art pixel about 6 px). One PNG, 3:2, real transparent background (true alpha), every part separate with clear empty space, straight-on view, flat cool moonlight from above, no drop shadows, no text.

Palette: deep night #0b1030, indigo #161f4a, slate blue #2a3566, moon silver #e3e9f6, spirit cyan #7fd3ff, lavender #b9a3e3, silver metal.

The sidebar is a narrow hanging banner of deep indigo washi paper, about 1:9 tall, hung from a rod, with icons down its middle.

1. Banner top: a short dark indigo lacquered rod with silver end caps, a little wider than the banner, with a silver-blue cord rising from both ends to a small decorative knot. The top of the paper hangs from the rod.
2. Banner middle, a seamless vertical tile (about 1:1.5): deep indigo washi paper with faint silver flecks, a thin stitched lavender-and-silver trim down both long sides, plain and even in the middle. Its top and bottom edges are cut perfectly straight and match each other exactly, so copies stacked vertically join with no visible seam, line, fold or change in shading.
3. Banner bottom: the same paper and side trim ending in a shallow V point, with a small silver-blue tassel hanging from the point.
4. Selected-page marker: a small square of moon-white paper (1:1) with torn edges, pinned at the top with a tiny silver pin, with a soft cyan glow around it, sized to sit behind one icon inside the banner.
5. Hover marker: the same square, faint: indigo paper one shade lighter than the banner, no glow.
6. Seven small pixel icons in moon silver (#e3e9f6) with a darker slate outline, 1:1, all the same line thickness, each on its own: a torii gate (home), a wooden crate (instances), a small globe (worlds), a compass (discover), a closed book (journal), two small ghost heads side by side (friends), a gear (settings).
7. The same seven icons again, lit: spirit cyan (#7fd3ff) with a white core and a faint glow, for the selected page.
```

### 2.8 Azure icon set

The same 24 icons as Wisp's set (1.4), in the same grid and order, so they cut the same way.

Attach: `Pixel-Art Shrine Icon Grid.png` (Wisp's icons, for the shapes) and `Azure Moonlit Pixel UI Sheet.png` (for the colours)

```text
A set of 24 matching pixel-art interface icons for the "Azure" moonlit theme of a cozy shrine-themed game launcher. Keep every icon's shape, size and position exactly as in the first attached sheet, and recolour them for a cold moonlit night like the second. Each icon on a 16x16 pixel grid, scaled up 8x with crisp nearest-neighbour pixels (each icon 128x128 px), arranged in a 6x4 grid with generous empty space between them. Real transparent background (true alpha), no checkerboard. Moon-silver (#e3e9f6) icons with a 1-pixel deep indigo outline (#0b1030) and cool slate-blue shading (#2a3566), with one accent where noted: spirit cyan (#7fd3ff) or lavender (#b9a3e3). Warm amber (#f0b15a) only on the lantern. No text, no backgrounds behind icons.

Icons, in order:
1 home (a small torii gate, deep cool red), 2 instances (a wooden crate in grey-blue moonlit wood), 3 worlds (a small globe of pixel land and sea, night colours), 4 discover (a compass, cyan needle), 5 journal (a bound book with a lavender ribbon), 6 friends (two small round ghosts with a tiny cyan flame), 7 settings (a gear), 8 search (magnifying glass), 9 notifications (a small wind chime with a lavender paper strip), 10 play (a solid triangle), 11 download (a cyan arrow into a tray), 12 folder (indigo with a lavender petal mark), 13 trash (small bin), 14 plus, 15 close (X, lavender), 16 chevron right, 17 cloud sync (a cloud with cyan circular arrows), 18 server (a stacked server box with a cyan light), 19 skin (a small blocky figure outline with a cyan spark), 20 screenshot (a camera), 21 mods (a jigsaw piece with a lavender corner), 22 lantern (amber glow pixels, the one warm icon), 23 link (two chain links, one cyan), 24 more (three dots).
```

---

## 3. Native

Voxel materials and your own world. The window background is a slow 360-degree turn around the exact spot where you last stood in your last world, like a title screen's turning scenery but inside the launcher. You can swap in your own pictures, and you can pick the button style.

**How the turning view works.** No art is needed for this.

- Wisp builds the 360 view from your save: where you stood, and the blocks around you.
- It renders that view using the game's textures already on your computer. Nothing from the game is shipped with Wisp.
- It renders once when you leave a world and keeps the picture.
- If there's no world yet, a default panorama from 3.5 is shown. You can also import any image.

**Guardrails specific to Native.** These keep it on the right side of Mojang's rules and the app review:

- It must not copy the game's title screen (big centred logo, a column of grey buttons, yellow splash text) or the official launcher's layout.
- No grey stone lettering.
- The headings font is an open pixel font, Pixelify Sans, not Minecraft's font.

### 3.1 Native: mockup

Attach: a screenshot of the current Wisp Home (for the layout logic)

```text
A polished desktop app screenshot, 16:10, of "Wisp", a fan-made game launcher, in its "Native" theme: chunky voxel materials over a living 3D world.

Background: a wide panoramic view of a voxel landscape at golden hour, seen from a player's eye height on a grassy hill: a cherry-blossom grove, a river, distant mountains, a small wooden house with a lit window, soft blocky clouds. The view is gently blurred at the edges with a dark vignette so the interface reads clearly.

Left edge: a slim column of square voxel icon buttons (home, instances, worlds, discover, journal, friends, settings), each a chunky bevelled block with a pixel icon; the current page's block is pressed in and glows green.

Bottom: a wide dark slate glass dock with chunky 2-pixel borders. In it, left: the last world as a card: a small square thumbnail, the name "Lantern Hollow" in a clean pixel font, and "Survival · 26.3 · Played 2 h ago" below. Centre: a big chunky green voxel "Play" button with a bevelled top highlight and a darker bottom edge, pixel-stepped corners. Right: two smaller voxel buttons "Instances" and "Friends (2)".

Top left: the word "Wisp" in chunky voxel letters with a fresh grass-green top face, warm oak-brown sides and a dark outline, a small red sparkle on the i. Top right: a compact account pill with a blocky avatar and a small "Change view" button with a camera icon.

Text in a clean readable pixel font for headings and a plain sans for small text. Bright, crisp, professional app UI.

Do not write the word "Minecraft" anywhere. No centred title logo, no column of grey menu buttons, no yellow splash text, no creeper, no grey stone lettering.
```

### 3.2 Native wordmark

Attach: `Wisp Voxel Logo Collection.png`

```text
Recolour the attached "WISP" voxel wordmark (top left of the sheet) for a bright daytime voxel theme, keeping the exact same letter shapes, pixel grid and layout. One PNG, real transparent background (true alpha).

Letter faces: fresh grass green (#6cbf4a) on the top faces and warm cream-white (#f4eee4) on the front faces. Letter sides (3D depth): warm oak brown (#8a5a32) with darker brown shading. Outline: dark brown (#2a1d14). The moon becomes a warm golden sun with a soft glow. The torii stays red. The sparkle on the I stays red. Maple leaves become fresh green leaves and pink blossoms.

Absolutely no grey stone colours or stone texture on the letters.

Also, separately on the same sheet: the same Native wordmark exploded into pieces (W, I, S, P each alone and complete; the sun alone; the torii alone; the sparkle alone; three leaves; three cloud puffs), all separate with clear space between.
```

### 3.3 Native button styles (you pick one in Settings)

One template, run once per material. Paste the template, then replace `[MATERIAL]` with one line from the list below. Every pack has the same parts in the same places, so I can cut them all the same way.

Template (attach nothing, or a previous pack once you have one, to keep the style consistent):

```text
A sprite sheet of game-interface parts in a chunky voxel style, material: [MATERIAL]. Pixel art, each art pixel about 6 px, bevelled like a block: a lighter highlight row along the top and left edge, a darker shadow row along the bottom and right edge, pixel-stepped corners. One PNG, 3:2, real transparent background (true alpha), every part separate with clear empty space, straight-on view, no perspective, no drop shadows, no text, no icons.

Parts, in this order:
1-4. A wide button blank (about 4:1) in four states, side by side: normal; hover (a little brighter, the top highlight stronger); pressed (the bevel inverted, looking pushed in, one pixel lower); disabled (desaturated and darker). Middles plain so they can stretch.
5-8. A square icon button (1:1) in the same four states.
9-10. A toggle: a short slot (about 2.2:1) with a small block knob at the left, off; and the same with the knob at the right and the slot lit with a soft glow, on.
11-12. A checkbox (1:1): empty; and ticked with a chunky pixel tick.
13-14. A slider: a long thin recessed track (about 20:1, plain middle) and a small block handle.
15. A panel frame: square, a thick border of the material with a recessed dark inner area, plain middle so it can stretch.
16. A text field frame: long (about 8:1), recessed, dark inside, plain middle.
17-18. A progress bar: a long recessed frame (about 14:1) and a short seamless fill strip (about 6:1) that tiles left to right.
19. A small tag for counts: a tiny square block (1:1), plain middle.
```

Materials, one per run:

1. **Moss (default).** Fresh green moss over dark earth: green top highlight, deep green shadows (#4f9a3a, #3a7a2a, highlight #8fd16a). The lit toggle glows light green.
2. **Oak.** Warm oak planks with fine horizontal grain (#b8874f, shadow #8a5a32).
3. **Birch.** Pale birch planks, cream-white with faint grey grain (#e3d9b8, shadow #b8ab84).
4. **Deepslate.** Dark blue-grey rock with fine chisel marks (#4a4d57, shadow #2c2e35). Lit parts glow cyan. Must not look like plain grey cobblestone.
5. **Copper.** Fresh polished copper, orange-pink with bright highlights (#d8875a, shadow #a35a36). Lit parts glow warm.
6. **Oxidised copper.** Teal-green patina copper (#5fa894, shadow #3c7a68). Lit parts glow teal.
7. **Amethyst.** Purple crystal with faceted pixel highlights (#9a6ad6, shadow #6a3fa3). Lit parts glow violet.
8. **Sandstone.** Warm sand blocks with layered bands (#e0c98f, shadow #b89c5e).
9. **Snow.** Packed snow and ice, white with pale blue shadows (#eef4fb, shadow #b7c9e0). Lit parts glow ice blue.
10. **Crimson.** Dark crimson brick with fine mortar lines (#7a2a2e, shadow #4e1a1e). Lit parts glow ember red.
11. **Cherry wood.** Soft pink cherry planks (#e8a7b8, shadow #b87386).

### 3.4 Native startup: storyboard and layers

Storyboard (I build it, about 2.4s):

1. **0.0s.** Black. The world view fades in already turning slowly, zooming from slightly close to normal.
2. **0.5s.** Small blocks fly in from below and stack into the letters W, I, S, P one by one. Each block lands with a tiny squash and a dust puff.
3. **1.4s.** The sun glows up behind, and the sparkle pops onto the I.
4. **1.8s.** The dock rises from the bottom and the icon column slides in from the left, its blocks landing one after another.
5. **2.4s.** Home.

Layers: the exploded Native wordmark from 3.2, plus this sheet.

```text
A small sprite sheet for an animation, chunky voxel pixel art, each art pixel about 6 px. One PNG, real transparent background (true alpha), all items separate with clear space, no text.

Row 1: four small single blocks seen at a slight three-quarter angle, each a different material: grass-topped dirt, oak planks, birch planks, cherry blossom leaves.
Row 2: a block-landing dust puff in 4 frames, left to right: a flat burst of little square particles at ground level, then wider, then breaking up, then almost gone. All frames the same canvas size.
Row 3: a soft golden sun glow, alone.
```

### 3.5 Default panoramas (until you've played a world, or to pick from)

Run as many as you like, one per scene. These need to wrap around seamlessly.

```text
A seamless 360-degree equirectangular panorama, exactly 2:1, of an original voxel landscape made of blocks, seen from a person's eye height. The left and right edges must join seamlessly, the horizon exactly across the middle, no distortion artefacts at the top and bottom, no people, no text, no UI, no logos, no creatures.

Scene: [SCENE]
```

Scenes, one per run:

1. A cherry-blossom grove in a valley at golden hour, a river, distant mountains, a small wooden house with a lit window.
2. A snowy spruce forest on a hillside at dusk, a frozen lake, purple sky.
3. Small sandy islands in a turquoise ocean at noon, coral visible under clear water, puffy blocky clouds.
4. A misty birch forest after rain at dawn, mossy boulders, soft fog.
5. A desert canyon at night with a huge starless deep-blue sky and a big moon, warm torches along a path.

### 3.6 Importing your own images

No prompt needed. Native will take:

- any 2:1 panorama, which turns all the way round;
- any wide picture, which drifts slowly side to side;
- a set of six cube faces.

### 3.7 Native icon set

The same 24 icons as Wisp's set (1.4), in the same grid and order. They sit on every material pack, light (birch, snow) and dark (deepslate, crimson), so they carry their own outline and bevel.

Attach: `Pixel-Art Shrine Icon Grid.png` (for the grid and order) and `Mossy Stone Pixel UI Sprite Sheet.png` (for the chunky style)

```text
A set of 24 matching pixel-art interface icons for the "Native" theme of a fan-made game launcher: chunky, bright daytime voxel style like the second attached sheet. Use the first attached sheet only for the grid, the order and roughly what each icon shows. Each icon on a 16x16 pixel grid, scaled up 8x with crisp nearest-neighbour pixels (each icon 128x128 px), arranged in a 6x4 grid with generous empty space between them. Real transparent background (true alpha), no checkerboard. Every icon is chunky and bevelled like a tiny block: warm white faces (#fbf8f2), a 2-pixel dark outline (#1f1a16), a 1-pixel lighter highlight on the top and left edges and a darker shade on the bottom and right, so it reads on both light and dark backgrounds. One accent colour where noted: grass green (#6cbf4a), sky blue (#5aa9e6), brick red (#e0483e) or gold (#f2c14e). Original shapes only: nothing copied from any game's item icons, no pickaxes, swords, gems or creatures. No text, no backgrounds behind icons.

Icons, in order:
1 home (a small cottage with a red roof), 2 instances (a wooden crate), 3 worlds (a small round planet of blocky green land and blue sea), 4 discover (a compass, red needle), 5 journal (a bound book with a green cover), 6 friends (two small round ghosts), 7 settings (a gear), 8 search (magnifying glass), 9 notifications (a small gold bell), 10 play (a solid green triangle), 11 download (a green arrow into a tray), 12 folder (gold), 13 trash (small bin), 14 plus (green), 15 close (a red X), 16 chevron right, 17 cloud sync (a cloud with blue circular arrows), 18 server (a stacked server box with a green light), 19 skin (a small blocky figure outline), 20 screenshot (a camera), 21 mods (a jigsaw piece with a blue corner), 22 lantern (gold glow pixels), 23 link (two chain links), 24 more (three dots).
```

---

## 4. Classic

No changes. Its startup stays as it is.
