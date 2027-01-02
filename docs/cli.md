_Last updated: with the commands it lists. `just reference` writes it from `klad reference`; `cargo test -p klad-cli` fails when it is out of date._

# klad command reference

Every command of the `klad` command line with its options, as `klad <command> --help` prints them. A drawing is a `.klad` folder (`docs/format.md`); `klad apply` takes the same edits as JSON lines, one transaction per call. `docs/skill/SKILL.md` explains how an agent uses them, and the `klad-client` crate (`crates/client`) runs them from Rust.

This reference is licensed under the MIT License (`LICENSE-MIT`), unlike klad itself.

## Commands

- [`klad import`](#klad-import): Open an Aseprite file or a picture as a klad pixel drawing
- [`klad pixelize`](#klad-pixelize): Make pixels of a picture or of a painted or vector layer
- [`klad new`](#klad-new): Create an empty bundle with paint layers
- [`klad canvas`](#klad-canvas): The canvas: its size and background, whether it wraps at its edges, and the size of its tiles
- [`klad grid`](#klad-grid): The grid: its spacing, offset, look, and whether it shows and snaps
- [`klad guides`](#klad-guides): Guides: level and upright lines to snap to, and drawing guides (perspective, rulers, ellipses) the brush follows
- [`klad frames`](#klad-frames): Exposure sheet: a row per frame, a column per layer (top first)
- [`klad frame`](#klad-frame): Insert or remove frames in every layer or the listed ones
- [`klad arcs`](#klad-arcs): Track marks, parts or points across frames: positions, spacing, ground contacts, feet crossing
- [`klad part`](#klad-part): Name a group of marks in a drawing (a part), so in-betweens pair them whatever their ids
- [`klad duplicate`](#klad-duplicate): Duplicate a layer with its drawings, links and mask, above it
- [`klad cel`](#klad-cel): Make drawings on the timeline: new, dup, link, unlink, move
- [`klad copy`](#klad-copy): Copy strokes and fills into another drawing, with new ids, moving them on the way
- [`klad retime`](#klad-retime): Retime a range of frames: on ones/twos/threes, fit into n frames, reverse, ping-pong
- [`klad inbetween`](#klad-inbetween): Make the drawings between two keys: a new cel on each frame between them
- [`klad font`](#klad-font): Copy a font into the bundle for text nodes, by name or from a file, or list the fonts it has
- [`klad fonts`](#klad-fonts): List the fonts that come with klad, search the open fonts it can download, or download one
- [`klad atmosphere`](#klad-atmosphere): Fog and haze by depth: show, set or turn off the document's atmosphere
- [`klad maps`](#klad-maps): Light maps: show, set or turn off the drawing's normal, height, specular, emission, depth and occlusion maps
- [`klad surface`](#klad-surface): A layer's own surface for the light maps, or the drawing's: bevel, profile, strength, body, range and directions
- [`klad lights`](#klad-lights): Preview lights: list, add, change or remove the lights klad render --lit and the editor light the drawing with
- [`klad timeline`](#klad-timeline): Show the timeline (fps, length, origin, clips) or set fps, length and origin
- [`klad clip`](#klad-clip): List, add, change, rename and remove clips (named frame ranges)
- [`klad ls`](#klad-ls): Layer tree with ids, kinds, contents and bounds at a frame, top layer first
- [`klad show`](#klad-show): One layer, cel, node, stroke or fill (<cel>:s<id>) in full (JSON)
- [`klad add`](#klad-add): Add a layer, cel or shape
- [`klad set`](#klad-set): Change properties: klad set art.klad n4 fill=#ff0000 transform.rotate=15 (null removes)
- [`klad recolour`](#klad-recolour): Recolour strokes and fills together: the group moves to the colour and each keeps its own lighter or darker shade
- [`klad detach`](#klad-detach): Detach eraser, smudge and blender strokes from the marks they are attached to
- [`klad merge`](#klad-merge): Merge layers into the lowest of them, or every visible layer into one picture
- [`klad ungroup`](#klad-ungroup): Take a group apart: its layers go where it was
- [`klad style`](#klad-style): Give shapes the look of another: its fill, outline and opacity
- [`klad combine`](#klad-combine): Unite, subtract, intersect or exclude shapes into one path
- [`klad order`](#klad-order): Put shapes, strokes or fills in front of or behind the others on their layer
- [`klad align`](#klad-align): Align shapes to each other, the canvas or one shape, or spread them evenly
- [`klad rm`](#klad-rm): Remove layers, cels or nodes
- [`klad transform`](#klad-transform): Move, rotate or scale strokes and fills (<cel>:s<id>), or a whole layer or group (--layer)
- [`klad lasso`](#klad-lasso): Lasso strokes and fills on a paint layer; --cut also takes the parts crossing the edge
- [`klad path`](#klad-path): List the points of a path, rect or ellipse, or edit them
- [`klad mv`](#klad-mv): Move a layer or node: --above, --below, --in, --index
- [`klad apply`](#klad-apply): Apply many edits from JSON lines (stdin or --file) in one write
- [`klad render`](#klad-render): Render a frame to PNG and print the path
- [`klad stroke`](#klad-stroke): Paint a stroke with a brush along an SVG path or explicit points
- [`klad fill`](#klad-fill): Fill a region of a paint layer, inside the lines (flood) or inside a polygon (lasso)
- [`klad pixel`](#klad-pixel): Put whole pixels of one palette colour on a pixel layer, or erase them
- [`klad ink`](#klad-ink): Ink the outlines of vector shapes as tapered strokes, the way an inker would
- [`klad light`](#klad-light): Shade and rim light vector shapes from one light direction
- [`klad hatch`](#klad-hatch): Fill a shape's area with short tapered strokes: hatching, bark, fur, stone grain
- [`klad paint`](#klad-paint): Paint a shape as a form, with strokes that follow it and colours from a light model
- [`klad prepare`](#klad-prepare): Buffer the drawings of a span of frames, as the editor's prepare does
- [`klad scatter`](#klad-scatter): Scatter copies of a small mark over a shape: grass, cracks, dots
- [`klad foliage`](#klad-foliage): Paint closed shapes as clumps of leaves, lit as forms
- [`klad bone`](#klad-bone): Add, remove, rename, move or reparent a bone of a layer's or group's skeleton
- [`klad ik`](#klad-ik): Add, change or remove an IK on a bone: a limb (the bone and its parent) or an aim reaches for a target set per pose
- [`klad attach`](#klad-attach): Rig a layer: attach it to a bone, let it bend with a skeleton, or unrig it
- [`klad solo`](#klad-solo): Show only one layer: hide every other layer (its groups stay shown, its own layers as they are)
- [`klad bones`](#klad-bones): List the skeletons, their bones and weights, and the posed drawings
- [`klad weights`](#klad-weights): Set how much each bone moves each part of the drawing: automatic, painted dabs, a whole part, smoothed
- [`klad pose`](#klad-pose): Pose a drawing with its bones: a new drawing at --to, bent from the rest drawing at --from
- [`klad key`](#klad-key): Key a layer, group or shape: its position, turn, scale or opacity at a frame, eased to the next key
- [`klad keys`](#klad-keys): List the keys of every keyed layer, group and shape (or one)
- [`klad compare`](#klad-compare): Measure a drawing against a reference picture: values, saturation, texture, edges, colour per region
- [`klad paintover`](#klad-paintover): Paint over a picture with brushwork: strokes that follow its forms and stop at its colour edges, big to small
- [`klad grass`](#klad-grass): Grow grass in closed shapes: blades lit by the ground, smaller with distance, breaking the top edge
- [`klad gaps`](#klad-gaps): List closed regions of the lines that no fill on the layer covers
- [`klad refill`](#klad-refill): Recompute the flood fills of a paint cel after the lines they were made from changed
- [`klad palette`](#klad-palette): The document palette: list it, --add or --rm a colour, --recolour one, --load a palette, or group colours in a --ramp
- [`klad pixels`](#klad-pixels): Read a pixel layer as a grid of characters, one per pixel, with a legend of its palette colours
- [`klad check`](#klad-check): Look over pixel art: stray pixels, doubled corners, jagged lines, banding, colours off the palette
- [`klad palettes`](#klad-palettes): The palettes that come with klad, to load with klad palette <bundle> --load <name>
- [`klad export`](#klad-export): Export PNGs, sprite sheets, numbered frames or a Godot SpriteFrames and scene
- [`klad brushes`](#klad-brushes): List brushes: the library, and with a bundle the ones it embeds; keep your own brushes for every drawing
- [`klad effect`](#klad-effect): List, add or remove a layer's effects: klad effect art.klad l3 glow radius=24 color=#ffd080
- [`klad reshape`](#klad-reshape): Bend a brush stroke along a new path; it keeps its pressure, tilt and timing (klad strokes --json gives each stroke's fitted path)
- [`klad save-as`](#klad-save-as): Save a copy of a drawing under a new name (everything but its undo history); the copy gets its own ids
- [`klad rename`](#klad-rename): Rename a drawing (its folder); an editor that has it open goes on in it
- [`klad undo`](#klad-undo): Undo the last change (from the CLI or the editor)
- [`klad redo`](#klad-redo): Redo the last undone change
- [`klad log`](#klad-log): Recent changes, newest first
- [`klad selection`](#klad-selection): What the human has selected in the editor (layer and shapes, with bounds)
- [`klad notes`](#klad-notes): Notes the human pinned on the canvas; --done <id> marks one as handled, --clear-done removes the handled ones
- [`klad diff`](#klad-diff): Before and after renders of a change, side by side (default: the last one)
- [`klad info`](#klad-info): Paint cels with stroke counts and file sizes
- [`klad repair`](#klad-repair): Give every layer, drawing or shape whose id is used twice (after a merge) a new id, moving its files along
- [`klad strokes`](#klad-strokes): List the strokes and fills of a paint layer's cel at a frame
- [`klad preview`](#klad-preview): Write the pictures Finder shows for a drawing: space shows QuickLook/Preview.png, icons QuickLook/Thumbnail.png
- [`klad hash`](#klad-hash): Print pixel hashes, for comparing macOS and Linux renders
- [`klad demo`](#klad-demo): Write a sample bundle (vector sky and hills, painted glow, clouds, hatching, grass)
- [`klad stress`](#klad-stress): Create a large bundle of synthetic paint layers for editor performance tests
- [`klad scribble`](#klad-scribble): Append synthetic ink strokes to a paint layer (sync test)
- [`klad watch`](#klad-watch): Print editor saves as they arrive, with how long they took to show up here
- [`klad licences`](#klad-licences): Print the licence and the third-party notices (every open source part klad is built on)
- [`klad install`](#klad-install): Put klad on the terminal's path, for you and for agents
- [`klad skill`](#klad-skill): Print an agent skill: how an agent draws with klad, how to work on a picture, or how to draw a hand
- [`klad samples`](#klad-samples): List the sample drawings that come with klad, or copy one to draw on
- [`klad report`](#klad-report): Print a problem report to paste into an issue: version, system and the last lines of klad's log
- [`klad updates`](#klad-updates): Check now whether a newer klad is out (the editor also checks once a day by itself)
- [`klad trial`](#klad-trial): How far the free trial is: days used and days left
- [`klad bench`](#klad-bench): Measure stroke storage, brush speed, replay, cache and compositing
- [`klad open`](#klad-open): Open the editor, on a bundle or on the start window (new, open, recent)
- [`klad mcp`](#klad-mcp): Serve klad to agent apps such as Claude Desktop and Codex (MCP), or connect klad to one

## klad import

```text
Make a klad drawing from an Aseprite file (.aseprite or .ase), or a pixel drawing from a picture (.png, .jpg). The drawing is written next to the file (hero.aseprite makes hero.klad) unless -o names it, and its path is printed.

  klad import hero.aseprite
  klad import hero.ase -o sprites/hero.klad
  klad import sprite.png                      (a picture of 512 px or less a side, at its own size)
  klad import sprite@8x.png --size 32         (shrunk to 32 px on its longest side)
  klad import photo.jpg --size 64 --colors 16
  klad import photo.jpg                       (larger than 512 px: a painting drawing of its size with the picture on a layer)
  klad import --clipboard                     (the picture copied in another app: pasted.klad here)
  klad import logo.svg                        (an SVG: a drawing of its size, a vector layer for each of its groups)
  klad import logo.svg --into art.klad        (its layers added to a drawing you have)

A picture larger than 512 px a side, without --size or --colors, or any picture with --painting, makes a painting drawing of its size: the picture on a layer at the bottom and a paint layer over it. Otherwise a picture becomes one pixel layer: every solid pixel takes a palette colour, and the palette is the picture's own colours when it has 256 or fewer, else 32 made from it, or --colors N. klad pixelize puts a picture on a layer of a drawing you have, in that drawing's palette.

From an Aseprite file, what comes over: image layers as pixel layers with their name, visibility, opacity and blend mode, groups as groups, every cel as a drawing on its frame (linked cels stay linked), the palette with its names, and tags as clips. Frame times become whole frames: a file of 100 ms frames is 10 frames a second, and a frame shown for 300 ms holds for three. Indexed, grey and RGBA files all open; every pixel is bound to its palette colour, and colours a file uses outside its palette are added to it.

What does not: tilemap layers, tilesets and slices are left out, a tag that plays backwards or back and forth becomes a clip that plays forwards, and blend modes klad does not have blend as normal. Each of these is said when it happens.

klad export art.klad --aseprite writes a drawing's pixel layers back to an Aseprite file.

Usage: klad import [OPTIONS] [FILES]...

Arguments:
  [FILES]...
          The file: a PSD, an SVG, an Aseprite file or a picture; several pictures or a folder of them come in as frames

Options:
      --clipboard
          The picture on the clipboard, copied in another app (the drawing is pasted.klad here unless -o names it)

      --painting
          A picture: a painting drawing with the picture on a layer, whatever its size (pictures larger than 512 px come in that way already)

      --into <BUNDLE>
          Add to this drawing instead of making one: an SVG's shapes (a vector layer for each group), or frames (a new layer with a cel per frame and a clip)

          [alias: --to]

      --cell <WxH>
          A sprite sheet: cut it into cells of this size, each a frame (empty cells are skipped)

      --grid <COLSxROWS>
          A sprite sheet: cut it into this many columns and rows, each a frame

      --padding <PADDING>
          A sprite sheet: px between the cells

          [default: 0]

      --margin <MARGIN>
          A sprite sheet: px around the cells, at the sheet's edges

          [default: 0]

      --size <SIZE>
          A picture: its longest side in pixels once it is pixel art, 1 to 512 (needed when the picture is larger)

      --colors <COLORS>
          A picture: reduce it to this many colours, 2 to 256 (default: its own colours when it has 256 or fewer, else 32)

  -o, --out <OUT>
          The drawing to make (default: the file's name with .klad, next to it)

  -h, --help
          Print help (see a summary with '-h')
```

## klad pixelize

```text
Turn a picture into pixel art. Each pixel takes one palette colour and becomes part of a pixel mark, so the result is edited like any pixel drawing: recolour a palette colour, move marks, shade along ramps.

A picture file onto a pixel layer of this drawing:

  klad pixelize sprite.klad --image ref.png --to l1               (at its own size, top left)
  klad pixelize sprite.klad --image photo.jpg --to l1 --size 48 --at 8,8

Every pixel takes the nearest colour of the drawing's palette, so the picture lands in the colours the sprite already has. --colors N makes N colours from the picture instead and adds them to the palette. --size is the picture's longest side in pixels once it is shrunk (each pixel is the average of the area it covers; a picture enlarged by a whole number comes back exact). Pixels less than half solid are left empty.

A painted or vector layer, or the whole picture, as a new pixel drawing:

  klad pixelize hero.klad --size 64                    (the whole picture, 64 px on its longest side: hero-pixel.klad)
  klad pixelize hero.klad --layer body --size 48 --colors 12 -o body.klad

Every frame is pixelised with one set of colours, frames that come out the same hold, and clips are kept. Without --colors the drawing's own palette is used when it has one, else 16 colours are made from the picture. The drawing itself is not changed.

klad import ref.png makes a new pixel drawing straight from a picture file.

Usage: klad pixelize [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --image <IMAGE>
          A PNG or JPEG file to put on a pixel layer

      --to <TO>
          With --image: the pixel layer it goes on (an id or a name)

      --at <AT>
          With --image: the canvas pixel of its top left corner, x,y

      --frame <FRAME>
          With --image: the frame it is drawn on

          [default: 0]

      --layer <LAYER>
          Without --image: the layer or group to pixelise (default: the whole picture)

      --size <SIZE>
          The longest side in pixels, 1 to 512

      --colors <COLORS>
          Make this many colours from the picture, 2 to 256

  -o, --out <OUT>
          Without --image: the pixel drawing to make

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad new

```text
Create an empty bundle with paint layers

Usage: klad new [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --width <WIDTH>
          [default: 2048]

      --height <HEIGHT>
          [default: 2048]

      --layers <LAYERS>
          [default: 1]

      --background <BACKGROUND>
          Background colour, for example #ffffff

      --fps <FPS>
          [default: 12]

      --frames <FRAMES>
          [default: 1]

      --sketch
          Add a vector layer named sketch on top, for blocking in shapes

      --palette
          Start with a palette of eight colour ramps of four (grey, red, orange, yellow, green, blue, purple, skin), the one the editor gives a new pixel drawing

      --pixel <WxH>
          A pixel art drawing of that many pixels, for example 64x64: its layers are pixel layers

      --wrap
          A tile: what is drawn past an edge comes back in on the other side

      --tile <SIZE>
          Cut the drawing into tiles of this size, 16 or 16x24: a tileset (the canvas has to be a whole number of tiles each way)

  -h, --help
          Print help
```

## klad canvas

```text
The canvas: its size and background, and whether it wraps at its edges. On a canvas that wraps, a tile, pixels drawn past an edge come back in on the other side, and fills and outlines go round the edges, so the drawing repeats without a seam. klad render --repeat 3 shows it repeated.

  klad canvas tile.klad
  klad canvas tile.klad --wrap on

A drawing can also be cut into tiles of one size, a tileset: --tile 16 (or 16x24) sets the size, which the canvas has to be a whole number of each way, and --tile off takes it away. klad pixels and klad pixel --grid then take --tile column,row to read and draw one tile at a time, the editor shows the tile lines, and klad export --tileset writes a Godot TileSet.

  klad canvas tiles.klad --tile 16
  klad pixels tiles.klad l1 --tile 2,0 --plain
  klad export tiles.klad --tileset ../game/art

The whole drawing, with everything tied to its canvas (strokes, shapes, pixels, bones and their weights, light maps and lights, the Godot origin), one history step each:

  klad canvas art.klad --size 2400,1600 --anchor top-left   (a bigger or smaller canvas; nothing scaled)
  klad canvas art.klad --crop 100,80,1200,900
  klad canvas art.klad --trim                                 (to what is drawn)
  klad canvas art.klad --resize 0.5                           (a pixel drawing by whole numbers)
  klad canvas art.klad --turn 90                              (-90, 180)
  klad canvas art.klad --flip h                               (v)
  klad canvas art.klad --paper '#f4efe6'                      (none: see-through)

As an op: {"op":"canvas","wrap":true}, {"op":"canvas","tile":16}, {"op":"canvas","tile":[16,24]}, {"op":"canvas","tile":null}; {"op":"canvas","size":[w,h]} and {"op":"canvas","background":"#f4efe6"} set the size alone (without moving anything) and the paper.

Usage: klad canvas [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --wrap <WRAP>
          Turn wrapping at the edges on or off

          [possible values: on, off]

      --tile <SIZE>
          Cut the drawing into tiles of this size, 16 or 16x24 (off: no tiles); the canvas has to be a whole number of tiles each way

      --size <W,H>
          A bigger or smaller canvas around the drawing, kept in place by --anchor; nothing is scaled

      --anchor <ANCHOR>
          With --size: where the drawing stays: top-left, top, top-right, left, center, right, bottom-left, bottom, bottom-right

          [default: center]

      --crop <X,Y,W,H>
          Keep only this area: it becomes the canvas; an area past the edges (x or y below 0, or wider than the canvas) grows it

      --trim
          Crop to what is drawn on the visible layers

      --resize <FACTOR>
          Scale the whole drawing, 2 or 0.5 (a pixel drawing by whole numbers): strokes and shapes stay sharp

      --turn <TURN>
          Turn the whole drawing: 90 (right), -90 (left) or 180

          [possible values: 90, -90, 180]

      --flip <FLIP>
          Mirror the whole drawing: h (left to right) or v (upside down)

          [possible values: h, v]

      --paper <COLOUR>
          The paper colour, #f4efe6, or none for a see-through paper

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad grid

```text
The grid over the drawing: its spacing across and down, a stronger line every few lines, where it starts, square or isometric (2:1 for pixel art), its colour and opacity, and two switches: whether it shows in the editor and whether things snap (to the grid, the guides, and other shapes' edges and centres). A drawing cut into tiles starts with the tile size. Without flags it prints the grid. One history step.

  klad grid art.klad --every 16 --sub 4 --show on --snap on
  klad grid art.klad --every 32,16 --iso
  klad grid art.klad --off

As an op: {"op":"grid","every":16,"sub":4,"show":true,"snap":true}.

Usage: klad grid [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --every <PX[,PX]>
          The spacing, across and down (one number for both)

      --sub <SUB>
          A stronger line every this many lines (0: none)

      --offset <X,Y>
          Where the grid starts

      --iso <ISO>
          Isometric (2:1) instead of square

          [possible values: on, off]

      --colour <COLOUR>
          The grid's colour, #4f8fe8

      --opacity <OPACITY>
          The grid's opacity, 0 to 1

      --show <SHOW>
          Show the grid in the editor

          [possible values: on, off]

      --snap <SNAP>
          Snap to the grid, the guides and other shapes

          [possible values: on, off]

      --off
          No grid

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad guides

```text
Guides: upright lines at x and level lines at y, in canvas px, kept in the drawing. Things snap to them when snapping is on (klad grid --snap on). Without flags it lists them. One history step.

  klad guides art.klad --x 120 --x 480 --y 64
  klad guides art.klad --rm-x 120
  klad guides art.klad --clear
  klad guides art.klad --locked on --hidden off

Drawing guides are what the brush follows while painting in the editor (and klad stroke --follow): one, two or three vanishing points, a ruler line, an ellipse. A stroke runs to the vanishing point it heads for (or stays level or upright), along a ruler (on it when it starts near it, parallel when not), round the ellipse or one of its shape through where it starts.

  klad guides art.klad --perspective -400,300,2400,300 --follow on
  klad guides art.klad --ruler 100,500,900,420
  klad guides art.klad --ellipse 512,512,300,120,15
  klad guides art.klad --rm-guide 0

As an op: {"op":"guides","x":[120,480],"y":[64]}, with "rmX", "rmY", "clear", "hidden", "locked" and "snap"; drawing guides: {"op":"assists","add":[{"kind":"perspective","points":[[-400,300],[2400,300]]}],"on":true}, with "remove" (numbers) and "clear".

Usage: klad guides [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --x <X>
          An upright guide at this x (repeat for more)

      --y <Y>
          A level guide at this y (repeat for more)

      --rm-x <RM_X>
          Take the upright guide at this x away

      --rm-y <RM_Y>
          Take the level guide at this y away

      --clear
          Take every guide away

      --hidden <HIDDEN>
          Hide the guides in the editor (they do not snap while hidden)

          [possible values: on, off]

      --locked <LOCKED>
          Lock the guides so they cannot be dragged

          [possible values: on, off]

      --perspective <X,Y[,X,Y[,X,Y]]>
          A drawing guide: perspective with one, two or three vanishing points

      --ruler <X0,Y0,X1,Y1>
          A drawing guide: a ruler line strokes run along

      --ellipse <CX,CY,RX,RY[,TURN]>
          A drawing guide: an ellipse strokes go round (turn in degrees)

      --rm-guide <N>
          Take drawing guide N away (0 is the first; klad guides lists them)

      --clear-drawing-guides
          Take every drawing guide away

      --follow <FOLLOW>
          Whether the brush follows the drawing guides in the editor

          [possible values: on, off]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad frames

```text
Exposure sheet: a row per frame, a column per layer (top first).

A cel id marks the frame a drawing starts, | that it is still showing, c5->c1 a link (c5 shows c1's drawing), . a blank frame. Clips are listed on the right ([run on their first frame, run] on their last).

Usage: klad frames [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --from <FROM>


      --to <TO>


      --json


  -h, --help
          Print help (see a summary with '-h')
```

## klad frame

```text
Insert or remove frames in every layer or the listed ones.

  klad frame art.klad insert 4 --count 2
  klad frame art.klad remove 4 --layers l3,l5

Insert: what showed at the frame now shows there and for the inserted frames too (that exposure lengthens), everything after moves later. Remove: exposures over the removed frames get shorter, drawings left with no frames go (links to them take them over), everything after moves earlier. On every layer, clips and the timeline length follow; on listed layers an insert lengthens the timeline only as far as their drawings need (a last drawing without a hold keeps its length).

Usage: klad frame [OPTIONS] <BUNDLE> <ACTION> <AT>

Arguments:
  <BUNDLE>


  <ACTION>
          [possible values: insert, remove]

  <AT>


Options:
      --count <COUNT>
          [default: 1]

      --layers <LAYERS>
          Layer ids or names (default: every layer)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad arcs

```text
Track things across frames, the way an animator checks arcs and spacing: a mark (c4:s12, through the drawings that keep its id, as in-betweens do), a part (leaf, or lines:leaf: the centre of the part's marks in each drawing) or a point (x,y: carried by the stroke nearest to it). Prints each frame's position, the distance moved since the frame before, and the lowest point. --ground y (one for all tracks, or one per track) adds the frames where a track goes under the ground line or slides along it while touching it (for a cycle drawn in place, --travel gives the px per frame the planted foot should move back by); with two or more tracks, the frames where two of them swap sides (feet crossing) are listed. --check makes any of these an error, for scripts. klad render --overlay arcs --track ... draws the same paths.

  klad arcs walk.klad --track 'near foot' --track 'far foot' --clip walk --ground 610,598 --travel 7 --check
  klad arcs walk.klad --track c12:s4 --from 12 --to 27 --json

Usage: klad arcs [OPTIONS] --track <TRACK> <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --track <TRACK>


      --clip <CLIP>
          The frames of this clip

      --from <FROM>


      --to <TO>


      --ground <GROUND>
          The ground line's y, one for every track or one per track: report feet under it or sliding on it

      --travel <TRAVEL>
          For a cycle drawn in place: how far the character travels per frame (px, + to the right); a planted foot should move back by as much

          [default: 0]

      --slack <SLACK>
          How many px off still counts as on the ground and not sliding

          [default: 2]

      --json


      --check
          Exit with an error when a track goes under the ground, slides, or two tracks swap sides

  -h, --help
          Print help (see a summary with '-h')
```

## klad part

```text
Name a group of marks in a drawing: a part such as leaf, near leg or body. In-betweens pair marks part by part first (in order within a part, nearest shape when the counts differ), whatever their ids; arcs track a part's centre. A mark is in one part at most; naming it again moves it. dup, copy and in-betweens keep parts. --name '' takes the marks out of their part.

  klad part art.klad c4:s14 c4:s15 --name leaf
  klad part art.klad c9:s17 c9:s18 --name leaf
  klad stroke art.klad lines --path "M..." --part leaf

Also an op: {"op":"part","ids":["c4:s14","c4:s15"],"name":"leaf"}. klad strokes lists each mark's part.

Usage: klad part [OPTIONS] --name <NAME> <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --name <NAME>


      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad duplicate

```text
Duplicate a layer: its drawings, links, in-between marks and mask are copied with new ids, and the copy, named "<name> copy", goes right above it.

  klad duplicate art.klad l3

Also an op in klad apply: {"op":"duplicate","layer":"l3"}.

Usage: klad duplicate [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad cel

```text
Make drawings on the timeline.

  klad cel art.klad new l3 --frame 4            a blank drawing on layer l3 at frame 4
  klad cel art.klad dup c4 [--frame 6]           a copy of c4's drawing (default: right after c4's exposure)
  klad cel art.klad link c4 --frame 8            show c4's drawing again at frame 8
  klad cel art.klad unlink c9                    turn the link c9 into a drawing of its own
  klad cel art.klad move c5 --frame 12           start c5 at frame 12, keeping its hold; drawings in the way are pushed along

Inside an exposure a new cel takes over the rest of it; elsewhere it lasts until the next cel, or --hold frames (dup and link default to their source's hold). --insert moves later cels of that layer back to make room (only at the start or end of an exposure). Strokes keep their ids in a dup.

Usage: klad cel [OPTIONS] <BUNDLE> <ACTION> <TARGET>

Arguments:
  <BUNDLE>


  <ACTION>
          [possible values: new, dup, link, unlink, move]

  <TARGET>
          new: the layer; dup, link, unlink, move: the cel

Options:
      --frame <FRAME>


      --hold <HOLD>


      --insert


      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad copy

```text
Copy strokes and fills (<cel>:s<id>) into another drawing. The copies get new ids, printed as a map (c1:s3 -> c9:s12), and land on top of that drawing in the order they had. --to names the drawing; --frame takes the drawing that starts at that frame; a frame that shows a drawing held from an earlier frame first gets its own copy of that drawing, so the frames before it stay as they were (a new drawing on an empty frame or past the end; a frame that shows a link names its source instead). The marks' own layer unless --layer. The move, turn, scale and flip options are klad transform's, applied to the copies together about the middle of their bounds or --pivot. --cut keeps only the parts inside a polygon.

  klad copy art.klad c1:s3 c1:s4 --frame 4
  klad copy art.klad c1:s3 --to c9 --move 12,-4 --rotate 8
  klad copy art.klad c1:s3 --frame 6 --layer shade --flip h --pivot 512,400

Also a copy op in klad apply: {"op":"copy","ids":["c1:s3"],"frame":4,"x":12,"y":-4} (or "to":"c9").

Usage: klad copy [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --to <TO>
          The drawing (cel id) the copies go into

      --frame <FRAME>
          The drawing shown at this frame (a new drawing on an empty frame)

      --layer <LAYER>
          With --frame: the layer (default: the marks' own)

      --move <OFFSET>
          dx,dy in px

      --rotate <ROTATE>
          Degrees, clockwise

      --scale <SCALE>
          Uniform scale

      --sx <SX>


      --sy <SY>


      --pivot <PIVOT>
          x,y to turn, scale and flip about

      --flip <FLIP>
          Mirror: h (left-right) or v (up-down)

          [possible values: h, v]

      --cut <CUT>
          Keep only the parts inside this polygon: x,y pairs separated by spaces

      --render
          Render a preview after the edit and print its path (longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad retime

```text
Retime frames FROM-TO (both included) on every layer, or on --layers (with their masks and children). The range is cut where any of those layers changes what it shows; each piece is one picture.

  klad retime art.klad 0-11 --on 2        every picture shows for 2 frames (ones to twos)
  klad retime art.klad 0-23 --on 1        and back to ones
  klad retime art.klad 0-11 --fit 16      the range becomes 16 frames; order and relative timing kept, at least one frame each
  klad retime art.klad 0-7 --reverse
  klad retime art.klad 0-7 --pingpong     the pictures again backwards as links, the ends not repeated: a b c d c b

Later cels move by the change in length; on every layer clips move and stretch with it and the timeline grows or shrinks; on listed layers clips stay and the timeline only grows. A drawing that ends up in two places is shown again by a link. One history step. Also a retime op: {"op":"retime","from":0,"to":11,"on":2,"layers":["l3"]} (or "fit":16, "reverse":true, "pingpong":true).

Usage: klad retime [OPTIONS] <BUNDLE> <RANGE>

Arguments:
  <BUNDLE>


  <RANGE>
          FROM-TO, both included

Options:
      --on <ON>
          Frames per picture: 1, 2, 3 ...

      --fit <FIT>
          The range becomes this many frames

      --reverse


      --pingpong


      --layers <LAYERS>
          Layer ids or names (default: every layer)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad inbetween

```text
Make in-betweens of two keys on paint layers: the drawings shown at --from and --to (the second key is the frame where a drawing starts; a link there names its source, so a loop's last in-betweens can lead back to its first drawing). By default a new cel on every frame between them; --count n spreads n of them, each holding until the next.

  klad inbetween art.klad --layers lines,colour --from 0 --to 6
  klad inbetween art.klad --layers lines --from 0 --to 8 --count 3 --spacing in-out
  klad inbetween art.klad --layers arm --from 4 --to 10 --match near --pair s3=s7
  klad inbetween art.klad --redo                     after a key changed

Strokes pair by id (a key duplicated from the other keeps its ids), by --match order or by nearest shape; --pair forces pairs (first key id = second key id). Each pair is resampled along its length; points, pressure, tilt, size, opacity, flow, taper and colour move at the spacing (colour evenly in OKLab, so colour the second key for its light and the in-betweens carry the change), and the pair turns and scales along an arc about the point its best-fit rotation turns around, so a swinging limb keeps its length. A line end that touches another line in both keys touches it in every in-between. Lasso fills are interpolated; flood fills are recomputed in each in-between from a seed carried with the lines next to it (the layers they fill against go first). Unpaired marks and fills that fail (a seed on a line, a leak) are left out and listed.

Spacing: even, in (eases in: the in-betweens bunch near the first key), out (they bunch near the second key), in-out, or the positions themselves, 0.2,0.5,0.9. Every in-between remembers its keys (tween in klad show), so --redo remakes them after a key changed; it refuses cels changed since they were made unless --force. One history step.

Usage: klad inbetween [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --layers <LAYERS>
          Paint layers (ids or names; a group means its paint layers)

      --from <FROM>
          The frame of the first key

      --to <TO>
          The frame where the second key starts

      --count <COUNT>
          How many in-betweens (default: one per frame between the keys)

      --spacing <SPACING>
          even, in, out, in-out, or positions like 0.25,0.5,0.9

          [default: even]

      --match <MATCHING>
          Pair strokes by id, order or near (nearest shape)

          [default: id]

      --pair <PAIR>
          Force pairs: s3=s7 (first key's s3 with the second key's s7)

      --redo
          Remake the in-betweens (of --layers, between --from and --to when given)

      --force
          Replace drawings between the keys, or redo in-betweens changed since they were made

      --loop
          The second key is the loop's first drawing (the clip holding --from, else frame 0); --to defaults to the loop's end

      --keep-drawn
          With --redo: remake the agent's marks and keep the marks drawn by hand on top, carried with the lines under them

      --unpaired <UNPAIRED>
          Marks in one key only: leave them out (listed), pop at --at, fade, or draw on along their length

          [default: leave]
          [possible values: leave, pop, fade, draw-on]

      --at <AT>
          With --unpaired pop: when it pops, 0 to 1 (default 0.5)

      --only <ONLY>
          With --redo: only these in-betweens (cel ids)

      --keep-cels <KEEP_CELS>
          With --redo: these in-betweens keep their hand-drawn marks on top

      --force-cels <FORCE_CELS>
          With --redo: these in-betweens are remade with their hand-drawn marks

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad font

```text
Copy one of klad's fonts (by family, or family and style) or a font file (TTF or OTF) into the bundle's fonts folder, so text nodes render the same on every machine; a family that klad does not have yet but Google Fonts does is downloaded first. With no font, list the bundle's fonts. Text nodes also take a family name directly (font=Inter, font="Inter Bold") and copy it in themselves.

  klad font art.klad Cinzel
  klad font art.klad "Barlow Bold"
  klad font art.klad ~/fonts/Signage.ttf
  klad add art.klad text --in l4 text=INN font=Cinzel size=48 x=120 y=80 fill=#2b1d12

Usage: klad font <BUNDLE> [FONT]

Arguments:
  <BUNDLE>


  [FONT]


Options:
  -h, --help
          Print help (see a summary with '-h')
```

## klad fonts

```text
List the font families that come with klad and the ones downloaded before, by group (sans, serif, mono, display, handwriting, pixel), with their licence and styles; with a bundle, also the fonts it holds. --search looks through every open family on Google Fonts (about 1,900) and --get downloads one into the per-user fonts folder, after which it works like the ones klad ships.

  klad fonts
  klad fonts --group pixel
  klad fonts --search "slab"
  klad fonts --get Lobster

Usage: klad fonts [OPTIONS] [BUNDLE]

Arguments:
  [BUNDLE]


Options:
      --group <GROUP>
          Only this group: sans, serif, mono, display, handwriting or pixel

      --search <SEARCH>
          Search the open fonts that can be downloaded, by words of the family name or the group

      --get <GET>
          Download this family from Google Fonts into the per-user fonts folder

      --json
          Print JSON

  -h, --help
          Print help (see a summary with '-h')
```

## klad atmosphere

```text
The atmosphere fades layers at the top of the stack that have a depth (klad set art.klad g2 depth=2) towards the fog colour, blurs them and takes colour out, more the deeper they are.

  klad atmosphere art.klad
  klad atmosphere art.klad color=#9aa8b8 top=#d8e0e8 density=0.5 blur=1 desaturate=0.15
  klad atmosphere art.klad --off

Usage: klad atmosphere [OPTIONS] <BUNDLE> [PROPS]...

Arguments:
  <BUNDLE>


  [PROPS]...


Options:
      --off
          Remove the atmosphere

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad maps

```text
Light maps for 2D lighting in a game: a normal map (OpenGL style, green up, as Godot expects), a height map, a specular map, an emission map, a depth map and an occlusion map, made from what is drawn. Each layer at the top of the stack is part of the drawing's surface, or a surface of its own (klad surface art.klad g2 bevel=6); the surface rounds in from its outline by the bevel, rises where paint with body is thick, and follows the height layers painted on it (klad set art.klad l7 map=height: white raises, black lowers, by the range). Layers with map=normal, map=specular or map=emission paint those maps directly; strokes on a normal layer take a direction (klad stroke --normal nw). Map layers are never drawn in the picture. See them with klad render --map normal, and lit with klad lights and klad render --lit.

  klad maps art.klad
  klad maps art.klad --on
  klad maps art.klad bevel=12 profile=round strength=1.5 body=1 range=12
  klad maps art.klad ambient=#30303c shininess=24
  klad maps art.klad --off

The surface: bevel (px the rim rounds over; bevel=fit makes it as deep as the shape at frame 0, so the whole silhouette rounds like a ball), profile (round, chamfer, pillow or flat), strength (how steep the slopes read), body (how much paint with body raises it, 0 for none), range (px a white height layer raises), directions (0 for smooth normals, 9 or 17 for a normal palette of whole directions, the default on pixel art). The light preview: ambient (the colour where no light reaches, like Godot's CanvasModulate) and shininess (how tight the highlights on the specular map are).

Layers add to the maps with klad set: shine=0.6 (0 matte to 1) and specular=#ffd0a0 (the shine's colour) make the specular map; emissive=true makes a layer glow whatever the light (the emission map), glows=#bff2ff,#ffd040 only the parts of it in those colours, on every frame; z=12 brings a layer that many px nearer within its plane (the depth map). A plane's depth (klad set art.klad l1 depth=2) and the height set the rest of the depth map: near is white, the front plane 75% grey, depth 1 half of that. The occlusion map darkens creases and the foot of raised forms.

Usage: klad maps [OPTIONS] <BUNDLE> [PROPS]...

Arguments:
  <BUNDLE>


  [PROPS]...


Options:
      --on
          Turn the maps on with the default surface

      --off
          Turn the maps off: the surface and the lights are forgotten, map layers stay

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad surface

```text
Set the surface a layer at the top of the stack rounds in from its own outline, instead of being part of the drawing's surface; with no layer, the drawing's surface (which turns the maps on). With no settings it shows the surface.

  klad surface art.klad l2 bevel=6 profile=pillow
  klad surface sprite.klad l1 --directions 9
  klad surface art.klad bevel=12
  klad surface art.klad l2 --off

bevel (px the rim rounds over, or fit: as deep as the layer's shape at frame 0), profile (round, chamfer, pillow or flat), strength, body, range and directions: 0 for smooth normals, 9 for facing out and the eight leans, 17 for those and the eight steep leans. A pixel drawing uses 9 unless told otherwise, so its normal map is painted in whole pixels from a normal palette, as pixel artists paint them by hand.

Usage: klad surface [OPTIONS] <BUNDLE> [ARGS]...

Arguments:
  <BUNDLE>


  [ARGS]...
          A layer at the top of the stack (leave out for the drawing's surface), then key=value settings

Options:
      --directions <0|9|17>
          Normals in a palette of 9 or 17 directions, or 0 for smooth

      --off
          The layer is part of the drawing's surface again

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad lights

```text
Lights to preview the light maps with, kept in the drawing (never in its picture). A point light sits at x,y on the canvas, height px in front of it, and fades out at range px; a directional light comes from the direction x,y, its height from 0 (along the picture) to 1 (straight from the front), as in Godot's PointLight2D and DirectionalLight2D.

  klad lights art.klad
  klad lights art.klad --add point --at 120,80 --height 90 --color '#ffd9a0' --energy 1.2 --range 500
  klad lights art.klad --add directional --at -1,-1 --height 0.4
  klad lights art.klad --set 1 --at 300,80
  klad lights art.klad --rm 2
  klad lights art.klad --clear

klad render art.klad --lit shows the drawing lit by them.

Usage: klad lights [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --add <point|directional>
          Add a light

      --set <N>
          Change light N (from 1, as listed)

      --rm <N>
          Remove light N

      --clear
          Remove every light

      --at <AT>
          A point light's place x,y, or the direction x,y a directional light comes from

      --height <HEIGHT>
          A point light's px in front of the canvas, or a directional light's 0 to 1

      --color <COLOR>


      --energy <ENERGY>


      --range <RANGE>
          A point light's px to where it fades out

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad timeline

```text
Show the timeline (fps, length, origin, clips) or set fps, length and origin.

  klad timeline art.klad
  klad timeline art.klad --fps 12 --frames 24
  klad timeline art.klad --origin 512,700      the canvas point a Godot export puts on the node's position
  klad timeline art.klad --origin centre       back to the middle of the canvas (the default)

Usage: klad timeline [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --fps <FPS>


      --frames <FRAMES>


      --origin <ORIGIN>
          x,y on the canvas, or centre

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad clip

```text
List, add, change, rename and remove clips: named frame ranges such as idle, run or attack. Exports turn each clip into an animation; a clip may have its own fps.

  klad clip art.klad                                        list them
  klad clip art.klad --add run --from 0 --to 11 --loop --fps 12
  klad clip art.klad --set run --to 15 --no-loop
  klad clip art.klad --set run --name sprint               rename
  klad clip art.klad --set run --fps doc                   use the document's fps again
  klad clip art.klad --rm run

Frames inserted or removed on every layer move and stretch clips; a clip ends where the timeline ends.

Usage: klad clip [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --add <ADD>
          Add a clip with this name

      --set <SET>
          Change the clip with this name

      --rm <RM>
          Remove the clip with this name

      --name <NAME>
          With --set: the clip's new name

      --from <FROM>
          First frame

      --to <TO>
          Last frame (included)

      --loop
          The clip loops

      --no-loop
          The clip plays once

      --fps <FPS>
          The clip's own fps, or doc for the document's

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad ls

```text
Layer tree with ids, kinds, contents and bounds at a frame, top layer first

Usage: klad ls [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --frame <FRAME>
          [default: 0]

      --json


  -h, --help
          Print help
```

## klad show

```text
One layer, cel, node, stroke or fill (<cel>:s<id>) in full (JSON)

Usage: klad show <BUNDLE> <ID>

Arguments:
  <BUNDLE>


  <ID>


Options:
  -h, --help
          Print help
```

## klad add

```text
Add a layer, cel or shape.

  klad add art.klad layer vector name=sky
  klad add art.klad layer map height --above l2 clip=true      a map layer for the light maps: height, normal, specular or emission
  klad add art.klad rect --in l2 x=0 y=0 w=2048 h=900 fill=#1b2a41
  klad add art.klad ellipse --in l2 cx=500 cy=300 rx=80 ry=80 'fill={"radial":{"center":[500,300],"radius":80,"stops":[[0,"#fff6d5"],[1,"#f3c76a"]]}}'
  klad add art.klad cel --in l3 frame=4 hold=2

Values are JSON when they parse as JSON, otherwise strings. Dotted keys nest: transform.rotate=15, stroke.width=3.

Usage: klad add [OPTIONS] <BUNDLE> <WHAT> [REST]...

Arguments:
  <BUNDLE>


  <WHAT>
          layer, cel, mask, rect, ellipse, path, group, rays, image, scatter, repeat, mirror or text

  [REST]...
          For layers the kind first (paint, pixel, vector, group, bones, image with src=photo.jpg or src=clipboard, or adjust and its type: hsl, levels, curves, balance, gradient-map, fill), then key=value pairs

Options:
      --in <INTO>
          Container: group layer, vector layer, cel or group node

      --above <ABOVE>
          Place just above this sibling

      --below <BELOW>
          Place just below this sibling

      --index <INDEX>
          Position in the container, 0 is the bottom

      --frame <FRAME>
          Frame whose cel receives new nodes (default 0)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad set

```text
Change properties of a layer, cel, shape, stroke or fill. Values are JSON when they parse as JSON, otherwise strings; null removes a key. Dotted keys nest.

  klad set art.klad n4 fill=#ff0000 transform.rotate=15
  klad set art.klad l2 opacity=0.5 blend=multiply
  klad set art.klad c4:s12 color=#c84a3a size=6 brush=pencil
  klad set art.klad c4:s7 color=skin opacity=0.8

Shapes take fill=none for no fill and stroke=none (or stroke=null) for no outline. Strokes take color, size, opacity, flow, brush and taper ([in,out] or null); fills take color and opacity. Colours may be palette names.

Usage: klad set [OPTIONS] <BUNDLE> <ID> [PROPS]...

Arguments:
  <BUNDLE>


  <ID>


  [PROPS]...


Options:
      --frame <FRAME>
          Frame to render with --render

          [default: 0]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad recolour

```text
Recolour strokes and fills together. The group's average colour moves to --to and every mark keeps its own difference from that average (in OKLab: lighter, darker, warmer, cooler), so painted strokes stay painted. One mark takes the colour as it is. One history step.

  klad recolour art.klad c9:s12 c9:s13 c9:s40 --to '#e3962f'
  klad recolour art.klad c9:s12 c9:s13 --to skin

Pixel marks take exactly the colour and its palette entry, with no shades kept. On pixel layers there are two more forms: --step moves each mark along its colour's ramp (1 one lighter, -1 one darker), and --from replaces a colour, taking every mark drawn in it (in one --layer or at one --frame, or everywhere).

  klad recolour sprite.klad c2:s4 c2:s9 --step -1
  klad recolour sprite.klad --from skin --to skin-dark --layer l1

Usage: klad recolour [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --to <TO>
          The colour: #rrggbb or a palette name

      --step <STEPS>
          Pixel marks: step each along its colour's ramp instead, 1 one lighter, -1 one darker

      --from <COLOUR>
          Pixel layers: in place of marks, every mark of this palette colour (a name, a colour, an index or an id)

      --layer <LAYER>
          With --from: only this pixel layer (default: every pixel layer)

      --frame <FRAME>
          With --from: only the drawing at this frame (default: every drawing)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad detach

```text
Detach eraser, smudge and blender strokes from the marks they are attached to. Give the modifier strokes, or marks to detach every modifier attached to them. A detached eraser erases whatever is under it again, and none of them move with other marks any more. One history step.

  klad detach art.klad c9:s40
  klad detach art.klad c9:s12 c9:s13

Usage: klad detach [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad merge

```text
Merge layers of one kind into the lowest of them, frame by frame: paint into paint keeps the strokes and fills as they are, pixel into pixel the pixels, vector into vector the shapes (in a group that keeps the layer's opacity). A see-through upper layer's opacity goes onto each of its strokes, so where they overlap they look a little stronger. Strokes and fills painted with lock alpha stay on the paint of their own layer: where one would now reach the paint of a layer under it, it gets a cut along its layer's edge. Layers of different kinds, with masks, clipping, blend modes, effects or animated keys, or in different groups, are refused with the reason. One history step.

  klad merge art.klad lines ink            (ink merges into lines, the lower of the two)
  klad merge art.klad --down ink           (ink merges into the layer under it)
  klad merge art.klad --visible            (every visible layer: merged as above when they can be, else one picture on a vector layer named merged)

Usage: klad merge [OPTIONS] <BUNDLE> [LAYERS]...

Arguments:
  <BUNDLE>


  [LAYERS]...


Options:
      --down <LAYER>
          Merge this layer into the one under it

      --visible
          Every visible layer that is not a reference

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad ungroup

```text
Take a group apart: its layers take its place, in the same order, and the group is gone. A see-through group passes its opacity on to each layer, a hidden one hides them; its blend mode, mask and effects go, and the command says so. One history step.

  klad ungroup art.klad trees

Usage: klad ungroup [OPTIONS] <BUNDLE> <GROUP>

Arguments:
  <BUNDLE>


  <GROUP>


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad style

```text
Give shapes the look of another shape: its fill (colour or gradient), its outline (colour, width, ends, joins and dashes) and its opacity. One history step.

  klad style art.klad n4 n7 n9        (n7 and n9 take the look of n4)

Also a style op: {"op":"style","from":"n4","ids":["n7","n9"]}.

Usage: klad style [OPTIONS] <BUNDLE> <FROM> <IDS>...

Arguments:
  <BUNDLE>


  <FROM>


  <IDS>...


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad combine

```text
Combine two shapes or more of one vector layer into one path, as their outlines overlap: --unite takes all of them, --subtract takes the shapes in front away from the one at the back, --intersect keeps where they all overlap, --exclude where an odd number of them do. The path takes the place, fill, outline and opacity of the shape at the back, and the shapes are gone. Rectangles, ellipses, paths and text combine; groups do not. One history step.

  klad combine art.klad n3 n4 --unite
  klad combine art.klad n3 n4 n5 --subtract

Usage: klad combine [OPTIONS] <BUNDLE> <IDS>...

Arguments:
  <BUNDLE>


  <IDS>...


Options:
      --unite


      --subtract


      --intersect


      --exclude


      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad order

```text
Put shapes, strokes or fills in front of or behind the others on their layer. Shapes are the nodes of a vector layer (they change places among the shapes of their drawing or group); strokes and fills are <cel>:s<id> and change places among the marks of their drawing, with the erasers and smudges attached to them. --front and --back go all the way; --up and --down go one place, past the next shape, or for marks past the next mark they overlap. Several things keep their order among themselves. One history step.

  klad order art.klad n4 --front
  klad order art.klad c9:s12 c9:s13 --down

Usage: klad order [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --front
          In front of everything on the layer

      --back
          Behind everything on the layer

      --up
          One place nearer the front

      --down
          One place further back

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad align

```text
Align shapes (the nodes of a vector layer) by their bounds on the canvas, or spread them evenly. --x lines up left edges, centres or right edges; --y lines up tops, middles or bottoms; both together stack them on one point. Without --to they line up on the bounds of the shapes together, so the outermost one stays; --to canvas uses the canvas (one shape is enough), --to <id> uses that shape, which stays where it is. --spread x or y keeps the two outer shapes and makes the gaps between neighbours equal; with --gap the first stays and each next one follows that many px after it. Aligning one way and spreading the other go together. A shape inside a group moves by the distance seen on the canvas. One history step.

  klad align art.klad n3 n4 n7 --y middle
  klad align art.klad n3 n4 n7 --y middle --spread x
  klad align art.klad n3 n4 n7 --spread x --gap 24
  klad align art.klad title --x centre --to canvas
  klad align art.klad n4 n7 --x left --to n3

Usage: klad align [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --x <X>
          Line up left edges, centres or right edges

          [possible values: left, centre, center, right]

      --y <Y>
          Line up tops, middles or bottoms

          [possible values: top, middle, bottom]

      --spread <SPREAD>
          Make the gaps between neighbours equal, across (x) or down (y)

          [possible values: x, y]

      --gap <GAP>
          With --spread: px between neighbours, counted from the first

      --to <TO>
          What to line up on: canvas, or a shape id that stays put (default: the shapes together)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad rm

```text
Remove layers, cels or nodes

Usage: klad rm [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad transform

```text
Move, rotate or scale strokes and fills, addressed as <cel>:s<id> (klad strokes lists them). Rotation and scale turn about --pivot, by default the middle of the marks' bounds. Stroke sizes and tapers scale with them; fills move by whole pixels and are resampled when turned or scaled.

--layer moves a whole layer or group instead: the marks of every drawing on it and on the layers in it (--only <frame>: just the drawings shown at that frame), its shapes, and with every drawing also its bones, its weights and its poses' roots and targets, so a rigged character moves as one. Shapes scale evenly only, and a layer with keyed shapes can only be moved. The pivot defaults to the middle of everything moved.

  klad transform art.klad c4:s12 c4:s13 --move 40,-10
  klad transform art.klad c4:s12 --rotate 15 --scale 1.2
  klad transform art.klad c4:s3 c4:s5 --sx -1 --pivot 512,400
  klad transform art.klad --layer figure --move -120,0
  klad transform art.klad --layer sky --scale 1.1 --only 12

Also a transform op in klad apply: {"op":"transform","ids":["c4:s12"],"x":40,"y":-10,"rotate":15,"sx":1.2,"sy":1.2}, or for a layer {"op":"transform","layer":"figure","x":-120,"y":0,"only":12}.

Usage: klad transform [OPTIONS] <BUNDLE> [IDS]...

Arguments:
  <BUNDLE>


  [IDS]...


Options:
      --layer <LAYER>
          a whole layer or group, every drawing on it (with its bones and poses), instead of ids

      --only <ONLY>
          with --layer: only the drawings shown at this frame

      --move <OFFSET>
          dx,dy in px

      --rotate <ROTATE>
          Degrees, clockwise

      --scale <SCALE>
          Uniform scale

      --sx <SX>


      --sy <SY>


      --pivot <PIVOT>
          x,y to turn and scale about

      --flip <FLIP>
          Mirror: h (left-right) or v (up-down)

          [possible values: h, v]

      --frame <FRAME>
          Frame to render with --render

          [default: 0]

      --render
          Render a preview after the edit and print its path (longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad lasso

```text
Select the strokes and fills of a paint layer inside a polygon and move, turn, scale, flip or delete them in one step. Without --cut only whole marks move: strokes whose points are all inside and fills whose pixels are. With --cut every stroke or fill crossing the edge is split at the edge: the part outside stays where it is and the part inside moves with the rest, so nothing outside the lasso changes. Without a move, turn, scale, flip or --rm it only lists what is inside and what crosses.

  klad lasso art.klad l3 --polygon '100,100 400,120 380,400 90,380'
  klad lasso art.klad l3 --polygon '100,100 400,120 380,400 90,380' --cut --move 60,-20
  klad lasso art.klad l3 --polygon '...' --cut --rotate 15 --scale 1.2
  klad lasso art.klad l3 --polygon '...' --flip h
  klad lasso art.klad l3 --polygon '...' --cut --rm
  klad lasso art.klad l3 --ellipse 100,100,300,200 --move 40,0
  klad lasso art.klad l3 --at 220,180 --tolerance 0.2 --rm

--box and --ellipse take a box (x,y,w,h) in place of the polygon. --at is a magic wand: it takes the area of one colour around that point of the layer, up to where the colour changes by more than --tolerance (0 to 1), and cuts what crosses its edge, so the parts inside are taken.

Also a lasso op in klad apply: {"op":"lasso","layer":"l3","polygon":[[100,100],[400,120],[380,400]],"cut":true,"x":60,"y":-20} (or "rm":true).

Usage: klad lasso [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --polygon <POLYGON>
          x,y pairs separated by spaces

      --ellipse <X,Y,W,H>
          The ellipse that fits this box, in place of a polygon

      --at <X,Y>
          A magic wand: the area of one colour around this point on the layer, up to its edge (takes the parts inside, as --cut)

      --tolerance <TOLERANCE>
          With --at: how far a colour may be from the one at the point, 0 to 1

          [default: 0.1]

      --box <X,Y,W,H>
          A box in place of a polygon: its top left pixel and its size in pixels

      --cut
          Split strokes and fills crossing the edge and take the inside parts too (pixel marks split between whole pixels)

      --move <OFFSET>
          dx,dy in px

      --rotate <ROTATE>
          Degrees, clockwise

      --scale <SCALE>
          Uniform scale

      --sx <SX>


      --sy <SY>


      --pivot <PIVOT>
          x,y to turn, scale and flip about

      --flip <FLIP>
          Mirror: h (left-right) or v (up-down)

          [possible values: h, v]

      --rm
          Delete what the lasso holds

      --frame <FRAME>
          [default: 0]

      --render
          Render a preview after the edit and print its path (longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad path

```text
Without edit flags: list the points (anchors) of a path, rect or ellipse with their handles, numbered across subpaths. Coordinates are the shape's own, as in its d, before its transform. Any edit turns a rect or ellipse into a path that looks the same.

  klad path art.klad n7
  klad path art.klad n7 --move 3 412,230
  klad path art.klad n7 --nudge 3,4,5 0,-20
  klad path art.klad n7 --handle 3 out 430,210
  klad path art.klad n7 --insert 3,0.5      (split the segment after point 3)
  klad path art.klad n7 --add 418,236       (a point on the nearest segment)
  klad path art.klad n7 --rm 4,5 --corner 2 --smooth 6
  klad path art.klad n7 --simplify 1.5      (fewer, smooth points within 1.5 px)

As ops: {"op":"path","id":"n7","move":3,"to":[412,230]}, "move":[3,4],"by":[0,-20]; "handle":3,"out":[430,210]; "insert":3,"t":0.5; "add":[418,236]; "rm":[4,5]; "corner":2; "smooth":6; "simplify":1.5. A smooth point keeps its handles in line unless "free":true.

Usage: klad path [OPTIONS] <BUNDLE> <NODE>

Arguments:
  <BUNDLE>


  <NODE>


Options:
      --move <POINT> <X,Y>


      --nudge <POINTS> <DX,DY>


      --handle <POINT> <in|out> <X,Y>


      --insert <POINT[,T]>


      --add <X,Y>


      --rm <POINTS>


      --corner <POINTS>


      --smooth <POINTS>


      --simplify <PX>


      --convert
          Turn a rect or ellipse into a path without other changes, or a text into the paths of its letters

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad mv

```text
Move a layer or node: --above, --below, --in, --index

Usage: klad mv [OPTIONS] <BUNDLE> <ID>

Arguments:
  <BUNDLE>


  <ID>


Options:
      --in <INTO>
          Container: group layer, vector layer, cel or group node

      --above <ABOVE>
          Place just above this sibling

      --below <BELOW>
          Place just below this sibling

      --index <INDEX>
          Position in the container, 0 is the bottom

      --frame <FRAME>
          Frame whose cel receives new nodes (default 0)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad apply

```text
Apply many edits from JSON lines in one transaction: all apply or none.

  {"op":"add","layer":{"kind":"vector","name":"sky"}}
  {"op":"add","node":{"type":"rect","x":0,"y":0,"w":100,"h":50,"fill":"#336699"},"in":"l1"}
  {"op":"set","id":"n2","fill":"#ff0000","transform.rotate":15}
  {"op":"rm","id":"n2"}
  {"op":"mv","id":"l1","below":"l3"}
  {"op":"add","cel":{"frame":4,"hold":2},"in":"l3"}

New ids are printed in order.

With --steps every line is an edit of its own, made in order: a step in the history that can be undone alone, and one the open editor shows as it lands. A line may be a list of ops that belong together ([{"op":...},{"op":...}]), and {"pause":600} waits that many ms between two parts. --delay 120 waits after each step, so a drawing made by a script appears mark by mark for someone watching; without a delay the pauses are skipped and the steps run as fast as they can, which is how to try the same file on a copy first. A line that fails stops the run with the lines before it in the drawing: fix it and go on with --from <line>. Ops that need a batch of their own (inbetween, fill --like, paintover) get one this way.

  klad apply art.klad --file ops.jsonl --steps --delay 120
  klad apply art.klad --file ops.jsonl --from 48 --delay 120

Usage: klad apply [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --file <FILE>


      --steps
          One edit per line, in order: each line is its own step in the history, and the open editor shows each one arrive

      --delay <MS>
          With --steps: wait this long after each step, so someone watching sees the drawing grow

      --from <LINE>
          With --steps: start at this line, to go on after a line that failed

      --frame <FRAME>
          Frame to render with --render

          [default: 0]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad render

```text
Render a frame to PNG and print the path

Usage: klad render [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
  -o, --out <OUT>


      --frame <FRAME>
          [default: 0]

      --scale <SCALE>
          Scale (default 1, or longest side 1024 px with --focus; a pixel drawing is enlarged by a whole number to about 512 px)

      --region <REGION>
          Only this canvas region: x,y,w,h

      --focus <FOCUS>
          Zoom to a layer, cel or node, with a margin

      --overlay <OVERLAY>
          Draw on top: ids, bbox, grid, onion, parts, arcs or all (comma separated); onion shows the drawings before (red) and after (green) under each animated layer, parts boxes each named part, arcs the paths of --track

      --track <TRACK>
          With --overlay arcs (implied): a mark (c4:s12), a part (leaf, or lines:leaf) or a point (x,y) whose path across the clip or sheet is drawn; repeat for more

      --depth <DEPTH>
          How deep into groups the overlay labels go

          [default: 1]

      --no-cache
          Replay every stroke instead of using cached tiles

      --repeat <REPEAT>
          Show the picture this many times across and down (up to 9), to check a tile's seams

          [default: 1]

      --references
          Show reference layers (photos to trace over), which renders leave out

      --onion <BEFORE,AFTER>
          Onion skin: how many drawings (or frames) before and after (default 2,2)

      --onion-by <drawings|frames>
          Count the onion skin in drawings (default) or in frames

      --onion-layers <LAYERS>
          Layers that show onion skin (ids or names; default: every layer with more than one drawing)

      --no-tint
          Onion skin without the red and green tint

      --onion-loop <FROM-TO>
          Treat these frames as a loop: the onion skin wraps around inside them

      --sheet <all|FROM-TO|CLIP>
          Render many frames in one grid, labelled with frame numbers, drawing ids and holds

      --drawings
          With --sheet: one cell per drawing (frames that look the same share a cell)

      --cell <CELL>
          With --sheet: the longest side of each cell in px

          [default: 256]

      --columns <COLUMNS>
          With --sheet: cells per row (default: about square)

      --map <normal|height|specular|emission|depth|occlusion>
          Render one of the light maps instead of the picture (see klad maps)

      --invert
          With --map depth: far is white instead of near

      --lit
          Render the picture lit by the drawing's lights through its maps (see klad lights)

  -h, --help
          Print help
```

## klad stroke

```text
Paint with a brush along an SVG path (M, L, H, V, C, S, Q, T, Z; several subpaths make several strokes) or explicit points.

  klad stroke art.klad l3 --brush ink --size 14 --color #1b1b1b --path 'M100 400 C 300 200 500 600 700 400' --pressure 0.1,1,0.05
  klad stroke art.klad l3 --brush ink --size 6 --taper 12,30 --path 'M100 100 Q 200 40 300 120'
  klad stroke art.klad l3 --points '10,10,0.5 40,30,1 80,35,0.2'
  klad stroke art.klad l3 --brush pencil --size 4 --line 100,100,400,100
  klad stroke art.klad l3 --rect 40,40,200,120
  klad stroke art.klad l3 --ellipse 40,40,200,120

--line paints a straight stroke between two points; --rect and --ellipse paint around a rectangle, or the ellipse that fits that box, with the brush: paint, not shapes. Pressure is spread evenly along the stroke. --taper thins the first and last px of the line whatever the pressure. Brushes are a bundle brush id or a library brush (klad brushes). Strokes are marked as agent strokes.

Usage: klad stroke [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --path <PATH>


      --points <POINTS>
          x,y,pressure triples separated by spaces

      --line <X0,Y0,X1,Y1>
          A straight stroke between two points

      --rect <X,Y,W,H>
          A stroke around a rectangle, painted with the brush

      --ellipse <X,Y,W,H>
          A stroke around the ellipse that fits this box, painted with the brush

      --follow
          Bend --points or --line onto the drawing's guides (klad guides --perspective, --ruler, --ellipse), as the brush follows them in the editor

      --brush <BRUSH>
          [default: ink]

      --color <COLOR>
          [default: #000000]

      --size <SIZE>
          [default: 8]

      --opacity <OPACITY>
          [default: 1]

      --flow <FLOW>
          [default: 1]

      --pressure <PRESSURE>
          Pressure along the stroke, for example 0.2,1,0.1

      --speed <SPEED>
          Pen speed in px/s, sets sample spacing and timing

          [default: 700]

      --seed <SEED>


      --taper <TAPER>
          Taper in and out by length in px, for example 12,30 (default: the brush's)

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --second <SECOND>
          The second colour, for brushes that mix towards it with pressure or along the stroke

      --normal <NORMAL>
          On a normal layer: the direction the stroke paints instead of a colour, x,y (how far the surface leans right and down, -1 to 1) or a name: out (facing out, which flattens), n, ne, e, se, s, sw, w, nw, n-steep and the like

          [alias: --facing]

      --string <PX>
          A pulled string this many px long: the brush hangs behind the points and moves only when the string is taut, so wobbles inside it leave a smooth line; the stroke ends at the last point. The same as the string in the editor's brush options, in canvas px

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad fill

```text
Fill a region of a paint layer. A flood fill starts at --at and spreads over pixels within --tolerance of that pixel in the reference: this layer (default), all (everything visible) or a layer id or name. --gap closes openings in the lines up to that many px wide; --expand grows the fill under the lines by that many px. --polygon fills a lasso polygon instead. The fill is stored with its coverage, so it renders the same later; klad refill recomputes it after the lines change.

  klad fill art.klad l2 --at 820,640 --ref lines --gap 4 --color '#c84a3a'
  klad fill art.klad l2 --at 820,640 --ref all --color skin
  klad fill art.klad l2 --polygon '100,100 400,120 260,380' --color '#20304a'

Colours are #rrggbb, #rrggbbaa or a palette name. Also a fill op in klad apply: {"op":"fill","layer":"l2","at":[820,640],"ref":"lines","gap":4,"color":"#c84a3a"}

Usage: klad fill [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --at <AT>
          Seed point x,y for a flood fill

      --polygon <POLYGON>
          Lasso polygon: x,y pairs separated by spaces

      --ref <REFERENCE>
          this (default), all, or a layer id or name

      --tolerance <TOLERANCE>
          0..1, how different a pixel may be from the seed

          [default: 0.1]

      --gap <GAP>
          Close openings in the lines up to this many px

          [default: 0]

      --expand <EXPAND>
          Grow the fill under the lines by this many px

          [default: 2]

      --color <COLOR>
          [default: #000000]

      --opacity <OPACITY>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --like <LIKE>
          Carry the flood fills of this drawing (a cel of the layer) to the layer's other drawings

      --frames <FRAMES>
          With --like: the frames whose drawings get them: all, FROM-TO or a clip

      --shape <SHAPE>
          Fill exactly the area of a vector shape (a group: each closed shape in it), grown by --expand

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad pixel

```text
Put whole pixels of one palette colour on a pixel layer, or erase them. A pixel layer is a grid with no anti-aliasing where one pixel is one canvas pixel; make a pixel drawing with klad new --pixel 64x64, or add a layer with klad add <bundle> layer pixel.

--cells lists them: x,y for one pixel, x0-x1,y for a run along a row, x,y0-y1 for a run down a column and x0-x1,y0-y1 for a block. --color is a palette name, a palette index or #rrggbb; a colour the palette does not have yet is added to it. The pixels become one mark bound to that palette entry, so it can be recoloured (klad set <cel>:s<id> color=...), moved (klad transform) or removed (klad rm) later, and klad strokes lists it. --erase takes those pixels out of the marks under them instead, and leaves no mark of its own.

--path draws SVG path data as a line of pixels: a pixel is the square from x,y to x+1,y+1, so aim at pixel middles (3.5, not 3). Straight segments keep the corners they are given; curves are cleaned so no corner is doubled. --size makes the pencil a square of that many pixels, for --cells and --path alike.

  klad pixel sprite.klad l1 --color '#2b2d42' --cells '3-12,4 3,5-9 12,5-9 3-12,10'
  klad pixel sprite.klad l1 --color '#2b2d42' --path 'M3.5 20.5 C 10 4 22 4 28.5 20.5'
  klad pixel sprite.klad l1 --erase --size 3 --path 'M4.5 4.5 L12.5 12.5'
  klad pixel sprite.klad l1 --color skin --cells '4-11,5-9'
  klad pixel sprite.klad l1 --erase --cells '7,7 8,7'

Shapes on the grid, each one mark: --line x0,y0,x1,y1 is a straight line between two pixels, --rect x,y,w,h and --ellipse x,y,w,h the outline of a rectangle or of the ellipse that fits that box (--filled for all of it), with --size for a thicker outline. --fill x,y is a flood fill: every pixel joined to that one that has exactly its colour, or is empty like it (--diagonal also crosses corners; --ref all reads every visible pixel layer, --ref <layer> another one, so flat colour can go on a layer under the lines).

  klad pixel sprite.klad l1 --color ink --ellipse 4,4,16,12
  klad pixel sprite.klad l1 --color body --fill 12,10
  klad pixel sprite.klad colour --color body --fill 12,10 --ref lines

Shading: --shade 1 (or -1) draws no colour of its own: every pixel it covers takes the next lighter (or darker) colour of its own ramp, so one call shades a form made of several colours; pixels in no ramp, or at its end, stay. --dither 50 draws only that share of the pixels in an even pattern (50 a checkerboard, 25 one in four), and --second gives the others a second colour, for a blend between two ramp steps. --outline draws a one-pixel outline around what the layer shows (--inside on its own edge pixels, --diagonal with the corners, --ref another layer or all).

  klad pixel sprite.klad l1 --shade -1 --rect 4,12,16,4 --filled
  klad pixel sprite.klad l1 --color wood-2 --second wood-3 --dither 50 --rect 4,8,16,2 --filled
  klad pixel sprite.klad l1 --color ink --outline

--grid draws a whole sprite from text, the way klad pixels --plain prints one: legend lines (one character, =, a palette name, a colour, erase or empty), a blank line, then a row of characters per row of pixels. . is empty unless the legend says otherwise. Each character becomes one mark bound to its colour; --at x,y moves the grid's top left.

  klad pixel sprite.klad l1 --grid - <<'GRID'
  i = ink
  b = body

  ..iiii..
  .ibbbbi.
  .ibbbbi.
  ..iiii..
  GRID

--text writes words in whole pixels with hard edges, in --color, its top left at --at; --font picks the font (Inter by default, klad fonts lists them) and --text-size the size of its letters in pixels. The pixels are one mark, as any other, and are not text any more.

  klad pixel sprite.klad l1 --color ink --text 'GO!' --at 2,3 --text-size 9

Also a pixel op in klad apply: {"op":"pixel","layer":"l1","color":"skin","cells":[[4,5],[5,5]]}, with "path":"M3.5 3.5 L9.5 3.5" in place of cells, "size":2, or "erase":true; "line":[x0,y0,x1,y1], "rect":[x,y,w,h] or "ellipse":[x,y,w,h] with "filled":true; "fill":[x,y] with "diagonal" and "ref"; and as a grid {"op":"pixel","layer":"l1","rows":["..ii..",".ibbi."],"legend":{"i":"ink","b":"body"},"at":[0,0]}.

Usage: klad pixel [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --cells <CELLS>
          The pixels: x,y, a row run x0-x1,y, a column run x,y0-y1 or a block x0-x1,y0-y1, separated by spaces

      --line <X0,Y0,X1,Y1>
          A straight line of pixels from one pixel to another

      --rect <X,Y,W,H>
          The outline of a rectangle, its top left pixel and its size in pixels (--filled: all of it)

      --ellipse <X,Y,W,H>
          The outline of the ellipse that fits that box of pixels (--filled: all of it)

      --filled
          With --rect or --ellipse: every pixel inside, not only the outline

      --fill <X,Y>
          Flood fill from that pixel: every pixel joined to it that has exactly its colour (or is empty like it)

      --diagonal
          A fill also spreads across corners (eight neighbours, not four); an outline also takes the corner pixels

      --ref <REFERENCE>
          What a fill or an outline reads: this layer (default), all (every visible pixel layer) or a pixel layer's id or name

      --outline
          A one-pixel outline: every empty pixel that touches a drawn one (--inside: every drawn pixel that touches an empty one)

      --inside
          The outline goes on the drawing's own edge pixels, not around it

      --shade <STEPS>
          Step the colours that are there along their ramps instead of drawing a colour: 1 one lighter, -1 one darker

      --dither <PERCENT>
          Draw only this share of the pixels, in an even pattern: 50 is a checkerboard, 25 one pixel in four

      --second <SECOND>
          With --dither: the colour of the pixels the pattern leaves out

      --grid <FILE>
          Draw a grid of characters from a file (- reads stdin): a legend (i = ink), a blank line, then one row of characters per row of pixels

      --at <AT>
          Where the grid's or the text's top left pixel goes: x,y

          [default: 0,0]

      --text <TEXT>
          Write this text in whole pixels with hard edges, its top left at --at (--font, --text-size)

      --font <FONT>
          The font of --text: one klad has (klad fonts) or a file in the bundle's fonts folder

          [default: Inter]

      --text-size <TEXT_SIZE>
          The size of the --text letters in pixels

          [default: 12]

      --tile <COLUMN,ROW>
          With --grid, in a drawing cut into tiles: put the grid's top left on that tile's (0,0 is the first tile)

      --path <PATH>
          SVG path data drawn as a line of pixels, one pixel wide with no doubled corners on curves: 'M3.5 20.5 C 10 4 22 4 28.5 20.5'

      --mirror-x <X>
          Also draw the mirror image across the upright line at this x: a whole number is the line between two pixels, .5 runs through a column

      --mirror-y <Y>
          Also draw the mirror image across the level line at this y

      --size <SIZE>
          The pencil's size: a square of this many pixels a side (1 to 64)

          [default: 1]

      --color <COLOR>
          A palette name, a palette index or #rrggbb

      --normal <NORMAL>
          On a normal layer: a direction from the drawing's normal palette instead of a colour: out (facing out), n, ne, e, se, s, sw, w, nw, n-steep and the like, or x,y taken to the nearest direction in the palette

      --erase
          Clear these pixels instead of colouring them

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the mark in this named part

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad ink

```text
Ink the outlines of vector shapes (rects, ellipses, paths, groups of them; often on a hidden sketch layer) as strokes on a paint layer. An outline is split into separate strokes at corners sharper than --break degrees, each stroke tapers in and out, and its weight follows rules instead of pressure written by hand: heavier on the side facing away from the light, heavier on the silhouette (the outer edge of the shapes inked together) than on inner lines, thinner along tight curves, with a small seeded wobble.

  klad ink art.klad lines --from body,eye,leg --weight 6 --light -1,-1
  klad ink art.klad lines --from rock --weight 9 --break 45 --gap 3 --wobble 1
  klad ink art.klad lines --path "M10 10 C 80 0 120 60 200 40" --weight 4

The strokes are ordinary agent strokes: klad set, klad transform and the editor edit them. Also an ink op: {"op":"ink","layer":"l3","from":["n5"],"weight":6,"light":[-1,-1],"break":60,"gap":0,"wobble":0.6}.

Usage: klad ink [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --from <FROM>
          Vector shape ids; a group inks every shape in it

      --path <PATH>
          SVG path data to ink instead of shapes

      --weight <WEIGHT>
          The full line weight in px

          [default: 6]

      --light <LIGHT>
          Where the light comes from, x,y (-1,-1: top left)

      --break <BREAK_DEG>
          Split strokes at corners sharper than this many degrees

          [default: 60]

      --gap <GAP>
          Leave this many px open at the ends of each stroke

          [default: 0]

      --wobble <WOBBLE>
          Seeded wobble in px (0: none)

          [default: 0.6]

      --taper <TAPER>
          Taper in,out in px (default: the brush's)

      --brush <BRUSH>
          [default: ink]

      --color <COLOR>
          [default: #000000]

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --hand <HAND>
          How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)

          [default: 1]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad light

```text
Make the two lighting layers of the flat-colour recipe from the shapes: on --shade, the side of each shape facing away from the light (the shape minus itself moved towards the light by --depth, in --soft overlapping steps so the inner edge is soft); on --rim, a thin band along the edge facing the light. Both are lasso fills with a cut, so with the layers clipped to the flats (multiply for shade, screen or add for rim) the light follows the shapes.

  klad light art.klad --from body,head --light -1,-1 --shade shade --rim rim
  klad light art.klad --from rock --shade shade --depth 24 --soft 4 --shade-color '#3a2f50'

Also a light op: {"op":"light","from":["n5"],"light":[-1,-1],"shade":"l5","rim":"l6","depth":14,"soft":3,"rimWidth":4}.

Usage: klad light [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --from <FROM>
          Vector shape ids; a group lights every closed shape in it

      --light <LIGHT>
          Where the light comes from, x,y (-1,-1: top left)

      --shade <SHADE>
          The paint layer for the shade

      --rim <RIM>
          The paint layer for the rim light

      --depth <DEPTH>
          How far the shade reaches into a shape, px

          [default: 14]

      --soft <SOFT>
          Overlapping shade steps (1: a hard edge)

          [default: 3]

      --rim-width <RIM_WIDTH>
          [default: 4]

      --shade-color <SHADE_COLOR>
          [default: #5a4a6a]

      --rim-color <RIM_COLOR>
          [default: #fff1cc]

      --shade-opacity <SHADE_OPACITY>
          [default: 0.6]

      --rim-opacity <RIM_OPACITY>
          [default: 0.85]

      --frame <FRAME>
          [default: 0]

      --lamp <LAMP>
          A lamp at x,y,height in canvas px: each shape is shaded away from it

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad hatch

```text
Fill the area of closed vector shapes (or a polygon) with short tapered strokes, parallel at --angle or following the outline (--along), clipped to the area, with seeded variation.

  klad hatch art.klad shade --in body --angle 35 --spacing 7 --length 10-24
  klad hatch art.klad lines --in trunk --along --spacing 9 --weight 1.5 --color '#3b2a1e'

Also a hatch op: {"op":"hatch","layer":"l5","in":["n5"],"angle":30,"spacing":6,"length":[12,30],"jitter":0.3,"weight":2}.

Usage: klad hatch [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --in <WITHIN>
          Closed vector shapes to hatch inside

      --polygon <POLYGON>
          Or a polygon: x,y pairs separated by spaces

      --angle <ANGLE>
          [default: 30]

      --along
          Follow the outline instead of parallel lines

      --spacing <SPACING>
          [default: 6]

      --length <LENGTH>
          Stroke lengths MIN-MAX px

          [default: 12-30]

      --jitter <JITTER>
          [default: 0.3]

      --weight <WEIGHT>
          Stroke size in px

          [default: 2]

      --brush <BRUSH>
          [default: ink]

      --color <COLOR>
          [default: #000000]

      --opacity <OPACITY>
          [default: 1]

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --hand <HAND>
          How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)

          [default: 1]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad paint

```text
Paint closed vector shapes (or a polygon) as forms. --form round bulges any closed shape like a pillow (its height grows with the distance to its outline), flat is a plane facing --facing x,y,z, cylinder is round across --axis degrees. The light model: a key light from --light x,y at --elevation (or a --lamp x,y,height in canvas px; the shape nearest the lamp gets the full key light and farther ones less, by inverse square), cool fill from above (--fill, --fill-strength), warm bounce from below (--bounce, --bounce-strength) and a darker core just past the terminator (--core). --color is the local colour in full light.

Strokes follow the form: along bands of equal light on round forms, along the axis on cylinders, at --angle on planes. Each takes its colour from the model where it lies and stops where the light changes, so no stroke carries the lit colour into the shadow. Passes go from 2x --weight down to half of it (the small ones only where the form turns), then a decisive pass with --bold in the lights and a few quiet strokes in the shadows (--decisive 0 skips both). Every stroke is drawn like a hand (--hand): its own pressure curve, tapers and width.

Paint on a layer clipped to the flats, or lock the flats layer and paint into it: then strokes run past the outline and a pass of short strokes along it cuts the edge in, so no flat colour shows at the rim. On a plain layer strokes stay inside the outline.

  klad paint art.klad paint --in rock --color '#8a8f96' --light -1,-1
  klad paint art.klad paint --in pillar --form cylinder --axis 90 --color '#c9b8a0' --lamp 200,600,150
  klad paint art.klad paint --in wall --form flat --facing 0,0,1 --angle 0 --weight 10

Also a paint op: {"op":"paint","layer":"l5","in":["n5"],"color":"#5d6a78","light":[-1,-1],"weight":14,"form":"round"}.

Usage: klad paint [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --in <WITHIN>
          Closed vector shapes to paint inside

      --polygon <POLYGON>
          Or a polygon: x,y pairs separated by spaces

      --brush <BRUSH>
          [default: oil]

      --bold <BOLD>
          The brush for the decisive strokes in the lights

          [default: oil-load]

      --color <COLOR>
          The local colour in full light

          [default: #808080]

      --form <FORM>
          round, flat or cylinder

          [default: round]

      --axis <AXIS>
          A cylinder's axis in degrees (90 is vertical)

          [default: 90]

      --facing <FACING>
          A flat form's facing x,y,z (z toward the viewer, y down)

          [default: 0,0,1]

      --light <LIGHT>
          Where the light comes from, as a direction x,y

          [default: -1,-1]

      --elevation <ELEVATION>
          How far the light is toward the viewer (0 grazes the picture)

          [default: 0.6]

      --lamp <LAMP>
          A lamp at x,y,height in canvas px instead of a direction

      --key <KEY>
          The key light's colour

          [default: #fff3e2]

      --fill <FILL>
          The fill light's colour, from above

          [default: #8a9ab8]

      --fill-strength <FILL_STRENGTH>
          [default: 0.16]

      --bounce <BOUNCE>
          The bounce light's colour, from below

          [default: #b08a66]

      --bounce-strength <BOUNCE_STRENGTH>
          [default: 0.1]

      --core <CORE>
          How much darker the core just past the terminator is

          [default: 0.35]

      --shadow <SHADOW>
          The shadow side takes this colour's hue and chroma and keeps its own values (a colour or a palette name)

      --shadow-mix <SHADOW_MIX>
          How far the shadow side goes towards --shadow, 0 to 1

          [default: 0.7]

      --angle <ANGLE>
          Stroke direction on flat forms, degrees

          [default: 30]

      --weight <WEIGHT>
          Stroke size in px of the middle pass

          [default: 14]

      --decisive <DECISIVE>
          How many decisive and quiet strokes, 0 for none

          [default: 1]

      --vary <VARY>
          How much each stroke's value strays

          [default: 0.03]

      --hand <HAND>
          How much each stroke is drawn like a hand (0 gives even strokes)

          [default: 1]

      --opacity <OPACITY>
          [default: 1]

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad prepare

```text
Replay every painted drawing shown in frames --from to --to (all frames by default) into the bundle's cache, so the editor and later renders read them instead of replaying their strokes. Run it after a big change made by the CLI, before the editor opens or plays the file.

  klad prepare art.klad
  klad prepare art.klad --from 0 --to 23

Usage: klad prepare [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --from <FROM>


      --to <TO>


  -h, --help
          Print help (see a summary with '-h')
```

## klad scatter

```text
Scatter copies of a small mark (SVG path data around 0,0) inside closed vector shapes (or a polygon), avoiding other shapes, each copy scaled and turned a little (seeded).

  klad scatter art.klad lines --in ground --mark "M0 0 L0 -18" --count 40 --size 0.7-1.2 --turn -15,15
  klad scatter art.klad lines --in rock --mark "M0 0 L6 3 L10 -2" --spacing 22 --avoid moss

Also a scatter op: {"op":"scatter","layer":"l3","in":["n5"],"mark":"M0 0 L0 -18","count":40,"size":[0.7,1.2],"turn":[-15,15],"avoid":["n9"]}.

Usage: klad scatter [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --in <WITHIN>
          Closed vector shapes to scatter inside

      --polygon <POLYGON>
          Or a polygon: x,y pairs separated by spaces

      --avoid <AVOID>
          Shapes to keep clear of

      --mark <MARK>
          [default: "M0 0 L0 -18"]

      --count <COUNT>
          How many marks (default: one every --spacing px)

      --spacing <SPACING>
          [default: 14]

      --size <SIZE>
          Scale of each copy MIN-MAX

          [default: 0.7-1.2]

      --turn <TURN>
          Turn of each copy MIN,MAX degrees

          [default: -15,15]

      --weight <WEIGHT>
          Stroke size in px

          [default: 2]

      --brush <BRUSH>
          [default: ink]

      --color <COLOR>
          [default: #000000]

      --opacity <OPACITY>
          [default: 1]

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --hand <HAND>
          How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)

          [default: 1]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad foliage

```text
Build each closed shape out of leaves: leaf marks across the clump take their colour from a round form lit by --light (or a --lamp x,y,height), in a few value steps from --shade through --color to --lit (by default darker and cooler, lighter and warmer than --color), with the most variety in the light; then leaves along the outline, most on the side facing the light and the sky, a few glowing (--glow) at the shadow side's edge, so the silhouette breaks up and the sky shows between them. --mass names a shape around the whole crown, so every clump also turns with the big form. --leaf is the leaf size in px, --density how close the leaves sit. Fill a darker, slightly smaller core under each clump first and paint clumps back to front on one layer. The brush is leaves (several leaf shapes, one per dab).

  klad foliage tree.klad canopy --in clump1 --color '#4d7a3b' --light -0.6,-0.8 --leaf 16 --mass crown

Also a foliage op: {"op":"foliage","layer":"canopy","in":["clump1"],"color":"#4d7a3b","light":[-0.6,-0.8],"leaf":16,"mass":"crown"}.

Usage: klad foliage [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --in <WITHIN>
          Closed vector shapes, each a clump of leaves

      --color <COLOR>
          The leaves' middle colour

          [default: #4f7a3c]

      --lit <LIT>
          The lit leaves' colour (default: lighter and warmer)

      --shade <SHADE>
          The shadowed leaves' colour (default: darker and cooler)

      --glow <GLOW>
          Light through thin leaves at the shadow edge (default: a warm yellow-green)

      --light <LIGHT>
          [default: -1,-1]

      --lamp <LAMP>
          A lamp at x,y,height in canvas px instead of a direction

      --leaf <LEAF>
          Leaf size in px

          [default: 14]

      --density <DENSITY>
          How close the leaves sit (2 is twice as many)

          [default: 1]

      --mass <MASS>
          A shape around the whole crown, so each clump also turns with the big form

      --brush <BRUSH>
          [default: leaves]

      --edges-only
          Only the leaves along the outline, not across the clump

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad bone

```text
Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.

Bones go on a bones layer (klad add <bundle> layer bones, or Layer > New bones layer), which draws nothing; klad attach rigs paint layers to them. A bone has a name, an optional parent, a head and a tail in canvas px; a child usually starts where its parent ends. --chain adds several bones at once, each the child of the one before and starting where it ends, through one more point than bones (the editor's bone tool draws chains the same way). Removing a bone removes its children (and the IK on them, its poses keeping their look). Moving a tail takes the heads of the children that start there along; --by moves a bone with all its children.

  klad bone art.klad body --add hip --head 400,500 --tail 400,420
  klad bone art.klad body --add thigh --parent hip --head 400,500 --tail 410,620
  klad bone art.klad body --chain thigh,shin,foot --through '400,500 410,620 405,740 440,745' --parent hip
  klad bone art.klad body --rename thigh --as femur
  klad bone art.klad body --move femur --tail 420,630
  klad bone art.klad body --move femur --by 12,-4
  klad bone art.klad body --reparent femur --parent pelvis
  klad bone art.klad body --rm femur

Also a bone op: {"op":"bone","layer":"body","add":"thigh","parent":"hip","head":[400,500],"tail":[410,620]}, or {"op":"bone","layer":"body","chain":["thigh","shin"],"through":[[400,500],[410,620],[405,740]],"parent":"hip"}.

Usage: klad bone [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --add <ADD>


      --rm <RM>


      --rename <RENAME>


      --as <TO_NAME>


      --move <MOVED>


      --reparent <REPARENT>


      --parent <PARENT>


      --head <HEAD>


      --tail <TAIL>


      --by <BY>
          dx,dy in px: with --move, the bone and its children

      --chain <CHAIN>
          names of a chain of new bones, comma separated: each the child of the one before

      --through <THROUGH>
          the chain's points, 'x,y x,y ...': one more than its bones

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad ik

```text
Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.

An IK turns bones so the end of a limb reaches a target, instead of turning each bone by hand. A limb (--chain 2, when the bone has a parent) turns the bone and its parent so the bone's tail lands on the target, the joint between them bending --bend clockwise or counterclockwise on screen (by default the way it bends in the rest drawing; flip turns it over); out of reach it points straight at the target. An aim (--chain 1) turns the bone to point at the target. --softness (px) eases the limb into full stretch so a knee does not snap straight: it starts slowing that far before full reach and is straight that far past it. Targets are set per pose (klad pose --target), in canvas px, and stay put when the root moves, so a foot stays planted while the body moves; a pose without a target for an IK leaves that limb to its turns. IKs are solved parent first: a foot's aim after its leg's limb.

  klad ik art.klad body --add shin
  klad ik art.klad body --add shin --chain 2 --bend counterclockwise --softness 8
  klad ik art.klad body --add foot --chain 1
  klad ik art.klad body --set shin --bend flip
  klad ik art.klad body --rm shin

Also an ik op: {"op":"ik","layer":"body","add":"shin","chain":2,"bend":"clockwise","softness":8}. Removing an IK (or its bone) keeps every pose as it looks, as turns.

Usage: klad ik [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --add <ADD>


      --set <SET>


      --rm <RM>


      --chain <CHAIN>
          2: a limb, the bone and its parent; 1: an aim, the bone alone

      --bend <BEND>
          which way the limb's joint bends on screen

          [possible values: clockwise, counterclockwise, flip]

      --softness <SOFTNESS>
          px: how far before full reach the limb starts to slow, so it does not snap straight

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad attach

```text
Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.

Bones live on bones layers (klad add <bundle> layer bones, or Layer > New bones layer); a bones layer draws nothing. Any paint layer in the drawing can be rigged to one: attached to a bone (--bone), it moves rigidly with that bone when posed, the way a cut-out arm follows its upper arm, so a character drawn in pieces (upper arm, forearm, hand on their own layers) needs no weights; set to bend (--bend), each of its points moves by the skeleton's weights, for a layer drawn in one piece across a joint. --off unrigs it: posing leaves it as it is. --skeleton names the bones layer when the drawing has more than one (with --bone, the one that has that bone is found).

  klad attach art.klad forearm --bone fore
  klad attach art.klad sleeve --bend --skeleton bones
  klad attach art.klad forearm --off

Also an attach op: {"op":"attach","layer":"forearm","bone":"fore"}; {"op":"attach","layer":"sleeve","skeleton":"bones"} bends; without either it unrigs. Renaming a bone keeps its layers on it; removing it unrigs them.

Usage: klad attach [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --bone <BONE>


      --bend
          bend with the skeleton by its weights, instead of following one bone

      --skeleton <SKELETON>
          the bones layer, when there is more than one

      --off
          unrig: posing leaves the layer as it is

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad solo

```text
Show only one layer: every other layer is hidden, the groups it is in stay shown and the layers inside it keep their own visibility, in one step that klad undo takes back. The editor's alt click on a layer's eye does the same.

  klad solo art.klad lines

Usage: klad solo [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad bones

```text
List the skeletons, their bones and weights, and the posed drawings

Usage: klad bones [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --json


  -h, --help
          Print help
```

## klad weights

```text
Every bone has a weight map over the rest drawing (a grid at a quarter of the canvas resolution); where weights blend, lines bend smoothly; a part held by one bone at weight 1 moves rigidly. --auto starts from the bones (by distance, blending across the joints). --set paints soft round dabs of a weight onto --bone: 'x,y,radius,weight ...'. --part makes a named part of the drawing (at --frame) fully that bone's (and no other's). --smooth blurs the maps a little. render --overlay weights:<bone> shows a bone's map.

  klad weights art.klad body --auto
  klad weights art.klad body --bone shin --set '400,600,30,1 410,640,20,0.8'
  klad weights art.klad body --bone head --part head

Also a weights op: {"op":"weights","layer":"body","bone":"shin","set":[[400,600,30,1]]}.

Usage: klad weights [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --auto


      --bone <BONE>


      --set <SET>


      --part <PART>


      --value <VALUE>
          [default: 1]

      --smooth


      --mode <MODE>
          What --set dabs do: paint toward the weight (the default), add it, remove it, or smooth under the brush

          [possible values: paint, add, remove, smooth]

      --strength <STRENGTH>
          How far one dab moves toward its weight, 0 to 1 (0.1 builds up over dabs)

          [default: 1]

      --hardness <HARDNESS>
          How hard the dab's edge is, 0 (soft) to 1

          [default: 0]

      --at <X,Y>
          With --bone: print that bone's weight at this point (painted and used)

      --frame <FRAME>
          [default: 0]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad pose

```text
Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.

A pose is a turn per bone (degrees from its rest angle, children follow their parent), a move of the whole (--root), and a target per IK (--target, canvas px; see klad ik): the IK's limb turns so its end reaches the target, and the target stays put when the root moves. --mix blends an IK's limb from its turns (0) to reaching the target (1, the default). Every paint layer rigged to the skeleton (klad attach) gets a new drawing at --to: a layer attached to a bone moves with that bone alone; in a layer set to bend each stroke point and fill moves by its bones' weighted blend, the same way Godot's Skeleton2D bends a Polygon2D. The pose is kept on the drawing; posing that frame again re-poses it from the same rest drawing, and posing from a posed drawing starts from its rest drawing. klad inbetween between two poses of one rest drawing turns the bones instead of matching strokes, and moves the targets in straight lines, so a foot planted in both keys stays planted.

  klad pose art.klad body --from 0 --to 4 --bone thigh=25 --bone shin=-40 --root 0,6
  klad pose art.klad body --from 0 --to 8 --target shin=410,740 --root 20,6
  klad pose art.klad body --from 0 --to 12 --target shin=430,700 --mix shin=0.5 --bone shin=-20

Also a pose op: {"op":"pose","layer":"body","from":0,"to":4,"bones":{"thigh":25,"shin":-40},"root":[0,6],"ik":{"shin":{"target":[410,740],"mix":1}}}.

Usage: klad pose [OPTIONS] --to <TO> <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --from <FROM>
          [default: 0]

      --to <TO>


      --bone <BONES>
          name=degrees; repeat for more

      --root <ROOT>
          [default: 0,0]

      --target <TARGETS>
          bone=x,y: where the end of that bone's IK reaches, in canvas px; repeat for more

      --mix <MIXES>
          bone=0..1: how far that IK pulls its limb from the turns to the target (default 1)

      --hold <HOLD>


      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad key

```text
Keys animate a layer, a group or a vector shape without a drawing per frame: x and y (px), rotate (degrees), sx, sy or scale, and opacity, each with its own keys. Between two keys the value follows the first key's ease: linear, in, out, in-out, step, or a curve x1,y1,x2,y2 (as in CSS). Before the first key and after the last the value holds. A layer or group turns and scales about the canvas centre; a shape about its own pivot. --rm removes the keys at that frame (only the named properties, or all).

  klad key art.klad lantern --frame 0 y=0
  klad key art.klad lantern --frame 12 y=-14 --ease in-out
  klad key art.klad glow --frame 6 opacity=0.4
  klad key art.klad lantern --frame 12 --rm

Also a key op: {"op":"key","id":"lantern","frame":12,"y":-14,"ease":"in-out"}.

Usage: klad key [OPTIONS] --frame <FRAME> <BUNDLE> <ID> [VALUES]...

Arguments:
  <BUNDLE>


  <ID>


  [VALUES]...
          prop=value: x, y, rotate, sx, sy, scale, opacity

Options:
      --frame <FRAME>


      --ease <EASE>
          [default: linear]

      --rm


      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad keys

```text
List the keys of every keyed layer, group and shape (or one)

Usage: klad keys [OPTIONS] <BUNDLE> [ID]

Arguments:
  <BUNDLE>


  [ID]


Options:
      --json


  -h, --help
          Print help
```

## klad compare

```text
Render the drawing (or read a PNG or JPEG) at the reference's size and compare the two in OKLab: the value range (L at the 5th, 50th and 95th percentile), mean chroma, stroke texture (mean absolute Laplacian of L), edge sharpness (99th percentile of the gradient) and the mean colour difference, with what differs in words (lighter, bluer, busier, softer edges). --region adds a row per named rectangle; --heat writes a picture of where they differ most (black, red, yellow, white as the difference grows to 20).

  klad compare cafe.klad reference.png --region shade=40,300,200,120 --region cup=610,180,90,120 --heat diff.png

Usage: klad compare [OPTIONS] <DRAWING> <REFERENCE>

Arguments:
  <DRAWING>


  <REFERENCE>


Options:
      --frame <FRAME>
          [default: 0]

      --region <REGIONS>
          name=x,y,w,h in the reference's pixels; repeat for more

      --heat <HEAT>


      --json


  -h, --help
          Print help (see a summary with '-h')
```

## klad paintover

```text
Repaint what is below a paint layer (or the layers in --from) with strokes on that layer: big brushes first, then smaller ones only where the painting still differs from the source by more than --threshold (a colour difference in OKLab, x100), so detail lands where the source has it. Each stroke takes the source's colour where it starts, broken a little warm and cool (--vary), and runs along the forms (across the colour gradient) until the colour under it changes, it reaches --length (in brush widths, min,max) or it would bend more than --curve allows (0 straight, 1 follows every turn). --in limits it to closed shapes; --focus lets the smallest brush work only in and near one shape. The strokes are ordinary strokes in the part "paint over" (--part), one history step, so they take body and relief and can be edited.

For animation, paint over one key, then carry it to the next with --like <cel>: every stroke moves with the marks under it, takes its colour from the new drawing, and strokes are only added (part "paint over added at <frame>") where the new drawing needs them. The carried strokes keep their order, so klad inbetween pairs them part by part and nothing boils; the added strokes belong to one drawing each, so in-betweens leave them unpaired: use --unpaired fade to fade them in and out.

  klad paintover still.klad brushwork --sizes 32,16,8 --threshold 6
  klad paintover walk.klad brushwork --frame 4 --like c12

Also a paintover op, alone in its batch: {"op":"paintover","layer":"brushwork","sizes":[32,16,8],"threshold":6}.

Usage: klad paintover [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --from <FROM>
          Layers to paint from (default: everything below the layer, with the background)

      --in <WITHIN>
          Closed vector shapes to paint inside

      --sizes <SIZES>
          Brush sizes in px, biggest first

          [default: 32 16 8]

      --threshold <THRESHOLD>
          How far the painting may differ from the source (OKLab difference x100)

          [default: 6]

      --length <LENGTH>
          Stroke length in brush widths: min,max

          [default: 1,8]

      --curve <CURVE>
          How closely strokes follow the forms' turns (0 to 1)

          [default: 0.5]

      --brush <BRUSH>
          [default: oil]

      --focus <FOCUS>
          A closed shape: the smallest brush only paints in and near it

      --vary <VARY>
          Warm and cool, light and dark break per stroke (OKLab)

          [default: 0.025]

      --like <LIKE>
          Carry the paint-over of this drawing (a cel id on the same layer) to this frame

      --frames <FRAMES>
          With --like: carry it from drawing to drawing over these frames (a-b), making a drawing on the layer wherever the source starts one

      --part <PART>
          [default: "paint over"]

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad grass

```text
Fill closed shapes with grass blades from the far (top) edge to the near (bottom) one: each blade rises from its root, leans with --wind (degrees) and bends, and is smaller and denser towards the top (--far is the far size against the near one). The ground under them rolls in soft patches about --patch px wide, lit by --light (or a --lamp x,y,height): each blade runs from a dark root to a lit tip in a few value families from --shade through --color to --lit. Along the top edge taller blades (--edge) break the outline against what is behind. Near blades are drawn last.

With a stroke brush (blade, the default, or any round or chalk tip) each blade is a tapered stroke whose colour runs from --color at the root to the lit colour at the tip when the brush blends to a second colour by pressure. With a picture brush (a tip made of pictures, like your own tufts) each blade is one stamp of the picture, turned to the blade. Build your own brush for your grass (klad brushes --picture, --set) and pass it with --brush: the op decides where the marks go and how they are lit, the brush decides what they look like.

  klad grass meadow.klad field --in field-shape --color '#6f8a3c' --light -0.9,-0.45 --blade 30 --far 0.22
  klad grass meadow.klad bank --in bank --brush my-tuft --blade 160 --density 0.1

Also a grass op: {"op":"grass","layer":"field","in":["field-shape"],"color":"#6f8a3c","blade":30,"far":0.22,"wind":12}.

Usage: klad grass [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --in <WITHIN>
          Closed vector shapes to grow grass in

      --color <COLOR>
          The grass's middle colour

          [default: #5f8a3e]

      --lit <LIT>
          The lit tips' colour (default: lighter and warmer)

      --shade <SHADE>
          The shadowed roots' colour (default: darker and cooler)

      --light <LIGHT>
          [default: -1,-1]

      --lamp <LAMP>
          A lamp at x,y,height in canvas px instead of a direction

      --blade <BLADE>
          Blade length in px at the near edge

          [default: 36]

      --width <WIDTH>
          Blade width in px at the near edge (default: an eighth of the length)

      --far <FAR>
          Size at the far edge against the near one

          [default: 0.45]

      --wind <WIND>
          How far the blades lean, degrees (negative leans left)

          [default: 8]

      --density <DENSITY>
          How close the blades stand (2 is twice as many)

          [default: 1]

      --edge <EDGE>
          How much taller the blades along the top edge are

          [default: 1.35]

      --patch <PATCH>
          Width of the ground's light patches in px (default: four blade lengths)

      --brush <BRUSH>
          [default: blade]

      --kinds <KINDS>
          The species, as JSON: [{"name":"fine","share":0.5,"width":0.7},{"brush":"my-clover","low":true,"share":0.2}] (default: a meadow mix of fine, broad, dry, seed heads and clover)

      --seed <SEED>
          [default: 1]

      --frame <FRAME>
          [default: 0]

      --part <PART>
          Put the new marks in this part of the drawing (see klad part)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad gaps

```text
List the closed regions of a fill layer's reference (the lines its flood fills fill against) that no fill on the layer covers: pockets a fill missed, or drawings not coloured yet. Regions open to the canvas edge are the outside and do not count. Each pocket prints its bounds and size, and a render of the frame marks them in magenta with a box.

  klad gaps art.klad colour --frame 4
  klad gaps art.klad colour --sheet all
  klad gaps art.klad colour --sheet walk --ref lines --gap 4

The reference, gap and tolerance default to those of the layer's flood fills on those frames.

Usage: klad gaps [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --frame <FRAME>


      --sheet <all|FROM-TO|CLIP>
          Check many frames

      --ref <REFERENCE>
          this, all or a layer (default: what the layer's fills use)

      --gap <GAP>
          Close openings up to this many px (default: the fills' gap)

      --tolerance <TOLERANCE>


      --min <MIN>
          Ignore pockets smaller than this many px

          [default: 12]

      --render
          Render the frames even when nothing is found

      --json


  -h, --help
          Print help (see a summary with '-h')
```

## klad refill

```text
Recompute the flood fills of a paint cel after the lines they were made from changed

Usage: klad refill [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --frame <FRAME>
          [default: 0]

      --id <ID>
          Only this fill (klad strokes lists fill ids)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad palette

```text
The document palette, kept in doc.json. Named colours can be used wherever a colour goes (--color skin). On pixel layers every mark is bound to the palette colour it was drawn with, so changing that colour here changes the marks.

  klad palette art.klad
  klad palette art.klad --add '#f0c8a0' --name skin
  klad palette art.klad --add '#d0a080' --name skin    (changes skin)
  klad palette art.klad --recolour skin --to '#e8b796'  (by name, colour, index or id)
  klad palette art.klad --rm skin
  klad palette art.klad --load pico-8                  (a palette that comes with klad: klad palettes lists them)
  klad palette art.klad --load my.hex                  (a list of hex colours, one per line, or a GIMP .gpl palette)
  klad palette art.klad --ramp wood --base '#8b5a2b' --steps 5   (wood-1 to wood-5, dark and cool to light and warm)
  klad palette art.klad --ramp skin --of skin-dark,skin,skin-light   (group colours it has, dark to light)

A loaded colour the palette already holds is not added again. A ramp is a row of colours from dark to light, used to shade one material.

Palette variants are named sets of other colours for the same palette (a red and a blue team). The drawing shows one at a time; base is the palette itself. A colour changed while a variant is shown belongs to that variant, and the base keeps its own; a variant follows the base for every colour it has not changed.

  klad palette art.klad --new-variant blue             (a variant, shown at once)
  klad palette art.klad --recolour team --to '#2a6fdb'  (blue's team colour; the base keeps its red)
  klad palette art.klad --variant base                 (show the base again; --variant blue shows blue)
  klad palette art.klad --rename-variant blue --to navy
  klad palette art.klad --rm-variant navy
  klad export art.klad --sheet all --variants          (a sheet for the base and one for each variant, art-blue-sheet.png)
  klad export art.klad --variant blue --scale 8        (one variant, whatever is shown)

As ops: {"op":"palette","add":"#f0c8a0","name":"skin"}, {"op":"palette","rm":"skin"}, {"op":"palette","recolour":"skin","to":"#e8b796"}, {"op":"palette","load":"pico-8"}, {"op":"palette","ramp":"skin","of":["skin-dark","skin"]}, {"op":"palette","set":[{"color":"#1b1b1b","name":"ink"}]}, {"op":"palette","newVariant":"blue"}, {"op":"palette","variant":"base"}, {"op":"palette","rmVariant":"blue"}, {"op":"palette","renameVariant":"blue","to":"navy"}

Usage: klad palette [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --add <ADD>


      --name <NAME>


      --rm <RM>


      --recolour <RECOLOUR>
          Change one colour (a name, a colour, an index or an id) to --to; pixel marks drawn with it change too

      --to <TO>
          The new colour for --recolour, or the new name for --rename-variant

      --variant <VARIANT>
          Show a palette variant (base is the palette itself): every pixel mark takes that variant's colours

      --new-variant <NEW_VARIANT>
          A new palette variant, shown at once; colours changed while it is shown are its own

      --rm-variant <RM_VARIANT>
          Remove a palette variant

      --rename-variant <RENAME_VARIANT>
          Rename a palette variant to --to

      --load <LOAD>
          Add the colours of a palette that comes with klad (klad palettes), or of a .hex or .gpl file

      --ramp <RAMP>
          A ramp of that name: made from --base in --steps, or the palette's own colours listed in --of

      --base <BASE>
          The middle colour of a new ramp

      --steps <STEPS>
          How many colours a new ramp has (2 to 16)

          [default: 5]

      --of <OF>
          The colours of the ramp, dark to light: names, colours, indexes or ids (empty: the ramp is dropped)

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad pixels

```text
Read a pixel layer as a grid of characters, one per pixel, with a legend of its palette colours. It is what the layer shows at the frame: later marks over earlier ones, erased pixels empty. Each colour gets a character (the first letter of its palette name where that is free), . is an empty pixel, and the numbers along the top and the left count the pixels.

  klad pixels sprite.klad l1
  klad pixels sprite.klad l1 --plain > sprite.txt     (the form klad pixel --grid reads back)
  klad pixels sprite.klad l1 --json

To draw from such a text: klad pixel sprite.klad l1 --grid sprite.txt. Each character of the legend becomes one mark bound to its colour.

Usage: klad pixels [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --frame <FRAME>
          [default: 0]

      --plain
          Only the legend and the rows, as klad pixel --grid reads them

      --json


      --tile <COLUMN,ROW>
          In a drawing cut into tiles: only that tile (0,0 is the first), with pixels counted from its own top left

  -h, --help
          Print help (see a summary with '-h')
```

## klad check

```text
Look over the pixel layers of a drawing for the usual slips of pixel art, and list each with its place:

  stray pixel      a single pixel with no neighbour of its colour
  doubled corner   a lone L in a one-pixel line, where the line reads thick (a corner whose arms are both two pixels or longer, as on a box, steps that go on all the way, and the edges of shapes are left alone)
  jagged line      a short run between two longer ones in a one-pixel line, a step that breaks its rhythm
  banding          a band one pixel wide, lighter than one side and darker than the other, that follows the edge next to it for four pixels or more
  off the palette  pixels in a colour that is not a palette entry

  klad check sprite.klad                  every pixel layer, frame 0
  klad check sprite.klad body --frame 4   one layer (or a group's layers) at a frame
  klad check sprite.klad --all            every drawing of every pixel layer
  klad check sprite.klad --json

Places are canvas pixels, x,y from the top left, the way klad pixels counts them. These are places to look at, not errors: a single pixel can be an eye, and a band can be a rim light. klad render --focus or klad pixels shows the spot; klad pixel fixes it.

What stands out is listed first: a single pixel outside the shape or in a field of one colour, an L in a line drawn in the darkest colour around it. Single pixels that sit among other colours (studs, glints, shading) and corners where two shades meet are most likely meant: they are counted in one line as left out, and --json lists them with "minor": true.

Usage: klad check [OPTIONS] <BUNDLE> [LAYER]

Arguments:
  <BUNDLE>


  [LAYER]
          A pixel layer or a group (default: every pixel layer)

Options:
      --frame <FRAME>
          [default: 0]

      --all
          Every drawing on every frame, each once

      --maps
          Look over the light maps instead: normals pointing into the surface, layers that read flat under light, map layers painted where nothing is drawn, glow bigger than what is drawn, and (with --all) seams where a map jumps between frames while the picture does not

      --json


  -h, --help
          Print help (see a summary with '-h')
```

## klad palettes

```text
The palettes that come with klad, to load with klad palette <bundle> --load <name>

Usage: klad palettes [OPTIONS]

Options:
      --json


  -h, --help
          Print help
```

## klad export

```text
Export a transparent PNG of the whole image or one layer or group, at a frame, at any scale from 1/16 to 8 (vectors stay sharp; paint layers are resampled). A pixel drawing exports at whole-number scales only, up to 64 (or 16384 px a side), enlarged pixel for pixel so it stays sharp: --scale 8 turns a 32 px sprite into 256 px. 8-bit PNGs are dithered from the 16-bit float pixels so gradients do not band; --depth 16 writes 16-bit PNGs. --background keeps the canvas background colour.

  klad export art.klad
  klad export art.klad --scale 2
  klad export art.klad --layer lines --scale 4 --depth 16 -o lines.png

Animations (each clip, or the whole timeline when there are no clips):

  klad export art.klad --sheet all [--scale 0.5] [--padding 2] [--max 4096]
      a PNG holding each distinct picture once, trimmed to its pixels (more pages, art-sheet-2.png ..., when it does not fit --max), plus art-sheet.json in Aseprite's array layout: one entry per exposure with its duration in ms, frameTags for clips
  klad export art.klad --sheet run            one clip; --sheet 0-11 a range
  klad export art.klad --frames run           numbered full-size PNGs, one per frame (run-0000.png ...) in art-run/
  klad export art.klad --gif [run] [--scale 8]  an animated GIF with each frame's own duration: one per clip (art-run.gif; clips that loop, loop), or art.gif of the whole timeline; up to 255 colours kept exactly, more are reduced to the nearest of 255, in flat areas of one colour or, with --dither, mixed in a fine even pattern that keeps gradients smooth; transparent unless --background
  klad export art.klad --aseprite             art.aseprite: the pixel layers and groups, the drawing of every frame (holds and links as linked cels), the palette and clips as tags, in RGBA; frames that show the same drawings are one frame with their time added up. Paint and vector layers are left out and named. klad import opens such a file
  klad export art.klad --tileset ../game/art  a drawing cut into tiles (klad canvas --tile 16) as a Godot TileSet: art-tiles.png and art-tiles.tres with one atlas source and a tile for every cell that is not empty; --frame, --scale and --variant choose what is shown
  klad export art.klad --godot ../game/art    the sheet, art.tres (SpriteFrames: one animation per clip with its fps, loop and per-frame durations) and art.tscn (an AnimatedSprite2D placed so the timeline's origin sits on the node's position). For a pixel drawing the scenes set texture_filter to nearest, so the sprite stays sharp in the game. The first folder given is kept in the document (export.godot); later exports and the editor's button write there, and Godot uids are kept so scenes using them keep working. --store replaces a kept folder.

Usage: klad export [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --png
          PNG output (the default for a single image)

      --layer <LAYER>
          A layer or group id or name instead of the whole image

      --frame <FRAME>
          [default: 0]

      --scale <SCALE>
          [default: 1]

      --depth <DEPTH>
          8 (dithered) or 16 bits per channel

          [default: 8]

      --background
          Keep the canvas background instead of transparency

      --references
          Keep reference layers (photos to trace over), which exports leave out

      --clipboard
          Put the picture on the clipboard, for pasting in another app, instead of writing a file

      --svg
          An SVG: the vector layers as shapes, each layer a group; paint and pixel layers as pictures in it unless --vectors-only. With --frames, an SVG per frame

      --vectors-only
          With --svg: leave paint and pixel layers out

      --outline-text
          With --svg: text as the paths of its letters, for apps without the font

      --only <ONLY>
          Only these, cut to them: shapes by id, or strokes as <cel>:s<id> (a selection), comma separated; with --svg shapes only

      --format <FORMAT>
          png, jpeg, webp, tiff, pdf or mp4 (default: from the -o file's extension, else png)

      --quality <1-100>
          JPEG, WebP and MP4 quality (default 90; 80 for MP4)

      --lossless
          With --format webp: keep every pixel exactly

      --matte <COLOUR>
          What shows where the picture is transparent in a JPEG or an MP4 (default white; --background gives the canvas colour)

      --animated [<FRAMES>]
          With --format webp: an animated WebP of these frames: all (one per clip), a clip or a range; an MP4 always plays them (default all)

      --dpi <DPI>
          With --format pdf: the drawing's pixels per inch on the page (default 72: a pixel is a point)

      --paper <PAPER>
          With --format pdf: fit the picture on a paper: a3, a4, a5, letter, legal or tabloid, with ,landscape

      --pages <FRAMES>
          With --format pdf: a page for each of these frames (all, a clip, a range), or clips for a page per clip

      --sheet <SHEET>
          Sprite sheet and Aseprite JSON: all, a clip or a range like 0-11

      --frames <FRAMES>
          Numbered PNGs, one per frame: all, a clip or a range

      --gif [<GIF>]
          An animated GIF: all (a GIF for each clip, or one of the whole timeline), a clip or a range like 0-11

      --dither
          With --gif: where a picture has more than 255 colours, mix the nearest ones in a fine even pattern so gradients do not band

      --aseprite
          An Aseprite file of the drawing's pixel layers: groups, the drawing of every frame, the palette and clips as tags

      --tileset [<TILESET>]
          A Godot TileSet of a drawing cut into tiles (klad canvas --tile): the picture and a .tres with a tile for every cell that is not empty, into this folder (default: the document's export.godot)

      --godot [<GODOT>]
          Godot SpriteFrames and AnimatedSprite2D scene into this folder (default: the document's export.godot)

      --store
          Keep the --godot folder as the document's, replacing the one it has

      --godot-scene [<GODOT_SCENE>]
          A Godot parallax scene: each top-level layer a texture (with its fog) on a Parallax2D that scrolls by 1/(1+depth), into this folder (default: the document's export.godot)

      --godot-rig [<GODOT_RIG>]
          A Godot rig: the rest drawing as Polygon2Ds weighted to a Skeleton2D, and an AnimationPlayer with the poses of every clip, into this folder

      --variant <VARIANT>
          Export in this palette variant (base is the palette itself), whatever the drawing shows now; the file names end in the variant's name

      --variants
          Export once for every palette variant: the base under the usual name, each variant with its name added (art-blue.png)

      --maps <MAPS>
          Light maps beside the picture, the same size, trim and layout: normal, height, specular, emission, depth, occlusion (comma separated) or all; each map is the picture's file name with _n, _h, _s, _e, _d or _o added (art_n.png). Normal maps are written as plain data with no colour profile, depth as 16-bit grey

      --invert
          With --maps depth: far is white instead of near

      --occluders
          Godot exports: shadows from the silhouette, an OccluderPolygon2D for every distinct picture (holes kept) on a LightOccluder2D that switches with the frame; a rig gets one per part, a parallax scene one per plane

      --tolerance <TOLERANCE>
          With --occluders: how far in px the polygon may stray from the edge

          [default: 1.5]

      --shaders <fog,rim,occlusion>
          Godot exports: a sample shader that reads the maps, set on the sprite with the maps as its parameters: fog (towards a colour by depth), rim (a rim light from the height), occlusion (darker creases), or all

      --padding <PADDING>
          Sheets: transparent pixels around each picture

          [default: 2]

      --max <MAX>
          Sheets: largest page side in px

          [default: 4096]

  -o, --out <OUT>
          Where the export goes: a file name, or a folder that exists, which takes the export under its usual name (frames and Godot exports always take a folder)

  -h, --help
          Print help (see a summary with '-h')
```

## klad brushes

```text
List brushes: the built-in library, and with a bundle the brushes it embeds (a document keeps every brush it uses in brushes/<id>.json, so it renders the same when the library changes).

  klad brushes
  klad brushes art.klad
  klad brushes art.klad --show ink

Your brushes are kept in your support folder (KLAD_LIBRARY overrides it) and shown in every drawing's brush tiles. A drawing that uses one keeps its own copy, so it renders the same where your brushes are missing. klad stroke --brush takes them too.

  klad brushes art.klad --save wet-ink [--as wet]
  klad brushes --library
  klad brushes new.klad --take wet-ink
  klad brushes --rename wet-ink 'wet ink' --group wet-ink inks --move wet-ink -1
  klad brushes --forget wet-ink
  klad brushes --export-library inks.json
  klad brushes --import-library inks.json

Usage: klad brushes [OPTIONS] [BUNDLE]

Arguments:
  [BUNDLE]


Options:
      --show <SHOW>
          Print one brush in full (JSON)

      --json


      --set <ID> <FILE>
          Add a brush to the bundle from a JSON file (- for stdin)

      --picture <NAME> <PNG>
          Add a picture (tip or texture) to the bundle's brushes/images

      --library
          List your brushes, the ones every drawing shows

      --save <ID>
          Save the bundle's brush in your brushes

      --as <ID>
          Save it under this id

      --take <ID>
          Give the bundle its own copy of one of your brushes

      --forget <ID>
          Take a brush out of your brushes (drawings keep their copy)

      --rename <ID> <NAME>
          Rename one of your brushes

      --group <ID> <GROUP>
          Put one of your brushes in a group ('' for none)

      --move <ID> <BY>
          Move one of your brushes up (negative) or down the list

      --export-library <FILE>
          Write your brushes, with their pictures, to one file to share

      --import-library <FILE>
          Add the brushes of a shared file to your brushes

  -h, --help
          Print help (see a summary with '-h')
```

## klad effect

```text
Effects apply in order when the layer composes: blur (radius), glow (radius, strength, threshold, color, blend), outline (width, color, inside), shadow (x, y, radius, color), noise (amount, size, seed, mono), displace (amount, size, seed, by: a layer id whose red and green push the pixels). With no effect name it lists them.

Usage: klad effect [OPTIONS] <BUNDLE> <LAYER> [REST]...

Arguments:
  <BUNDLE>


  <LAYER>


  [REST]...
          blur, glow, outline, shadow, noise or displace, then key=value pairs

Options:
      --rm <RM>
          Remove the effect at this position (0 is the first)

      --clear
          Remove every effect

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help (see a summary with '-h')
```

## klad reshape

```text
Bend a brush stroke along a new path; it keeps its pressure, tilt and timing (klad strokes --json gives each stroke's fitted path)

Usage: klad reshape [OPTIONS] --path <PATH> <BUNDLE> <STROKE>

Arguments:
  <BUNDLE>


  <STROKE>
          The stroke, <cel>:s<id>

Options:
      --path <PATH>
          SVG path data the stroke follows from start to end

      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad save-as

```text
Save a copy of a drawing under a new name, next to it unless the name has a folder. Everything outside .cache is copied; the copy starts with no undo history and gets ids of its own when it is first opened, so the two can be edited side by side and merged in git.

  klad save-as art.klad art-v2
  klad save-as art.klad ../shared/art.klad

Usage: klad save-as <BUNDLE> <TO>

Arguments:
  <BUNDLE>


  <TO>
          The copy's name or path (.klad is added)

Options:
  -h, --help
          Print help (see a summary with '-h')
```

## klad rename

```text
Rename a drawing's folder, next to it unless the name has a folder. The undo history and pinned notes go with it. An editor that has it open follows it.

  klad rename art.klad hero

Usage: klad rename <BUNDLE> <TO>

Arguments:
  <BUNDLE>


  <TO>
          The new name or path (.klad is added)

Options:
  -h, --help
          Print help (see a summary with '-h')
```

## klad undo

```text
Undo the last change (from the CLI or the editor)

Usage: klad undo [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad redo

```text
Redo the last undone change

Usage: klad redo [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --render
          Render a preview after the edit and print its path

      --scale <SCALE>
          Preview scale (default: longest side 1024 px)

      --json
          Print the result as JSON

      --overlay <OVERLAY>
          Draw on the preview: ids, bbox, grid or all (comma separated)

  -h, --help
          Print help
```

## klad log

```text
Recent changes, newest first

Usage: klad log [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --limit <LIMIT>
          [default: 20]

      --json


  -h, --help
          Print help
```

## klad selection

```text
What the human has selected in the editor (layer and shapes, with bounds)

Usage: klad selection [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --json


  -h, --help
          Print help
```

## klad notes

```text
Notes the human pinned on the canvas; --done <id> marks one as handled, --clear-done removes the handled ones

Usage: klad notes [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --done <DONE>


      --all
          Include notes already marked done

      --clear-done
          Remove every note marked done

      --json


  -h, --help
          Print help
```

## klad diff

```text
Before and after renders of a change, side by side (default: the last one)

Usage: klad diff [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --step <STEP>
          History step number from klad log

      --frame <FRAME>
          [default: 0]

      --scale <SCALE>


  -h, --help
          Print help
```

## klad info

```text
Paint cels with stroke counts and file sizes

Usage: klad info <BUNDLE>

Arguments:
  <BUNDLE>


Options:
  -h, --help
          Print help
```

## klad repair

```text
Give every layer, drawing or shape whose id is used twice (after a merge) a new id, moving its files along

Usage: klad repair [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --json


  -h, --help
          Print help
```

## klad strokes

```text
List the strokes and fills of a paint layer's cel at a frame

Usage: klad strokes [OPTIONS] <BUNDLE> <LAYER>

Arguments:
  <BUNDLE>


  <LAYER>


Options:
      --frame <FRAME>
          [default: 0]

      --after <AFTER>
          Only strokes with an id above this

          [default: 0]

      --entry <COLOUR>
          On a pixel layer: only the marks of one palette colour (a name, a colour, an index or an id), to edit them together

      --json
          Print strokes as JSON with their points (x, y, pressure)

  -h, --help
          Print help
```

## klad preview

```text
Write the pictures Finder shows for a drawing: space shows QuickLook/Preview.png (up to 1024 px a side) and icons QuickLook/Thumbnail.png (up to 512). Both show frame 0, or the first frame of the first clip; a pixel drawing is enlarged by whole pixels so it stays sharp. The editor writes them in the background when a drawing closes or klad quits; this command is for drawings made without the editor. QuickLook/ stays out of git.

  klad preview art.klad
  klad preview a.klad b.klad --changed
  klad preview --all ~/Drawings --changed

Usage: klad preview [OPTIONS] [BUNDLES]...

Arguments:
  [BUNDLES]...


Options:
      --all <FOLDER>
          Every drawing in a folder

      --changed
          Skip drawings that have not changed since their last preview

  -h, --help
          Print help (see a summary with '-h')
```

## klad hash

```text
Print pixel hashes, for comparing macOS and Linux renders

Usage: klad hash [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --frame <FRAME>
          [default: 0]

      --all
          One line per frame of the timeline

      --no-cache


      --map <normal|height|specular|emission|depth|occlusion>
          Hash a light map instead of the picture

  -h, --help
          Print help
```

## klad demo

```text
Write a sample bundle (vector sky and hills, painted glow, clouds, hatching, grass)

Usage: klad demo [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --size <SIZE>
          [default: 2048]

      --seed <SEED>
          [default: 1]

      --force
          Replace an existing bundle

  -h, --help
          Print help
```

## klad stress

```text
Create a large bundle of synthetic paint layers for editor performance tests

Usage: klad stress [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --size <SIZE>
          [default: 4096]

      --layers <LAYERS>
          [default: 30]

      --strokes <STROKES>
          [default: 300]

      --seed <SEED>
          [default: 1]

      --frames <FRAMES>
          Timeline length; a drawing per layer every --every frames

          [default: 1]

      --every <EVERY>
          [default: 2]

  -h, --help
          Print help
```

## klad scribble

```text
Append synthetic ink strokes to a paint layer (sync test)

Usage: klad scribble [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --layer <LAYER>


      --frame <FRAME>
          [default: 0]

      --count <COUNT>
          [default: 1]

      --seed <SEED>


      --size <SIZE>
          Brush size for every stroke (default: varied)

      --color <COLOR>
          [default: #bf2620]

  -h, --help
          Print help
```

## klad watch

```text
Print editor saves as they arrive, with how long they took to show up here

Usage: klad watch [OPTIONS] <BUNDLE>

Arguments:
  <BUNDLE>


Options:
      --poll
          Poll instead of native file events

      --seconds <SECONDS>
          [default: 120]

  -h, --help
          Print help
```

## klad licences

```text
Print the licence and the third-party notices (every open source part klad is built on)

Usage: klad licences

Options:
  -h, --help
          Print help
```

## klad install

```text
Put klad on the terminal's path, for you and for agents. macOS: a link in /usr/local/bin (asks for your password when that folder is not yours). Linux: a link in ~/.local/bin. Windows: this folder is added to your PATH. --dir puts the link in another folder.

  klad install
  klad install --dir ~/bin

Usage: klad install [OPTIONS]

Options:
      --dir <DIR>


  -h, --help
          Print help (see a summary with '-h')
```

## klad skill

```text
Print an agent skill, to hand to an agent as its instructions.

  klad skill            how an agent draws with klad: the commands, layers, brushes and traps (docs/skill/SKILL.md)
  klad skill drawing    how to work on a picture in any style: deciding the look, planning, light, passes, common mistakes and a check against the look (docs/skill/drawing/SKILL.md)
  klad skill hands      how to draw a hand: a small skeleton in 3D, the grip, one skin around it and the outline taken from that skin (docs/skill/hands/SKILL.md)
  klad skill pixel      the craft of pixel art: size and palette, silhouette, clusters, clean lines, outlines, ramps with hue shift, shading without pillows or banding, anti-aliasing by hand, tiles, animation and a checklist at real size (docs/skill/pixel/SKILL.md)

All of them are under the MIT licence.

Usage: klad skill [WHICH]

Arguments:
  [WHICH]
          Which skill: klad (the default), drawing, hands or pixel

Options:
  -h, --help
          Print help (see a summary with '-h')
```

## klad samples

```text
List the sample drawings that come with klad (the editor's start window shows the same ones), or copy one into a folder to open, render and draw on; the copy is yours, the samples stay as they are. Without --into it goes in the current folder, as <name>.klad (or <name> 2.klad when that is taken). KLAD_SAMPLES points at another samples folder (one holding shipped.json).

  klad samples
  klad samples --copy lantern
  klad samples --copy rig --into ~/Drawings

Usage: klad samples [OPTIONS]

Options:
      --copy <COPY>
          The sample to copy, by name

      --into <INTO>
          The folder the copy goes in (default: the current folder)

      --json


  -h, --help
          Print help (see a summary with '-h')
```

## klad report

```text
Print a problem report to paste into a new issue on klad's GitHub page: klad's version, your system and the last lines of klad's log (errors the editor showed, and crashes), with your home folder written as ~. Nothing is sent. --drawing names the drawing's size and zips it next to itself, without its cache, to attach to the issue; the editor's Help > Report a problem does the same, with its last messages. KLAD_LOG points at another log file.

  klad report
  klad report --drawing art.klad

Usage: klad report [OPTIONS]

Options:
      --drawing <DRAWING>
          A drawing to zip next to itself and attach

  -h, --help
          Print help (see a summary with '-h')
```

## klad updates

```text
Check now whether a newer klad is out, on klad's releases page (the editor also checks once a day by itself, and its About window has check now). KLAD_UPDATE_FEED points it at another feed, a URL or a JSON file shaped like GitHub's latest release.

  klad updates

Usage: klad updates

Options:
  -h, --help
          Print help (see a summary with '-h')
```

## klad trial

```text
How far the free trial is: the edition of this klad (trial or full), the days used and the days left. A day counts only when something is drawn or changed on it; looking, rendering and exporting are free, and stay free after the trial. The full klad has no trial.

  klad trial
  klad trial --json

Usage: klad trial [OPTIONS]

Options:
      --json
          Print {edition, days, used, left, ended, url}

  -h, --help
          Print help (see a summary with '-h')
```

## klad bench

```text
Measure stroke storage, brush speed, replay, cache and compositing

Usage: klad bench [OPTIONS]

Options:
      --strokes <STROKES>
          [default: 10000]

      --size <SIZE>
          [default: 4096]

      --seed <SEED>
          [default: 1]

  -h, --help
          Print help
```

## klad open

```text
Open the editor, on a bundle or on the start window (new, open, recent)

Usage: klad open [BUNDLE]

Arguments:
  [BUNDLE]


Options:
  -h, --help
          Print help
```

## klad mcp

```text
Serve klad to agent apps over the Model Context Protocol, or connect it to one. An agent app (Claude Desktop, the Codex app, Claude Code, Cursor, VS Code) starts `klad mcp` itself and paints and edits drawings through its tools: look, read, edit, run, new, note_done and open. The klad guide comes with it, as a prompt and a resource named klad. The agent works only on drawings in the drawings folder, the folders of recent drawings, the folders added in the editor (File > Connect an agent app) and the ones given with --root.

  klad mcp --status                    (which agent apps are here, and which have klad)
  klad mcp --install claude-desktop     (then quit Claude Desktop and open it again)
  klad mcp --install codex
  klad mcp --print cursor               (what --install writes, to add it by hand)
  klad mcp --uninstall claude-desktop

The editor does the same in File > Connect an agent app, without a terminal.

Usage: klad mcp [OPTIONS]

Options:
      --root <FOLDER>
          A folder the agent may work in, besides the drawings folder and the folders of recent drawings (repeat for more)

      --install <APP>
          Put klad in an agent app's settings: claude-desktop, codex, claude-code, cursor or vscode

      --uninstall <APP>
          Take klad out of an agent app's settings

      --print <APP>
          Print what --install writes, to add it by hand

      --status
          Which agent apps are on this computer, and which have klad

      --client <APP>
          The agent app starting this server (--install and the editor write it), so klad knows that app has started klad

  -h, --help
          Print help (see a summary with '-h')
```
