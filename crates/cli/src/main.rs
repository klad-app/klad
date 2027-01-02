mod agent;
mod arcs;
mod aseprite;
mod bench;
mod brushes;
mod check;
mod colour;
mod compare;
mod demo;
mod edit;
mod export;
mod fills;
mod flatten;
mod fonts;
mod formats;
mod frames;
mod history;
mod inbetween;
mod install;
mod keys;
mod layers;
mod looks;
mod maps;
mod marks;
mod oom;
mod paintover;
mod paths;
mod pixelise;
mod preview;
mod psdfile;
mod rig;
mod roots;
mod scene;
mod shapes;
mod sheet;
mod sheetin;
mod sprites;
mod svgin;
mod svgout;
mod trial;

use agent::{Look, Output};
use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use klad_brush::BrushSet;
use klad_core::bundle::{Blank, Bundle};
use klad_core::doc::Kind;
use klad_core::fill::{EXPAND, FillSource, TOLERANCE};
use klad_core::history::Stack;
use klad_core::markedit::{LassoAction, MarkTransform};
use klad_core::ops::{
    BoneSpec, ClipEdit, CopySpec, CopyTarget, FillSpec, FoliageSpec, GrassSpec, HatchSpec, IkSpec, InbetweenSpec,
    InkSpec, LassoSpec, LightSpec, Op, PaintOverSpec, PaintSpec, PaletteEdit, PixelSpec, Place, PoseSpec, ScatterSpec,
    ShiftSpec, StrokeSpec, WeightsSpec,
};
use klad_core::retime::{Retime, RetimeSpec};
use klad_core::stroke::{fills_of, strokes_of};
use klad_core::timing::{CelAction, CelSpec, FrameSpec};
use klad_core::tween::{Match, Spacing, Unpaired};
use klad_render::maps::Map;
use klad_render::{View, compose};
use marks::{fill_json, hex8, stroke_json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

const VERSION: &str = match env!("KLAD_BUILD").is_empty() {
    true => env!("CARGO_PKG_VERSION"),
    false => concat!(env!("CARGO_PKG_VERSION"), " (", env!("KLAD_BUILD"), ")"),
};

#[derive(Parser)]
#[command(
    name = "klad",
    version = VERSION,
    about = "klad: draw and paint with an agent, from the command line"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct EditFlags {
    #[arg(long, help = "Render a preview after the edit and print its path")]
    render: bool,
    #[arg(long, help = "Preview scale (default: longest side 1024 px)")]
    scale: Option<f32>,
    #[arg(long, help = "Print the result as JSON")]
    json: bool,
    #[arg(long, help = "Draw on the preview: ids, bbox, grid or all (comma separated)")]
    overlay: Option<String>,
}

#[derive(Args)]
struct MarkFlags {
    #[arg(
        long,
        help = "Render a preview after the edit and print its path (longest side 1024 px)"
    )]
    render: bool,
    #[arg(long, help = "Print the result as JSON")]
    json: bool,
    #[arg(long, help = "Draw on the preview: ids, bbox, grid or all (comma separated)")]
    overlay: Option<String>,
}

impl MarkFlags {
    fn edit(&self) -> EditFlags {
        EditFlags {
            render: self.render,
            scale: None,
            json: self.json,
            overlay: self.overlay.clone(),
        }
    }
}

#[derive(Args)]
struct Where {
    #[arg(long = "in", help = "Container: group layer, vector layer, cel or group node")]
    into: Option<String>,
    #[arg(long, help = "Place just above this sibling")]
    above: Option<String>,
    #[arg(long, help = "Place just below this sibling")]
    below: Option<String>,
    #[arg(long, help = "Position in the container, 0 is the bottom")]
    index: Option<usize>,
    #[arg(long, help = "Frame whose cel receives new nodes (default 0)")]
    frame: Option<u32>,
}

impl Where {
    fn place(&self) -> Place {
        Place {
            above: self.above.clone(),
            below: self.below.clone(),
            into: self.into.clone(),
            index: self.index,
            frame: self.frame,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Open an Aseprite file or a picture as a klad pixel drawing",
        long_about = "Make a klad drawing from an Aseprite file (.aseprite or .ase), or a pixel drawing from a picture (.png, .jpg). The drawing is written next to the file (hero.aseprite makes hero.klad) unless -o names it, and its path is printed.\n\n  klad import hero.aseprite\n  klad import hero.ase -o sprites/hero.klad\n  klad import sprite.png                      (a picture of 512 px or less a side, at its own size)\n  klad import sprite@8x.png --size 32         (shrunk to 32 px on its longest side)\n  klad import photo.jpg --size 64 --colors 16\n  klad import photo.jpg                       (larger than 512 px: a painting drawing of its size with the picture on a layer)\n  klad import --clipboard                     (the picture copied in another app: pasted.klad here)\n  klad import logo.svg                        (an SVG: a drawing of its size, a vector layer for each of its groups)\n  klad import logo.svg --into art.klad        (its layers added to a drawing you have)\n\nA picture larger than 512 px a side, without --size or --colors, or any picture with --painting, makes a painting drawing of its size: the picture on a layer at the bottom and a paint layer over it. Otherwise a picture becomes one pixel layer: every solid pixel takes a palette colour, and the palette is the picture's own colours when it has 256 or fewer, else 32 made from it, or --colors N. klad pixelize puts a picture on a layer of a drawing you have, in that drawing's palette.\n\nFrom an Aseprite file, what comes over: image layers as pixel layers with their name, visibility, opacity and blend mode, groups as groups, every cel as a drawing on its frame (linked cels stay linked), the palette with its names, and tags as clips. Frame times become whole frames: a file of 100 ms frames is 10 frames a second, and a frame shown for 300 ms holds for three. Indexed, grey and RGBA files all open; every pixel is bound to its palette colour, and colours a file uses outside its palette are added to it.\n\nWhat does not: tilemap layers, tilesets and slices are left out, a tag that plays backwards or back and forth becomes a clip that plays forwards, and blend modes klad does not have blend as normal. Each of these is said when it happens.\n\nklad export art.klad --aseprite writes a drawing's pixel layers back to an Aseprite file."
    )]
    Import {
        #[arg(
            required_unless_present = "clipboard",
            help = "The file: a PSD, an SVG, an Aseprite file or a picture; several pictures or a folder of them come in as frames"
        )]
        files: Vec<PathBuf>,
        #[arg(
            long,
            conflicts_with = "files",
            help = "The picture on the clipboard, copied in another app (the drawing is pasted.klad here unless -o names it)"
        )]
        clipboard: bool,
        #[arg(
            long,
            help = "A picture: a painting drawing with the picture on a layer, whatever its size (pictures larger than 512 px come in that way already)"
        )]
        painting: bool,
        #[arg(
            long,
            visible_alias = "to",
            value_name = "BUNDLE",
            help = "Add to this drawing instead of making one: an SVG's shapes (a vector layer for each group), or frames (a new layer with a cel per frame and a clip)"
        )]
        into: Option<PathBuf>,
        #[arg(
            long,
            value_name = "WxH",
            help = "A sprite sheet: cut it into cells of this size, each a frame (empty cells are skipped)"
        )]
        cell: Option<String>,
        #[arg(
            long,
            value_name = "COLSxROWS",
            help = "A sprite sheet: cut it into this many columns and rows, each a frame"
        )]
        grid: Option<String>,
        #[arg(long, default_value_t = 0, help = "A sprite sheet: px between the cells")]
        padding: u32,
        #[arg(
            long,
            default_value_t = 0,
            help = "A sprite sheet: px around the cells, at the sheet's edges"
        )]
        margin: u32,
        #[arg(
            long,
            help = "A picture: its longest side in pixels once it is pixel art, 1 to 512 (needed when the picture is larger)"
        )]
        size: Option<u32>,
        #[arg(
            long,
            alias = "colours",
            help = "A picture: reduce it to this many colours, 2 to 256 (default: its own colours when it has 256 or fewer, else 32)"
        )]
        colors: Option<usize>,
        #[arg(
            short,
            long,
            help = "The drawing to make (default: the file's name with .klad, next to it)"
        )]
        out: Option<PathBuf>,
    },
    #[command(
        about = "Make pixels of a picture or of a painted or vector layer",
        long_about = "Turn a picture into pixel art. Each pixel takes one palette colour and becomes part of a pixel mark, so the result is edited like any pixel drawing: recolour a palette colour, move marks, shade along ramps.\n\nA picture file onto a pixel layer of this drawing:\n\n  klad pixelize sprite.klad --image ref.png --to l1               (at its own size, top left)\n  klad pixelize sprite.klad --image photo.jpg --to l1 --size 48 --at 8,8\n\nEvery pixel takes the nearest colour of the drawing's palette, so the picture lands in the colours the sprite already has. --colors N makes N colours from the picture instead and adds them to the palette. --size is the picture's longest side in pixels once it is shrunk (each pixel is the average of the area it covers; a picture enlarged by a whole number comes back exact). Pixels less than half solid are left empty.\n\nA painted or vector layer, or the whole picture, as a new pixel drawing:\n\n  klad pixelize hero.klad --size 64                    (the whole picture, 64 px on its longest side: hero-pixel.klad)\n  klad pixelize hero.klad --layer body --size 48 --colors 12 -o body.klad\n\nEvery frame is pixelised with one set of colours, frames that come out the same hold, and clips are kept. Without --colors the drawing's own palette is used when it has one, else 16 colours are made from the picture. The drawing itself is not changed.\n\nklad import ref.png makes a new pixel drawing straight from a picture file."
    )]
    Pixelize {
        bundle: PathBuf,
        #[arg(
            long,
            requires = "to",
            conflicts_with = "layer",
            help = "A PNG or JPEG file to put on a pixel layer"
        )]
        image: Option<PathBuf>,
        #[arg(
            long,
            requires = "image",
            help = "With --image: the pixel layer it goes on (an id or a name)"
        )]
        to: Option<String>,
        #[arg(
            long,
            requires = "image",
            allow_hyphen_values = true,
            help = "With --image: the canvas pixel of its top left corner, x,y"
        )]
        at: Option<String>,
        #[arg(long, default_value_t = 0, help = "With --image: the frame it is drawn on")]
        frame: u32,
        #[arg(
            long,
            help = "Without --image: the layer or group to pixelise (default: the whole picture)"
        )]
        layer: Option<String>,
        #[arg(long, help = "The longest side in pixels, 1 to 512")]
        size: Option<u32>,
        #[arg(long, alias = "colours", help = "Make this many colours from the picture, 2 to 256")]
        colors: Option<usize>,
        #[arg(
            short,
            long,
            conflicts_with = "image",
            help = "Without --image: the pixel drawing to make"
        )]
        out: Option<PathBuf>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Create an empty bundle with paint layers")]
    New {
        bundle: PathBuf,
        #[arg(long, default_value_t = 2048)]
        width: u32,
        #[arg(long, default_value_t = 2048)]
        height: u32,
        #[arg(long, default_value_t = 1)]
        layers: usize,
        #[arg(long, help = "Background colour, for example #ffffff")]
        background: Option<String>,
        #[arg(long, default_value_t = 12)]
        fps: u32,
        #[arg(long, default_value_t = 1)]
        frames: u32,
        #[arg(long, help = "Add a vector layer named sketch on top, for blocking in shapes")]
        sketch: bool,
        #[arg(
            long,
            help = "Start with a palette of eight colour ramps of four (grey, red, orange, yellow, green, blue, purple, skin), the one the editor gives a new pixel drawing"
        )]
        palette: bool,
        #[arg(
            long,
            value_name = "WxH",
            help = "A pixel art drawing of that many pixels, for example 64x64: its layers are pixel layers"
        )]
        pixel: Option<String>,
        #[arg(long, help = "A tile: what is drawn past an edge comes back in on the other side")]
        wrap: bool,
        #[arg(
            long,
            value_name = "SIZE",
            help = "Cut the drawing into tiles of this size, 16 or 16x24: a tileset (the canvas has to be a whole number of tiles each way)"
        )]
        tile: Option<String>,
    },
    #[command(
        about = "The canvas: its size and background, whether it wraps at its edges, and the size of its tiles",
        long_about = "The canvas: its size and background, and whether it wraps at its edges. On a canvas that wraps, a tile, pixels drawn past an edge come back in on the other side, and fills and outlines go round the edges, so the drawing repeats without a seam. klad render --repeat 3 shows it repeated.\n\n  klad canvas tile.klad\n  klad canvas tile.klad --wrap on\n\nA drawing can also be cut into tiles of one size, a tileset: --tile 16 (or 16x24) sets the size, which the canvas has to be a whole number of each way, and --tile off takes it away. klad pixels and klad pixel --grid then take --tile column,row to read and draw one tile at a time, the editor shows the tile lines, and klad export --tileset writes a Godot TileSet.\n\n  klad canvas tiles.klad --tile 16\n  klad pixels tiles.klad l1 --tile 2,0 --plain\n  klad export tiles.klad --tileset ../game/art\n\nThe whole drawing, with everything tied to its canvas (strokes, shapes, pixels, bones and their weights, light maps and lights, the Godot origin), one history step each:\n\n  klad canvas art.klad --size 2400,1600 --anchor top-left   (a bigger or smaller canvas; nothing scaled)\n  klad canvas art.klad --crop 100,80,1200,900\n  klad canvas art.klad --trim                                 (to what is drawn)\n  klad canvas art.klad --resize 0.5                           (a pixel drawing by whole numbers)\n  klad canvas art.klad --turn 90                              (-90, 180)\n  klad canvas art.klad --flip h                               (v)\n  klad canvas art.klad --paper '#f4efe6'                      (none: see-through)\n\nAs an op: {\"op\":\"canvas\",\"wrap\":true}, {\"op\":\"canvas\",\"tile\":16}, {\"op\":\"canvas\",\"tile\":[16,24]}, {\"op\":\"canvas\",\"tile\":null}; {\"op\":\"canvas\",\"size\":[w,h]} and {\"op\":\"canvas\",\"background\":\"#f4efe6\"} set the size alone (without moving anything) and the paper."
    )]
    Canvas {
        bundle: PathBuf,
        #[arg(long, value_parser = ["on", "off"], help = "Turn wrapping at the edges on or off")]
        wrap: Option<String>,
        #[arg(
            long,
            value_name = "SIZE",
            help = "Cut the drawing into tiles of this size, 16 or 16x24 (off: no tiles); the canvas has to be a whole number of tiles each way"
        )]
        tile: Option<String>,
        #[arg(long, value_name = "W,H", conflicts_with_all = ["crop", "trim", "resize", "turn", "flip"], help = "A bigger or smaller canvas around the drawing, kept in place by --anchor; nothing is scaled")]
        size: Option<String>,
        #[arg(
            long,
            default_value = "center",
            requires = "size",
            help = "With --size: where the drawing stays: top-left, top, top-right, left, center, right, bottom-left, bottom, bottom-right"
        )]
        anchor: String,
        #[arg(long, value_name = "X,Y,W,H", allow_hyphen_values = true, conflicts_with_all = ["trim", "resize", "turn", "flip"], help = "Keep only this area: it becomes the canvas; an area past the edges (x or y below 0, or wider than the canvas) grows it")]
        crop: Option<String>,
        #[arg(long, conflicts_with_all = ["resize", "turn", "flip"], help = "Crop to what is drawn on the visible layers")]
        trim: bool,
        #[arg(long, value_name = "FACTOR", conflicts_with_all = ["turn", "flip"], help = "Scale the whole drawing, 2 or 0.5 (a pixel drawing by whole numbers): strokes and shapes stay sharp")]
        resize: Option<f32>,
        #[arg(long, allow_hyphen_values = true, value_parser = ["90", "-90", "180"], conflicts_with = "flip", help = "Turn the whole drawing: 90 (right), -90 (left) or 180")]
        turn: Option<String>,
        #[arg(long, value_parser = ["h", "v"], help = "Mirror the whole drawing: h (left to right) or v (upside down)")]
        flip: Option<String>,
        #[arg(
            long,
            value_name = "COLOUR",
            help = "The paper colour, #f4efe6, or none for a see-through paper"
        )]
        paper: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "The grid: its spacing, offset, look, and whether it shows and snaps",
        long_about = "The grid over the drawing: its spacing across and down, a stronger line every few lines, where it starts, square or isometric (2:1 for pixel art), its colour and opacity, and two switches: whether it shows in the editor and whether things snap (to the grid, the guides, and other shapes' edges and centres). A drawing cut into tiles starts with the tile size. Without flags it prints the grid. One history step.\n\n  klad grid art.klad --every 16 --sub 4 --show on --snap on\n  klad grid art.klad --every 32,16 --iso\n  klad grid art.klad --off\n\nAs an op: {\"op\":\"grid\",\"every\":16,\"sub\":4,\"show\":true,\"snap\":true}."
    )]
    Grid {
        bundle: PathBuf,
        #[arg(
            long,
            value_name = "PX[,PX]",
            help = "The spacing, across and down (one number for both)"
        )]
        every: Option<String>,
        #[arg(long, help = "A stronger line every this many lines (0: none)")]
        sub: Option<u32>,
        #[arg(long, value_name = "X,Y", allow_hyphen_values = true, help = "Where the grid starts")]
        offset: Option<String>,
        #[arg(long, value_parser = ["on", "off"], help = "Isometric (2:1) instead of square")]
        iso: Option<String>,
        #[arg(long, alias = "color", help = "The grid's colour, #4f8fe8")]
        colour: Option<String>,
        #[arg(long, help = "The grid's opacity, 0 to 1")]
        opacity: Option<f32>,
        #[arg(long, value_parser = ["on", "off"], help = "Show the grid in the editor")]
        show: Option<String>,
        #[arg(long, value_parser = ["on", "off"], help = "Snap to the grid, the guides and other shapes")]
        snap: Option<String>,
        #[arg(long, help = "No grid")]
        off: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Guides: level and upright lines to snap to, and drawing guides (perspective, rulers, ellipses) the brush follows",
        long_about = "Guides: upright lines at x and level lines at y, in canvas px, kept in the drawing. Things snap to them when snapping is on (klad grid --snap on). Without flags it lists them. One history step.\n\n  klad guides art.klad --x 120 --x 480 --y 64\n  klad guides art.klad --rm-x 120\n  klad guides art.klad --clear\n  klad guides art.klad --locked on --hidden off\n\nDrawing guides are what the brush follows while painting in the editor (and klad stroke --follow): one, two or three vanishing points, a ruler line, an ellipse. A stroke runs to the vanishing point it heads for (or stays level or upright), along a ruler (on it when it starts near it, parallel when not), round the ellipse or one of its shape through where it starts.\n\n  klad guides art.klad --perspective -400,300,2400,300 --follow on\n  klad guides art.klad --ruler 100,500,900,420\n  klad guides art.klad --ellipse 512,512,300,120,15\n  klad guides art.klad --rm-guide 0\n\nAs an op: {\"op\":\"guides\",\"x\":[120,480],\"y\":[64]}, with \"rmX\", \"rmY\", \"clear\", \"hidden\", \"locked\" and \"snap\"; drawing guides: {\"op\":\"assists\",\"add\":[{\"kind\":\"perspective\",\"points\":[[-400,300],[2400,300]]}],\"on\":true}, with \"remove\" (numbers) and \"clear\"."
    )]
    Guides {
        bundle: PathBuf,
        #[arg(
            long,
            allow_hyphen_values = true,
            help = "An upright guide at this x (repeat for more)"
        )]
        x: Vec<f32>,
        #[arg(long, allow_hyphen_values = true, help = "A level guide at this y (repeat for more)")]
        y: Vec<f32>,
        #[arg(
            long = "rm-x",
            allow_hyphen_values = true,
            help = "Take the upright guide at this x away"
        )]
        rm_x: Vec<f32>,
        #[arg(
            long = "rm-y",
            allow_hyphen_values = true,
            help = "Take the level guide at this y away"
        )]
        rm_y: Vec<f32>,
        #[arg(long, help = "Take every guide away")]
        clear: bool,
        #[arg(long, value_parser = ["on", "off"], help = "Hide the guides in the editor (they do not snap while hidden)")]
        hidden: Option<String>,
        #[arg(long, value_parser = ["on", "off"], help = "Lock the guides so they cannot be dragged")]
        locked: Option<String>,
        #[arg(
            long,
            value_name = "X,Y[,X,Y[,X,Y]]",
            allow_hyphen_values = true,
            help = "A drawing guide: perspective with one, two or three vanishing points"
        )]
        perspective: Vec<String>,
        #[arg(
            long,
            value_name = "X0,Y0,X1,Y1",
            allow_hyphen_values = true,
            help = "A drawing guide: a ruler line strokes run along"
        )]
        ruler: Vec<String>,
        #[arg(
            long,
            value_name = "CX,CY,RX,RY[,TURN]",
            allow_hyphen_values = true,
            help = "A drawing guide: an ellipse strokes go round (turn in degrees)"
        )]
        ellipse: Vec<String>,
        #[arg(
            long = "rm-guide",
            value_name = "N",
            help = "Take drawing guide N away (0 is the first; klad guides lists them)"
        )]
        rm_guide: Vec<usize>,
        #[arg(long = "clear-drawing-guides", help = "Take every drawing guide away")]
        clear_drawing_guides: bool,
        #[arg(long, value_parser = ["on", "off"], help = "Whether the brush follows the drawing guides in the editor")]
        follow: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Exposure sheet: a row per frame, a column per layer (top first)",
        long_about = "Exposure sheet: a row per frame, a column per layer (top first).\n\nA cel id marks the frame a drawing starts, | that it is still showing, c5->c1 a link (c5 shows c1's drawing), . a blank frame. Clips are listed on the right ([run on their first frame, run] on their last)."
    )]
    Frames {
        bundle: PathBuf,
        #[arg(long)]
        from: Option<u32>,
        #[arg(long)]
        to: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Insert or remove frames in every layer or the listed ones",
        long_about = "Insert or remove frames in every layer or the listed ones.\n\n  klad frame art.klad insert 4 --count 2\n  klad frame art.klad remove 4 --layers l3,l5\n\nInsert: what showed at the frame now shows there and for the inserted frames too (that exposure lengthens), everything after moves later. Remove: exposures over the removed frames get shorter, drawings left with no frames go (links to them take them over), everything after moves earlier. On every layer, clips and the timeline length follow; on listed layers an insert lengthens the timeline only as far as their drawings need (a last drawing without a hold keeps its length)."
    )]
    Frame {
        bundle: PathBuf,
        #[arg(value_parser = ["insert", "remove"])]
        action: String,
        at: u32,
        #[arg(long, default_value_t = 1)]
        count: u32,
        #[arg(long, value_delimiter = ',', help = "Layer ids or names (default: every layer)")]
        layers: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Track marks, parts or points across frames: positions, spacing, ground contacts, feet crossing",
        long_about = "Track things across frames, the way an animator checks arcs and spacing: a mark (c4:s12, through the drawings that keep its id, as in-betweens do), a part (leaf, or lines:leaf: the centre of the part's marks in each drawing) or a point (x,y: carried by the stroke nearest to it). Prints each frame's position, the distance moved since the frame before, and the lowest point. --ground y (one for all tracks, or one per track) adds the frames where a track goes under the ground line or slides along it while touching it (for a cycle drawn in place, --travel gives the px per frame the planted foot should move back by); with two or more tracks, the frames where two of them swap sides (feet crossing) are listed. --check makes any of these an error, for scripts. klad render --overlay arcs --track ... draws the same paths.\n\n  klad arcs walk.klad --track 'near foot' --track 'far foot' --clip walk --ground 610,598 --travel 7 --check\n  klad arcs walk.klad --track c12:s4 --from 12 --to 27 --json"
    )]
    Arcs {
        bundle: PathBuf,
        #[arg(long, required = true)]
        track: Vec<String>,
        #[arg(long, conflicts_with_all = ["from", "to"], help = "The frames of this clip")]
        clip: Option<String>,
        #[arg(long)]
        from: Option<u32>,
        #[arg(long)]
        to: Option<u32>,
        #[arg(
            long,
            allow_hyphen_values = true,
            value_delimiter = ',',
            help = "The ground line's y, one for every track or one per track: report feet under it or sliding on it"
        )]
        ground: Vec<f32>,
        #[arg(
            long,
            default_value_t = 0.0,
            allow_hyphen_values = true,
            help = "For a cycle drawn in place: how far the character travels per frame (px, + to the right); a planted foot should move back by as much"
        )]
        travel: f32,
        #[arg(long, default_value_t = arcs::SLACK, help = "How many px off still counts as on the ground and not sliding")]
        slack: f32,
        #[arg(long)]
        json: bool,
        #[arg(
            long,
            help = "Exit with an error when a track goes under the ground, slides, or two tracks swap sides"
        )]
        check: bool,
    },
    #[command(
        about = "Name a group of marks in a drawing (a part), so in-betweens pair them whatever their ids",
        long_about = "Name a group of marks in a drawing: a part such as leaf, near leg or body. In-betweens pair marks part by part first (in order within a part, nearest shape when the counts differ), whatever their ids; arcs track a part's centre. A mark is in one part at most; naming it again moves it. dup, copy and in-betweens keep parts. --name '' takes the marks out of their part.\n\n  klad part art.klad c4:s14 c4:s15 --name leaf\n  klad part art.klad c9:s17 c9:s18 --name leaf\n  klad stroke art.klad lines --path \"M...\" --part leaf\n\nAlso an op: {\"op\":\"part\",\"ids\":[\"c4:s14\",\"c4:s15\"],\"name\":\"leaf\"}. klad strokes lists each mark's part."
    )]
    Part {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(long)]
        name: String,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Duplicate a layer with its drawings, links and mask, above it",
        long_about = "Duplicate a layer: its drawings, links, in-between marks and mask are copied with new ids, and the copy, named \"<name> copy\", goes right above it.\n\n  klad duplicate art.klad l3\n\nAlso an op in klad apply: {\"op\":\"duplicate\",\"layer\":\"l3\"}."
    )]
    Duplicate {
        bundle: PathBuf,
        layer: String,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Make drawings on the timeline: new, dup, link, unlink, move",
        long_about = "Make drawings on the timeline.\n\n  klad cel art.klad new l3 --frame 4            a blank drawing on layer l3 at frame 4\n  klad cel art.klad dup c4 [--frame 6]           a copy of c4's drawing (default: right after c4's exposure)\n  klad cel art.klad link c4 --frame 8            show c4's drawing again at frame 8\n  klad cel art.klad unlink c9                    turn the link c9 into a drawing of its own\n  klad cel art.klad move c5 --frame 12           start c5 at frame 12, keeping its hold; drawings in the way are pushed along\n\nInside an exposure a new cel takes over the rest of it; elsewhere it lasts until the next cel, or --hold frames (dup and link default to their source's hold). --insert moves later cels of that layer back to make room (only at the start or end of an exposure). Strokes keep their ids in a dup."
    )]
    Cel {
        bundle: PathBuf,
        #[arg(value_parser = ["new", "dup", "link", "unlink", "move"])]
        action: String,
        #[arg(help = "new: the layer; dup, link, unlink, move: the cel")]
        target: String,
        #[arg(long)]
        frame: Option<u32>,
        #[arg(long)]
        hold: Option<u32>,
        #[arg(long)]
        insert: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Copy strokes and fills into another drawing, with new ids, moving them on the way",
        long_about = "Copy strokes and fills (<cel>:s<id>) into another drawing. The copies get new ids, printed as a map (c1:s3 -> c9:s12), and land on top of that drawing in the order they had. --to names the drawing; --frame takes the drawing that starts at that frame; a frame that shows a drawing held from an earlier frame first gets its own copy of that drawing, so the frames before it stay as they were (a new drawing on an empty frame or past the end; a frame that shows a link names its source instead). The marks' own layer unless --layer. The move, turn, scale and flip options are klad transform's, applied to the copies together about the middle of their bounds or --pivot. --cut keeps only the parts inside a polygon.\n\n  klad copy art.klad c1:s3 c1:s4 --frame 4\n  klad copy art.klad c1:s3 --to c9 --move 12,-4 --rotate 8\n  klad copy art.klad c1:s3 --frame 6 --layer shade --flip h --pivot 512,400\n\nAlso a copy op in klad apply: {\"op\":\"copy\",\"ids\":[\"c1:s3\"],\"frame\":4,\"x\":12,\"y\":-4} (or \"to\":\"c9\")."
    )]
    Copy {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(long, conflicts_with = "frame", help = "The drawing (cel id) the copies go into")]
        to: Option<String>,
        #[arg(long, help = "The drawing shown at this frame (a new drawing on an empty frame)")]
        frame: Option<u32>,
        #[arg(long, requires = "frame", help = "With --frame: the layer (default: the marks' own)")]
        layer: Option<String>,
        #[arg(long = "move", value_parser = parse_pair, allow_hyphen_values = true, help = "dx,dy in px")]
        offset: Option<[f32; 2]>,
        #[arg(long, allow_hyphen_values = true, help = "Degrees, clockwise")]
        rotate: Option<f32>,
        #[arg(long, allow_hyphen_values = true, help = "Uniform scale")]
        scale: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sx: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sy: Option<f32>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "x,y to turn, scale and flip about")]
        pivot: Option<[f32; 2]>,
        #[arg(long, value_parser = ["h", "v"], help = "Mirror: h (left-right) or v (up-down)")]
        flip: Option<String>,
        #[arg(
            long,
            help = "Keep only the parts inside this polygon: x,y pairs separated by spaces"
        )]
        cut: Option<String>,
        #[command(flatten)]
        flags: MarkFlags,
    },
    #[command(
        about = "Retime a range of frames: on ones/twos/threes, fit into n frames, reverse, ping-pong",
        long_about = "Retime frames FROM-TO (both included) on every layer, or on --layers (with their masks and children). The range is cut where any of those layers changes what it shows; each piece is one picture.\n\n  klad retime art.klad 0-11 --on 2        every picture shows for 2 frames (ones to twos)\n  klad retime art.klad 0-23 --on 1        and back to ones\n  klad retime art.klad 0-11 --fit 16      the range becomes 16 frames; order and relative timing kept, at least one frame each\n  klad retime art.klad 0-7 --reverse\n  klad retime art.klad 0-7 --pingpong     the pictures again backwards as links, the ends not repeated: a b c d c b\n\nLater cels move by the change in length; on every layer clips move and stretch with it and the timeline grows or shrinks; on listed layers clips stay and the timeline only grows. A drawing that ends up in two places is shown again by a link. One history step. Also a retime op: {\"op\":\"retime\",\"from\":0,\"to\":11,\"on\":2,\"layers\":[\"l3\"]} (or \"fit\":16, \"reverse\":true, \"pingpong\":true)."
    )]
    Retime {
        bundle: PathBuf,
        #[arg(value_parser = parse_frames_span, help = "FROM-TO, both included")]
        range: (u32, u32),
        #[arg(long, help = "Frames per picture: 1, 2, 3 ...")]
        on: Option<u32>,
        #[arg(long, help = "The range becomes this many frames")]
        fit: Option<u32>,
        #[arg(long)]
        reverse: bool,
        #[arg(long)]
        pingpong: bool,
        #[arg(long, value_delimiter = ',', help = "Layer ids or names (default: every layer)")]
        layers: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Make the drawings between two keys: a new cel on each frame between them",
        long_about = "Make in-betweens of two keys on paint layers: the drawings shown at --from and --to (the second key is the frame where a drawing starts; a link there names its source, so a loop's last in-betweens can lead back to its first drawing). By default a new cel on every frame between them; --count n spreads n of them, each holding until the next.\n\n  klad inbetween art.klad --layers lines,colour --from 0 --to 6\n  klad inbetween art.klad --layers lines --from 0 --to 8 --count 3 --spacing in-out\n  klad inbetween art.klad --layers arm --from 4 --to 10 --match near --pair s3=s7\n  klad inbetween art.klad --redo                     after a key changed\n\nStrokes pair by id (a key duplicated from the other keeps its ids), by --match order or by nearest shape; --pair forces pairs (first key id = second key id). Each pair is resampled along its length; points, pressure, tilt, size, opacity, flow, taper and colour move at the spacing (colour evenly in OKLab, so colour the second key for its light and the in-betweens carry the change), and the pair turns and scales along an arc about the point its best-fit rotation turns around, so a swinging limb keeps its length. A line end that touches another line in both keys touches it in every in-between. Lasso fills are interpolated; flood fills are recomputed in each in-between from a seed carried with the lines next to it (the layers they fill against go first). Unpaired marks and fills that fail (a seed on a line, a leak) are left out and listed.\n\nSpacing: even, in (eases in: the in-betweens bunch near the first key), out (they bunch near the second key), in-out, or the positions themselves, 0.2,0.5,0.9. Every in-between remembers its keys (tween in klad show), so --redo remakes them after a key changed; it refuses cels changed since they were made unless --force. One history step."
    )]
    Inbetween {
        bundle: PathBuf,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Paint layers (ids or names; a group means its paint layers)"
        )]
        layers: Vec<String>,
        #[arg(long, help = "The frame of the first key")]
        from: Option<u32>,
        #[arg(long, help = "The frame where the second key starts")]
        to: Option<u32>,
        #[arg(long, help = "How many in-betweens (default: one per frame between the keys)")]
        count: Option<u32>,
        #[arg(
            long,
            default_value = "even",
            help = "even, in, out, in-out, or positions like 0.25,0.5,0.9"
        )]
        spacing: String,
        #[arg(
            long = "match",
            default_value = "id",
            help = "Pair strokes by id, order or near (nearest shape)"
        )]
        matching: String,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Force pairs: s3=s7 (first key's s3 with the second key's s7)"
        )]
        pair: Vec<String>,
        #[arg(
            long,
            help = "Remake the in-betweens (of --layers, between --from and --to when given)"
        )]
        redo: bool,
        #[arg(
            long,
            help = "Replace drawings between the keys, or redo in-betweens changed since they were made"
        )]
        force: bool,
        #[arg(
            long = "loop",
            help = "The second key is the loop's first drawing (the clip holding --from, else frame 0); --to defaults to the loop's end"
        )]
        looping: bool,
        #[arg(
            long,
            requires = "redo",
            help = "With --redo: remake the agent's marks and keep the marks drawn by hand on top, carried with the lines under them"
        )]
        keep_drawn: bool,
        #[arg(
            long,
            value_parser = ["leave", "pop", "fade", "draw-on"],
            default_value = "leave",
            help = "Marks in one key only: leave them out (listed), pop at --at, fade, or draw on along their length"
        )]
        unpaired: String,
        #[arg(long, help = "With --unpaired pop: when it pops, 0 to 1 (default 0.5)")]
        at: Option<f32>,
        #[arg(
            long,
            value_delimiter = ',',
            requires = "redo",
            help = "With --redo: only these in-betweens (cel ids)"
        )]
        only: Vec<String>,
        #[arg(
            long,
            value_delimiter = ',',
            requires = "redo",
            help = "With --redo: these in-betweens keep their hand-drawn marks on top"
        )]
        keep_cels: Vec<String>,
        #[arg(
            long,
            value_delimiter = ',',
            requires = "redo",
            help = "With --redo: these in-betweens are remade with their hand-drawn marks"
        )]
        force_cels: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Copy a font into the bundle for text nodes, by name or from a file, or list the fonts it has",
        long_about = "Copy one of klad's fonts (by family, or family and style) or a font file (TTF or OTF) into the bundle's fonts folder, so text nodes render the same on every machine; a family that klad does not have yet but Google Fonts does is downloaded first. With no font, list the bundle's fonts. Text nodes also take a family name directly (font=Inter, font=\"Inter Bold\") and copy it in themselves.\n\n  klad font art.klad Cinzel\n  klad font art.klad \"Barlow Bold\"\n  klad font art.klad ~/fonts/Signage.ttf\n  klad add art.klad text --in l4 text=INN font=Cinzel size=48 x=120 y=80 fill=#2b1d12"
    )]
    Font { bundle: PathBuf, font: Option<String> },
    #[command(
        about = "List the fonts that come with klad, search the open fonts it can download, or download one",
        long_about = "List the font families that come with klad and the ones downloaded before, by group (sans, serif, mono, display, handwriting, pixel), with their licence and styles; with a bundle, also the fonts it holds. --search looks through every open family on Google Fonts (about 1,900) and --get downloads one into the per-user fonts folder, after which it works like the ones klad ships.\n\n  klad fonts\n  klad fonts --group pixel\n  klad fonts --search \"slab\"\n  klad fonts --get Lobster"
    )]
    Fonts {
        bundle: Option<PathBuf>,
        #[arg(long, help = "Only this group: sans, serif, mono, display, handwriting or pixel")]
        group: Option<String>,
        #[arg(
            long,
            help = "Search the open fonts that can be downloaded, by words of the family name or the group"
        )]
        search: Option<String>,
        #[arg(long, help = "Download this family from Google Fonts into the per-user fonts folder")]
        get: Option<String>,
        #[arg(long, help = "Print JSON")]
        json: bool,
    },
    #[command(
        about = "Fog and haze by depth: show, set or turn off the document's atmosphere",
        long_about = "The atmosphere fades layers at the top of the stack that have a depth (klad set art.klad g2 depth=2) towards the fog colour, blurs them and takes colour out, more the deeper they are.\n\n  klad atmosphere art.klad\n  klad atmosphere art.klad color=#9aa8b8 top=#d8e0e8 density=0.5 blur=1 desaturate=0.15\n  klad atmosphere art.klad --off"
    )]
    Atmosphere {
        bundle: PathBuf,
        props: Vec<String>,
        #[arg(long, help = "Remove the atmosphere")]
        off: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Light maps: show, set or turn off the drawing's normal, height, specular, emission, depth and occlusion maps",
        long_about = "Light maps for 2D lighting in a game: a normal map (OpenGL style, green up, as Godot expects), a height map, a specular map, an emission map, a depth map and an occlusion map, made from what is drawn. Each layer at the top of the stack is part of the drawing's surface, or a surface of its own (klad surface art.klad g2 bevel=6); the surface rounds in from its outline by the bevel, rises where paint with body is thick, and follows the height layers painted on it (klad set art.klad l7 map=height: white raises, black lowers, by the range). Layers with map=normal, map=specular or map=emission paint those maps directly; strokes on a normal layer take a direction (klad stroke --normal nw). Map layers are never drawn in the picture. See them with klad render --map normal, and lit with klad lights and klad render --lit.\n\n  klad maps art.klad\n  klad maps art.klad --on\n  klad maps art.klad bevel=12 profile=round strength=1.5 body=1 range=12\n  klad maps art.klad ambient=#30303c shininess=24\n  klad maps art.klad --off\n\nThe surface: bevel (px the rim rounds over; bevel=fit makes it as deep as the shape at frame 0, so the whole silhouette rounds like a ball), profile (round, chamfer, pillow or flat), strength (how steep the slopes read), body (how much paint with body raises it, 0 for none), range (px a white height layer raises), directions (0 for smooth normals, 9 or 17 for a normal palette of whole directions, the default on pixel art). The light preview: ambient (the colour where no light reaches, like Godot's CanvasModulate) and shininess (how tight the highlights on the specular map are).\n\nLayers add to the maps with klad set: shine=0.6 (0 matte to 1) and specular=#ffd0a0 (the shine's colour) make the specular map; emissive=true makes a layer glow whatever the light (the emission map), glows=#bff2ff,#ffd040 only the parts of it in those colours, on every frame; z=12 brings a layer that many px nearer within its plane (the depth map). A plane's depth (klad set art.klad l1 depth=2) and the height set the rest of the depth map: near is white, the front plane 75% grey, depth 1 half of that. The occlusion map darkens creases and the foot of raised forms."
    )]
    Maps {
        bundle: PathBuf,
        props: Vec<String>,
        #[arg(long, help = "Turn the maps on with the default surface")]
        on: bool,
        #[arg(
            long,
            help = "Turn the maps off: the surface and the lights are forgotten, map layers stay"
        )]
        off: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "A layer's own surface for the light maps, or the drawing's: bevel, profile, strength, body, range and directions",
        long_about = "Set the surface a layer at the top of the stack rounds in from its own outline, instead of being part of the drawing's surface; with no layer, the drawing's surface (which turns the maps on). With no settings it shows the surface.\n\n  klad surface art.klad l2 bevel=6 profile=pillow\n  klad surface sprite.klad l1 --directions 9\n  klad surface art.klad bevel=12\n  klad surface art.klad l2 --off\n\nbevel (px the rim rounds over, or fit: as deep as the layer's shape at frame 0), profile (round, chamfer, pillow or flat), strength, body, range and directions: 0 for smooth normals, 9 for facing out and the eight leans, 17 for those and the eight steep leans. A pixel drawing uses 9 unless told otherwise, so its normal map is painted in whole pixels from a normal palette, as pixel artists paint them by hand."
    )]
    Surface {
        bundle: PathBuf,
        #[arg(help = "A layer at the top of the stack (leave out for the drawing's surface), then key=value settings")]
        args: Vec<String>,
        #[arg(
            long,
            value_name = "0|9|17",
            help = "Normals in a palette of 9 or 17 directions, or 0 for smooth"
        )]
        directions: Option<u32>,
        #[arg(long, help = "The layer is part of the drawing's surface again")]
        off: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Preview lights: list, add, change or remove the lights klad render --lit and the editor light the drawing with",
        long_about = "Lights to preview the light maps with, kept in the drawing (never in its picture). A point light sits at x,y on the canvas, height px in front of it, and fades out at range px; a directional light comes from the direction x,y, its height from 0 (along the picture) to 1 (straight from the front), as in Godot's PointLight2D and DirectionalLight2D.\n\n  klad lights art.klad\n  klad lights art.klad --add point --at 120,80 --height 90 --color '#ffd9a0' --energy 1.2 --range 500\n  klad lights art.klad --add directional --at -1,-1 --height 0.4\n  klad lights art.klad --set 1 --at 300,80\n  klad lights art.klad --rm 2\n  klad lights art.klad --clear\n\nklad render art.klad --lit shows the drawing lit by them."
    )]
    Lights {
        bundle: PathBuf,
        #[arg(long, value_name = "point|directional", help = "Add a light")]
        add: Option<String>,
        #[arg(long = "set", value_name = "N", help = "Change light N (from 1, as listed)")]
        change: Option<usize>,
        #[arg(long, value_name = "N", help = "Remove light N")]
        rm: Option<usize>,
        #[arg(long, help = "Remove every light")]
        clear: bool,
        #[arg(long, allow_hyphen_values = true, value_parser = maps::parse_at, help = "A point light's place x,y, or the direction x,y a directional light comes from")]
        at: Option<[f32; 2]>,
        #[arg(
            long,
            help = "A point light's px in front of the canvas, or a directional light's 0 to 1"
        )]
        height: Option<f32>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        energy: Option<f32>,
        #[arg(long, help = "A point light's px to where it fades out")]
        range: Option<f32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Show the timeline (fps, length, origin, clips) or set fps, length and origin",
        long_about = "Show the timeline (fps, length, origin, clips) or set fps, length and origin.\n\n  klad timeline art.klad\n  klad timeline art.klad --fps 12 --frames 24\n  klad timeline art.klad --origin 512,700      the canvas point a Godot export puts on the node's position\n  klad timeline art.klad --origin centre       back to the middle of the canvas (the default)"
    )]
    Timeline {
        bundle: PathBuf,
        #[arg(long)]
        fps: Option<u32>,
        #[arg(long)]
        frames: Option<u32>,
        #[arg(long, help = "x,y on the canvas, or centre")]
        origin: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "List, add, change, rename and remove clips (named frame ranges)",
        long_about = "List, add, change, rename and remove clips: named frame ranges such as idle, run or attack. Exports turn each clip into an animation; a clip may have its own fps.\n\n  klad clip art.klad                                        list them\n  klad clip art.klad --add run --from 0 --to 11 --loop --fps 12\n  klad clip art.klad --set run --to 15 --no-loop\n  klad clip art.klad --set run --name sprint               rename\n  klad clip art.klad --set run --fps doc                   use the document's fps again\n  klad clip art.klad --rm run\n\nFrames inserted or removed on every layer move and stretch clips; a clip ends where the timeline ends."
    )]
    Clip {
        bundle: PathBuf,
        #[arg(long, conflicts_with_all = ["set", "rm"], help = "Add a clip with this name")]
        add: Option<String>,
        #[arg(long, conflicts_with = "rm", help = "Change the clip with this name")]
        set: Option<String>,
        #[arg(long, help = "Remove the clip with this name")]
        rm: Option<String>,
        #[arg(long, help = "With --set: the clip's new name")]
        name: Option<String>,
        #[arg(long, help = "First frame")]
        from: Option<u32>,
        #[arg(long, help = "Last frame (included)")]
        to: Option<u32>,
        #[arg(long = "loop", conflicts_with = "no_loop", help = "The clip loops")]
        looping: bool,
        #[arg(long = "no-loop", help = "The clip plays once")]
        no_loop: bool,
        #[arg(long, help = "The clip's own fps, or doc for the document's")]
        fps: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Layer tree with ids, kinds, contents and bounds at a frame, top layer first")]
    Ls {
        bundle: PathBuf,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "One layer, cel, node, stroke or fill (<cel>:s<id>) in full (JSON)")]
    Show { bundle: PathBuf, id: String },
    #[command(
        about = "Add a layer, cel or shape",
        long_about = "Add a layer, cel or shape.\n\n  klad add art.klad layer vector name=sky\n  klad add art.klad layer map height --above l2 clip=true      a map layer for the light maps: height, normal, specular or emission\n  klad add art.klad rect --in l2 x=0 y=0 w=2048 h=900 fill=#1b2a41\n  klad add art.klad ellipse --in l2 cx=500 cy=300 rx=80 ry=80 'fill={\"radial\":{\"center\":[500,300],\"radius\":80,\"stops\":[[0,\"#fff6d5\"],[1,\"#f3c76a\"]]}}'\n  klad add art.klad cel --in l3 frame=4 hold=2\n\nValues are JSON when they parse as JSON, otherwise strings. Dotted keys nest: transform.rotate=15, stroke.width=3."
    )]
    Add {
        bundle: PathBuf,
        #[arg(help = "layer, cel, mask, rect, ellipse, path, group, rays, image, scatter, repeat, mirror or text")]
        what: String,
        #[arg(
            help = "For layers the kind first (paint, pixel, vector, group, bones, image with src=photo.jpg or src=clipboard, or adjust and its type: hsl, levels, curves, balance, gradient-map, fill), then key=value pairs"
        )]
        rest: Vec<String>,
        #[command(flatten)]
        place: Where,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Change properties: klad set art.klad n4 fill=#ff0000 transform.rotate=15 (null removes)",
        long_about = "Change properties of a layer, cel, shape, stroke or fill. Values are JSON when they parse as JSON, otherwise strings; null removes a key. Dotted keys nest.\n\n  klad set art.klad n4 fill=#ff0000 transform.rotate=15\n  klad set art.klad l2 opacity=0.5 blend=multiply\n  klad set art.klad c4:s12 color=#c84a3a size=6 brush=pencil\n  klad set art.klad c4:s7 color=skin opacity=0.8\n\nShapes take fill=none for no fill and stroke=none (or stroke=null) for no outline. Strokes take color, size, opacity, flow, brush and taper ([in,out] or null); fills take color and opacity. Colours may be palette names."
    )]
    Set {
        bundle: PathBuf,
        id: String,
        props: Vec<String>,
        #[arg(long, default_value_t = 0, help = "Frame to render with --render")]
        frame: u32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Recolour strokes and fills together: the group moves to the colour and each keeps its own lighter or darker shade",
        long_about = "Recolour strokes and fills together. The group's average colour moves to --to and every mark keeps its own difference from that average (in OKLab: lighter, darker, warmer, cooler), so painted strokes stay painted. One mark takes the colour as it is. One history step.\n\n  klad recolour art.klad c9:s12 c9:s13 c9:s40 --to '#e3962f'\n  klad recolour art.klad c9:s12 c9:s13 --to skin\n\nPixel marks take exactly the colour and its palette entry, with no shades kept. On pixel layers there are two more forms: --step moves each mark along its colour's ramp (1 one lighter, -1 one darker), and --from replaces a colour, taking every mark drawn in it (in one --layer or at one --frame, or everywhere).\n\n  klad recolour sprite.klad c2:s4 c2:s9 --step -1\n  klad recolour sprite.klad --from skin --to skin-dark --layer l1"
    )]
    Recolour {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(
            long,
            required_unless_present = "step",
            help = "The colour: #rrggbb or a palette name"
        )]
        to: Option<String>,
        #[arg(
            long,
            value_name = "STEPS",
            allow_hyphen_values = true,
            conflicts_with_all = ["to", "from"],
            help = "Pixel marks: step each along its colour's ramp instead, 1 one lighter, -1 one darker"
        )]
        step: Option<i32>,
        #[arg(
            long,
            value_name = "COLOUR",
            requires = "to",
            help = "Pixel layers: in place of marks, every mark of this palette colour (a name, a colour, an index or an id)"
        )]
        from: Option<String>,
        #[arg(
            long,
            requires = "from",
            help = "With --from: only this pixel layer (default: every pixel layer)"
        )]
        layer: Option<String>,
        #[arg(
            long,
            requires = "from",
            help = "With --from: only the drawing at this frame (default: every drawing)"
        )]
        frame: Option<u32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Detach eraser, smudge and blender strokes from the marks they are attached to",
        long_about = "Detach eraser, smudge and blender strokes from the marks they are attached to. Give the modifier strokes, or marks to detach every modifier attached to them. A detached eraser erases whatever is under it again, and none of them move with other marks any more. One history step.\n\n  klad detach art.klad c9:s40\n  klad detach art.klad c9:s12 c9:s13"
    )]
    Detach {
        bundle: PathBuf,
        ids: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Merge layers into the lowest of them, or every visible layer into one picture",
        long_about = "Merge layers of one kind into the lowest of them, frame by frame: paint into paint keeps the strokes and fills as they are, pixel into pixel the pixels, vector into vector the shapes (in a group that keeps the layer's opacity). A see-through upper layer's opacity goes onto each of its strokes, so where they overlap they look a little stronger. Strokes and fills painted with lock alpha stay on the paint of their own layer: where one would now reach the paint of a layer under it, it gets a cut along its layer's edge. Layers of different kinds, with masks, clipping, blend modes, effects or animated keys, or in different groups, are refused with the reason. One history step.\n\n  klad merge art.klad lines ink            (ink merges into lines, the lower of the two)\n  klad merge art.klad --down ink           (ink merges into the layer under it)\n  klad merge art.klad --visible            (every visible layer: merged as above when they can be, else one picture on a vector layer named merged)"
    )]
    Merge {
        bundle: PathBuf,
        layers: Vec<String>,
        #[arg(long, value_name = "LAYER", conflicts_with_all = ["layers", "visible"], help = "Merge this layer into the one under it")]
        down: Option<String>,
        #[arg(
            long,
            conflicts_with = "layers",
            help = "Every visible layer that is not a reference"
        )]
        visible: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Take a group apart: its layers go where it was",
        long_about = "Take a group apart: its layers take its place, in the same order, and the group is gone. A see-through group passes its opacity on to each layer, a hidden one hides them; its blend mode, mask and effects go, and the command says so. One history step.\n\n  klad ungroup art.klad trees"
    )]
    Ungroup {
        bundle: PathBuf,
        group: String,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Give shapes the look of another: its fill, outline and opacity",
        long_about = "Give shapes the look of another shape: its fill (colour or gradient), its outline (colour, width, ends, joins and dashes) and its opacity. One history step.\n\n  klad style art.klad n4 n7 n9        (n7 and n9 take the look of n4)\n\nAlso a style op: {\"op\":\"style\",\"from\":\"n4\",\"ids\":[\"n7\",\"n9\"]}."
    )]
    Style {
        bundle: PathBuf,
        from: String,
        #[arg(required = true)]
        ids: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Unite, subtract, intersect or exclude shapes into one path",
        long_about = "Combine two shapes or more of one vector layer into one path, as their outlines overlap: --unite takes all of them, --subtract takes the shapes in front away from the one at the back, --intersect keeps where they all overlap, --exclude where an odd number of them do. The path takes the place, fill, outline and opacity of the shape at the back, and the shapes are gone. Rectangles, ellipses, paths and text combine; groups do not. One history step.\n\n  klad combine art.klad n3 n4 --unite\n  klad combine art.klad n3 n4 n5 --subtract"
    )]
    Combine {
        bundle: PathBuf,
        #[arg(required = true)]
        ids: Vec<String>,
        #[arg(long, group = "how")]
        unite: bool,
        #[arg(long, group = "how")]
        subtract: bool,
        #[arg(long, group = "how")]
        intersect: bool,
        #[arg(long, group = "how")]
        exclude: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Put shapes, strokes or fills in front of or behind the others on their layer",
        long_about = "Put shapes, strokes or fills in front of or behind the others on their layer. Shapes are the nodes of a vector layer (they change places among the shapes of their drawing or group); strokes and fills are <cel>:s<id> and change places among the marks of their drawing, with the erasers and smudges attached to them. --front and --back go all the way; --up and --down go one place, past the next shape, or for marks past the next mark they overlap. Several things keep their order among themselves. One history step.\n\n  klad order art.klad n4 --front\n  klad order art.klad c9:s12 c9:s13 --down"
    )]
    Order {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(long, help = "In front of everything on the layer")]
        front: bool,
        #[arg(long, help = "Behind everything on the layer")]
        back: bool,
        #[arg(long, help = "One place nearer the front")]
        up: bool,
        #[arg(long, help = "One place further back")]
        down: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Align shapes to each other, the canvas or one shape, or spread them evenly",
        long_about = "Align shapes (the nodes of a vector layer) by their bounds on the canvas, or spread them evenly. --x lines up left edges, centres or right edges; --y lines up tops, middles or bottoms; both together stack them on one point. Without --to they line up on the bounds of the shapes together, so the outermost one stays; --to canvas uses the canvas (one shape is enough), --to <id> uses that shape, which stays where it is. --spread x or y keeps the two outer shapes and makes the gaps between neighbours equal; with --gap the first stays and each next one follows that many px after it. Aligning one way and spreading the other go together. A shape inside a group moves by the distance seen on the canvas. One history step.\n\n  klad align art.klad n3 n4 n7 --y middle\n  klad align art.klad n3 n4 n7 --y middle --spread x\n  klad align art.klad n3 n4 n7 --spread x --gap 24\n  klad align art.klad title --x centre --to canvas\n  klad align art.klad n4 n7 --x left --to n3"
    )]
    Align {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(long, value_parser = ["left", "centre", "center", "right"], help = "Line up left edges, centres or right edges")]
        x: Option<String>,
        #[arg(long, value_parser = ["top", "middle", "bottom"], help = "Line up tops, middles or bottoms")]
        y: Option<String>,
        #[arg(long, value_parser = ["x", "y"], help = "Make the gaps between neighbours equal, across (x) or down (y)")]
        spread: Option<String>,
        #[arg(
            long,
            allow_hyphen_values = true,
            help = "With --spread: px between neighbours, counted from the first"
        )]
        gap: Option<f32>,
        #[arg(
            long,
            help = "What to line up on: canvas, or a shape id that stays put (default: the shapes together)"
        )]
        to: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Remove layers, cels or nodes")]
    Rm {
        bundle: PathBuf,
        ids: Vec<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Move, rotate or scale strokes and fills (<cel>:s<id>), or a whole layer or group (--layer)",
        long_about = "Move, rotate or scale strokes and fills, addressed as <cel>:s<id> (klad strokes lists them). Rotation and scale turn about --pivot, by default the middle of the marks' bounds. Stroke sizes and tapers scale with them; fills move by whole pixels and are resampled when turned or scaled.\n\n--layer moves a whole layer or group instead: the marks of every drawing on it and on the layers in it (--only <frame>: just the drawings shown at that frame), its shapes, and with every drawing also its bones, its weights and its poses' roots and targets, so a rigged character moves as one. Shapes scale evenly only, and a layer with keyed shapes can only be moved. The pivot defaults to the middle of everything moved.\n\n  klad transform art.klad c4:s12 c4:s13 --move 40,-10\n  klad transform art.klad c4:s12 --rotate 15 --scale 1.2\n  klad transform art.klad c4:s3 c4:s5 --sx -1 --pivot 512,400\n  klad transform art.klad --layer figure --move -120,0\n  klad transform art.klad --layer sky --scale 1.1 --only 12\n\nAlso a transform op in klad apply: {\"op\":\"transform\",\"ids\":[\"c4:s12\"],\"x\":40,\"y\":-10,\"rotate\":15,\"sx\":1.2,\"sy\":1.2}, or for a layer {\"op\":\"transform\",\"layer\":\"figure\",\"x\":-120,\"y\":0,\"only\":12}."
    )]
    Transform {
        bundle: PathBuf,
        ids: Vec<String>,
        #[arg(
            long,
            help = "a whole layer or group, every drawing on it (with its bones and poses), instead of ids"
        )]
        layer: Option<String>,
        #[arg(long, help = "with --layer: only the drawings shown at this frame")]
        only: Option<u32>,
        #[arg(long = "move", value_parser = parse_pair, allow_hyphen_values = true, help = "dx,dy in px")]
        offset: Option<[f32; 2]>,
        #[arg(long, allow_hyphen_values = true, help = "Degrees, clockwise")]
        rotate: Option<f32>,
        #[arg(long, allow_hyphen_values = true, help = "Uniform scale")]
        scale: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sx: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sy: Option<f32>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "x,y to turn and scale about")]
        pivot: Option<[f32; 2]>,
        #[arg(long, value_parser = ["h", "v"], help = "Mirror: h (left-right) or v (up-down)")]
        flip: Option<String>,
        #[arg(long, default_value_t = 0, help = "Frame to render with --render")]
        frame: u32,
        #[command(flatten)]
        flags: MarkFlags,
    },
    #[command(
        about = "Lasso strokes and fills on a paint layer; --cut also takes the parts crossing the edge",
        long_about = "Select the strokes and fills of a paint layer inside a polygon and move, turn, scale, flip or delete them in one step. Without --cut only whole marks move: strokes whose points are all inside and fills whose pixels are. With --cut every stroke or fill crossing the edge is split at the edge: the part outside stays where it is and the part inside moves with the rest, so nothing outside the lasso changes. Without a move, turn, scale, flip or --rm it only lists what is inside and what crosses.\n\n  klad lasso art.klad l3 --polygon '100,100 400,120 380,400 90,380'\n  klad lasso art.klad l3 --polygon '100,100 400,120 380,400 90,380' --cut --move 60,-20\n  klad lasso art.klad l3 --polygon '...' --cut --rotate 15 --scale 1.2\n  klad lasso art.klad l3 --polygon '...' --flip h\n  klad lasso art.klad l3 --polygon '...' --cut --rm\n  klad lasso art.klad l3 --ellipse 100,100,300,200 --move 40,0\n  klad lasso art.klad l3 --at 220,180 --tolerance 0.2 --rm\n\n--box and --ellipse take a box (x,y,w,h) in place of the polygon. --at is a magic wand: it takes the area of one colour around that point of the layer, up to where the colour changes by more than --tolerance (0 to 1), and cuts what crosses its edge, so the parts inside are taken.\n\nAlso a lasso op in klad apply: {\"op\":\"lasso\",\"layer\":\"l3\",\"polygon\":[[100,100],[400,120],[380,400]],\"cut\":true,\"x\":60,\"y\":-20} (or \"rm\":true)."
    )]
    Lasso {
        bundle: PathBuf,
        layer: String,
        #[arg(long, required_unless_present_any = ["area", "ellipse", "at"], help = "x,y pairs separated by spaces")]
        polygon: Option<String>,
        #[arg(long, value_name = "X,Y,W,H", conflicts_with_all = ["polygon", "area", "at"], help = "The ellipse that fits this box, in place of a polygon")]
        ellipse: Option<String>,
        #[arg(long, value_name = "X,Y", value_parser = parse_pair, conflicts_with_all = ["polygon", "area"], help = "A magic wand: the area of one colour around this point on the layer, up to its edge (takes the parts inside, as --cut)")]
        at: Option<[f32; 2]>,
        #[arg(long, default_value_t = klad_render::wand::TOLERANCE, requires = "at", help = "With --at: how far a colour may be from the one at the point, 0 to 1")]
        tolerance: f32,
        #[arg(
            long = "box",
            value_name = "X,Y,W,H",
            value_parser = parse_box,
            allow_hyphen_values = true,
            conflicts_with = "polygon",
            help = "A box in place of a polygon: its top left pixel and its size in pixels"
        )]
        area: Option<[i64; 4]>,
        #[arg(
            long,
            help = "Split strokes and fills crossing the edge and take the inside parts too (pixel marks split between whole pixels)"
        )]
        cut: bool,
        #[arg(long = "move", value_parser = parse_pair, allow_hyphen_values = true, help = "dx,dy in px")]
        offset: Option<[f32; 2]>,
        #[arg(long, allow_hyphen_values = true, help = "Degrees, clockwise")]
        rotate: Option<f32>,
        #[arg(long, allow_hyphen_values = true, help = "Uniform scale")]
        scale: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sx: Option<f32>,
        #[arg(long, allow_hyphen_values = true)]
        sy: Option<f32>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "x,y to turn, scale and flip about")]
        pivot: Option<[f32; 2]>,
        #[arg(long, value_parser = ["h", "v"], help = "Mirror: h (left-right) or v (up-down)")]
        flip: Option<String>,
        #[arg(long, help = "Delete what the lasso holds")]
        rm: bool,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[command(flatten)]
        flags: MarkFlags,
    },
    #[command(
        about = "List the points of a path, rect or ellipse, or edit them",
        long_about = "Without edit flags: list the points (anchors) of a path, rect or ellipse with their handles, numbered across subpaths. Coordinates are the shape's own, as in its d, before its transform. Any edit turns a rect or ellipse into a path that looks the same.\n\n  klad path art.klad n7\n  klad path art.klad n7 --move 3 412,230\n  klad path art.klad n7 --nudge 3,4,5 0,-20\n  klad path art.klad n7 --handle 3 out 430,210\n  klad path art.klad n7 --insert 3,0.5      (split the segment after point 3)\n  klad path art.klad n7 --add 418,236       (a point on the nearest segment)\n  klad path art.klad n7 --rm 4,5 --corner 2 --smooth 6\n  klad path art.klad n7 --simplify 1.5      (fewer, smooth points within 1.5 px)\n\nAs ops: {\"op\":\"path\",\"id\":\"n7\",\"move\":3,\"to\":[412,230]}, \"move\":[3,4],\"by\":[0,-20]; \"handle\":3,\"out\":[430,210]; \"insert\":3,\"t\":0.5; \"add\":[418,236]; \"rm\":[4,5]; \"corner\":2; \"smooth\":6; \"simplify\":1.5. A smooth point keeps its handles in line unless \"free\":true."
    )]
    Path {
        bundle: PathBuf,
        node: String,
        #[arg(long = "move", num_args = 2, value_names = ["POINT", "X,Y"], allow_hyphen_values = true)]
        move_to: Option<Vec<String>>,
        #[arg(long, num_args = 2, value_names = ["POINTS", "DX,DY"], allow_hyphen_values = true)]
        nudge: Option<Vec<String>>,
        #[arg(long, num_args = 3, value_names = ["POINT", "in|out", "X,Y"], allow_hyphen_values = true)]
        handle: Option<Vec<String>>,
        #[arg(long, value_name = "POINT[,T]")]
        insert: Option<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, value_name = "X,Y")]
        add: Option<[f32; 2]>,
        #[arg(long, value_name = "POINTS")]
        rm: Option<String>,
        #[arg(long, value_name = "POINTS")]
        corner: Option<String>,
        #[arg(long, value_name = "POINTS")]
        smooth: Option<String>,
        #[arg(long, value_name = "PX")]
        simplify: Option<f32>,
        #[arg(
            long,
            help = "Turn a rect or ellipse into a path without other changes, or a text into the paths of its letters"
        )]
        convert: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Move a layer or node: --above, --below, --in, --index")]
    Mv {
        bundle: PathBuf,
        id: String,
        #[command(flatten)]
        place: Where,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Apply many edits from JSON lines (stdin or --file) in one write",
        long_about = "Apply many edits from JSON lines in one transaction: all apply or none.\n\n  {\"op\":\"add\",\"layer\":{\"kind\":\"vector\",\"name\":\"sky\"}}\n  {\"op\":\"add\",\"node\":{\"type\":\"rect\",\"x\":0,\"y\":0,\"w\":100,\"h\":50,\"fill\":\"#336699\"},\"in\":\"l1\"}\n  {\"op\":\"set\",\"id\":\"n2\",\"fill\":\"#ff0000\",\"transform.rotate\":15}\n  {\"op\":\"rm\",\"id\":\"n2\"}\n  {\"op\":\"mv\",\"id\":\"l1\",\"below\":\"l3\"}\n  {\"op\":\"add\",\"cel\":{\"frame\":4,\"hold\":2},\"in\":\"l3\"}\n\nNew ids are printed in order.\n\nWith --steps every line is an edit of its own, made in order: a step in the history that can be undone alone, and one the open editor shows as it lands. A line may be a list of ops that belong together ([{\"op\":...},{\"op\":...}]), and {\"pause\":600} waits that many ms between two parts. --delay 120 waits after each step, so a drawing made by a script appears mark by mark for someone watching; without a delay the pauses are skipped and the steps run as fast as they can, which is how to try the same file on a copy first. A line that fails stops the run with the lines before it in the drawing: fix it and go on with --from <line>. Ops that need a batch of their own (inbetween, fill --like, paintover) get one this way.\n\n  klad apply art.klad --file ops.jsonl --steps --delay 120\n  klad apply art.klad --file ops.jsonl --from 48 --delay 120"
    )]
    Apply {
        bundle: PathBuf,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(
            long,
            help = "One edit per line, in order: each line is its own step in the history, and the open editor shows each one arrive"
        )]
        steps: bool,
        #[arg(
            long,
            value_name = "MS",
            help = "With --steps: wait this long after each step, so someone watching sees the drawing grow"
        )]
        delay: Option<u64>,
        #[arg(
            long,
            value_name = "LINE",
            help = "With --steps: start at this line, to go on after a line that failed"
        )]
        from: Option<usize>,
        #[arg(long, default_value_t = 0, help = "Frame to render with --render")]
        frame: u32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Render a frame to PNG and print the path")]
    Render {
        bundle: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(
            long,
            help = "Scale (default 1, or longest side 1024 px with --focus; a pixel drawing is enlarged by a whole number to about 512 px)"
        )]
        scale: Option<f32>,
        #[arg(long, value_parser = parse_region, help = "Only this canvas region: x,y,w,h")]
        region: Option<[i32; 4]>,
        #[arg(long, help = "Zoom to a layer, cel or node, with a margin")]
        focus: Option<String>,
        #[arg(
            long,
            help = "Draw on top: ids, bbox, grid, onion, parts, arcs or all (comma separated); onion shows the drawings before (red) and after (green) under each animated layer, parts boxes each named part, arcs the paths of --track"
        )]
        overlay: Option<String>,
        #[arg(
            long,
            help = "With --overlay arcs (implied): a mark (c4:s12), a part (leaf, or lines:leaf) or a point (x,y) whose path across the clip or sheet is drawn; repeat for more"
        )]
        track: Vec<String>,
        #[arg(long, default_value_t = 1, help = "How deep into groups the overlay labels go")]
        depth: usize,
        #[arg(long, help = "Replay every stroke instead of using cached tiles")]
        no_cache: bool,
        #[arg(
            long,
            default_value_t = 1,
            help = "Show the picture this many times across and down (up to 9), to check a tile's seams"
        )]
        repeat: u32,
        #[arg(long, help = "Show reference layers (photos to trace over), which renders leave out")]
        references: bool,
        #[arg(long, value_name = "BEFORE,AFTER", value_parser = parse_onion_counts, help = "Onion skin: how many drawings (or frames) before and after (default 2,2)")]
        onion: Option<(u32, u32)>,
        #[arg(
            long,
            value_name = "drawings|frames",
            help = "Count the onion skin in drawings (default) or in frames"
        )]
        onion_by: Option<String>,
        #[arg(
            long,
            value_name = "LAYERS",
            value_delimiter = ',',
            help = "Layers that show onion skin (ids or names; default: every layer with more than one drawing)"
        )]
        onion_layers: Option<Vec<String>>,
        #[arg(long, help = "Onion skin without the red and green tint")]
        no_tint: bool,
        #[arg(long, value_name = "FROM-TO", value_parser = parse_span, help = "Treat these frames as a loop: the onion skin wraps around inside them")]
        onion_loop: Option<(u32, u32)>,
        #[arg(
            long,
            value_name = "all|FROM-TO|CLIP",
            help = "Render many frames in one grid, labelled with frame numbers, drawing ids and holds"
        )]
        sheet: Option<String>,
        #[arg(
            long,
            help = "With --sheet: one cell per drawing (frames that look the same share a cell)"
        )]
        drawings: bool,
        #[arg(
            long,
            default_value_t = 256,
            help = "With --sheet: the longest side of each cell in px"
        )]
        cell: u32,
        #[arg(long, help = "With --sheet: cells per row (default: about square)")]
        columns: Option<usize>,
        #[arg(
            long,
            value_name = "normal|height|specular|emission|depth|occlusion",
            help = "Render one of the light maps instead of the picture (see klad maps)"
        )]
        map: Option<String>,
        #[arg(long, requires = "map", help = "With --map depth: far is white instead of near")]
        invert: bool,
        #[arg(
            long,
            help = "Render the picture lit by the drawing's lights through its maps (see klad lights)"
        )]
        lit: bool,
    },
    #[command(
        about = "Paint a stroke with a brush along an SVG path or explicit points",
        long_about = "Paint with a brush along an SVG path (M, L, H, V, C, S, Q, T, Z; several subpaths make several strokes) or explicit points.\n\n  klad stroke art.klad l3 --brush ink --size 14 --color #1b1b1b --path 'M100 400 C 300 200 500 600 700 400' --pressure 0.1,1,0.05\n  klad stroke art.klad l3 --brush ink --size 6 --taper 12,30 --path 'M100 100 Q 200 40 300 120'\n  klad stroke art.klad l3 --points '10,10,0.5 40,30,1 80,35,0.2'\n  klad stroke art.klad l3 --brush pencil --size 4 --line 100,100,400,100\n  klad stroke art.klad l3 --rect 40,40,200,120\n  klad stroke art.klad l3 --ellipse 40,40,200,120\n\n--line paints a straight stroke between two points; --rect and --ellipse paint around a rectangle, or the ellipse that fits that box, with the brush: paint, not shapes. Pressure is spread evenly along the stroke. --taper thins the first and last px of the line whatever the pressure. Brushes are a bundle brush id or a library brush (klad brushes). Strokes are marked as agent strokes."
    )]
    Stroke {
        bundle: PathBuf,
        layer: String,
        #[arg(long)]
        path: Option<String>,
        #[arg(long, help = "x,y,pressure triples separated by spaces")]
        points: Option<String>,
        #[arg(long, value_name = "X0,Y0,X1,Y1", conflicts_with_all = ["path", "points", "rect", "ellipse"], help = "A straight stroke between two points")]
        line: Option<String>,
        #[arg(long, value_name = "X,Y,W,H", conflicts_with_all = ["path", "points", "ellipse"], help = "A stroke around a rectangle, painted with the brush")]
        rect: Option<String>,
        #[arg(long, value_name = "X,Y,W,H", conflicts_with_all = ["path", "points"], help = "A stroke around the ellipse that fits this box, painted with the brush")]
        ellipse: Option<String>,
        #[arg(long, conflicts_with_all = ["path", "rect", "ellipse"], help = "Bend --points or --line onto the drawing's guides (klad guides --perspective, --ruler, --ellipse), as the brush follows them in the editor")]
        follow: bool,
        #[arg(long, default_value = "ink")]
        brush: String,
        #[arg(long, default_value = "#000000")]
        color: String,
        #[arg(long, default_value_t = 8.0)]
        size: f32,
        #[arg(long, default_value_t = 1.0)]
        opacity: f32,
        #[arg(long, default_value_t = 1.0)]
        flow: f32,
        #[arg(long, help = "Pressure along the stroke, for example 0.2,1,0.1")]
        pressure: Option<String>,
        #[arg(
            long,
            default_value_t = 700.0,
            help = "Pen speed in px/s, sets sample spacing and timing"
        )]
        speed: f32,
        #[arg(long)]
        seed: Option<u32>,
        #[arg(
            long,
            help = "Taper in and out by length in px, for example 12,30 (default: the brush's)"
        )]
        taper: Option<String>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[arg(
            long,
            help = "The second colour, for brushes that mix towards it with pressure or along the stroke"
        )]
        second: Option<String>,
        #[arg(
            long,
            visible_alias = "facing",
            allow_hyphen_values = true,
            conflicts_with = "color",
            help = "On a normal layer: the direction the stroke paints instead of a colour, x,y (how far the surface leans right and down, -1 to 1) or a name: out (facing out, which flattens), n, ne, e, se, s, sw, w, nw, n-steep and the like"
        )]
        normal: Option<String>,
        #[arg(
            long,
            value_name = "PX",
            help = "A pulled string this many px long: the brush hangs behind the points and moves only when the string is taut, so wobbles inside it leave a smooth line; the stroke ends at the last point. The same as the string in the editor's brush options, in canvas px"
        )]
        string: Option<f32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Fill a region of a paint layer, inside the lines (flood) or inside a polygon (lasso)",
        long_about = "Fill a region of a paint layer. A flood fill starts at --at and spreads over pixels within --tolerance of that pixel in the reference: this layer (default), all (everything visible) or a layer id or name. --gap closes openings in the lines up to that many px wide; --expand grows the fill under the lines by that many px. --polygon fills a lasso polygon instead. The fill is stored with its coverage, so it renders the same later; klad refill recomputes it after the lines change.\n\n  klad fill art.klad l2 --at 820,640 --ref lines --gap 4 --color '#c84a3a'\n  klad fill art.klad l2 --at 820,640 --ref all --color skin\n  klad fill art.klad l2 --polygon '100,100 400,120 260,380' --color '#20304a'\n\nColours are #rrggbb, #rrggbbaa or a palette name. Also a fill op in klad apply: {\"op\":\"fill\",\"layer\":\"l2\",\"at\":[820,640],\"ref\":\"lines\",\"gap\":4,\"color\":\"#c84a3a\"}"
    )]
    Fill {
        bundle: PathBuf,
        layer: String,
        #[arg(long, value_parser = parse_pair, help = "Seed point x,y for a flood fill")]
        at: Option<[f32; 2]>,
        #[arg(long, help = "Lasso polygon: x,y pairs separated by spaces")]
        polygon: Option<String>,
        #[arg(long = "ref", help = "this (default), all, or a layer id or name")]
        reference: Option<String>,
        #[arg(long, default_value_t = TOLERANCE, help = "0..1, how different a pixel may be from the seed")]
        tolerance: f32,
        #[arg(long, default_value_t = 0.0, help = "Close openings in the lines up to this many px")]
        gap: f32,
        #[arg(long, default_value_t = EXPAND, help = "Grow the fill under the lines by this many px")]
        expand: f32,
        #[arg(long, default_value = "#000000")]
        color: String,
        #[arg(long, default_value_t = 1.0)]
        opacity: f32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(
            long,
            conflicts_with_all = ["at", "polygon"],
            help = "Carry the flood fills of this drawing (a cel of the layer) to the layer's other drawings"
        )]
        like: Option<String>,
        #[arg(
            long,
            requires = "like",
            help = "With --like: the frames whose drawings get them: all, FROM-TO or a clip"
        )]
        frames: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["at", "polygon", "like"],
            help = "Fill exactly the area of a vector shape (a group: each closed shape in it), grown by --expand"
        )]
        shape: Option<String>,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Put whole pixels of one palette colour on a pixel layer, or erase them",
        long_about = "Put whole pixels of one palette colour on a pixel layer, or erase them. A pixel layer is a grid with no anti-aliasing where one pixel is one canvas pixel; make a pixel drawing with klad new --pixel 64x64, or add a layer with klad add <bundle> layer pixel.\n\n--cells lists them: x,y for one pixel, x0-x1,y for a run along a row, x,y0-y1 for a run down a column and x0-x1,y0-y1 for a block. --color is a palette name, a palette index or #rrggbb; a colour the palette does not have yet is added to it. The pixels become one mark bound to that palette entry, so it can be recoloured (klad set <cel>:s<id> color=...), moved (klad transform) or removed (klad rm) later, and klad strokes lists it. --erase takes those pixels out of the marks under them instead, and leaves no mark of its own.\n\n--path draws SVG path data as a line of pixels: a pixel is the square from x,y to x+1,y+1, so aim at pixel middles (3.5, not 3). Straight segments keep the corners they are given; curves are cleaned so no corner is doubled. --size makes the pencil a square of that many pixels, for --cells and --path alike.\n\n  klad pixel sprite.klad l1 --color '#2b2d42' --cells '3-12,4 3,5-9 12,5-9 3-12,10'\n  klad pixel sprite.klad l1 --color '#2b2d42' --path 'M3.5 20.5 C 10 4 22 4 28.5 20.5'\n  klad pixel sprite.klad l1 --erase --size 3 --path 'M4.5 4.5 L12.5 12.5'\n  klad pixel sprite.klad l1 --color skin --cells '4-11,5-9'\n  klad pixel sprite.klad l1 --erase --cells '7,7 8,7'\n\nShapes on the grid, each one mark: --line x0,y0,x1,y1 is a straight line between two pixels, --rect x,y,w,h and --ellipse x,y,w,h the outline of a rectangle or of the ellipse that fits that box (--filled for all of it), with --size for a thicker outline. --fill x,y is a flood fill: every pixel joined to that one that has exactly its colour, or is empty like it (--diagonal also crosses corners; --ref all reads every visible pixel layer, --ref <layer> another one, so flat colour can go on a layer under the lines).\n\n  klad pixel sprite.klad l1 --color ink --ellipse 4,4,16,12\n  klad pixel sprite.klad l1 --color body --fill 12,10\n  klad pixel sprite.klad colour --color body --fill 12,10 --ref lines\n\nShading: --shade 1 (or -1) draws no colour of its own: every pixel it covers takes the next lighter (or darker) colour of its own ramp, so one call shades a form made of several colours; pixels in no ramp, or at its end, stay. --dither 50 draws only that share of the pixels in an even pattern (50 a checkerboard, 25 one in four), and --second gives the others a second colour, for a blend between two ramp steps. --outline draws a one-pixel outline around what the layer shows (--inside on its own edge pixels, --diagonal with the corners, --ref another layer or all).\n\n  klad pixel sprite.klad l1 --shade -1 --rect 4,12,16,4 --filled\n  klad pixel sprite.klad l1 --color wood-2 --second wood-3 --dither 50 --rect 4,8,16,2 --filled\n  klad pixel sprite.klad l1 --color ink --outline\n\n--grid draws a whole sprite from text, the way klad pixels --plain prints one: legend lines (one character, =, a palette name, a colour, erase or empty), a blank line, then a row of characters per row of pixels. . is empty unless the legend says otherwise. Each character becomes one mark bound to its colour; --at x,y moves the grid's top left.\n\n  klad pixel sprite.klad l1 --grid - <<'GRID'\n  i = ink\n  b = body\n\n  ..iiii..\n  .ibbbbi.\n  .ibbbbi.\n  ..iiii..\n  GRID\n\n--text writes words in whole pixels with hard edges, in --color, its top left at --at; --font picks the font (Inter by default, klad fonts lists them) and --text-size the size of its letters in pixels. The pixels are one mark, as any other, and are not text any more.\n\n  klad pixel sprite.klad l1 --color ink --text 'GO!' --at 2,3 --text-size 9\n\nAlso a pixel op in klad apply: {\"op\":\"pixel\",\"layer\":\"l1\",\"color\":\"skin\",\"cells\":[[4,5],[5,5]]}, with \"path\":\"M3.5 3.5 L9.5 3.5\" in place of cells, \"size\":2, or \"erase\":true; \"line\":[x0,y0,x1,y1], \"rect\":[x,y,w,h] or \"ellipse\":[x,y,w,h] with \"filled\":true; \"fill\":[x,y] with \"diagonal\" and \"ref\"; and as a grid {\"op\":\"pixel\",\"layer\":\"l1\",\"rows\":[\"..ii..\",\".ibbi.\"],\"legend\":{\"i\":\"ink\",\"b\":\"body\"},\"at\":[0,0]}."
    )]
    Pixel {
        bundle: PathBuf,
        layer: String,
        #[arg(
            long,
            required_unless_present_any = ["path", "grid", "line", "rect", "ellipse", "fill", "outline", "text"],
            help = "The pixels: x,y, a row run x0-x1,y, a column run x,y0-y1 or a block x0-x1,y0-y1, separated by spaces"
        )]
        cells: Option<String>,
        #[arg(
            long,
            value_name = "X0,Y0,X1,Y1",
            value_parser = parse_box,
            allow_hyphen_values = true,
            conflicts_with_all = ["cells", "path", "grid"],
            help = "A straight line of pixels from one pixel to another"
        )]
        line: Option<[i64; 4]>,
        #[arg(
            long,
            value_name = "X,Y,W,H",
            value_parser = parse_box,
            allow_hyphen_values = true,
            conflicts_with_all = ["cells", "path", "grid", "line"],
            help = "The outline of a rectangle, its top left pixel and its size in pixels (--filled: all of it)"
        )]
        rect: Option<[i64; 4]>,
        #[arg(
            long,
            value_name = "X,Y,W,H",
            value_parser = parse_box,
            allow_hyphen_values = true,
            conflicts_with_all = ["cells", "path", "grid", "line", "rect"],
            help = "The outline of the ellipse that fits that box of pixels (--filled: all of it)"
        )]
        ellipse: Option<[i64; 4]>,
        #[arg(long, help = "With --rect or --ellipse: every pixel inside, not only the outline")]
        filled: bool,
        #[arg(
            long,
            value_name = "X,Y",
            value_parser = parse_cell,
            allow_hyphen_values = true,
            conflicts_with_all = ["cells", "path", "grid", "line", "rect", "ellipse", "size"],
            help = "Flood fill from that pixel: every pixel joined to it that has exactly its colour (or is empty like it)"
        )]
        fill: Option<[i64; 2]>,
        #[arg(
            long,
            help = "A fill also spreads across corners (eight neighbours, not four); an outline also takes the corner pixels"
        )]
        diagonal: bool,
        #[arg(
            long = "ref",
            help = "What a fill or an outline reads: this layer (default), all (every visible pixel layer) or a pixel layer's id or name"
        )]
        reference: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["cells", "path", "grid", "line", "rect", "ellipse", "fill", "size"],
            help = "A one-pixel outline: every empty pixel that touches a drawn one (--inside: every drawn pixel that touches an empty one)"
        )]
        outline: bool,
        #[arg(
            long,
            requires = "outline",
            help = "The outline goes on the drawing's own edge pixels, not around it"
        )]
        inside: bool,
        #[arg(
            long,
            value_name = "STEPS",
            allow_hyphen_values = true,
            conflicts_with_all = ["color", "erase", "grid", "dither"],
            help = "Step the colours that are there along their ramps instead of drawing a colour: 1 one lighter, -1 one darker"
        )]
        shade: Option<i32>,
        #[arg(
            long,
            value_name = "PERCENT",
            conflicts_with_all = ["erase", "grid"],
            help = "Draw only this share of the pixels, in an even pattern: 50 is a checkerboard, 25 one pixel in four"
        )]
        dither: Option<u32>,
        #[arg(
            long,
            requires = "dither",
            help = "With --dither: the colour of the pixels the pattern leaves out"
        )]
        second: Option<String>,
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["cells", "path", "color", "erase"],
            help = "Draw a grid of characters from a file (- reads stdin): a legend (i = ink), a blank line, then one row of characters per row of pixels"
        )]
        grid: Option<PathBuf>,
        #[arg(
            long,
            value_parser = parse_cell,
            allow_hyphen_values = true,
            default_value = "0,0",
            help = "Where the grid's or the text's top left pixel goes: x,y"
        )]
        at: [i64; 2],
        #[arg(
            long,
            conflicts_with_all = ["cells", "path", "grid", "line", "rect", "ellipse", "fill", "outline"],
            help = "Write this text in whole pixels with hard edges, its top left at --at (--font, --text-size)"
        )]
        text: Option<String>,
        #[arg(
            long,
            requires = "text",
            default_value = "Inter",
            help = "The font of --text: one klad has (klad fonts) or a file in the bundle's fonts folder"
        )]
        font: String,
        #[arg(
            long = "text-size",
            requires = "text",
            default_value_t = 12.0,
            help = "The size of the --text letters in pixels"
        )]
        text_size: f32,
        #[arg(
            long,
            requires = "grid",
            value_parser = parse_cell,
            value_name = "COLUMN,ROW",
            help = "With --grid, in a drawing cut into tiles: put the grid's top left on that tile's (0,0 is the first tile)"
        )]
        tile: Option<[i64; 2]>,
        #[arg(
            long,
            conflicts_with = "cells",
            help = "SVG path data drawn as a line of pixels, one pixel wide with no doubled corners on curves: 'M3.5 20.5 C 10 4 22 4 28.5 20.5'"
        )]
        path: Option<String>,
        #[arg(
            long,
            value_name = "X",
            help = "Also draw the mirror image across the upright line at this x: a whole number is the line between two pixels, .5 runs through a column"
        )]
        mirror_x: Option<f32>,
        #[arg(
            long,
            value_name = "Y",
            help = "Also draw the mirror image across the level line at this y"
        )]
        mirror_y: Option<f32>,
        #[arg(
            long,
            default_value_t = 1,
            help = "The pencil's size: a square of this many pixels a side (1 to 64)"
        )]
        size: u32,
        #[arg(long, conflicts_with = "erase", help = "A palette name, a palette index or #rrggbb")]
        color: Option<String>,
        #[arg(
            long,
            allow_hyphen_values = true,
            conflicts_with_all = ["erase", "color"],
            help = "On a normal layer: a direction from the drawing's normal palette instead of a colour: out (facing out), n, ne, e, se, s, sw, w, nw, n-steep and the like, or x,y taken to the nearest direction in the palette"
        )]
        normal: Option<String>,
        #[arg(long, help = "Clear these pixels instead of colouring them")]
        erase: bool,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the mark in this named part")]
        part: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Ink the outlines of vector shapes as tapered strokes, the way an inker would",
        long_about = "Ink the outlines of vector shapes (rects, ellipses, paths, groups of them; often on a hidden sketch layer) as strokes on a paint layer. An outline is split into separate strokes at corners sharper than --break degrees, each stroke tapers in and out, and its weight follows rules instead of pressure written by hand: heavier on the side facing away from the light, heavier on the silhouette (the outer edge of the shapes inked together) than on inner lines, thinner along tight curves, with a small seeded wobble.\n\n  klad ink art.klad lines --from body,eye,leg --weight 6 --light -1,-1\n  klad ink art.klad lines --from rock --weight 9 --break 45 --gap 3 --wobble 1\n  klad ink art.klad lines --path \"M10 10 C 80 0 120 60 200 40\" --weight 4\n\nThe strokes are ordinary agent strokes: klad set, klad transform and the editor edit them. Also an ink op: {\"op\":\"ink\",\"layer\":\"l3\",\"from\":[\"n5\"],\"weight\":6,\"light\":[-1,-1],\"break\":60,\"gap\":0,\"wobble\":0.6}."
    )]
    Ink {
        bundle: PathBuf,
        layer: String,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Vector shape ids; a group inks every shape in it"
        )]
        from: Vec<String>,
        #[arg(long, help = "SVG path data to ink instead of shapes")]
        path: Option<String>,
        #[arg(long, default_value_t = 6.0, help = "The full line weight in px")]
        weight: f32,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "Where the light comes from, x,y (-1,-1: top left)")]
        light: Option<[f32; 2]>,
        #[arg(
            long = "break",
            default_value_t = 60.0,
            help = "Split strokes at corners sharper than this many degrees"
        )]
        break_deg: f32,
        #[arg(
            long,
            default_value_t = 0.0,
            help = "Leave this many px open at the ends of each stroke"
        )]
        gap: f32,
        #[arg(long, default_value_t = 0.6, help = "Seeded wobble in px (0: none)")]
        wobble: f32,
        #[arg(long, value_parser = parse_pair, help = "Taper in,out in px (default: the brush's)")]
        taper: Option<[f32; 2]>,
        #[arg(long, default_value = "ink")]
        brush: String,
        #[arg(long, default_value = "#000000")]
        color: String,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)"
        )]
        hand: f32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Shade and rim light vector shapes from one light direction",
        long_about = "Make the two lighting layers of the flat-colour recipe from the shapes: on --shade, the side of each shape facing away from the light (the shape minus itself moved towards the light by --depth, in --soft overlapping steps so the inner edge is soft); on --rim, a thin band along the edge facing the light. Both are lasso fills with a cut, so with the layers clipped to the flats (multiply for shade, screen or add for rim) the light follows the shapes.\n\n  klad light art.klad --from body,head --light -1,-1 --shade shade --rim rim\n  klad light art.klad --from rock --shade shade --depth 24 --soft 4 --shade-color '#3a2f50'\n\nAlso a light op: {\"op\":\"light\",\"from\":[\"n5\"],\"light\":[-1,-1],\"shade\":\"l5\",\"rim\":\"l6\",\"depth\":14,\"soft\":3,\"rimWidth\":4}."
    )]
    Light {
        bundle: PathBuf,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Vector shape ids; a group lights every closed shape in it"
        )]
        from: Vec<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "Where the light comes from, x,y (-1,-1: top left)")]
        light: Option<[f32; 2]>,
        #[arg(long, help = "The paint layer for the shade")]
        shade: Option<String>,
        #[arg(long, help = "The paint layer for the rim light")]
        rim: Option<String>,
        #[arg(long, default_value_t = 14.0, help = "How far the shade reaches into a shape, px")]
        depth: f32,
        #[arg(long, default_value_t = 3, help = "Overlapping shade steps (1: a hard edge)")]
        soft: u32,
        #[arg(long = "rim-width", default_value_t = 4.0)]
        rim_width: f32,
        #[arg(long = "shade-color", default_value = "#5a4a6a")]
        shade_color: String,
        #[arg(long = "rim-color", default_value = "#fff1cc")]
        rim_color: String,
        #[arg(long = "shade-opacity", default_value_t = 0.6)]
        shade_opacity: f32,
        #[arg(long = "rim-opacity", default_value_t = 0.85)]
        rim_opacity: f32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(
            long,
            allow_hyphen_values = true,
            help = "A lamp at x,y,height in canvas px: each shape is shaded away from it"
        )]
        lamp: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Fill a shape's area with short tapered strokes: hatching, bark, fur, stone grain",
        long_about = "Fill the area of closed vector shapes (or a polygon) with short tapered strokes, parallel at --angle or following the outline (--along), clipped to the area, with seeded variation.\n\n  klad hatch art.klad shade --in body --angle 35 --spacing 7 --length 10-24\n  klad hatch art.klad lines --in trunk --along --spacing 9 --weight 1.5 --color '#3b2a1e'\n\nAlso a hatch op: {\"op\":\"hatch\",\"layer\":\"l5\",\"in\":[\"n5\"],\"angle\":30,\"spacing\":6,\"length\":[12,30],\"jitter\":0.3,\"weight\":2}."
    )]
    Hatch {
        bundle: PathBuf,
        layer: String,
        #[arg(long = "in", value_delimiter = ',', help = "Closed vector shapes to hatch inside")]
        within: Vec<String>,
        #[arg(long, help = "Or a polygon: x,y pairs separated by spaces")]
        polygon: Option<String>,
        #[arg(long, default_value_t = 30.0, allow_hyphen_values = true)]
        angle: f32,
        #[arg(long, help = "Follow the outline instead of parallel lines")]
        along: bool,
        #[arg(long, default_value_t = 6.0)]
        spacing: f32,
        #[arg(long, value_parser = parse_range, default_value = "12-30", help = "Stroke lengths MIN-MAX px")]
        length: [f32; 2],
        #[arg(long, default_value_t = 0.3)]
        jitter: f32,
        #[arg(long, default_value_t = 2.0, help = "Stroke size in px")]
        weight: f32,
        #[arg(long, default_value = "ink")]
        brush: String,
        #[arg(long, default_value = "#000000")]
        color: String,
        #[arg(long, default_value_t = 1.0)]
        opacity: f32,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)"
        )]
        hand: f32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Paint a shape as a form, with strokes that follow it and colours from a light model",
        long_about = "Paint closed vector shapes (or a polygon) as forms. --form round bulges any closed shape like a pillow (its height grows with the distance to its outline), flat is a plane facing --facing x,y,z, cylinder is round across --axis degrees. The light model: a key light from --light x,y at --elevation (or a --lamp x,y,height in canvas px; the shape nearest the lamp gets the full key light and farther ones less, by inverse square), cool fill from above (--fill, --fill-strength), warm bounce from below (--bounce, --bounce-strength) and a darker core just past the terminator (--core). --color is the local colour in full light.\n\nStrokes follow the form: along bands of equal light on round forms, along the axis on cylinders, at --angle on planes. Each takes its colour from the model where it lies and stops where the light changes, so no stroke carries the lit colour into the shadow. Passes go from 2x --weight down to half of it (the small ones only where the form turns), then a decisive pass with --bold in the lights and a few quiet strokes in the shadows (--decisive 0 skips both). Every stroke is drawn like a hand (--hand): its own pressure curve, tapers and width.\n\nPaint on a layer clipped to the flats, or lock the flats layer and paint into it: then strokes run past the outline and a pass of short strokes along it cuts the edge in, so no flat colour shows at the rim. On a plain layer strokes stay inside the outline.\n\n  klad paint art.klad paint --in rock --color '#8a8f96' --light -1,-1\n  klad paint art.klad paint --in pillar --form cylinder --axis 90 --color '#c9b8a0' --lamp 200,600,150\n  klad paint art.klad paint --in wall --form flat --facing 0,0,1 --angle 0 --weight 10\n\nAlso a paint op: {\"op\":\"paint\",\"layer\":\"l5\",\"in\":[\"n5\"],\"color\":\"#5d6a78\",\"light\":[-1,-1],\"weight\":14,\"form\":\"round\"}."
    )]
    Paint {
        bundle: PathBuf,
        layer: String,
        #[arg(long = "in", value_delimiter = ',', help = "Closed vector shapes to paint inside")]
        within: Vec<String>,
        #[arg(long, help = "Or a polygon: x,y pairs separated by spaces")]
        polygon: Option<String>,
        #[arg(long, default_value = "oil")]
        brush: String,
        #[arg(
            long,
            default_value = "oil-load",
            help = "The brush for the decisive strokes in the lights"
        )]
        bold: String,
        #[arg(long, default_value = "#808080", help = "The local colour in full light")]
        color: String,
        #[arg(long, default_value = "round", help = "round, flat or cylinder")]
        form: String,
        #[arg(
            long,
            default_value_t = 90.0,
            allow_hyphen_values = true,
            help = "A cylinder's axis in degrees (90 is vertical)"
        )]
        axis: f32,
        #[arg(
            long,
            default_value = "0,0,1",
            allow_hyphen_values = true,
            help = "A flat form's facing x,y,z (z toward the viewer, y down)"
        )]
        facing: String,
        #[arg(long, value_parser = parse_pair, default_value = "-1,-1", allow_hyphen_values = true, help = "Where the light comes from, as a direction x,y")]
        light: [f32; 2],
        #[arg(
            long,
            default_value_t = 0.6,
            help = "How far the light is toward the viewer (0 grazes the picture)"
        )]
        elevation: f32,
        #[arg(
            long,
            allow_hyphen_values = true,
            help = "A lamp at x,y,height in canvas px instead of a direction"
        )]
        lamp: Option<String>,
        #[arg(long, default_value = "#fff3e2", help = "The key light's colour")]
        key: String,
        #[arg(long, default_value = "#8a9ab8", help = "The fill light's colour, from above")]
        fill: String,
        #[arg(long, default_value_t = 0.16)]
        fill_strength: f32,
        #[arg(long, default_value = "#b08a66", help = "The bounce light's colour, from below")]
        bounce: String,
        #[arg(long, default_value_t = 0.1)]
        bounce_strength: f32,
        #[arg(
            long,
            default_value_t = 0.35,
            help = "How much darker the core just past the terminator is"
        )]
        core: f32,
        #[arg(
            long,
            help = "The shadow side takes this colour's hue and chroma and keeps its own values (a colour or a palette name)"
        )]
        shadow: Option<String>,
        #[arg(
            long,
            default_value_t = 0.7,
            help = "How far the shadow side goes towards --shadow, 0 to 1"
        )]
        shadow_mix: f32,
        #[arg(
            long,
            default_value_t = 30.0,
            allow_hyphen_values = true,
            help = "Stroke direction on flat forms, degrees"
        )]
        angle: f32,
        #[arg(long, default_value_t = 14.0, help = "Stroke size in px of the middle pass")]
        weight: f32,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How many decisive and quiet strokes, 0 for none"
        )]
        decisive: f32,
        #[arg(long, default_value_t = 0.03, help = "How much each stroke's value strays")]
        vary: f32,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How much each stroke is drawn like a hand (0 gives even strokes)"
        )]
        hand: f32,
        #[arg(long, default_value_t = 1.0)]
        opacity: f32,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Buffer the drawings of a span of frames, as the editor's prepare does",
        long_about = "Replay every painted drawing shown in frames --from to --to (all frames by default) into the bundle's cache, so the editor and later renders read them instead of replaying their strokes. Run it after a big change made by the CLI, before the editor opens or plays the file.\n\n  klad prepare art.klad\n  klad prepare art.klad --from 0 --to 23"
    )]
    Prepare {
        bundle: PathBuf,
        #[arg(long)]
        from: Option<u32>,
        #[arg(long)]
        to: Option<u32>,
    },
    #[command(
        about = "Scatter copies of a small mark over a shape: grass, cracks, dots",
        long_about = "Scatter copies of a small mark (SVG path data around 0,0) inside closed vector shapes (or a polygon), avoiding other shapes, each copy scaled and turned a little (seeded).\n\n  klad scatter art.klad lines --in ground --mark \"M0 0 L0 -18\" --count 40 --size 0.7-1.2 --turn -15,15\n  klad scatter art.klad lines --in rock --mark \"M0 0 L6 3 L10 -2\" --spacing 22 --avoid moss\n\nAlso a scatter op: {\"op\":\"scatter\",\"layer\":\"l3\",\"in\":[\"n5\"],\"mark\":\"M0 0 L0 -18\",\"count\":40,\"size\":[0.7,1.2],\"turn\":[-15,15],\"avoid\":[\"n9\"]}."
    )]
    Scatter {
        bundle: PathBuf,
        layer: String,
        #[arg(long = "in", value_delimiter = ',', help = "Closed vector shapes to scatter inside")]
        within: Vec<String>,
        #[arg(long, help = "Or a polygon: x,y pairs separated by spaces")]
        polygon: Option<String>,
        #[arg(long, value_delimiter = ',', help = "Shapes to keep clear of")]
        avoid: Vec<String>,
        #[arg(long, default_value = "M0 0 L0 -18", allow_hyphen_values = true)]
        mark: String,
        #[arg(long, help = "How many marks (default: one every --spacing px)")]
        count: Option<usize>,
        #[arg(long, default_value_t = 14.0)]
        spacing: f32,
        #[arg(long, value_parser = parse_range, default_value = "0.7-1.2", help = "Scale of each copy MIN-MAX")]
        size: [f32; 2],
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, default_value = "-15,15", help = "Turn of each copy MIN,MAX degrees")]
        turn: [f32; 2],
        #[arg(long, default_value_t = 2.0, help = "Stroke size in px")]
        weight: f32,
        #[arg(long, default_value = "ink")]
        brush: String,
        #[arg(long, default_value = "#000000")]
        color: String,
        #[arg(long, default_value_t = 1.0)]
        opacity: f32,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How much each stroke is drawn like a hand: its own pressure curve, tapers and width (0 gives even strokes)"
        )]
        hand: f32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Paint closed shapes as clumps of leaves, lit as forms",
        long_about = "Build each closed shape out of leaves: leaf marks across the clump take their colour from a round form lit by --light (or a --lamp x,y,height), in a few value steps from --shade through --color to --lit (by default darker and cooler, lighter and warmer than --color), with the most variety in the light; then leaves along the outline, most on the side facing the light and the sky, a few glowing (--glow) at the shadow side's edge, so the silhouette breaks up and the sky shows between them. --mass names a shape around the whole crown, so every clump also turns with the big form. --leaf is the leaf size in px, --density how close the leaves sit. Fill a darker, slightly smaller core under each clump first and paint clumps back to front on one layer. The brush is leaves (several leaf shapes, one per dab).\n\n  klad foliage tree.klad canopy --in clump1 --color '#4d7a3b' --light -0.6,-0.8 --leaf 16 --mass crown\n\nAlso a foliage op: {\"op\":\"foliage\",\"layer\":\"canopy\",\"in\":[\"clump1\"],\"color\":\"#4d7a3b\",\"light\":[-0.6,-0.8],\"leaf\":16,\"mass\":\"crown\"}."
    )]
    Foliage {
        bundle: PathBuf,
        layer: String,
        #[arg(
            long = "in",
            value_delimiter = ',',
            help = "Closed vector shapes, each a clump of leaves"
        )]
        within: Vec<String>,
        #[arg(long, default_value = "#4f7a3c", help = "The leaves' middle colour")]
        color: String,
        #[arg(long, help = "The lit leaves' colour (default: lighter and warmer)")]
        lit: Option<String>,
        #[arg(long, help = "The shadowed leaves' colour (default: darker and cooler)")]
        shade: Option<String>,
        #[arg(
            long,
            help = "Light through thin leaves at the shadow edge (default: a warm yellow-green)"
        )]
        glow: Option<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, default_value = "-1,-1")]
        light: [f32; 2],
        #[arg(long, help = "A lamp at x,y,height in canvas px instead of a direction")]
        lamp: Option<String>,
        #[arg(long, default_value_t = 14.0, help = "Leaf size in px")]
        leaf: f32,
        #[arg(long, default_value_t = 1.0, help = "How close the leaves sit (2 is twice as many)")]
        density: f32,
        #[arg(
            long,
            help = "A shape around the whole crown, so each clump also turns with the big form"
        )]
        mass: Option<String>,
        #[arg(long, default_value = "leaves")]
        brush: String,
        #[arg(long, help = "Only the leaves along the outline, not across the clump")]
        edges_only: bool,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Add, remove, rename, move or reparent a bone of a layer's or group's skeleton",
        long_about = "Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.\n\nBones go on a bones layer (klad add <bundle> layer bones, or Layer > New bones layer), which draws nothing; klad attach rigs paint layers to them. A bone has a name, an optional parent, a head and a tail in canvas px; a child usually starts where its parent ends. --chain adds several bones at once, each the child of the one before and starting where it ends, through one more point than bones (the editor's bone tool draws chains the same way). Removing a bone removes its children (and the IK on them, its poses keeping their look). Moving a tail takes the heads of the children that start there along; --by moves a bone with all its children.\n\n  klad bone art.klad body --add hip --head 400,500 --tail 400,420\n  klad bone art.klad body --add thigh --parent hip --head 400,500 --tail 410,620\n  klad bone art.klad body --chain thigh,shin,foot --through '400,500 410,620 405,740 440,745' --parent hip\n  klad bone art.klad body --rename thigh --as femur\n  klad bone art.klad body --move femur --tail 420,630\n  klad bone art.klad body --move femur --by 12,-4\n  klad bone art.klad body --reparent femur --parent pelvis\n  klad bone art.klad body --rm femur\n\nAlso a bone op: {\"op\":\"bone\",\"layer\":\"body\",\"add\":\"thigh\",\"parent\":\"hip\",\"head\":[400,500],\"tail\":[410,620]}, or {\"op\":\"bone\",\"layer\":\"body\",\"chain\":[\"thigh\",\"shin\"],\"through\":[[400,500],[410,620],[405,740]],\"parent\":\"hip\"}."
    )]
    Bone {
        bundle: PathBuf,
        layer: String,
        #[arg(long)]
        add: Option<String>,
        #[arg(long)]
        rm: Option<String>,
        #[arg(long)]
        rename: Option<String>,
        #[arg(long = "as")]
        to_name: Option<String>,
        #[arg(long = "move")]
        moved: Option<String>,
        #[arg(long)]
        reparent: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true)]
        head: Option<[f32; 2]>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true)]
        tail: Option<[f32; 2]>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, help = "dx,dy in px: with --move, the bone and its children")]
        by: Option<[f32; 2]>,
        #[arg(
            long,
            help = "names of a chain of new bones, comma separated: each the child of the one before"
        )]
        chain: Option<String>,
        #[arg(
            long,
            allow_hyphen_values = true,
            help = "the chain's points, 'x,y x,y ...': one more than its bones"
        )]
        through: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Add, change or remove an IK on a bone: a limb (the bone and its parent) or an aim reaches for a target set per pose",
        long_about = "Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.\n\nAn IK turns bones so the end of a limb reaches a target, instead of turning each bone by hand. A limb (--chain 2, when the bone has a parent) turns the bone and its parent so the bone's tail lands on the target, the joint between them bending --bend clockwise or counterclockwise on screen (by default the way it bends in the rest drawing; flip turns it over); out of reach it points straight at the target. An aim (--chain 1) turns the bone to point at the target. --softness (px) eases the limb into full stretch so a knee does not snap straight: it starts slowing that far before full reach and is straight that far past it. Targets are set per pose (klad pose --target), in canvas px, and stay put when the root moves, so a foot stays planted while the body moves; a pose without a target for an IK leaves that limb to its turns. IKs are solved parent first: a foot's aim after its leg's limb.\n\n  klad ik art.klad body --add shin\n  klad ik art.klad body --add shin --chain 2 --bend counterclockwise --softness 8\n  klad ik art.klad body --add foot --chain 1\n  klad ik art.klad body --set shin --bend flip\n  klad ik art.klad body --rm shin\n\nAlso an ik op: {\"op\":\"ik\",\"layer\":\"body\",\"add\":\"shin\",\"chain\":2,\"bend\":\"clockwise\",\"softness\":8}. Removing an IK (or its bone) keeps every pose as it looks, as turns."
    )]
    Ik {
        bundle: PathBuf,
        layer: String,
        #[arg(long)]
        add: Option<String>,
        #[arg(long)]
        set: Option<String>,
        #[arg(long)]
        rm: Option<String>,
        #[arg(long, help = "2: a limb, the bone and its parent; 1: an aim, the bone alone")]
        chain: Option<u8>,
        #[arg(long, value_parser = ["clockwise", "counterclockwise", "flip"], help = "which way the limb's joint bends on screen")]
        bend: Option<String>,
        #[arg(
            long,
            help = "px: how far before full reach the limb starts to slow, so it does not snap straight"
        )]
        softness: Option<f32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Rig a layer: attach it to a bone, let it bend with a skeleton, or unrig it",
        long_about = "Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.\n\nBones live on bones layers (klad add <bundle> layer bones, or Layer > New bones layer); a bones layer draws nothing. Any paint layer in the drawing can be rigged to one: attached to a bone (--bone), it moves rigidly with that bone when posed, the way a cut-out arm follows its upper arm, so a character drawn in pieces (upper arm, forearm, hand on their own layers) needs no weights; set to bend (--bend), each of its points moves by the skeleton's weights, for a layer drawn in one piece across a joint. --off unrigs it: posing leaves it as it is. --skeleton names the bones layer when the drawing has more than one (with --bone, the one that has that bone is found).\n\n  klad attach art.klad forearm --bone fore\n  klad attach art.klad sleeve --bend --skeleton bones\n  klad attach art.klad forearm --off\n\nAlso an attach op: {\"op\":\"attach\",\"layer\":\"forearm\",\"bone\":\"fore\"}; {\"op\":\"attach\",\"layer\":\"sleeve\",\"skeleton\":\"bones\"} bends; without either it unrigs. Renaming a bone keeps its layers on it; removing it unrigs them."
    )]
    Attach {
        bundle: PathBuf,
        layer: String,
        #[arg(long, conflicts_with_all = ["off", "bend"], required_unless_present_any = ["off", "bend"])]
        bone: Option<String>,
        #[arg(
            long,
            conflicts_with = "off",
            help = "bend with the skeleton by its weights, instead of following one bone"
        )]
        bend: bool,
        #[arg(
            long,
            help = "the bones layer, when there is more than one",
            required_if_eq("bend", "true")
        )]
        skeleton: Option<String>,
        #[arg(long, help = "unrig: posing leaves the layer as it is")]
        off: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Show only one layer: hide every other layer (its groups stay shown, its own layers as they are)",
        long_about = "Show only one layer: every other layer is hidden, the groups it is in stay shown and the layers inside it keep their own visibility, in one step that klad undo takes back. The editor's alt click on a layer's eye does the same.\n\n  klad solo art.klad lines"
    )]
    Solo {
        bundle: PathBuf,
        layer: String,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "List the skeletons, their bones and weights, and the posed drawings")]
    Bones {
        bundle: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Set how much each bone moves each part of the drawing: automatic, painted dabs, a whole part, smoothed",
        long_about = "Every bone has a weight map over the rest drawing (a grid at a quarter of the canvas resolution); where weights blend, lines bend smoothly; a part held by one bone at weight 1 moves rigidly. --auto starts from the bones (by distance, blending across the joints). --set paints soft round dabs of a weight onto --bone: 'x,y,radius,weight ...'. --part makes a named part of the drawing (at --frame) fully that bone's (and no other's). --smooth blurs the maps a little. render --overlay weights:<bone> shows a bone's map.\n\n  klad weights art.klad body --auto\n  klad weights art.klad body --bone shin --set '400,600,30,1 410,640,20,0.8'\n  klad weights art.klad body --bone head --part head\n\nAlso a weights op: {\"op\":\"weights\",\"layer\":\"body\",\"bone\":\"shin\",\"set\":[[400,600,30,1]]}."
    )]
    Weights {
        bundle: PathBuf,
        layer: String,
        #[arg(long)]
        auto: bool,
        #[arg(long)]
        bone: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        set: Option<String>,
        #[arg(long)]
        part: Option<String>,
        #[arg(long, default_value_t = 1.0)]
        value: f32,
        #[arg(long)]
        smooth: bool,
        #[arg(long, value_parser = ["paint", "add", "remove", "smooth"], help = "What --set dabs do: paint toward the weight (the default), add it, remove it, or smooth under the brush")]
        mode: Option<String>,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How far one dab moves toward its weight, 0 to 1 (0.1 builds up over dabs)"
        )]
        strength: f32,
        #[arg(long, default_value_t = 0.0, help = "How hard the dab's edge is, 0 (soft) to 1")]
        hardness: f32,
        #[arg(long, value_name = "X,Y", value_parser = parse_pair, allow_hyphen_values = true, help = "With --bone: print that bone's weight at this point (painted and used)")]
        at: Option<[f32; 2]>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Pose a drawing with its bones: a new drawing at --to, bent from the rest drawing at --from",
        long_about = "Bones are a preview: these commands may still change in later versions, and drawings keep their rigs when they do.\n\nA pose is a turn per bone (degrees from its rest angle, children follow their parent), a move of the whole (--root), and a target per IK (--target, canvas px; see klad ik): the IK's limb turns so its end reaches the target, and the target stays put when the root moves. --mix blends an IK's limb from its turns (0) to reaching the target (1, the default). Every paint layer rigged to the skeleton (klad attach) gets a new drawing at --to: a layer attached to a bone moves with that bone alone; in a layer set to bend each stroke point and fill moves by its bones' weighted blend, the same way Godot's Skeleton2D bends a Polygon2D. The pose is kept on the drawing; posing that frame again re-poses it from the same rest drawing, and posing from a posed drawing starts from its rest drawing. klad inbetween between two poses of one rest drawing turns the bones instead of matching strokes, and moves the targets in straight lines, so a foot planted in both keys stays planted.\n\n  klad pose art.klad body --from 0 --to 4 --bone thigh=25 --bone shin=-40 --root 0,6\n  klad pose art.klad body --from 0 --to 8 --target shin=410,740 --root 20,6\n  klad pose art.klad body --from 0 --to 12 --target shin=430,700 --mix shin=0.5 --bone shin=-20\n\nAlso a pose op: {\"op\":\"pose\",\"layer\":\"body\",\"from\":0,\"to\":4,\"bones\":{\"thigh\":25,\"shin\":-40},\"root\":[0,6],\"ik\":{\"shin\":{\"target\":[410,740],\"mix\":1}}}."
    )]
    Pose {
        bundle: PathBuf,
        layer: String,
        #[arg(long, default_value_t = 0)]
        from: u32,
        #[arg(long)]
        to: u32,
        #[arg(long = "bone", help = "name=degrees; repeat for more", allow_hyphen_values = true)]
        bones: Vec<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, default_value = "0,0")]
        root: [f32; 2],
        #[arg(
            long = "target",
            help = "bone=x,y: where the end of that bone's IK reaches, in canvas px; repeat for more",
            allow_hyphen_values = true
        )]
        targets: Vec<String>,
        #[arg(
            long = "mix",
            help = "bone=0..1: how far that IK pulls its limb from the turns to the target (default 1)",
            allow_hyphen_values = true
        )]
        mixes: Vec<String>,
        #[arg(long)]
        hold: Option<u32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Key a layer, group or shape: its position, turn, scale or opacity at a frame, eased to the next key",
        long_about = "Keys animate a layer, a group or a vector shape without a drawing per frame: x and y (px), rotate (degrees), sx, sy or scale, and opacity, each with its own keys. Between two keys the value follows the first key's ease: linear, in, out, in-out, step, or a curve x1,y1,x2,y2 (as in CSS). Before the first key and after the last the value holds. A layer or group turns and scales about the canvas centre; a shape about its own pivot. --rm removes the keys at that frame (only the named properties, or all).\n\n  klad key art.klad lantern --frame 0 y=0\n  klad key art.klad lantern --frame 12 y=-14 --ease in-out\n  klad key art.klad glow --frame 6 opacity=0.4\n  klad key art.klad lantern --frame 12 --rm\n\nAlso a key op: {\"op\":\"key\",\"id\":\"lantern\",\"frame\":12,\"y\":-14,\"ease\":\"in-out\"}."
    )]
    Key {
        bundle: PathBuf,
        id: String,
        #[arg(long)]
        frame: u32,
        #[arg(help = "prop=value: x, y, rotate, sx, sy, scale, opacity")]
        values: Vec<String>,
        #[arg(long, default_value = "linear")]
        ease: String,
        #[arg(long)]
        rm: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "List the keys of every keyed layer, group and shape (or one)")]
    Keys {
        bundle: PathBuf,
        id: Option<String>,
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Measure a drawing against a reference picture: values, saturation, texture, edges, colour per region",
        long_about = "Render the drawing (or read a PNG or JPEG) at the reference's size and compare the two in OKLab: the value range (L at the 5th, 50th and 95th percentile), mean chroma, stroke texture (mean absolute Laplacian of L), edge sharpness (99th percentile of the gradient) and the mean colour difference, with what differs in words (lighter, bluer, busier, softer edges). --region adds a row per named rectangle; --heat writes a picture of where they differ most (black, red, yellow, white as the difference grows to 20).\n\n  klad compare cafe.klad reference.png --region shade=40,300,200,120 --region cup=610,180,90,120 --heat diff.png"
    )]
    Compare {
        drawing: PathBuf,
        reference: PathBuf,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long = "region", help = "name=x,y,w,h in the reference's pixels; repeat for more")]
        regions: Vec<String>,
        #[arg(long)]
        heat: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Paint over a picture with brushwork: strokes that follow its forms and stop at its colour edges, big to small",
        long_about = "Repaint what is below a paint layer (or the layers in --from) with strokes on that layer: big brushes first, then smaller ones only where the painting still differs from the source by more than --threshold (a colour difference in OKLab, x100), so detail lands where the source has it. Each stroke takes the source's colour where it starts, broken a little warm and cool (--vary), and runs along the forms (across the colour gradient) until the colour under it changes, it reaches --length (in brush widths, min,max) or it would bend more than --curve allows (0 straight, 1 follows every turn). --in limits it to closed shapes; --focus lets the smallest brush work only in and near one shape. The strokes are ordinary strokes in the part \"paint over\" (--part), one history step, so they take body and relief and can be edited.\n\nFor animation, paint over one key, then carry it to the next with --like <cel>: every stroke moves with the marks under it, takes its colour from the new drawing, and strokes are only added (part \"paint over added at <frame>\") where the new drawing needs them. The carried strokes keep their order, so klad inbetween pairs them part by part and nothing boils; the added strokes belong to one drawing each, so in-betweens leave them unpaired: use --unpaired fade to fade them in and out.\n\n  klad paintover still.klad brushwork --sizes 32,16,8 --threshold 6\n  klad paintover walk.klad brushwork --frame 4 --like c12\n\nAlso a paintover op, alone in its batch: {\"op\":\"paintover\",\"layer\":\"brushwork\",\"sizes\":[32,16,8],\"threshold\":6}."
    )]
    Paintover {
        bundle: PathBuf,
        layer: String,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Layers to paint from (default: everything below the layer, with the background)"
        )]
        from: Vec<String>,
        #[arg(long = "in", value_delimiter = ',', help = "Closed vector shapes to paint inside")]
        within: Vec<String>,
        #[arg(long, value_delimiter = ',', default_values_t = [32.0, 16.0, 8.0], help = "Brush sizes in px, biggest first")]
        sizes: Vec<f32>,
        #[arg(
            long,
            default_value_t = 6.0,
            help = "How far the painting may differ from the source (OKLab difference x100)"
        )]
        threshold: f32,
        #[arg(long, default_value = "1,8", help = "Stroke length in brush widths: min,max")]
        length: String,
        #[arg(
            long,
            default_value_t = 0.5,
            help = "How closely strokes follow the forms' turns (0 to 1)"
        )]
        curve: f32,
        #[arg(long, default_value = "oil")]
        brush: String,
        #[arg(long, help = "A closed shape: the smallest brush only paints in and near it")]
        focus: Option<String>,
        #[arg(
            long,
            default_value_t = 0.025,
            help = "Warm and cool, light and dark break per stroke (OKLab)"
        )]
        vary: f32,
        #[arg(
            long,
            help = "Carry the paint-over of this drawing (a cel id on the same layer) to this frame"
        )]
        like: Option<String>,
        #[arg(
            long,
            help = "With --like: carry it from drawing to drawing over these frames (a-b), making a drawing on the layer wherever the source starts one"
        )]
        frames: Option<String>,
        #[arg(long, default_value = "paint over")]
        part: String,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Grow grass in closed shapes: blades lit by the ground, smaller with distance, breaking the top edge",
        long_about = "Fill closed shapes with grass blades from the far (top) edge to the near (bottom) one: each blade rises from its root, leans with --wind (degrees) and bends, and is smaller and denser towards the top (--far is the far size against the near one). The ground under them rolls in soft patches about --patch px wide, lit by --light (or a --lamp x,y,height): each blade runs from a dark root to a lit tip in a few value families from --shade through --color to --lit. Along the top edge taller blades (--edge) break the outline against what is behind. Near blades are drawn last.\n\nWith a stroke brush (blade, the default, or any round or chalk tip) each blade is a tapered stroke whose colour runs from --color at the root to the lit colour at the tip when the brush blends to a second colour by pressure. With a picture brush (a tip made of pictures, like your own tufts) each blade is one stamp of the picture, turned to the blade. Build your own brush for your grass (klad brushes --picture, --set) and pass it with --brush: the op decides where the marks go and how they are lit, the brush decides what they look like.\n\n  klad grass meadow.klad field --in field-shape --color '#6f8a3c' --light -0.9,-0.45 --blade 30 --far 0.22\n  klad grass meadow.klad bank --in bank --brush my-tuft --blade 160 --density 0.1\n\nAlso a grass op: {\"op\":\"grass\",\"layer\":\"field\",\"in\":[\"field-shape\"],\"color\":\"#6f8a3c\",\"blade\":30,\"far\":0.22,\"wind\":12}."
    )]
    Grass {
        bundle: PathBuf,
        layer: String,
        #[arg(long = "in", value_delimiter = ',', help = "Closed vector shapes to grow grass in")]
        within: Vec<String>,
        #[arg(long, default_value = "#5f8a3e", help = "The grass's middle colour")]
        color: String,
        #[arg(long, help = "The lit tips' colour (default: lighter and warmer)")]
        lit: Option<String>,
        #[arg(long, help = "The shadowed roots' colour (default: darker and cooler)")]
        shade: Option<String>,
        #[arg(long, value_parser = parse_pair, allow_hyphen_values = true, default_value = "-1,-1")]
        light: [f32; 2],
        #[arg(long, help = "A lamp at x,y,height in canvas px instead of a direction")]
        lamp: Option<String>,
        #[arg(long, default_value_t = 36.0, help = "Blade length in px at the near edge")]
        blade: f32,
        #[arg(long, help = "Blade width in px at the near edge (default: an eighth of the length)")]
        width: Option<f32>,
        #[arg(long, default_value_t = 0.45, help = "Size at the far edge against the near one")]
        far: f32,
        #[arg(
            long,
            default_value_t = 8.0,
            allow_hyphen_values = true,
            help = "How far the blades lean, degrees (negative leans left)"
        )]
        wind: f32,
        #[arg(
            long,
            default_value_t = 1.0,
            help = "How close the blades stand (2 is twice as many)"
        )]
        density: f32,
        #[arg(
            long,
            default_value_t = 1.35,
            help = "How much taller the blades along the top edge are"
        )]
        edge: f32,
        #[arg(
            long,
            help = "Width of the ground's light patches in px (default: four blade lengths)"
        )]
        patch: Option<f32>,
        #[arg(long, default_value = "blade")]
        brush: String,
        #[arg(
            long,
            help = "The species, as JSON: [{\"name\":\"fine\",\"share\":0.5,\"width\":0.7},{\"brush\":\"my-clover\",\"low\":true,\"share\":0.2}] (default: a meadow mix of fine, broad, dry, seed heads and clover)"
        )]
        kinds: Option<String>,
        #[arg(long, default_value_t = 1)]
        seed: u32,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Put the new marks in this part of the drawing (see klad part)")]
        part: Option<String>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "List closed regions of the lines that no fill on the layer covers",
        long_about = "List the closed regions of a fill layer's reference (the lines its flood fills fill against) that no fill on the layer covers: pockets a fill missed, or drawings not coloured yet. Regions open to the canvas edge are the outside and do not count. Each pocket prints its bounds and size, and a render of the frame marks them in magenta with a box.\n\n  klad gaps art.klad colour --frame 4\n  klad gaps art.klad colour --sheet all\n  klad gaps art.klad colour --sheet walk --ref lines --gap 4\n\nThe reference, gap and tolerance default to those of the layer's flood fills on those frames."
    )]
    Gaps {
        bundle: PathBuf,
        layer: String,
        #[arg(long, conflicts_with = "sheet")]
        frame: Option<u32>,
        #[arg(long, value_name = "all|FROM-TO|CLIP", help = "Check many frames")]
        sheet: Option<String>,
        #[arg(long = "ref", help = "this, all or a layer (default: what the layer's fills use)")]
        reference: Option<String>,
        #[arg(long, help = "Close openings up to this many px (default: the fills' gap)")]
        gap: Option<f32>,
        #[arg(long)]
        tolerance: Option<f32>,
        #[arg(long, default_value_t = 12, help = "Ignore pockets smaller than this many px")]
        min: usize,
        #[arg(long, help = "Render the frames even when nothing is found")]
        render: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Recompute the flood fills of a paint cel after the lines they were made from changed")]
    Refill {
        bundle: PathBuf,
        layer: String,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "Only this fill (klad strokes lists fill ids)")]
        id: Option<u32>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "The document palette: list it, --add or --rm a colour, --recolour one, --load a palette, or group colours in a --ramp",
        long_about = "The document palette, kept in doc.json. Named colours can be used wherever a colour goes (--color skin). On pixel layers every mark is bound to the palette colour it was drawn with, so changing that colour here changes the marks.\n\n  klad palette art.klad\n  klad palette art.klad --add '#f0c8a0' --name skin\n  klad palette art.klad --add '#d0a080' --name skin    (changes skin)\n  klad palette art.klad --recolour skin --to '#e8b796'  (by name, colour, index or id)\n  klad palette art.klad --rm skin\n  klad palette art.klad --load pico-8                  (a palette that comes with klad: klad palettes lists them)\n  klad palette art.klad --load my.hex                  (a list of hex colours, one per line, or a GIMP .gpl palette)\n  klad palette art.klad --ramp wood --base '#8b5a2b' --steps 5   (wood-1 to wood-5, dark and cool to light and warm)\n  klad palette art.klad --ramp skin --of skin-dark,skin,skin-light   (group colours it has, dark to light)\n\nA loaded colour the palette already holds is not added again. A ramp is a row of colours from dark to light, used to shade one material.\n\nPalette variants are named sets of other colours for the same palette (a red and a blue team). The drawing shows one at a time; base is the palette itself. A colour changed while a variant is shown belongs to that variant, and the base keeps its own; a variant follows the base for every colour it has not changed.\n\n  klad palette art.klad --new-variant blue             (a variant, shown at once)\n  klad palette art.klad --recolour team --to '#2a6fdb'  (blue's team colour; the base keeps its red)\n  klad palette art.klad --variant base                 (show the base again; --variant blue shows blue)\n  klad palette art.klad --rename-variant blue --to navy\n  klad palette art.klad --rm-variant navy\n  klad export art.klad --sheet all --variants          (a sheet for the base and one for each variant, art-blue-sheet.png)\n  klad export art.klad --variant blue --scale 8        (one variant, whatever is shown)\n\nAs ops: {\"op\":\"palette\",\"add\":\"#f0c8a0\",\"name\":\"skin\"}, {\"op\":\"palette\",\"rm\":\"skin\"}, {\"op\":\"palette\",\"recolour\":\"skin\",\"to\":\"#e8b796\"}, {\"op\":\"palette\",\"load\":\"pico-8\"}, {\"op\":\"palette\",\"ramp\":\"skin\",\"of\":[\"skin-dark\",\"skin\"]}, {\"op\":\"palette\",\"set\":[{\"color\":\"#1b1b1b\",\"name\":\"ink\"}]}, {\"op\":\"palette\",\"newVariant\":\"blue\"}, {\"op\":\"palette\",\"variant\":\"base\"}, {\"op\":\"palette\",\"rmVariant\":\"blue\"}, {\"op\":\"palette\",\"renameVariant\":\"blue\",\"to\":\"navy\"}"
    )]
    Palette {
        bundle: PathBuf,
        #[arg(long)]
        add: Option<String>,
        #[arg(long, requires = "add")]
        name: Option<String>,
        #[arg(long, conflicts_with = "add")]
        rm: Option<String>,
        #[arg(
            long,
            alias = "recolor",
            requires = "to",
            conflicts_with_all = ["add", "rm"],
            help = "Change one colour (a name, a colour, an index or an id) to --to; pixel marks drawn with it change too"
        )]
        recolour: Option<String>,
        #[arg(long, help = "The new colour for --recolour, or the new name for --rename-variant")]
        to: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["add", "rm", "recolour", "load", "ramp"],
            help = "Show a palette variant (base is the palette itself): every pixel mark takes that variant's colours"
        )]
        variant: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["add", "rm", "recolour", "load", "ramp", "variant"],
            help = "A new palette variant, shown at once; colours changed while it is shown are its own"
        )]
        new_variant: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["add", "rm", "recolour", "load", "ramp", "variant", "new_variant"],
            help = "Remove a palette variant"
        )]
        rm_variant: Option<String>,
        #[arg(
            long,
            requires = "to",
            conflicts_with_all = ["add", "rm", "recolour", "load", "ramp", "variant", "new_variant", "rm_variant"],
            help = "Rename a palette variant to --to"
        )]
        rename_variant: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["add", "rm", "recolour"],
            help = "Add the colours of a palette that comes with klad (klad palettes), or of a .hex or .gpl file"
        )]
        load: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["add", "rm", "recolour", "load"],
            help = "A ramp of that name: made from --base in --steps, or the palette's own colours listed in --of"
        )]
        ramp: Option<String>,
        #[arg(
            long,
            requires = "ramp",
            conflicts_with = "of",
            help = "The middle colour of a new ramp"
        )]
        base: Option<String>,
        #[arg(
            long,
            requires = "base",
            default_value_t = 5,
            help = "How many colours a new ramp has (2 to 16)"
        )]
        steps: usize,
        #[arg(
            long,
            requires = "ramp",
            value_delimiter = ',',
            help = "The colours of the ramp, dark to light: names, colours, indexes or ids (empty: the ramp is dropped)"
        )]
        of: Option<Vec<String>>,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Read a pixel layer as a grid of characters, one per pixel, with a legend of its palette colours",
        long_about = "Read a pixel layer as a grid of characters, one per pixel, with a legend of its palette colours. It is what the layer shows at the frame: later marks over earlier ones, erased pixels empty. Each colour gets a character (the first letter of its palette name where that is free), . is an empty pixel, and the numbers along the top and the left count the pixels.\n\n  klad pixels sprite.klad l1\n  klad pixels sprite.klad l1 --plain > sprite.txt     (the form klad pixel --grid reads back)\n  klad pixels sprite.klad l1 --json\n\nTo draw from such a text: klad pixel sprite.klad l1 --grid sprite.txt. Each character of the legend becomes one mark bound to its colour."
    )]
    Pixels {
        bundle: PathBuf,
        layer: String,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(
            long,
            conflicts_with = "json",
            help = "Only the legend and the rows, as klad pixel --grid reads them"
        )]
        plain: bool,
        #[arg(long)]
        json: bool,
        #[arg(
            long,
            value_parser = parse_cell,
            value_name = "COLUMN,ROW",
            help = "In a drawing cut into tiles: only that tile (0,0 is the first), with pixels counted from its own top left"
        )]
        tile: Option<[i64; 2]>,
    },
    #[command(
        about = "Look over pixel art: stray pixels, doubled corners, jagged lines, banding, colours off the palette",
        long_about = "Look over the pixel layers of a drawing for the usual slips of pixel art, and list each with its place:\n\n  stray pixel      a single pixel with no neighbour of its colour\n  doubled corner   a lone L in a one-pixel line, where the line reads thick (a corner whose arms are both two pixels or longer, as on a box, steps that go on all the way, and the edges of shapes are left alone)\n  jagged line      a short run between two longer ones in a one-pixel line, a step that breaks its rhythm\n  banding          a band one pixel wide, lighter than one side and darker than the other, that follows the edge next to it for four pixels or more\n  off the palette  pixels in a colour that is not a palette entry\n\n  klad check sprite.klad                  every pixel layer, frame 0\n  klad check sprite.klad body --frame 4   one layer (or a group's layers) at a frame\n  klad check sprite.klad --all            every drawing of every pixel layer\n  klad check sprite.klad --json\n\nPlaces are canvas pixels, x,y from the top left, the way klad pixels counts them. These are places to look at, not errors: a single pixel can be an eye, and a band can be a rim light. klad render --focus or klad pixels shows the spot; klad pixel fixes it.\n\nWhat stands out is listed first: a single pixel outside the shape or in a field of one colour, an L in a line drawn in the darkest colour around it. Single pixels that sit among other colours (studs, glints, shading) and corners where two shades meet are most likely meant: they are counted in one line as left out, and --json lists them with \"minor\": true."
    )]
    Check {
        bundle: PathBuf,
        #[arg(help = "A pixel layer or a group (default: every pixel layer)")]
        layer: Option<String>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, conflicts_with = "frame", help = "Every drawing on every frame, each once")]
        all: bool,
        #[arg(
            long,
            conflicts_with = "layer",
            help = "Look over the light maps instead: normals pointing into the surface, layers that read flat under light, map layers painted where nothing is drawn, glow bigger than what is drawn, and (with --all) seams where a map jumps between frames while the picture does not"
        )]
        maps: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "The palettes that come with klad, to load with klad palette <bundle> --load <name>")]
    Palettes {
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Export PNGs, sprite sheets, numbered frames or a Godot SpriteFrames and scene",
        long_about = "Export a transparent PNG of the whole image or one layer or group, at a frame, at any scale from 1/16 to 8 (vectors stay sharp; paint layers are resampled). A pixel drawing exports at whole-number scales only, up to 64 (or 16384 px a side), enlarged pixel for pixel so it stays sharp: --scale 8 turns a 32 px sprite into 256 px. 8-bit PNGs are dithered from the 16-bit float pixels so gradients do not band; --depth 16 writes 16-bit PNGs. --background keeps the canvas background colour.\n\n  klad export art.klad\n  klad export art.klad --scale 2\n  klad export art.klad --layer lines --scale 4 --depth 16 -o lines.png\n\nAnimations (each clip, or the whole timeline when there are no clips):\n\n  klad export art.klad --sheet all [--scale 0.5] [--padding 2] [--max 4096]\n      a PNG holding each distinct picture once, trimmed to its pixels (more pages, art-sheet-2.png ..., when it does not fit --max), plus art-sheet.json in Aseprite's array layout: one entry per exposure with its duration in ms, frameTags for clips\n  klad export art.klad --sheet run            one clip; --sheet 0-11 a range\n  klad export art.klad --frames run           numbered full-size PNGs, one per frame (run-0000.png ...) in art-run/\n  klad export art.klad --gif [run] [--scale 8]  an animated GIF with each frame's own duration: one per clip (art-run.gif; clips that loop, loop), or art.gif of the whole timeline; up to 255 colours kept exactly, more are reduced to the nearest of 255, in flat areas of one colour or, with --dither, mixed in a fine even pattern that keeps gradients smooth; transparent unless --background\n  klad export art.klad --aseprite             art.aseprite: the pixel layers and groups, the drawing of every frame (holds and links as linked cels), the palette and clips as tags, in RGBA; frames that show the same drawings are one frame with their time added up. Paint and vector layers are left out and named. klad import opens such a file\n  klad export art.klad --tileset ../game/art  a drawing cut into tiles (klad canvas --tile 16) as a Godot TileSet: art-tiles.png and art-tiles.tres with one atlas source and a tile for every cell that is not empty; --frame, --scale and --variant choose what is shown\n  klad export art.klad --godot ../game/art    the sheet, art.tres (SpriteFrames: one animation per clip with its fps, loop and per-frame durations) and art.tscn (an AnimatedSprite2D placed so the timeline's origin sits on the node's position). For a pixel drawing the scenes set texture_filter to nearest, so the sprite stays sharp in the game. The first folder given is kept in the document (export.godot); later exports and the editor's button write there, and Godot uids are kept so scenes using them keep working. --store replaces a kept folder."
    )]
    Export {
        bundle: PathBuf,
        #[arg(long, help = "PNG output (the default for a single image)")]
        png: bool,
        #[arg(long, help = "A layer or group id or name instead of the whole image")]
        layer: Option<String>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
        #[arg(long, default_value_t = 8, help = "8 (dithered) or 16 bits per channel")]
        depth: u8,
        #[arg(long, help = "Keep the canvas background instead of transparency")]
        background: bool,
        #[arg(long, help = "Keep reference layers (photos to trace over), which exports leave out")]
        references: bool,
        #[arg(
            long,
            conflicts_with_all = ["sheet", "frames", "gif", "godot", "godot_scene", "godot_rig", "aseprite", "tileset", "out"],
            help = "Put the picture on the clipboard, for pasting in another app, instead of writing a file"
        )]
        clipboard: bool,
        #[arg(
            long,
            conflicts_with_all = ["sheet", "gif", "godot", "godot_scene", "godot_rig", "aseprite", "tileset", "clipboard"],
            help = "An SVG: the vector layers as shapes, each layer a group; paint and pixel layers as pictures in it unless --vectors-only. With --frames, an SVG per frame"
        )]
        svg: bool,
        #[arg(long, requires = "svg", help = "With --svg: leave paint and pixel layers out")]
        vectors_only: bool,
        #[arg(
            long,
            requires = "svg",
            help = "With --svg: text as the paths of its letters, for apps without the font"
        )]
        outline_text: bool,
        #[arg(
            long,
            value_delimiter = ',',
            help = "Only these, cut to them: shapes by id, or strokes as <cel>:s<id> (a selection), comma separated; with --svg shapes only"
        )]
        only: Vec<String>,
        #[arg(
            long,
            value_name = "FORMAT",
            help = "png, jpeg, webp, tiff, pdf or mp4 (default: from the -o file's extension, else png)"
        )]
        format: Option<String>,
        #[arg(
            long,
            value_name = "1-100",
            help = "JPEG, WebP and MP4 quality (default 90; 80 for MP4)"
        )]
        quality: Option<f32>,
        #[arg(long, help = "With --format webp: keep every pixel exactly")]
        lossless: bool,
        #[arg(
            long,
            value_name = "COLOUR",
            help = "What shows where the picture is transparent in a JPEG or an MP4 (default white; --background gives the canvas colour)"
        )]
        matte: Option<String>,
        #[arg(long, num_args = 0..=1, default_missing_value = "all", value_name = "FRAMES", help = "With --format webp: an animated WebP of these frames: all (one per clip), a clip or a range; an MP4 always plays them (default all)")]
        animated: Option<String>,
        #[arg(
            long,
            help = "With --format pdf: the drawing's pixels per inch on the page (default 72: a pixel is a point)"
        )]
        dpi: Option<f32>,
        #[arg(
            long,
            help = "With --format pdf: fit the picture on a paper: a3, a4, a5, letter, legal or tabloid, with ,landscape"
        )]
        paper: Option<String>,
        #[arg(
            long,
            value_name = "FRAMES",
            help = "With --format pdf: a page for each of these frames (all, a clip, a range), or clips for a page per clip"
        )]
        pages: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["frames", "godot"],
            help = "Sprite sheet and Aseprite JSON: all, a clip or a range like 0-11"
        )]
        sheet: Option<String>,
        #[arg(
            long,
            conflicts_with = "godot",
            help = "Numbered PNGs, one per frame: all, a clip or a range"
        )]
        frames: Option<String>,
        #[arg(
            long,
            num_args = 0..=1,
            default_missing_value = "all",
            conflicts_with_all = ["sheet", "frames", "godot"],
            help = "An animated GIF: all (a GIF for each clip, or one of the whole timeline), a clip or a range like 0-11"
        )]
        gif: Option<String>,
        #[arg(
            long,
            requires = "gif",
            help = "With --gif: where a picture has more than 255 colours, mix the nearest ones in a fine even pattern so gradients do not band"
        )]
        dither: bool,
        #[arg(
            long,
            conflicts_with_all = ["sheet", "frames", "gif", "godot", "godot_scene", "godot_rig"],
            help = "An Aseprite file of the drawing's pixel layers: groups, the drawing of every frame, the palette and clips as tags"
        )]
        aseprite: bool,
        #[arg(
            long,
            num_args = 0..=1,
            conflicts_with_all = ["sheet", "frames", "gif", "godot", "godot_scene", "godot_rig", "aseprite"],
            help = "A Godot TileSet of a drawing cut into tiles (klad canvas --tile): the picture and a .tres with a tile for every cell that is not empty, into this folder (default: the document's export.godot)"
        )]
        tileset: Option<Option<PathBuf>>,
        #[arg(
            long,
            num_args = 0..=1,
            help = "Godot SpriteFrames and AnimatedSprite2D scene into this folder (default: the document's export.godot)"
        )]
        godot: Option<Option<PathBuf>>,
        #[arg(
            long,
            requires = "godot",
            help = "Keep the --godot folder as the document's, replacing the one it has"
        )]
        store: bool,
        #[arg(
            long = "godot-scene",
            num_args = 0..=1,
            conflicts_with_all = ["sheet", "frames"],
            help = "A Godot parallax scene: each top-level layer a texture (with its fog) on a Parallax2D that scrolls by 1/(1+depth), into this folder (default: the document's export.godot)"
        )]
        godot_scene: Option<Option<PathBuf>>,
        #[arg(
            long = "godot-rig",
            num_args = 0..=1,
            conflicts_with_all = ["sheet", "frames"],
            help = "A Godot rig: the rest drawing as Polygon2Ds weighted to a Skeleton2D, and an AnimationPlayer with the poses of every clip, into this folder"
        )]
        godot_rig: Option<Option<PathBuf>>,
        #[arg(
            long,
            conflicts_with_all = ["variants", "godot_scene", "godot_rig"],
            help = "Export in this palette variant (base is the palette itself), whatever the drawing shows now; the file names end in the variant's name"
        )]
        variant: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["godot_scene", "godot_rig"],
            help = "Export once for every palette variant: the base under the usual name, each variant with its name added (art-blue.png)"
        )]
        variants: bool,
        #[arg(
            long,
            value_name = "MAPS",
            help = "Light maps beside the picture, the same size, trim and layout: normal, height, specular, emission, depth, occlusion (comma separated) or all; each map is the picture's file name with _n, _h, _s, _e, _d or _o added (art_n.png). Normal maps are written as plain data with no colour profile, depth as 16-bit grey"
        )]
        maps: Option<String>,
        #[arg(long, help = "With --maps depth: far is white instead of near")]
        invert: bool,
        #[arg(
            long,
            help = "Godot exports: shadows from the silhouette, an OccluderPolygon2D for every distinct picture (holes kept) on a LightOccluder2D that switches with the frame; a rig gets one per part, a parallax scene one per plane"
        )]
        occluders: bool,
        #[arg(
            long,
            default_value_t = klad_render::occluders::TOLERANCE,
            requires = "occluders",
            help = "With --occluders: how far in px the polygon may stray from the edge"
        )]
        tolerance: f32,
        #[arg(
            long,
            value_name = "fog,rim,occlusion",
            help = "Godot exports: a sample shader that reads the maps, set on the sprite with the maps as its parameters: fog (towards a colour by depth), rim (a rim light from the height), occlusion (darker creases), or all"
        )]
        shaders: Option<String>,
        #[arg(long, default_value_t = 2, help = "Sheets: transparent pixels around each picture")]
        padding: u32,
        #[arg(long, default_value_t = 4096, help = "Sheets: largest page side in px")]
        max: u32,
        #[arg(
            short,
            long,
            help = "Where the export goes: a file name, or a folder that exists, which takes the export under its usual name (frames and Godot exports always take a folder)"
        )]
        out: Option<PathBuf>,
    },
    #[command(
        about = "List brushes: the library, and with a bundle the ones it embeds; keep your own brushes for every drawing",
        long_about = "List brushes: the built-in library, and with a bundle the brushes it embeds (a document keeps every brush it uses in brushes/<id>.json, so it renders the same when the library changes).\n\n  klad brushes\n  klad brushes art.klad\n  klad brushes art.klad --show ink\n\nYour brushes are kept in your support folder (KLAD_LIBRARY overrides it) and shown in every drawing's brush tiles. A drawing that uses one keeps its own copy, so it renders the same where your brushes are missing. klad stroke --brush takes them too.\n\n  klad brushes art.klad --save wet-ink [--as wet]\n  klad brushes --library\n  klad brushes new.klad --take wet-ink\n  klad brushes --rename wet-ink 'wet ink' --group wet-ink inks --move wet-ink -1\n  klad brushes --forget wet-ink\n  klad brushes --export-library inks.json\n  klad brushes --import-library inks.json"
    )]
    Brushes {
        bundle: Option<PathBuf>,
        #[arg(long, help = "Print one brush in full (JSON)")]
        show: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long, num_args = 2, value_names = ["ID", "FILE"], help = "Add a brush to the bundle from a JSON file (- for stdin)")]
        set: Option<Vec<String>>,
        #[arg(long, num_args = 2, value_names = ["NAME", "PNG"], help = "Add a picture (tip or texture) to the bundle's brushes/images")]
        picture: Option<Vec<String>>,
        #[arg(long, help = "List your brushes, the ones every drawing shows")]
        library: bool,
        #[arg(long, value_name = "ID", help = "Save the bundle's brush in your brushes")]
        save: Option<String>,
        #[arg(long = "as", value_name = "ID", requires = "save", help = "Save it under this id")]
        save_as: Option<String>,
        #[arg(
            long,
            value_name = "ID",
            help = "Give the bundle its own copy of one of your brushes"
        )]
        take: Option<String>,
        #[arg(
            long,
            value_name = "ID",
            help = "Take a brush out of your brushes (drawings keep their copy)"
        )]
        forget: Option<String>,
        #[arg(long, num_args = 2, value_names = ["ID", "NAME"], help = "Rename one of your brushes")]
        rename: Option<Vec<String>>,
        #[arg(long, num_args = 2, value_names = ["ID", "GROUP"], help = "Put one of your brushes in a group ('' for none)")]
        group: Option<Vec<String>>,
        #[arg(long = "move", num_args = 2, value_names = ["ID", "BY"], allow_hyphen_values = true, help = "Move one of your brushes up (negative) or down the list")]
        shift: Option<Vec<String>>,
        #[arg(
            long = "export-library",
            value_name = "FILE",
            help = "Write your brushes, with their pictures, to one file to share"
        )]
        export_library: Option<PathBuf>,
        #[arg(
            long = "import-library",
            value_name = "FILE",
            help = "Add the brushes of a shared file to your brushes"
        )]
        import_library: Option<PathBuf>,
    },
    #[command(
        about = "List, add or remove a layer's effects: klad effect art.klad l3 glow radius=24 color=#ffd080",
        long_about = "Effects apply in order when the layer composes: blur (radius), glow (radius, strength, threshold, color, blend), outline (width, color, inside), shadow (x, y, radius, color), noise (amount, size, seed, mono), displace (amount, size, seed, by: a layer id whose red and green push the pixels). With no effect name it lists them."
    )]
    Effect {
        bundle: PathBuf,
        layer: String,
        #[arg(help = "blur, glow, outline, shadow, noise or displace, then key=value pairs")]
        rest: Vec<String>,
        #[arg(long, help = "Remove the effect at this position (0 is the first)")]
        rm: Option<usize>,
        #[arg(long, help = "Remove every effect")]
        clear: bool,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        about = "Bend a brush stroke along a new path; it keeps its pressure, tilt and timing (klad strokes --json gives each stroke's fitted path)"
    )]
    Reshape {
        bundle: PathBuf,
        #[arg(help = "The stroke, <cel>:s<id>")]
        stroke: String,
        #[arg(long, help = "SVG path data the stroke follows from start to end")]
        path: String,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(
        name = "save-as",
        about = "Save a copy of a drawing under a new name (everything but its undo history); the copy gets its own ids",
        long_about = "Save a copy of a drawing under a new name, next to it unless the name has a folder. Everything outside .cache is copied; the copy starts with no undo history and gets ids of its own when it is first opened, so the two can be edited side by side and merged in git.\n\n  klad save-as art.klad art-v2\n  klad save-as art.klad ../shared/art.klad"
    )]
    SaveAs {
        bundle: PathBuf,
        #[arg(help = "The copy's name or path (.klad is added)")]
        to: PathBuf,
    },
    #[command(
        about = "Rename a drawing (its folder); an editor that has it open goes on in it",
        long_about = "Rename a drawing's folder, next to it unless the name has a folder. The undo history and pinned notes go with it. An editor that has it open follows it.\n\n  klad rename art.klad hero"
    )]
    Rename {
        bundle: PathBuf,
        #[arg(help = "The new name or path (.klad is added)")]
        to: PathBuf,
    },
    #[command(about = "Undo the last change (from the CLI or the editor)")]
    Undo {
        bundle: PathBuf,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Redo the last undone change")]
    Redo {
        bundle: PathBuf,
        #[command(flatten)]
        flags: EditFlags,
    },
    #[command(about = "Recent changes, newest first")]
    Log {
        bundle: PathBuf,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "What the human has selected in the editor (layer and shapes, with bounds)")]
    Selection {
        bundle: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Notes the human pinned on the canvas; --done <id> marks one as handled, --clear-done removes the handled ones"
    )]
    Notes {
        bundle: PathBuf,
        #[arg(long)]
        done: Option<u32>,
        #[arg(long, help = "Include notes already marked done")]
        all: bool,
        #[arg(long, help = "Remove every note marked done")]
        clear_done: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Before and after renders of a change, side by side (default: the last one)")]
    Diff {
        bundle: PathBuf,
        #[arg(long, help = "History step number from klad log")]
        step: Option<u64>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long)]
        scale: Option<f32>,
    },
    #[command(about = "Paint cels with stroke counts and file sizes")]
    Info { bundle: PathBuf },
    #[command(
        about = "Give every layer, drawing or shape whose id is used twice (after a merge) a new id, moving its files along"
    )]
    Repair {
        bundle: PathBuf,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "List the strokes and fills of a paint layer's cel at a frame")]
    Strokes {
        bundle: PathBuf,
        layer: String,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, default_value_t = 0, help = "Only strokes with an id above this")]
        after: u32,
        #[arg(
            long,
            value_name = "COLOUR",
            help = "On a pixel layer: only the marks of one palette colour (a name, a colour, an index or an id), to edit them together"
        )]
        entry: Option<String>,
        #[arg(long, help = "Print strokes as JSON with their points (x, y, pressure)")]
        json: bool,
    },
    #[command(
        about = "Write the pictures Finder shows for a drawing: space shows QuickLook/Preview.png, icons QuickLook/Thumbnail.png",
        long_about = "Write the pictures Finder shows for a drawing: space shows QuickLook/Preview.png (up to 1024 px a side) and icons QuickLook/Thumbnail.png (up to 512). Both show frame 0, or the first frame of the first clip; a pixel drawing is enlarged by whole pixels so it stays sharp. The editor writes them in the background when a drawing closes or klad quits; this command is for drawings made without the editor. QuickLook/ stays out of git.\n\n  klad preview art.klad\n  klad preview a.klad b.klad --changed\n  klad preview --all ~/Drawings --changed"
    )]
    Preview {
        #[arg(required_unless_present = "all")]
        bundles: Vec<PathBuf>,
        #[arg(
            long,
            value_name = "FOLDER",
            conflicts_with = "bundles",
            help = "Every drawing in a folder"
        )]
        all: Option<PathBuf>,
        #[arg(long, help = "Skip drawings that have not changed since their last preview")]
        changed: bool,
    },
    #[command(about = "Print pixel hashes, for comparing macOS and Linux renders")]
    Hash {
        bundle: PathBuf,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, help = "One line per frame of the timeline")]
        all: bool,
        #[arg(long)]
        no_cache: bool,
        #[arg(
            long,
            value_name = "normal|height|specular|emission|depth|occlusion",
            help = "Hash a light map instead of the picture"
        )]
        map: Option<String>,
    },
    #[command(about = "Write a sample bundle (vector sky and hills, painted glow, clouds, hatching, grass)")]
    Demo {
        bundle: PathBuf,
        #[arg(long, default_value_t = 2048)]
        size: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(long, help = "Replace an existing bundle")]
        force: bool,
    },
    #[command(about = "Create a large bundle of synthetic paint layers for editor performance tests")]
    Stress {
        bundle: PathBuf,
        #[arg(long, default_value_t = 4096)]
        size: u32,
        #[arg(long, default_value_t = 30)]
        layers: usize,
        #[arg(long, default_value_t = 300)]
        strokes: usize,
        #[arg(long, default_value_t = 1)]
        seed: u64,
        #[arg(
            long,
            default_value_t = 1,
            help = "Timeline length; a drawing per layer every --every frames"
        )]
        frames: u32,
        #[arg(long, default_value_t = 2)]
        every: u32,
    },
    #[command(about = "Append synthetic ink strokes to a paint layer (sync test)")]
    Scribble {
        bundle: PathBuf,
        #[arg(long)]
        layer: Option<String>,
        #[arg(long, default_value_t = 0)]
        frame: u32,
        #[arg(long, default_value_t = 1)]
        count: usize,
        #[arg(long)]
        seed: Option<u64>,
        #[arg(long, help = "Brush size for every stroke (default: varied)")]
        size: Option<f32>,
        #[arg(long, default_value = "#bf2620")]
        color: String,
    },
    #[command(about = "Print editor saves as they arrive, with how long they took to show up here")]
    Watch {
        bundle: PathBuf,
        #[arg(long, help = "Poll instead of native file events")]
        poll: bool,
        #[arg(long, default_value_t = 120)]
        seconds: u64,
    },
    #[command(
        about = "Print the licence and the third-party notices (every open source part klad is built on)",
        alias = "licenses"
    )]
    Licences,
    #[command(
        about = "Put klad on the terminal's path, for you and for agents",
        long_about = "Put klad on the terminal's path, for you and for agents. macOS: a link in /usr/local/bin (asks for your password when that folder is not yours). Linux: a link in ~/.local/bin. Windows: this folder is added to your PATH. --dir puts the link in another folder.\n\n  klad install\n  klad install --dir ~/bin"
    )]
    Install {
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    #[command(
        about = "Print an agent skill: how an agent draws with klad, how to work on a picture, or how to draw a hand",
        long_about = "Print an agent skill, to hand to an agent as its instructions.\n\n  klad skill            how an agent draws with klad: the commands, layers, brushes and traps (docs/skill/SKILL.md)\n  klad skill drawing    how to work on a picture in any style: deciding the look, planning, light, passes, common mistakes and a check against the look (docs/skill/drawing/SKILL.md)\n  klad skill hands      how to draw a hand: a small skeleton in 3D, the grip, one skin around it and the outline taken from that skin (docs/skill/hands/SKILL.md)\n  klad skill pixel      the craft of pixel art: size and palette, silhouette, clusters, clean lines, outlines, ramps with hue shift, shading without pillows or banding, anti-aliasing by hand, tiles, animation and a checklist at real size (docs/skill/pixel/SKILL.md)\n\nAll of them are under the MIT licence."
    )]
    Skill {
        #[arg(help = "Which skill: klad (the default), drawing, hands or pixel")]
        which: Option<String>,
    },
    #[command(
        about = "List the sample drawings that come with klad, or copy one to draw on",
        long_about = "List the sample drawings that come with klad (the editor's start window shows the same ones), or copy one into a folder to open, render and draw on; the copy is yours, the samples stay as they are. Without --into it goes in the current folder, as <name>.klad (or <name> 2.klad when that is taken). KLAD_SAMPLES points at another samples folder (one holding shipped.json).\n\n  klad samples\n  klad samples --copy lantern\n  klad samples --copy rig --into ~/Drawings"
    )]
    Samples {
        #[arg(long, help = "The sample to copy, by name")]
        copy: Option<String>,
        #[arg(long, help = "The folder the copy goes in (default: the current folder)")]
        into: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true, about = "Print the command reference, docs/cli.md")]
    Reference,
    #[cfg(feature = "editor")]
    #[command(
        about = "Print a problem report to paste into an issue: version, system and the last lines of klad's log",
        long_about = "Print a problem report to paste into a new issue on klad's GitHub page: klad's version, your system and the last lines of klad's log (errors the editor showed, and crashes), with your home folder written as ~. Nothing is sent. --drawing names the drawing's size and zips it next to itself, without its cache, to attach to the issue; the editor's Help > Report a problem does the same, with its last messages. KLAD_LOG points at another log file.\n\n  klad report\n  klad report --drawing art.klad"
    )]
    Report {
        #[arg(long, help = "A drawing to zip next to itself and attach")]
        drawing: Option<PathBuf>,
    },
    #[cfg(feature = "editor")]
    #[command(
        about = "Check now whether a newer klad is out (the editor also checks once a day by itself)",
        long_about = "Check now whether a newer klad is out, on klad's releases page (the editor also checks once a day by itself, and its About window has check now). KLAD_UPDATE_FEED points it at another feed, a URL or a JSON file shaped like GitHub's latest release.\n\n  klad updates"
    )]
    Updates,
    #[command(
        about = "How far the free trial is: days used and days left",
        long_about = "How far the free trial is: the edition of this klad (trial or full), the days used and the days left. A day counts only when something is drawn or changed on it; looking, rendering and exporting are free, and stay free after the trial. The full klad has no trial.\n\n  klad trial\n  klad trial --json"
    )]
    Trial {
        #[arg(long, help = "Print {edition, days, used, left, ended, url}")]
        json: bool,
    },
    #[command(about = "Measure stroke storage, brush speed, replay, cache and compositing")]
    Bench {
        #[arg(long, default_value_t = 10_000)]
        strokes: usize,
        #[arg(long, default_value_t = 4096)]
        size: u32,
        #[arg(long, default_value_t = 1)]
        seed: u64,
    },
    #[cfg(feature = "editor")]
    #[command(about = "Open the editor, on a bundle or on the start window (new, open, recent)")]
    Open { bundle: Option<PathBuf> },
    #[command(
        about = "Serve klad to agent apps such as Claude Desktop and Codex (MCP), or connect klad to one",
        long_about = "Serve klad to agent apps over the Model Context Protocol, or connect it to one. An agent app (Claude Desktop, the Codex app, Claude Code, Cursor, VS Code) starts `klad mcp` itself and paints and edits drawings through its tools: look, read, edit, run, new, note_done and open. The klad guide comes with it, as a prompt and a resource named klad. The agent works only on drawings in the drawings folder, the folders of recent drawings, the folders added in the editor (File > Connect an agent app) and the ones given with --root.\n\n  klad mcp --status                    (which agent apps are here, and which have klad)\n  klad mcp --install claude-desktop     (then quit Claude Desktop and open it again)\n  klad mcp --install codex\n  klad mcp --print cursor               (what --install writes, to add it by hand)\n  klad mcp --uninstall claude-desktop\n\nThe editor does the same in File > Connect an agent app, without a terminal."
    )]
    Mcp {
        #[arg(
            long,
            value_name = "FOLDER",
            help = "A folder the agent may work in, besides the drawings folder and the folders of recent drawings (repeat for more)"
        )]
        root: Vec<PathBuf>,
        #[arg(long, value_name = "APP", conflicts_with_all = ["uninstall", "print", "status"], help = "Put klad in an agent app's settings: claude-desktop, codex, claude-code, cursor or vscode")]
        install: Option<String>,
        #[arg(long, value_name = "APP", conflicts_with_all = ["print", "status"], help = "Take klad out of an agent app's settings")]
        uninstall: Option<String>,
        #[arg(
            long,
            value_name = "APP",
            conflicts_with = "status",
            help = "Print what --install writes, to add it by hand"
        )]
        print: Option<String>,
        #[arg(long, help = "Which agent apps are on this computer, and which have klad")]
        status: bool,
        #[arg(
            long,
            value_name = "APP",
            conflicts_with_all = ["install", "uninstall", "print", "status"],
            help = "The agent app starting this server (--install and the editor write it), so klad knows that app has started klad"
        )]
        client: Option<String>,
    },
}

fn mcp(
    root: Vec<PathBuf>,
    install: Option<String>,
    uninstall: Option<String>,
    print: Option<String>,
    status: bool,
    client: Option<String>,
) -> Result<()> {
    use klad_mcp::{App, Entry, Places, Status};
    let program = std::env::current_exe().context("finding klad itself")?;
    let entry = Entry::serving(&program);
    let app = |word: &str| {
        App::parse(word).ok_or_else(|| anyhow!("klad knows no agent app {word}: it knows {}", App::words()))
    };
    let places = || Places::here().ok_or_else(|| anyhow!("this computer has no home folder for agent apps' settings"));
    if status {
        let places = places()?;
        App::ALL.into_iter().for_each(|a| {
            let state = match a.status(&places) {
                Status::Missing => "not on this computer".to_string(),
                Status::Found => format!("found, without klad (klad mcp --install {})", a.word()),
                Status::Connected(e) if a.waiting(&places) => format!(
                    "connected ({}), not started yet: {}",
                    e.command.display(),
                    a.next_step()
                ),
                Status::Connected(e) => format!("connected ({})", e.command.display()),
                Status::Moved(e) => format!(
                    "set to a klad that is gone ({}): klad mcp --install {} again",
                    e.command.display(),
                    a.word()
                ),
            };
            println!("{:<15} {state}", a.name());
        });
        return Ok(());
    }
    if let Some(word) = print {
        let a = app(&word)?;
        let places = places()?;
        println!("{}", a.snippet(&entry).trim_end());
        eprintln!("goes in {}", a.file(&places).display());
        return Ok(());
    }
    if let Some(word) = install {
        let a = app(&word)?;
        let file = a.connect(&places()?, &entry).map_err(|e| anyhow!(e))?;
        println!(
            "klad is in {}'s settings ({}): {}",
            a.name(),
            file.display(),
            a.next_step()
        );
        return Ok(());
    }
    if let Some(word) = uninstall {
        let a = app(&word)?;
        match a.disconnect(&places()?).map_err(|e| anyhow!(e))? {
            true => println!("klad is out of {}'s settings: {}", a.name(), a.next_step()),
            false => println!("{} had no klad in its settings", a.name()),
        }
        return Ok(());
    }
    #[cfg(feature = "editor")]
    let usual = klad_app::agent_roots();
    #[cfg(not(feature = "editor"))]
    let usual: Vec<PathBuf> = Vec::new();
    if let Some(drawings) = usual.first() {
        let _ = std::fs::create_dir_all(drawings);
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    root.into_iter()
        .chain(usual)
        .filter(|p| p.is_dir())
        .filter_map(|p| p.canonicalize().ok())
        .for_each(|p| {
            if !roots.contains(&p) {
                roots.push(p);
            }
        });
    let app_bundle = program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf);
    let client = client.map(|word| app(&word)).transpose()?;
    #[cfg(feature = "editor")]
    klad_app::share_trial_while_serving();
    klad_mcp::serve(klad_mcp::Config {
        program,
        version: env!("CARGO_PKG_VERSION").to_string(),
        roots,
        app: app_bundle,
        client,
    })
    .map_err(|e| anyhow!("{e}"))
}

fn output(flags: &EditFlags, frame: u32) -> Output {
    Output {
        json: flags.json,
        render: flags.render || flags.overlay.is_some(),
        scale: flags.scale,
        frame,
        overlay: flags.overlay.clone(),
    }
}

fn mark_transform(
    offset: Option<[f32; 2]>,
    rotate: Option<f32>,
    (scale, sx, sy): (Option<f32>, Option<f32>, Option<f32>),
    pivot: Option<[f32; 2]>,
    flip: Option<&str>,
) -> Result<Option<MarkTransform>> {
    if offset.is_none() && rotate.is_none() && scale.is_none() && sx.is_none() && sy.is_none() && flip.is_none() {
        return Ok(None);
    }
    let [x, y] = offset.unwrap_or_default();
    let k = scale.unwrap_or(1.0);
    let (fx, fy) = match flip {
        Some("h") => (-1.0, 1.0),
        Some("v") => (1.0, -1.0),
        _ => (1.0, 1.0),
    };
    let transform = MarkTransform {
        x,
        y,
        rotate: rotate.unwrap_or(0.0),
        sx: sx.unwrap_or(1.0) * k * fx,
        sy: sy.unwrap_or(1.0) * k * fy,
        pivot,
    };
    if transform.sx == 0.0 || transform.sy == 0.0 {
        return Err(anyhow!("scale cannot be 0"));
    }
    Ok(Some(transform))
}

fn parse_numbers(text: &str) -> Result<Vec<f32>> {
    text.split(',')
        .map(|v| {
            v.trim()
                .parse::<f32>()
                .map_err(|e| anyhow!("{v:?}: {e}"))
                .and_then(|n| match n.is_finite() {
                    true => Ok(n),
                    false => Err(anyhow!("{v:?} is not a number klad can draw with")),
                })
        })
        .collect()
}

fn parse_range(text: &str) -> Result<[f32; 2]> {
    let (a, b) = text
        .split_once('-')
        .ok_or_else(|| anyhow!("{text:?} is not MIN-MAX, for example 12-30"))?;
    Ok([a.trim().parse()?, b.trim().parse()?])
}

fn polygon_arg(polygon: Option<String>) -> Result<Option<Vec<[f32; 2]>>> {
    polygon
        .as_deref()
        .map(|p| p.split_whitespace().map(parse_pair).collect::<Result<Vec<_>>>())
        .transpose()
}

fn layer_id(bundle: &std::path::Path, name: &str) -> Result<String> {
    let opened = klad_core::bundle::Bundle::open(bundle)?;
    Ok(opened.doc.find_layer(name).map_or(name.to_string(), |l| l.id.clone()))
}

fn parse_pair(text: &str) -> Result<[f32; 2]> {
    parse_numbers(text)?
        .try_into()
        .map_err(|_| anyhow!("{text:?} is not x,y"))
}

fn text_cells(bundle: &Path, words: &str, font: &str, size: f32, at: [i64; 2]) -> Result<Vec<[i64; 2]>> {
    let chosen = klad_render::fonts::bring(bundle, font)?;
    let bytes = std::fs::read(bundle.join(klad_render::assets::FONTS).join(&chosen.file))
        .with_context(|| format!("reading the font {}", chosen.file))?;
    let t = klad_core::generators::Text {
        text: words.to_string(),
        font: chosen.file,
        x: at[0] as f32,
        y: at[1] as f32,
        size,
        weight: chosen.weight,
        ..klad_core::generators::Text::default()
    };
    let cells = klad_render::text::cells(&bytes, &t)?;
    if cells.is_empty() {
        bail!("the text {words:?} leaves no pixels at size {size}: give it a larger --text-size");
    }
    Ok(cells)
}

fn parse_cells(text: &str) -> Result<Vec<[i64; 2]>> {
    let span = |part: &str| -> Option<(i64, i64)> {
        let part = part.trim();
        let split = part.char_indices().skip(1).find(|(_, c)| *c == '-').map(|(i, _)| i);
        match split {
            Some(i) => {
                let (a, b) = (part[..i].parse::<i64>().ok()?, part[i + 1..].parse::<i64>().ok()?);
                Some((a.min(b), a.max(b)))
            }
            None => part.parse::<i64>().ok().map(|v| (v, v)),
        }
    };
    let cells = text
        .split_whitespace()
        .map(|item| {
            let bad = || anyhow!("{item:?} is not x,y, a row run x0-x1,y, a column run x,y0-y1 or a block x0-x1,y0-y1");
            let (x, y) = item.split_once(',').ok_or_else(bad)?;
            let ((x0, x1), (y0, y1)) = (span(x).ok_or_else(bad)?, span(y).ok_or_else(bad)?);
            if (x1 - x0).max(y1 - y0) > klad_core::doc::MAX_SIZE as i64 {
                bail!("{item:?} runs further than any canvas");
            }
            Ok((y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| [x, y])))
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if cells.is_empty() {
        bail!("--cells is empty: give pixels like '3,4 4,4' or runs like '3-9,4'");
    }
    Ok(cells)
}

fn parse_box(text: &str) -> Result<[i64; 4]> {
    let parts: Vec<i64> = text
        .split(',')
        .map(|part| part.trim().parse::<i64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("{text:?} is not four whole numbers like 2,3,10,8"))?;
    parts
        .try_into()
        .map_err(|_| anyhow!("{text:?} is not four whole numbers like 2,3,10,8"))
}

fn tile_size(text: &str) -> Result<Option<[u32; 2]>> {
    let text = text.trim();
    if ["off", "none", "0"].contains(&text) {
        return Ok(None);
    }
    let sides: Vec<u32> = text
        .split(['x', 'X', ','])
        .map(|part| part.trim().parse::<u32>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("a tile size is a number of pixels, 16 or 16x24, or off: not {text:?}"))?;
    match sides.as_slice() {
        [side] => Ok(Some([*side, *side])),
        [width, height] => Ok(Some([*width, *height])),
        _ => Err(anyhow!(
            "a tile size is a number of pixels, 16 or 16x24, or off: not {text:?}"
        )),
    }
}

fn tile_of(canvas: &klad_core::doc::Canvas, at: [i64; 2]) -> Result<[u32; 4]> {
    match (u32::try_from(at[0]), u32::try_from(at[1])) {
        (Ok(column), Ok(row)) => canvas.tile_at(column, row),
        _ => Err(anyhow!(
            "a tile is its column and row, counted from 0,0 at the top left"
        )),
    }
}

fn parse_cell(text: &str) -> Result<[i64; 2]> {
    let parts: Vec<i64> = text
        .split(',')
        .map(|part| part.trim().parse::<i64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("{text:?} is not x,y in whole pixels"))?;
    parts
        .try_into()
        .map_err(|_| anyhow!("{text:?} is not x,y in whole pixels"))
}

fn parse_origin(text: &str) -> Result<Option<[f32; 2]>> {
    match text {
        "centre" | "center" => Ok(None),
        _ => Ok(Some(parse_pair(text)?)),
    }
}

fn parse_clip_fps(text: &str) -> Result<Option<u32>> {
    match text {
        "doc" => Ok(None),
        _ => text
            .parse::<u32>()
            .ok()
            .filter(|f| (1..=240).contains(f))
            .map(Some)
            .ok_or_else(|| anyhow!("--fps takes 1 to 240, or doc for the document's fps")),
    }
}

fn assist_edit(
    perspective: &[String],
    ruler: &[String],
    ellipse: &[String],
    remove: Vec<usize>,
    clear: bool,
    on: Option<bool>,
) -> Result<klad_core::guides::AssistEdit> {
    use klad_core::assist::Assist;
    let pairs = |v: Vec<f32>| v.chunks(2).map(|c| [c[0], c[1]]).collect::<Vec<_>>();
    let mut add = perspective
        .iter()
        .map(|t| {
            let v = parse_numbers(t)?;
            match v.len() {
                2 | 4 | 6 => Ok(Assist::Perspective { points: pairs(v) }),
                _ => Err(anyhow!(
                    "--perspective takes one, two or three vanishing points: x,y[,x,y[,x,y]]"
                )),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    ruler.iter().try_for_each(|t| match parse_numbers(t)?[..] {
        [x0, y0, x1, y1] if (x0, y0) != (x1, y1) => {
            add.push(Assist::Ruler {
                from: [x0, y0],
                to: [x1, y1],
            });
            Ok(())
        }
        _ => Err(anyhow!("--ruler takes two different points: x0,y0,x1,y1")),
    })?;
    ellipse.iter().try_for_each(|t| {
        let v = parse_numbers(t)?;
        match v[..] {
            [cx, cy, rx, ry] | [cx, cy, rx, ry, _] if rx > 0.0 && ry > 0.0 => {
                add.push(Assist::Ellipse {
                    center: [cx, cy],
                    radii: [rx, ry],
                    turn: v.get(4).copied().unwrap_or(0.0),
                });
                Ok(())
            }
            _ => Err(anyhow!("--ellipse takes cx,cy,rx,ry[,turn] with radii above 0")),
        }
    })?;
    let on = match (on, add.is_empty()) {
        (None, false) => Some(true),
        (on, _) => on,
    };
    Ok(klad_core::guides::AssistEdit {
        add,
        set: None,
        remove,
        clear,
        on,
    })
}

fn library_brush(bundle: &Path, brush: &str) -> Result<()> {
    if klad_core::brushes::library(brush).is_some() {
        return Ok(());
    }
    let opened = Bundle::open(bundle)?;
    if opened.brush(brush)?.is_some() {
        return Ok(());
    }
    if let Ok(lib) = klad_render::library::Library::home()
        && lib.get(brush).is_some()
    {
        lib.take(&opened, brush)?;
    }
    Ok(())
}

fn followed(bundle: &Path, points: Vec<[f32; 3]>) -> Result<Vec<[f32; 3]>> {
    let assists = Bundle::open(bundle)?.doc.guides.assists;
    if assists.is_empty() {
        bail!("the drawing has no drawing guides to follow: klad guides --perspective, --ruler or --ellipse adds one");
    }
    let dense: Vec<[f32; 3]> = points
        .windows(2)
        .flat_map(|w| {
            let (a, b) = (w[0], w[1]);
            let steps = ((b[0] - a[0]).hypot(b[1] - a[1]) / 4.0).ceil().max(1.0) as usize;
            (0..steps).map(move |k| {
                let t = k as f32 / steps as f32;
                [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ]
            })
        })
        .chain(points.last().copied())
        .collect();
    let xy: Vec<[f32; 2]> = dense.iter().map(|p| [p[0], p[1]]).collect();
    Ok(klad_core::assist::follow(&assists, &xy)
        .into_iter()
        .zip(dense)
        .map(|(q, p)| [q[0], q[1], p[2]])
        .collect())
}

pub(crate) fn note_memory(doc: &klad_core::doc::Document) {
    let (w, h) = (doc.canvas.width, doc.canvas.height);
    let layers = doc
        .all_layers()
        .iter()
        .filter(|l| l.kind() == klad_core::doc::Kind::Paint)
        .count()
        .max(1) as u64;
    let need = w as u64 * h as u64 * 8 * (layers + 1);
    if let Some(have) = klad_core::memory::total().filter(|have| need > have / 2) {
        eprintln!(
            "note: rendering this {w}x{h} drawing can take up to {} of memory ({layers} paint layers at once), and this machine has {}: it may be slow or run out",
            klad_core::memory::gb(need),
            klad_core::memory::gb(have)
        );
    }
}

fn parse_points(text: &str) -> Result<Vec<[f32; 3]>> {
    text.split_whitespace()
        .map(|triple| {
            let v = parse_numbers(triple)?;
            match v[..] {
                [x, y] => Ok([x, y, 1.0]),
                [x, y, p] => Ok([x, y, p]),
                _ => Err(anyhow!("{triple:?} is not x,y or x,y,pressure")),
            }
        })
        .collect()
}

const CHANGED_EXIT: i32 = 75;

fn wand_polygon(path: &Path, layer: &str, frame: u32, x: f32, y: f32, tolerance: f32) -> Result<Vec<[f32; 2]>> {
    let bundle = Bundle::open(path)?;
    let owner = bundle.doc.find_layer(layer)?;
    let cel = owner
        .content_at(frame)
        .ok_or_else(|| anyhow!("layer {layer} has no drawing at frame {frame}"))?
        .id
        .clone();
    let marks = bundle.read_marks(&owner.id, &cel)?;
    let brushes = klad_brush::BrushSet::for_bundle(&bundle)?;
    let mut raster = klad_brush::Raster::new(bundle.doc.canvas.width, bundle.doc.canvas.height);
    klad_brush::replay_onto(&mut raster, &marks, &brushes)?;
    klad_render::wand::region(&raster, x, y, tolerance, owner.pixel()).ok_or_else(|| {
        anyhow!(
            "nothing is painted at {x},{y} on {layer}: the wand takes an area of one colour, so give a point on paint"
        )
    })
}

fn figure_path(kind: &str, text: &str) -> Result<String> {
    let [a, b, c, d]: [f32; 4] = parse_numbers(text)?
        .try_into()
        .map_err(|_| anyhow!("--{kind} takes four numbers"))?;
    Ok(match kind {
        "line" => format!("M{a} {b} L{c} {d}"),
        "rect" => format!("M{a} {b} H{} V{} H{a} Z", a + c, b + d),
        _ => {
            let (rx, ry, cx, cy) = (c / 2.0, d / 2.0, a + c / 2.0, b + d / 2.0);
            let (kx, ky) = (rx * 0.552_284_8, ry * 0.552_284_8);
            format!(
                "M{cx} {} C{} {} {} {} {} {cy} C{} {} {} {} {cx} {} C{} {} {} {} {} {cy} C{} {} {} {} {cx} {}",
                cy - ry,
                cx + kx,
                cy - ry,
                cx + rx,
                cy - ky,
                cx + rx,
                cx + rx,
                cy + ky,
                cx + kx,
                cy + ry,
                cy + ry,
                cx - kx,
                cy + ry,
                cx - rx,
                cy + ky,
                cx - rx,
                cx - rx,
                cy - ky,
                cx - kx,
                cy - ry,
                cy - ry
            )
        }
    })
}

#[global_allocator]
static GUARD: oom::Guard = oom::Guard;

fn main() {
    oom::arm();
    let traced = std::env::var_os("KLAD_BACKTRACE").is_some_and(|v| v != "0");
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    match traced {
        true => unsafe { std::env::set_var("RUST_BACKTRACE", "1") },
        false => std::panic::set_hook(Box::new(|info| {
            #[cfg(feature = "editor")]
            klad_app::report::log(&format!(
                "klad {}: {}",
                std::env::args().nth(1).unwrap_or_default(),
                klad_app::report::panic_text(info)
            ));
            eprintln!("error: {}", bug(info))
        })),
    }
    let done = run();
    klad_render::assets::left_out()
        .iter()
        .for_each(|why| eprintln!("note: {why}"));
    if let Err(e) = done {
        match traced {
            true => eprintln!("error: {e:?}"),
            false => eprintln!("error: {e:#}"),
        }
        std::process::exit(match () {
            () if e.downcast_ref::<klad_core::bundle::Changed>().is_some() => CHANGED_EXIT,
            () if e.downcast_ref::<klad_trial::Ended>().is_some() => klad_trial::EXIT,
            () => 1,
        });
    }
}

fn bug(info: &std::panic::PanicHookInfo) -> String {
    let what = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_default();
    let place = info
        .location()
        .map(|l| format!(" at {}:{}", l.file(), l.line()))
        .unwrap_or_default();
    format!(
        "klad hit a bug: {}{place}. KLAD_BACKTRACE=1 shows the details; please report it to {} or at {}",
        what.replace('\n', " "),
        klad_core::contact::SUPPORT,
        klad_core::contact::ISSUES
    )
}

fn pixel_size(text: &str) -> Result<(u32, u32)> {
    let side = |part: &str| part.trim().parse::<u32>().ok().filter(|n| *n > 0);
    let sides: Vec<Option<u32>> = text.split(['x', 'X']).map(side).collect();
    match sides.as_slice() {
        [Some(w)] => Ok((*w, *w)),
        [Some(w), Some(h)] => Ok((*w, *h)),
        _ => bail!("--pixel takes a size in pixels like 64x64 or 32, not {text:?}"),
    }
}

fn run() -> Result<()> {
    let mut cli = Cli::command();
    let matches = cli.get_matches_mut();
    roots::args(&cli, &matches)?;
    let command = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit()).command;
    trial::begin(&command)?;
    obey(command)?;
    trial::landed();
    Ok(())
}

fn obey(command: Command) -> Result<()> {
    match command {
        Command::Import {
            files,
            clipboard,
            painting,
            into,
            cell,
            grid,
            padding,
            margin,
            size,
            colors,
            out,
        } => {
            let ask = pixelise::Ask { size, colors };
            let cut = sheetin::parse_cut(cell.as_deref(), grid.as_deref(), padding, margin)?;
            let frames = cut.is_some()
                || files.len() > 1
                || files
                    .iter()
                    .any(|f| f.is_dir() && !f.join("doc.json").is_file() && f.extension().is_none_or(|e| e != "klad"));
            if frames || (into.is_some() && files.first().is_some_and(|f| pixelise::is_picture(f))) {
                if size.is_some() || colors.is_some() || painting {
                    return Err(anyhow!(
                        "--size, --colors and --painting are for one picture; frames come in at their own size"
                    ));
                }
                let notes = match into {
                    Some(bundle) => {
                        let notes = sheetin::into(&files, cut.as_ref(), &bundle)?;
                        println!("{}", bundle.display());
                        notes
                    }
                    None => {
                        let (made, notes) = sheetin::new_drawing(&files, cut.as_ref(), out)?;
                        println!("{}", made.display());
                        notes
                    }
                };
                notes.iter().for_each(|n| eprintln!("note: {n}"));
                return Ok(());
            }
            let file = match (files.into_iter().next(), clipboard) {
                (_, true) => {
                    println!("{}", pixelise::from_clipboard(&ask, out, painting)?.display());
                    return Ok(());
                }
                (Some(file), false) => file,
                (None, false) => return Err(anyhow!("give a file to import, or --clipboard")),
            };
            if svgin::is_svg(&file) {
                let quiet = Output {
                    json: false,
                    render: false,
                    scale: None,
                    frame: 0,
                    overlay: None,
                };
                match into {
                    Some(bundle) => svgin::into(&file, &bundle, &quiet)?,
                    None => println!("{}", svgin::import(&file, out)?.display()),
                }
                return Ok(());
            }
            if psdfile::is_file(&file) {
                if into.is_some() || size.is_some() || colors.is_some() {
                    return Err(anyhow!(
                        "a PSD comes in as a drawing of its own, with its layers: leave out --into, --size and --colors"
                    ));
                }
                println!("{}", psdfile::import(&file, out)?.display());
                return Ok(());
            }
            if into.is_some() {
                return Err(anyhow!(
                    "--into takes an SVG or frames; a picture goes on a layer with klad add <bundle> layer image src=<file>"
                ));
            }
            let made = match (aseprite::is_file(&file), pixelise::is_picture(&file)) {
                (true, _) if size.is_some() || colors.is_some() => {
                    return Err(anyhow!(
                        "--size and --colors are for pictures: an Aseprite file comes in as it is"
                    ));
                }
                (true, _) => aseprite::import(&file, out)?,
                (_, true) => pixelise::import(&file, &ask, out, painting)?,
                _ => {
                    return Err(anyhow!(
                        "klad import opens PSDs, SVGs, Aseprite files (.aseprite, .ase) and pictures (.png, .jpg): {} is something else. A picture to trace or paint over goes on a layer with klad add <bundle> layer image src=<file>",
                        file.display()
                    ));
                }
            };
            println!("{}", made.display());
        }
        Command::Pixelize {
            bundle,
            image,
            to,
            at,
            frame,
            layer,
            size,
            colors,
            out,
            flags,
        } => {
            let ask = pixelise::Ask { size, colors };
            match (image, to) {
                (Some(file), Some(to)) => {
                    let at = match at.as_deref().map(|text| {
                        text.split(',')
                            .map(|part| part.trim().parse::<i64>())
                            .collect::<std::result::Result<Vec<_>, _>>()
                    }) {
                        None => [0, 0],
                        Some(Ok(v)) if v.len() == 2 => [v[0], v[1]],
                        _ => {
                            return Err(anyhow!(
                                "--at takes x,y: the canvas pixel of the picture's top left corner"
                            ));
                        }
                    };
                    let doc = Bundle::open(&bundle)?.doc;
                    let (ops, notes) = pixelise::placed(&doc, &file, &to, frame, at, &ask)?;
                    agent::edit(&bundle, &ops, &output(&flags, frame))?;
                    notes.iter().for_each(|note| eprintln!("note: {note}"));
                }
                _ => println!(
                    "{}",
                    pixelise::pixelize(&bundle, layer.as_deref(), &ask, out)?.display()
                ),
            }
        }
        Command::New {
            bundle,
            width,
            height,
            layers,
            background,
            fps,
            frames,
            sketch,
            palette,
            pixel,
            wrap,
            tile,
        } => {
            let size = pixel.as_deref().map(pixel_size).transpose()?;
            let mut made = edit::new(
                &bundle,
                &Blank {
                    width: size.map_or(width, |s| s.0),
                    height: size.map_or(height, |s| s.1),
                    layers,
                    background,
                    fps,
                    frames,
                    sketch,
                    pixel: size.is_some(),
                    palette,
                },
            )?;
            let cut = tile.as_deref().map(tile_size).transpose()?;
            if wrap || cut.is_some() {
                let applied = made.apply(&[Op::Canvas {
                    wrap: wrap.then_some(true),
                    tile: cut,
                    size: None,
                    background: None,
                }]);
                if let Err(error) = applied {
                    let _ = std::fs::remove_dir_all(&bundle);
                    return Err(error);
                }
                made.stamp("cli")?;
            }
            if let Ok(made) = Bundle::open(&bundle) {
                let (w, h) = (made.doc.canvas.width, made.doc.canvas.height);
                if let Some(words) = klad_core::memory::fit(w, h).words(w, h) {
                    eprintln!("note: {words}");
                }
            }
            println!("{}", bundle.display());
        }
        Command::Canvas {
            bundle,
            wrap,
            tile,
            size,
            anchor,
            crop,
            trim,
            resize,
            turn,
            flip,
            paper,
            flags,
        } if size.is_some()
            || crop.is_some()
            || trim
            || resize.is_some()
            || turn.is_some()
            || flip.is_some()
            || paper.is_some() =>
        {
            let opened = Bundle::open(&bundle)?;
            use klad_render::reshape::Reshape;
            let numbers = |text: &str, n: usize, what: &str| -> Result<Vec<f32>> {
                let v = parse_numbers(text)?;
                match v.len() == n {
                    true => Ok(v),
                    false => Err(anyhow!("{what} takes {n} numbers")),
                }
            };
            let shape = match (size, crop, trim, resize, turn, flip) {
                (Some(s), ..) => {
                    let v = numbers(&s, 2, "--size")?;
                    Some(Reshape::Size {
                        width: v[0] as u32,
                        height: v[1] as u32,
                        anchor: klad_render::reshape::anchor(&anchor)?,
                    })
                }
                (_, Some(c), ..) => {
                    let v = numbers(&c, 4, "--crop")?;
                    Some(Reshape::Crop {
                        x: v[0],
                        y: v[1],
                        width: v[2] as u32,
                        height: v[3] as u32,
                    })
                }
                (_, _, true, ..) => {
                    let Some([x0, y0, x1, y1]) = klad_render::reshape::drawn(&opened)? else {
                        return Err(anyhow!("nothing is drawn yet: there is nothing to trim to"));
                    };
                    let pixel = opened.doc.pixel_art();
                    let (lo_x, lo_y) = if pixel {
                        (x0.round(), y0.round())
                    } else {
                        (x0.floor(), y0.floor())
                    };
                    let (hi_x, hi_y) = if pixel {
                        (x1.round(), y1.round())
                    } else {
                        (x1.ceil(), y1.ceil())
                    };
                    Some(Reshape::Crop {
                        x: lo_x,
                        y: lo_y,
                        width: (hi_x - lo_x) as u32,
                        height: (hi_y - lo_y) as u32,
                    })
                }
                (.., Some(k), _, _) => Some(Reshape::Scale { sx: k, sy: k }),
                (.., Some(t), _) => Some(Reshape::Turn(t.parse::<i32>()?)),
                (.., Some(f)) => Some(Reshape::Flip { level: f == "h" }),
                _ => None,
            };
            let mut ops = match shape {
                Some(r) => klad_render::reshape::ops(&opened, &r)?,
                None => Vec::new(),
            };
            if paper.is_some() || wrap.is_some() || tile.is_some() {
                ops.push(Op::Canvas {
                    wrap: wrap.map(|w| w == "on"),
                    tile: tile.as_deref().map(tile_size).transpose()?,
                    size: None,
                    background: paper.map(|p| (p != "none").then_some(p)),
                });
            }
            agent::edit(&bundle, &ops, &output(&flags, 0))?;
        }
        Command::Grid {
            bundle,
            every,
            sub,
            offset,
            iso,
            colour,
            opacity,
            show,
            snap,
            off,
            flags,
        } => {
            let pair = |text: Option<String>| -> Result<Option<[f32; 2]>> {
                text.map(|t| {
                    let v = parse_numbers(&t)?;
                    match v.as_slice() {
                        [a] => Ok([*a, *a]),
                        [a, b] => Ok([*a, *b]),
                        _ => Err(anyhow!("give one number or two: 16 or 16,8")),
                    }
                })
                .transpose()
            };
            let on = |v: Option<String>| v.map(|v| v == "on");
            let edit = klad_core::guides::GridEdit {
                off,
                every: pair(every)?,
                sub,
                offset: pair(offset)?,
                iso: on(iso),
                colour,
                opacity,
                show: on(show),
                snap: on(snap),
            };
            match edit == klad_core::guides::GridEdit::default() {
                true => {
                    let doc = Bundle::open(&bundle)?.doc;
                    let g = &doc.guides;
                    match &g.grid {
                        None => println!("no grid; snapping {}", if g.snap { "on" } else { "off" }),
                        Some(grid) => println!(
                            "grid every {}x{} px, a stronger line every {}, from {},{}, {}, {} at {}; {}, snapping {}",
                            grid.every[0],
                            grid.every[1],
                            grid.sub,
                            grid.offset[0],
                            grid.offset[1],
                            if grid.iso { "isometric" } else { "square" },
                            grid.colour,
                            grid.opacity,
                            if g.show_grid { "shown" } else { "hidden" },
                            if g.snap { "on" } else { "off" }
                        ),
                    }
                }
                false => agent::edit(&bundle, &[Op::Grid(edit)], &output(&flags, 0))?,
            }
        }
        Command::Guides {
            bundle,
            x,
            y,
            rm_x,
            rm_y,
            clear,
            hidden,
            locked,
            perspective,
            ruler,
            ellipse,
            rm_guide,
            clear_drawing_guides,
            follow,
            flags,
        } => {
            let on = |v: Option<String>| v.map(|v| v == "on");
            let assists = assist_edit(
                &perspective,
                &ruler,
                &ellipse,
                rm_guide,
                clear_drawing_guides,
                on(follow),
            )?;
            let edit = klad_core::guides::GuideEdit {
                add_x: x,
                add_y: y,
                rm_x,
                rm_y,
                clear,
                hidden: on(hidden),
                locked: on(locked),
                snap: None,
            };
            let ops: Vec<Op> = [
                (edit != klad_core::guides::GuideEdit::default()).then_some(Op::Guides(edit)),
                (assists != klad_core::guides::AssistEdit::default()).then_some(Op::Assists(assists)),
            ]
            .into_iter()
            .flatten()
            .collect();
            match ops.is_empty() {
                true => {
                    let doc = Bundle::open(&bundle)?.doc;
                    let g = &doc.guides;
                    let list = |v: &[f32]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
                    println!("upright at x: {}", list(&g.x));
                    println!("level at y: {}", list(&g.y));
                    println!(
                        "{}{}; snapping {}",
                        if g.hidden { "hidden" } else { "shown" },
                        if g.locked { ", locked" } else { "" },
                        if g.snap { "on" } else { "off" }
                    );
                    g.assists.iter().enumerate().for_each(|(i, a)| {
                        let at = a
                            .handles()
                            .iter()
                            .map(|p| format!("{},{}", p[0], p[1]))
                            .collect::<Vec<_>>()
                            .join(" ");
                        println!("drawing guide {i}: {} at {at}", a.word());
                    });
                    if !g.assists.is_empty() {
                        println!("the brush {}", if g.follow { "follows them" } else { "paints freely" });
                    }
                }
                false => agent::edit(&bundle, &ops, &output(&flags, 0))?,
            }
        }
        Command::Canvas {
            bundle,
            wrap,
            tile,
            flags,
            ..
        } => match (wrap, tile) {
            (None, None) => {
                let canvas = Bundle::open(&bundle)?.doc.canvas;
                match flags.json {
                    true => println!("{}", serde_json::to_string(&canvas)?),
                    false => println!(
                        "{}x{}  background {}  {}{}",
                        canvas.width,
                        canvas.height,
                        canvas.background.as_deref().unwrap_or("none"),
                        match canvas.wrap {
                            true => "wraps at its edges",
                            false => "stops at its edges",
                        },
                        match (canvas.tile, canvas.tiles()) {
                            (Some([w, h]), Some((columns, rows))) => {
                                format!("  tiles of {w}x{h}, {columns} across and {rows} down")
                            }
                            _ => String::new(),
                        }
                    ),
                }
            }
            (wrap, tile) => agent::edit(
                &bundle,
                &[Op::Canvas {
                    wrap: wrap.map(|w| w == "on"),
                    tile: tile.as_deref().map(tile_size).transpose()?,
                    size: None,
                    background: None,
                }],
                &output(&flags, 0),
            )?,
        },
        Command::Frames { bundle, from, to, json } => frames::sheet(&bundle, from, to, json)?,
        Command::Frame {
            bundle,
            action,
            at,
            count,
            layers,
            flags,
        } => {
            let spec = FrameSpec {
                insert: action == "insert",
                at,
                count,
                layers: (!layers.is_empty()).then_some(layers),
            };
            agent::edit(&bundle, &[Op::Frames(spec)], &output(&flags, at))?;
        }
        Command::Arcs {
            bundle,
            track,
            clip,
            from,
            to,
            ground,
            travel,
            slack,
            json,
            check,
        } => {
            let opened = Bundle::open(&bundle)?;
            let span = match clip {
                Some(name) => {
                    let c = opened
                        .doc
                        .timeline
                        .clip(&name)
                        .ok_or_else(|| anyhow!("no clip {name}"))?;
                    (c.from, c.to)
                }
                None => (
                    from.unwrap_or(0),
                    to.unwrap_or(opened.doc.timeline.frames.saturating_sub(1)),
                ),
            };
            let tracks = track
                .iter()
                .map(|t| arcs::Track::parse(t))
                .collect::<Result<Vec<_>>>()?;
            let checks = arcs::Checks {
                ground,
                travel,
                slack,
                json,
                check,
            };
            arcs::report(&opened, &tracks, span, &checks)?;
        }
        Command::Part {
            bundle,
            ids,
            name,
            flags,
        } => {
            agent::edit(&bundle, &[Op::Part { ids, name }], &output(&flags, 0))?;
        }
        Command::Duplicate { bundle, layer, flags } => {
            let layer = layer_id(&bundle, &layer)?;
            agent::edit(&bundle, &[Op::Duplicate { layer }], &output(&flags, 0))?;
        }
        Command::Cel {
            bundle,
            action,
            target,
            frame,
            hold,
            insert,
            flags,
        } => {
            let action = match action.as_str() {
                "new" => CelAction::New { layer: target },
                "dup" => CelAction::Dup { cel: target },
                "link" => CelAction::Link { cel: target },
                "move" => CelAction::Move { cel: target },
                _ => CelAction::Unlink { cel: target },
            };
            let spec = CelSpec {
                action,
                id: None,
                frame,
                hold,
                insert,
            };
            agent::edit(&bundle, &[Op::Cel(spec)], &output(&flags, frame.unwrap_or(0)))?;
        }
        Command::Copy {
            bundle,
            ids,
            to,
            frame,
            layer,
            offset,
            rotate,
            scale,
            sx,
            sy,
            pivot,
            flip,
            cut,
            flags,
        } => {
            if ids.is_empty() {
                return Err(anyhow!("give the strokes and fills to copy (<cel>:s<id>)"));
            }
            let target = match (to, frame) {
                (Some(cel), None) => CopyTarget::Cel(cel),
                (None, Some(frame)) => CopyTarget::Frame { frame, layer },
                _ => return Err(anyhow!("say where the copies go: --to <cel> or --frame <n>")),
            };
            let cut = cut
                .map(|text| text.split_whitespace().map(parse_pair).collect::<Result<Vec<_>>>())
                .transpose()?;
            let shown = match &target {
                CopyTarget::Frame { frame, .. } => *frame,
                CopyTarget::Cel(_) => 0,
            };
            let spec = CopySpec {
                ids,
                held: Vec::new(),
                to: target,
                transform: mark_transform(offset, rotate, (scale, sx, sy), pivot, flip.as_deref())?,
                cut,
            };
            agent::edit(&bundle, &[Op::Copy(spec)], &output(&flags.edit(), shown))?;
        }
        Command::Inbetween {
            bundle,
            layers,
            from,
            to,
            count,
            spacing,
            matching,
            pair,
            redo,
            force,
            looping,
            keep_drawn,
            unpaired,
            at,
            only,
            keep_cels,
            force_cels,
            flags,
        } => {
            let pairs = pair.iter().map(|p| parse_mark_pair(p)).collect::<Result<Vec<_>>>()?;
            let unpaired = match (unpaired.as_str(), at) {
                ("pop", Some(at)) => Unpaired::parse(&format!("pop {at}"))?,
                (_, Some(_)) => return Err(anyhow!("--at goes with --unpaired pop")),
                (mode, None) => Unpaired::parse(mode)?,
            };
            let spec = InbetweenSpec {
                layers,
                from,
                to,
                count,
                spacing: Spacing::parse(&spacing)?,
                matching: Match::parse(&matching)?,
                pairs,
                redo,
                force,
                looping,
                keep_drawn,
                unpaired,
                only,
                keep_cels,
                force_cels,
                resolved: None,
            };
            if !redo && (spec.layers.is_empty() || from.is_none() || (to.is_none() && !looping)) {
                return Err(anyhow!(
                    "give --layers, --from and --to (the two keys; with --loop --to may be left out), or --redo"
                ));
            }
            agent::edit(&bundle, &[Op::Inbetween(spec)], &output(&flags, from.unwrap_or(0)))?;
        }
        Command::Retime {
            bundle,
            range: (from, to),
            on,
            fit,
            reverse,
            pingpong,
            layers,
            flags,
        } => {
            let action = match (on, fit, reverse, pingpong) {
                (Some(n), None, false, false) => Retime::On(n),
                (None, Some(n), false, false) => Retime::Fit(n),
                (None, None, true, false) => Retime::Reverse,
                (None, None, false, true) => Retime::Pingpong,
                _ => return Err(anyhow!("say how, with one of --on n, --fit n, --reverse or --pingpong")),
            };
            let spec = RetimeSpec {
                from,
                to,
                action,
                layers: (!layers.is_empty()).then_some(layers),
            };
            agent::edit(&bundle, &[Op::Retime(spec)], &output(&flags, from))?;
        }
        Command::Timeline {
            bundle,
            fps,
            frames,
            origin,
            flags,
        } => {
            let origin = origin.as_deref().map(parse_origin).transpose()?;
            if fps.is_none() && frames.is_none() && origin.is_none() {
                frames::show_timeline(&Bundle::open(&bundle)?);
            } else {
                agent::edit(&bundle, &[Op::Timeline { fps, frames, origin }], &output(&flags, 0))?;
            }
        }
        Command::Clip {
            bundle,
            add,
            set,
            rm,
            name,
            from,
            to,
            looping,
            no_loop,
            fps,
            flags,
        } => {
            let fps = fps.as_deref().map(parse_clip_fps).transpose()?;
            let looped = (looping || no_loop).then_some(looping);
            let edit = match (add, set, rm) {
                (Some(add), None, None) => {
                    let (Some(from), Some(to)) = (from, to) else {
                        return Err(anyhow!("--add needs --from and --to"));
                    };
                    Some(ClipEdit::Add(klad_core::doc::Clip {
                        fps: fps.flatten(),
                        ..klad_core::doc::Clip::new(&add, from, to, looping)
                    }))
                }
                (None, Some(set), None) => Some(ClipEdit::Set {
                    name: set,
                    rename: name,
                    from,
                    to,
                    looping: looped,
                    fps,
                }),
                (None, None, Some(rm)) => Some(ClipEdit::Remove { name: rm }),
                _ => None,
            };
            match edit {
                Some(edit) => agent::edit(&bundle, &[Op::Clip(edit)], &output(&flags, 0))?,
                None => frames::list_clips(&Bundle::open(&bundle)?, flags.json)?,
            }
        }
        Command::Ls { bundle, frame, json } => agent::ls(&bundle, frame, json)?,
        Command::Show { bundle, id } => agent::show(&bundle, &id)?,
        Command::Add {
            bundle,
            what,
            rest,
            place,
            flags,
        } => {
            let op = match (what.as_str(), rest.split_first()) {
                ("layer", Some((kind, props))) if kind == "image" => Op::AddLayer {
                    layer: looks::image_layer(&bundle, props)?,
                    place: place.place(),
                },
                ("image", _) => Op::AddNode {
                    node: looks::image_node(&bundle, &rest)?,
                    place: place.place(),
                },
                _ => agent::add_op(&what, &rest, place.place())?,
            };
            agent::edit(&bundle, &[op], &output(&flags, place.frame.unwrap_or(0)))?;
        }
        Command::Set {
            bundle,
            id,
            props,
            frame,
            flags,
        } => {
            let op = Op::Set {
                id,
                props: agent::parse_props(&props)?,
            };
            agent::edit(&bundle, &[op], &output(&flags, frame))?;
        }
        Command::Recolour {
            bundle,
            ids,
            to,
            step,
            from,
            layer,
            frame,
            flags,
        } => {
            let ids = match &from {
                Some(colour) => marks_of_colour(&bundle, colour, layer.as_deref(), frame)?,
                None => ids,
            };
            let ops = match (step, to) {
                (Some(by), _) => step_ops(&bundle, &ids, by)?,
                (None, Some(to)) => recolour_ops(&bundle, &ids, &to)?,
                (None, None) => return Err(anyhow!("recolour needs --to <colour> or --step <steps>")),
            };
            agent::edit(&bundle, &ops, &output(&flags, frame.unwrap_or(0)))?;
        }
        Command::Detach { bundle, ids, flags } => {
            if ids.is_empty() {
                return Err(anyhow!(
                    "give the strokes to detach, or marks to detach what is attached to them"
                ));
            }
            agent::edit(&bundle, &[Op::Detach { ids }], &output(&flags, 0))?;
        }
        Command::Merge {
            bundle,
            layers,
            down,
            visible,
            flags,
        } => {
            let opened = Bundle::open(&bundle)?;
            let keys = match (down, visible) {
                (Some(layer), _) => vec![klad_core::merge::below(&opened, &layer)?, layer],
                (None, true) => flatten::visible(&opened),
                (None, false) => layers,
            };
            match klad_core::merge::merge(&opened, &keys) {
                Ok(mut merged) => {
                    let brushes = klad_brush::BrushSet::for_bundle(&opened)?;
                    let kept = klad_render::keep::merged(&opened, &brushes, &mut merged.ops)?;
                    agent::edit(&bundle, &merged.ops, &output(&flags, 0))?;
                    eprintln!("merged {} layers into {}", merged.count, merged.into);
                    if kept > 0 {
                        eprintln!(
                            "note: {kept} alpha-locked marks keep to the paint of their own layer (cut along its edge), so the picture stays as it was"
                        );
                    }
                    if !merged.baked.is_empty() {
                        eprintln!(
                            "note: the opacity of {} went onto each of its strokes",
                            merged.baked.join(", ")
                        );
                    }
                }
                Err(e) if visible => {
                    let brushes = klad_brush::BrushSet::for_bundle(&opened)?;
                    let ops = flatten::picture(&opened, &brushes, &keys)?;
                    agent::edit(&bundle, &ops, &output(&flags, 0))?;
                    eprintln!("note: merged as one picture on a vector layer named merged, as {e:#}");
                }
                Err(e) => return Err(e),
            }
        }
        Command::Ungroup { bundle, group, flags } => {
            let opened = Bundle::open(&bundle)?;
            let (ops, lost) = klad_core::merge::ungroup(&opened.doc, &group)?;
            agent::edit(&bundle, &ops, &output(&flags, 0))?;
            if !lost.is_empty() {
                eprintln!("note: the group's {} went with it", lost.join(" and "));
            }
        }
        Command::Style {
            bundle,
            from,
            ids,
            flags,
        } => agent::edit(&bundle, &[Op::Style { from, ids }], &output(&flags, 0))?,
        Command::Combine {
            bundle,
            ids,
            unite,
            subtract,
            intersect,
            exclude,
            flags,
        } => {
            let how = match (unite, subtract, intersect, exclude) {
                (true, ..) => klad_render::combine::Combine::Unite,
                (_, true, ..) => klad_render::combine::Combine::Subtract,
                (_, _, true, _) => klad_render::combine::Combine::Intersect,
                (.., true) => klad_render::combine::Combine::Exclude,
                _ => return Err(anyhow!("give one of --unite, --subtract, --intersect or --exclude")),
            };
            let doc = Bundle::open(&bundle)?.doc;
            let ops = klad_render::combine::combine(&doc, &ids, how)?;
            agent::edit(&bundle, &ops, &output(&flags, 0))?;
        }
        Command::Order {
            bundle,
            ids,
            front,
            back,
            up,
            down,
            flags,
        } => {
            if ids.is_empty() {
                return Err(anyhow!("give the shapes, strokes or fills to put in front or behind"));
            }
            let to = match (front, back, up, down) {
                (true, false, false, false) => klad_core::markedit::Order::Front,
                (false, true, false, false) => klad_core::markedit::Order::Back,
                (false, false, true, false) => klad_core::markedit::Order::Forward,
                (false, false, false, true) => klad_core::markedit::Order::Backward,
                _ => return Err(anyhow!("give one of --front, --back, --up or --down")),
            };
            agent::edit(&bundle, &[Op::Order { ids, to }], &output(&flags, 0))?;
        }
        Command::Align {
            bundle,
            ids,
            x,
            y,
            spread,
            gap,
            to,
            flags,
        } => {
            use klad_render::align::{Across, Axis, Down, Plan, To};
            let plan = Plan {
                x: x.as_deref().map(|x| match x {
                    "left" => Across::Left,
                    "right" => Across::Right,
                    _ => Across::Centre,
                }),
                y: y.as_deref().map(|y| match y {
                    "top" => Down::Top,
                    "bottom" => Down::Bottom,
                    _ => Down::Middle,
                }),
                spread: spread
                    .as_deref()
                    .map(|axis| if axis == "x" { Axis::X } else { Axis::Y }),
                gap,
                to: match to.as_deref() {
                    None => To::Selection,
                    Some("canvas") => To::Canvas,
                    Some(id) => To::Shape(id.to_string()),
                },
            };
            let ops = klad_render::align::ops(&Bundle::open(&bundle)?.doc, &ids, &plan)?;
            match ops.is_empty() {
                true => println!("already there: nothing moved"),
                false => agent::edit(&bundle, &ops, &output(&flags, 0))?,
            }
        }
        Command::Rm { bundle, ids, flags } => {
            if ids.is_empty() {
                return Err(anyhow!("give the ids to remove"));
            }
            agent::edit(&bundle, &[Op::Remove { ids }], &output(&flags, 0))?;
        }
        Command::Mv {
            bundle,
            id,
            place,
            flags,
        } => {
            let op = Op::Move {
                id,
                place: place.place(),
            };
            agent::edit(&bundle, &[op], &output(&flags, place.frame.unwrap_or(0)))?;
        }
        Command::Apply {
            bundle,
            file,
            steps,
            delay,
            from,
            frame,
            flags,
        } => {
            let steps = (steps || delay.is_some() || from.is_some()).then(|| agent::Steps {
                delay_ms: delay.unwrap_or(0),
                from: from.unwrap_or(1),
            });
            agent::apply(&bundle, file, steps, &output(&flags, frame))?
        }
        Command::Path {
            bundle,
            node,
            move_to,
            nudge,
            handle,
            insert,
            add,
            rm,
            corner,
            smooth,
            simplify,
            convert,
            flags,
        } => {
            if convert {
                let doc = Bundle::open(&bundle)?.doc;
                if let Some(ops) = klad_render::combine::text_to_path(&doc, &node)? {
                    agent::edit(&bundle, &ops, &output(&flags, 0))?;
                    return Ok(());
                }
            }
            let edits = paths::Edits {
                move_to,
                nudge,
                handle,
                insert,
                add,
                rm,
                corner,
                smooth,
                simplify,
                convert,
            };
            paths::run(&bundle, &node, &edits, flags.json, &output(&flags, 0))?;
        }
        Command::Transform {
            bundle,
            ids,
            layer,
            only,
            offset,
            rotate,
            scale,
            sx,
            sy,
            pivot,
            flip,
            frame,
            flags,
        } => {
            let transform = mark_transform(offset, rotate, (scale, sx, sy), pivot, flip.as_deref())?
                .ok_or_else(|| anyhow!("say how: --move, --rotate, --scale, --sx, --sy or --flip"))?;
            let op = match (layer, ids.is_empty()) {
                (Some(_), false) => return Err(anyhow!("give ids or --layer, not both")),
                (Some(layer), true) => Op::Shift(ShiftSpec {
                    layer: layer_id(&bundle, &layer)?,
                    transform,
                    only,
                    resolved: None,
                }),
                (None, true) => {
                    return Err(anyhow!(
                        "give the strokes and fills to transform (<cel>:s<id>), or --layer for a whole layer"
                    ));
                }
                (None, false) => Op::Transform { ids, transform },
            };
            agent::edit(&bundle, &[op], &output(&flags.edit(), frame))?;
        }
        Command::Lasso {
            bundle,
            layer,
            polygon,
            ellipse,
            at,
            tolerance,
            area,
            cut,
            offset,
            rotate,
            scale,
            sx,
            sy,
            pivot,
            flip,
            rm,
            frame,
            flags,
        } => {
            let cut = cut || at.is_some();
            let polygon = match (area, polygon, ellipse, at) {
                (Some([x, y, w, h]), ..) => {
                    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
                    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                }
                (None, Some(text), ..) => text.split_whitespace().map(parse_pair).collect::<Result<Vec<_>>>()?,
                (None, None, Some(e), _) => {
                    let [x, y, w, h]: [f32; 4] = parse_numbers(&e)?
                        .try_into()
                        .map_err(|_| anyhow!("--ellipse takes x,y,w,h"))?;
                    klad_core::region::ellipse(x, y, w, h, 64)
                }
                (None, None, None, Some([x, y])) => wand_polygon(&bundle, &layer, frame, x, y, tolerance)?,
                (None, None, None, None) => Vec::new(),
            };
            if polygon.len() < 3 {
                return Err(anyhow!("--polygon needs at least 3 x,y points"));
            }
            let transform = mark_transform(offset, rotate, (scale, sx, sy), pivot, flip.as_deref())?;
            let action = match (rm, transform) {
                (true, Some(_)) => return Err(anyhow!("--rm deletes; leave out the move, turn, scale and flip")),
                (true, None) => LassoAction::Remove,
                (false, Some(t)) => LassoAction::Transform(t),
                (false, None) => return marks::lassoed(&bundle, &layer, frame, &polygon, flags.json),
            };
            let layer = Bundle::open(&bundle)?.doc.find_layer(&layer)?.id.clone();
            let op = Op::Lasso(LassoSpec {
                layer,
                frame,
                polygon,
                cut,
                action,
            });
            agent::edit(&bundle, &[op], &output(&flags.edit(), frame))?;
        }
        Command::Render {
            bundle,
            out,
            frame,
            scale,
            region,
            focus,
            overlay,
            repeat,
            onion,
            sheet,
            track,
            map,
            lit,
            invert,
            ..
        } if map.is_some() || lit => {
            if sheet.is_some()
                || overlay.is_some()
                || focus.is_some()
                || onion.is_some()
                || !track.is_empty()
                || repeat > 1
            {
                return Err(anyhow!(
                    "--map and --lit render the whole frame (with --scale, --region and --frame): not with --sheet, --overlay, --focus, --onion, --track or --repeat"
                ));
            }
            maps::render(&bundle, out, frame, (scale, region), (map.as_deref(), invert), lit)?
        }
        Command::Render {
            bundle,
            out,
            frame,
            scale,
            region,
            focus,
            overlay,
            depth,
            no_cache,
            repeat,
            references,
            onion,
            onion_by,
            onion_layers,
            no_tint,
            onion_loop,
            sheet,
            drawings,
            cell,
            columns,
            track,
            ..
        } => {
            let defaults = klad_render::onion::Onion::default();
            let (before, after) = onion.unwrap_or((defaults.before, defaults.after));
            let by = match onion_by.as_deref() {
                None | Some("drawings") => klad_render::onion::By::Drawings,
                Some("frames") => klad_render::onion::By::Frames,
                Some(other) => return Err(anyhow!("--onion-by takes drawings or frames, not {other:?}")),
            };
            let kinds = match (
                &overlay,
                onion.is_some() || onion_layers.is_some() || onion_loop.is_some(),
            ) {
                (Some(k), true) if !k.split(',').any(|k| k.trim() == "onion") => Some(format!("{k},onion")),
                (None, true) => Some("onion".to_string()),
                _ => overlay,
            };
            let kinds = match (kinds, track.is_empty()) {
                (Some(k), false) if !k.split(',').any(|k| k.trim() == "arcs") => Some(format!("{k},arcs")),
                (None, false) => Some("arcs".to_string()),
                (k, _) => k,
            };
            let look = Look {
                kinds,
                focus,
                depth,
                onion: klad_render::onion::Onion {
                    before,
                    after,
                    by,
                    tint: !no_tint,
                    wrap: onion_loop,
                    ..defaults
                },
                onion_layers,
                tracks: track,
                references,
                repeat: repeat.clamp(1, 9),
            };
            match sheet {
                Some(spec) => {
                    if look.focus.is_some() || region.is_some() || scale.is_some() {
                        return Err(anyhow!(
                            "--sheet renders whole frames: use --cell for the size, not --focus, --region or --scale"
                        ));
                    }
                    let args = sheet::Sheet {
                        spec,
                        drawings,
                        cell,
                        columns,
                    };
                    sheet::render(&bundle, &args, &look, out)?
                }
                None => render(&bundle, out, frame, (scale, region), &look, !no_cache)?,
            }
        }
        Command::Stroke {
            bundle,
            layer,
            path,
            points,
            line,
            rect,
            ellipse,
            follow,
            brush,
            color,
            size,
            opacity,
            flow,
            pressure,
            speed,
            seed,
            taper,
            frame,
            part,
            second,
            normal,
            string,
            flags,
        } => {
            let (line, points) = match follow {
                false => (line, points.as_deref().map(parse_points).transpose()?),
                true => {
                    let given = match (&line, &points) {
                        (Some(l), _) => match parse_numbers(l)?[..] {
                            [x0, y0, x1, y1] => vec![[x0, y0, 1.0], [x1, y1, 1.0]],
                            _ => bail!("--line takes x0,y0,x1,y1"),
                        },
                        (None, Some(p)) => parse_points(p)?,
                        (None, None) => bail!("--follow bends --points or --line"),
                    };
                    (None, Some(followed(&bundle, given)?))
                }
            };
            library_brush(&bundle, &brush)?;
            let taper = taper
                .as_deref()
                .map(|t| {
                    parse_numbers(t)?
                        .try_into()
                        .map_err(|_| anyhow!("--taper takes two lengths: in,out"))
                })
                .transpose()?;
            let path = match (line, rect, ellipse) {
                (Some(l), _, _) => Some(figure_path("line", &l)?),
                (_, Some(r), _) => Some(figure_path("rect", &r)?),
                (_, _, Some(e)) => Some(figure_path("ellipse", &e)?),
                _ => path,
            };
            let spec = StrokeSpec {
                layer,
                frame,
                brush,
                color,
                size,
                opacity,
                flow,
                path,
                points,
                pressure: pressure.as_deref().map(parse_numbers).transpose()?.unwrap_or_default(),
                tilt: [0.0, 0.0],
                speed,
                seed,
                taper,
                part,
                second,
                normal,
                string,
            };
            agent::edit(&bundle, &[Op::Stroke(spec)], &output(&flags, frame))?;
        }
        Command::Pixel {
            bundle,
            layer,
            cells,
            grid,
            at,
            text,
            font,
            text_size,
            tile,
            path,
            line,
            rect,
            ellipse,
            filled,
            fill,
            diagonal,
            reference,
            outline,
            inside,
            shade,
            dither,
            second,
            mirror_x,
            mirror_y,
            size,
            color,
            normal,
            erase,
            frame,
            part,
            flags,
        } => {
            let layer = Bundle::open(&bundle)?.doc.find_layer(&layer)?.id.clone();
            let color = match normal {
                Some(text) => Some(maps::palette_colour(&Bundle::open(&bundle)?.doc, &text)?),
                None => color,
            };
            if let Some(source) = grid {
                let text = match source.to_str() {
                    Some("-") => std::io::read_to_string(std::io::stdin()).context("reading the grid from stdin")?,
                    _ => std::fs::read_to_string(&source).with_context(|| format!("reading {}", source.display()))?,
                };
                let (legend, rows) = klad_core::pixel::parse_text(&text)?;
                let at = match tile {
                    Some(tile) => {
                        let [x, y, ..] = tile_of(&Bundle::open(&bundle)?.doc.canvas, tile)?;
                        [x as i64 + at[0], y as i64 + at[1]]
                    }
                    None => at,
                };
                let spec = klad_core::ops::GridSpec {
                    layer,
                    frame,
                    rows,
                    legend,
                    at,
                    part,
                };
                spec.check()?;
                return agent::edit(&bundle, &[Op::PixelGrid(spec)], &output(&flags, frame));
            }
            let spec = PixelSpec {
                layer,
                frame,
                color,
                erase,
                cells: match text {
                    Some(words) => text_cells(&bundle, &words, &font, text_size, at)?,
                    None => cells.as_deref().map(parse_cells).transpose()?.unwrap_or_default(),
                },
                path,
                line,
                rect,
                ellipse,
                filled,
                fill,
                diagonal,
                reference,
                outline,
                inside,
                shade,
                dither,
                second,
                mirror_x,
                mirror_y,
                size,
                part,
                by_hand: false,
            };
            spec.check()?;
            agent::edit(&bundle, &[Op::Pixel(spec)], &output(&flags, frame))?;
        }
        Command::Fill {
            bundle,
            layer,
            at,
            polygon,
            reference,
            tolerance,
            gap,
            expand,
            color,
            opacity,
            frame,
            like,
            frames,
            shape,
            part,
            flags,
        } => {
            if let Some(shape) = shape {
                let spec = FillSpec {
                    at: None,
                    shape: Some(shape),
                    expand,
                    color,
                    opacity,
                    frame,
                    part,
                    ..FillSpec::seeded(&layer_id(&bundle, &layer)?, [0.0, 0.0])
                };
                spec.check()?;
                return agent::edit(&bundle, &[Op::Fill(spec)], &output(&flags, frame));
            }
            if like.is_some() {
                let spec = FillSpec {
                    at: None,
                    like,
                    frames,
                    ..FillSpec::seeded(&layer, [0.0, 0.0])
                };
                spec.check()?;
                return agent::edit(&bundle, &[Op::Fill(spec)], &output(&flags, frame));
            }
            let polygon = polygon
                .as_deref()
                .map(|p| p.split_whitespace().map(parse_pair).collect::<Result<Vec<_>>>())
                .transpose()?;
            let spec = FillSpec {
                at,
                polygon,
                reference,
                tolerance,
                gap,
                expand,
                color,
                opacity,
                frame,
                part,
                ..FillSpec::seeded(&layer, [0.0, 0.0])
            };
            spec.check()?;
            agent::edit(&bundle, &[Op::Fill(spec)], &output(&flags, frame))?;
        }
        Command::Ink {
            bundle,
            layer,
            from,
            path,
            weight,
            light,
            break_deg,
            gap,
            wobble,
            taper,
            brush,
            color,
            seed,
            frame,
            part,
            hand,
            flags,
        } => {
            let spec = InkSpec {
                layer: layer_id(&bundle, &layer)?,
                from,
                path,
                frame,
                weight,
                light: light.unwrap_or([-1.0, -1.0]),
                break_deg,
                gap,
                wobble,
                taper,
                brush,
                color,
                opacity: 1.0,
                seed,
                part,
                hand,
            };
            agent::edit(&bundle, &[Op::Ink(spec)], &output(&flags, frame))?;
        }
        Command::Light {
            bundle,
            from,
            light,
            shade,
            rim,
            depth,
            soft,
            rim_width,
            shade_color,
            rim_color,
            shade_opacity,
            rim_opacity,
            frame,
            lamp,
            flags,
        } => {
            let spec = LightSpec {
                from,
                frame,
                light: light.unwrap_or([-1.0, -1.0]),
                lamp: lamp
                    .as_deref()
                    .map(|l| -> Result<[f32; 3]> {
                        parse_numbers(l)?
                            .try_into()
                            .map_err(|_| anyhow!("--lamp {l:?} is not x,y,height"))
                    })
                    .transpose()?,
                shade: shade.map(|l| layer_id(&bundle, &l)).transpose()?,
                rim: rim.map(|l| layer_id(&bundle, &l)).transpose()?,
                depth,
                soft,
                rim_width,
                shade_color,
                rim_color,
                shade_opacity,
                rim_opacity,
            };
            agent::edit(&bundle, &[Op::Light(spec)], &output(&flags, frame))?;
        }
        Command::Hatch {
            bundle,
            layer,
            within,
            polygon,
            angle,
            along,
            spacing,
            length,
            jitter,
            weight,
            brush,
            color,
            opacity,
            seed,
            frame,
            part,
            hand,
            flags,
        } => {
            let spec = HatchSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                within,
                polygon: polygon_arg(polygon)?,
                angle,
                along,
                spacing,
                length,
                jitter,
                weight,
                brush,
                color,
                opacity,
                seed,
                part,
                hand,
            };
            agent::edit(&bundle, &[Op::Hatch(spec)], &output(&flags, frame))?;
        }
        Command::Paint {
            bundle,
            layer,
            within,
            polygon,
            brush,
            bold,
            color,
            form,
            axis,
            facing,
            light,
            elevation,
            lamp,
            key,
            fill,
            fill_strength,
            bounce,
            bounce_strength,
            core,
            shadow,
            shadow_mix,
            angle,
            weight,
            decisive,
            vary,
            hand,
            opacity,
            seed,
            frame,
            part,
            flags,
        } => {
            let triple = |text: &str, what: &str| -> Result<[f32; 3]> {
                parse_numbers(text)?
                    .try_into()
                    .map_err(|_| anyhow!("{what} {text:?} is not x,y,z"))
            };
            let spec = PaintSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                within,
                polygon: polygon_arg(polygon)?,
                brush,
                bold,
                color,
                form,
                axis,
                facing: triple(&facing, "--facing")?,
                light,
                elevation,
                lamp: lamp.as_deref().map(|l| triple(l, "--lamp")).transpose()?,
                key,
                fill,
                fill_strength,
                bounce,
                bounce_strength,
                core,
                shadow,
                shadow_mix,
                angle,
                weight,
                decisive,
                vary,
                hand,
                opacity,
                seed,
                part,
            };
            agent::edit(&bundle, &[Op::Paint(spec)], &output(&flags, frame))?;
        }
        Command::Prepare { bundle, from, to } => {
            let bundle_ = Bundle::open(&bundle)?;
            let last = bundle_.doc.timeline.frames.saturating_sub(1);
            let (from, to) = (from.unwrap_or(0), to.unwrap_or(last).min(last));
            let brushes = BrushSet::for_bundle(&bundle_)?;
            let start = std::time::Instant::now();
            let done = layers::prepare(&bundle_, &brushes, from, to)?;
            println!(
                "frames {from} to {to}: {} drawings, {} replayed, {} already buffered, {} ms",
                done.replayed + done.updated + done.cached,
                done.replayed + done.updated,
                done.cached,
                start.elapsed().as_millis()
            );
        }
        Command::Scatter {
            bundle,
            layer,
            within,
            polygon,
            avoid,
            mark,
            count,
            spacing,
            size,
            turn,
            weight,
            brush,
            color,
            opacity,
            seed,
            frame,
            part,
            hand,
            flags,
        } => {
            let spec = ScatterSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                within,
                polygon: polygon_arg(polygon)?,
                avoid,
                mark,
                count,
                spacing,
                size,
                turn,
                weight,
                brush,
                color,
                opacity,
                seed,
                part,
                hand,
            };
            agent::edit(&bundle, &[Op::Scatter(spec)], &output(&flags, frame))?;
        }
        Command::Foliage {
            bundle,
            layer,
            within,
            color,
            lit,
            shade,
            glow,
            light,
            lamp,
            leaf,
            density,
            mass,
            brush,
            edges_only,
            seed,
            frame,
            part,
            flags,
        } => {
            let lamp = lamp
                .as_deref()
                .map(|l| -> Result<[f32; 3]> {
                    parse_numbers(l)?
                        .try_into()
                        .map_err(|_| anyhow!("--lamp {l:?} is not x,y,height"))
                })
                .transpose()?;
            let spec = FoliageSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                within,
                color,
                lit,
                shade,
                glow,
                light,
                lamp,
                leaf,
                mass,
                density,
                brush,
                body: !edges_only,
                seed,
                part,
            };
            agent::edit(&bundle, &[Op::Foliage(spec)], &output(&flags, frame))?;
        }
        Command::Bone {
            bundle,
            layer,
            add,
            rm,
            rename,
            to_name,
            moved,
            reparent,
            parent,
            head,
            tail,
            by,
            chain,
            through,
            flags,
        } => {
            let through = through
                .map(|t| {
                    t.split_whitespace()
                        .map(parse_pair)
                        .collect::<Result<Vec<_>>>()
                        .context("--through takes points 'x,y x,y ...'")
                })
                .transpose()?;
            let chain = chain.map(|c| c.split(',').map(|n| n.trim().to_string()).collect::<Vec<_>>());
            if chain.is_some() != through.is_some() {
                bail!("--chain names the bones and --through gives their points: give both");
            }
            let spec = BoneSpec {
                layer: layer_id(&bundle, &layer)?,
                add,
                rm,
                rename,
                to_name,
                moved,
                reparent,
                parent,
                head,
                tail,
                by,
                chain,
                through,
            };
            agent::edit(&bundle, &[Op::Bone(spec)], &output(&flags, 0))?;
        }
        Command::Ik {
            bundle,
            layer,
            add,
            set,
            rm,
            chain,
            bend,
            softness,
            flags,
        } => {
            let spec = IkSpec {
                layer: layer_id(&bundle, &layer)?,
                add,
                set,
                rm,
                chain,
                bend: bend
                    .map(|b| serde_json::from_value(serde_json::Value::String(b)))
                    .transpose()?,
                softness,
            };
            agent::edit(&bundle, &[Op::Ik(spec)], &output(&flags, 0))?;
        }
        Command::Attach {
            bundle,
            layer,
            bone,
            bend: _,
            skeleton,
            off: _,
            flags,
        } => {
            let spec = klad_core::ops::AttachSpec {
                layer: layer_id(&bundle, &layer)?,
                skeleton,
                bone,
            };
            agent::edit(&bundle, &[Op::Attach(spec)], &output(&flags, 0))?;
        }
        Command::Bones { bundle, json } => rig::list(&Bundle::open(&bundle)?, json)?,
        Command::Solo { bundle, layer, flags } => {
            let opened = Bundle::open(&bundle)?;
            let id = opened.doc.find_layer(&layer)?.id.clone();
            let ops = klad_core::ops::solo(&opened.doc, &id)?;
            match ops.is_empty() {
                true => println!("{layer} already shows alone"),
                false => agent::edit(&bundle, &ops, &output(&flags, 0))?,
            }
        }
        Command::Key {
            bundle,
            id,
            frame,
            values,
            ease,
            rm,
            flags,
        } => {
            let opened = Bundle::open(&bundle)?;
            let id = match opened.doc.locate(&id) {
                Some(_) => id,
                None => opened.doc.find_layer(&id)?.id.clone(),
            };
            let mut op = serde_json::json!({"op": "key", "id": id, "frame": frame, "rm": rm, "ease": ease});
            values.iter().try_for_each(|v| -> Result<()> {
                let (k, n) = v.split_once('=').ok_or_else(|| anyhow!("{v:?} is not prop=value"))?;
                op[k.trim()] = serde_json::json!(n.trim().parse::<f64>()?);
                Ok(())
            })?;
            agent::edit(
                &bundle,
                &klad_core::ops::parse_lines(&op.to_string())?,
                &output(&flags, frame),
            )?;
        }
        Command::Keys { bundle, id, json } => keys::list(&Bundle::open(&bundle)?, id.as_deref(), json)?,
        Command::Weights {
            bundle,
            layer,
            auto,
            bone,
            set,
            part,
            value,
            smooth,
            mode,
            strength,
            hardness,
            at,
            frame,
            flags,
        } => {
            if let Some(p) = at {
                let opened = Bundle::open(&bundle)?;
                let owner = layer_id(&bundle, &layer)?;
                let found = opened.doc.find_layer(&owner)?;
                let bones = match &found.content {
                    klad_core::doc::LayerContent::Bones {} => found.bones.clone(),
                    _ => bail!("{layer} is not a bones layer"),
                };
                let bone = bone.ok_or_else(|| anyhow!("--at reads one bone's weight: give --bone"))?;
                let index = bones
                    .iter()
                    .position(|b| b.name == bone)
                    .ok_or_else(|| anyhow!("no bone {bone} on {layer}"))?;
                let weights = opened.read_weights(&owner)?;
                let used = weights.at(&bones, p)[index];
                println!(
                    "{bone} at {},{}: painted {:.2}, used {:.2}",
                    p[0],
                    p[1],
                    weights.value_at(&bone, p),
                    used
                );
                return Ok(());
            }
            let set = set
                .as_deref()
                .map(|text| {
                    text.split_whitespace()
                        .map(|d| -> Result<[f32; 4]> {
                            parse_numbers(d)?
                                .try_into()
                                .map_err(|_| anyhow!("dab {d:?} is not x,y,radius,weight"))
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?
                .unwrap_or_default();
            if !auto && set.is_empty() && part.is_none() && !smooth {
                bail!("say what to do: --auto, --set with --bone, --part with --bone, or --smooth");
            }
            let spec = WeightsSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                auto,
                bone,
                set,
                part,
                value,
                smooth,
                mode: mode
                    .as_deref()
                    .map(klad_core::rig::Mode::parse)
                    .transpose()?
                    .unwrap_or_default(),
                strength,
                hardness,
                ..WeightsSpec::default()
            };
            agent::edit(&bundle, &[Op::Weights(spec)], &output(&flags, frame))?;
        }
        Command::Pose {
            bundle,
            layer,
            from,
            to,
            bones,
            root,
            targets,
            mixes,
            hold,
            flags,
        } => {
            let bones = bones
                .iter()
                .map(|b| -> Result<(String, f32)> {
                    let (name, deg) = b
                        .split_once('=')
                        .ok_or_else(|| anyhow!("--bone {b:?} is not name=degrees"))?;
                    Ok((name.trim().to_string(), deg.trim().parse()?))
                })
                .collect::<Result<_>>()?;
            let mut ik: BTreeMap<String, klad_core::rig::Reach> = targets
                .iter()
                .map(|t| -> Result<(String, klad_core::rig::Reach)> {
                    let (name, at) = t
                        .split_once('=')
                        .ok_or_else(|| anyhow!("--target {t:?} is not bone=x,y"))?;
                    Ok((
                        name.trim().to_string(),
                        klad_core::rig::Reach {
                            target: parse_pair(at.trim())?,
                            mix: 1.0,
                        },
                    ))
                })
                .collect::<Result<_>>()?;
            mixes.iter().try_for_each(|m| -> Result<()> {
                let (name, value) = m
                    .split_once('=')
                    .ok_or_else(|| anyhow!("--mix {m:?} is not bone=0..1"))?;
                let value: f32 = value.trim().parse()?;
                if !(0.0..=1.0).contains(&value) {
                    bail!("--mix {m:?}: the mix goes from 0 (its turns) to 1 (the target)");
                }
                match ik.get_mut(name.trim()) {
                    Some(r) => r.mix = value,
                    None => bail!("--mix {}: give its --target {}=x,y too", name.trim(), name.trim()),
                }
                Ok(())
            })?;
            let spec = PoseSpec {
                layer: layer_id(&bundle, &layer)?,
                from,
                to,
                bones,
                root,
                ik,
                hold,
                resolved: None,
            };
            agent::edit(&bundle, &[Op::Pose(spec)], &output(&flags, to))?;
        }
        Command::Compare {
            drawing,
            reference,
            frame,
            regions,
            heat,
            json,
        } => {
            let regions = regions
                .iter()
                .map(|r| compare::parse_region(r))
                .collect::<Result<Vec<_>>>()?;
            compare::compare(&drawing, &reference, frame, &regions, heat, json)?;
        }
        Command::Paintover {
            bundle,
            layer,
            from,
            within,
            sizes,
            threshold,
            length,
            curve,
            brush,
            focus,
            vary,
            like,
            frames,
            part,
            seed,
            frame,
            flags,
        } => {
            let length: [f32; 2] = parse_numbers(&length)?
                .try_into()
                .map_err(|_| anyhow!("--length {length:?} is not min,max"))?;
            let spec = PaintOverSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                from,
                within,
                sizes,
                threshold,
                length,
                curve,
                brush,
                focus,
                vary,
                like,
                part,
                seed,
            };
            match frames {
                Some(range) => {
                    let (a, b) = range
                        .split_once('-')
                        .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
                        .ok_or_else(|| anyhow!("--frames {range:?} is not first-last"))?;
                    paintover::chain(&bundle, &spec, (a, b), &output(&flags, frame))?;
                }
                None => agent::edit(&bundle, &[Op::PaintOver(spec)], &output(&flags, frame))?,
            }
        }
        Command::Grass {
            bundle,
            layer,
            within,
            color,
            lit,
            shade,
            light,
            lamp,
            blade,
            width,
            far,
            wind,
            density,
            edge,
            patch,
            brush,
            kinds,
            seed,
            frame,
            part,
            flags,
        } => {
            let kinds = match kinds {
                Some(text) => {
                    serde_json::from_str(&text).map_err(|e| anyhow!("--kinds is not a list of species: {e}"))?
                }
                None => Vec::new(),
            };
            let lamp = lamp
                .as_deref()
                .map(|l| -> Result<[f32; 3]> {
                    parse_numbers(l)?
                        .try_into()
                        .map_err(|_| anyhow!("--lamp {l:?} is not x,y,height"))
                })
                .transpose()?;
            let spec = GrassSpec {
                layer: layer_id(&bundle, &layer)?,
                frame,
                within,
                color,
                lit,
                shade,
                light,
                lamp,
                blade,
                width,
                far,
                wind,
                density,
                edge,
                patch,
                brush,
                kinds,
                seed,
                part,
            };
            agent::edit(&bundle, &[Op::Grass(spec)], &output(&flags, frame))?;
        }
        Command::Gaps {
            bundle,
            layer,
            frame,
            sheet,
            reference,
            gap,
            tolerance,
            min,
            render,
            json,
        } => {
            let ask = colour::GapAsk {
                layer,
                frames: sheet.unwrap_or_else(|| {
                    let f = frame.unwrap_or(0);
                    format!("{f}-{f}")
                }),
                reference,
                gap,
                tolerance,
                min,
            };
            let out = Output {
                json,
                render,
                scale: None,
                frame: frame.unwrap_or(0),
                overlay: None,
            };
            colour::gaps(&bundle, &ask, &out)?;
        }
        Command::Refill {
            bundle,
            layer,
            frame,
            id,
            flags,
        } => fills::refill(&bundle, &layer, frame, id, &output(&flags, frame))?,
        Command::Palette {
            bundle,
            add,
            name,
            rm,
            recolour,
            to,
            load,
            ramp,
            base,
            steps,
            of,
            variant,
            new_variant,
            rm_variant,
            rename_variant,
            flags,
        } => {
            if to.is_some() && recolour.is_none() && rename_variant.is_none() {
                return Err(anyhow!(
                    "--to goes with --recolour (a colour) or --rename-variant (a name)"
                ));
            }
            let of_variants = match (variant, new_variant, rm_variant, rename_variant) {
                (Some(name), ..) => Some(PaletteEdit::Variant { name }),
                (_, Some(name), ..) => Some(PaletteEdit::NewVariant { name }),
                (_, _, Some(name), _) => Some(PaletteEdit::RemoveVariant { name }),
                (_, _, _, Some(name)) => Some(PaletteEdit::RenameVariant {
                    name,
                    to: to.clone().unwrap_or_default(),
                }),
                _ => None,
            };
            if let Some(edit) = of_variants {
                agent::edit(&bundle, &[Op::Palette(edit)], &output(&flags, 0))?;
                return Ok(());
            }
            let edit = match (add, rm, recolour, load, ramp) {
                (Some(color), ..) => Some(PaletteEdit::Add {
                    color,
                    name: name.unwrap_or_default(),
                    index: None,
                }),
                (_, Some(key), ..) => Some(PaletteEdit::Remove { key }),
                (_, _, Some(key), ..) => Some(PaletteEdit::Recolour {
                    key,
                    color: to.unwrap_or_default(),
                }),
                (_, _, _, Some(source), _) => Some(PaletteEdit::Load {
                    swatches: palette_source(&source)?,
                }),
                (_, _, _, _, Some(name)) => Some(match (base, of) {
                    (Some(base), _) => PaletteEdit::Load {
                        swatches: klad_core::palettes::ramp_swatches(&name, &base, steps)?,
                    },
                    (None, Some(keys)) => PaletteEdit::Ramp {
                        name,
                        keys: keys.into_iter().filter(|k| !k.trim().is_empty()).collect(),
                    },
                    (None, None) => {
                        return Err(anyhow!(
                            "--ramp needs --base '#rrggbb' to make its colours, or --of with the palette colours it groups"
                        ));
                    }
                }),
                _ => None,
            };
            let ramped = match &edit {
                Some(PaletteEdit::Load { swatches }) => swatches.first().filter(|s| !s.ramp.is_empty()).map(|first| {
                    Op::Palette(PaletteEdit::Ramp {
                        name: first.ramp.clone(),
                        keys: swatches.iter().map(|s| s.color.clone()).collect(),
                    })
                }),
                _ => None,
            };
            match edit {
                Some(edit) => {
                    let ops: Vec<Op> = std::iter::once(Op::Palette(edit)).chain(ramped).collect();
                    agent::edit(&bundle, &ops, &output(&flags, 0))?
                }
                None => palette(&bundle, flags.json)?,
            }
        }
        Command::Palettes { json } => palettes(json),
        Command::Check {
            bundle,
            layer: _,
            frame,
            all,
            maps: true,
            json,
        } => check::maps(&bundle, frame, all, json)?,
        Command::Check {
            bundle,
            layer,
            frame,
            all,
            maps: false,
            json,
        } => check::run(&bundle, layer.as_deref(), frame, all, json)?,
        Command::Pixels {
            bundle,
            layer,
            frame,
            plain,
            json,
            tile,
        } => pixels(&bundle, &layer, frame, plain, json, tile)?,
        Command::Export {
            bundle,
            png: _,
            layer,
            frame,
            scale,
            depth,
            background,
            references,
            clipboard,
            svg,
            vectors_only,
            outline_text,
            only,
            sheet,
            frames,
            gif,
            dither,
            aseprite,
            tileset,
            godot,
            store,
            godot_scene,
            godot_rig,
            padding,
            max,
            variant,
            variants,
            out,
            maps,
            invert,
            occluders,
            tolerance,
            shaders,
            format,
            quality,
            lossless,
            matte,
            animated,
            dpi,
            paper,
            pages,
        } => {
            let format = match (
                format.as_deref(),
                out.as_deref().and_then(klad_render::formats::Format::of_path),
            ) {
                (Some(f), _) => Some(klad_render::formats::Format::parse(f)?),
                (None, found) => found,
            };
            let kind = match () {
                () if svg => "svg",
                () if aseprite => "aseprite",
                () if godot.is_some() || godot_scene.is_some() || godot_rig.is_some() => "godot",
                () if tileset.is_some() => "tileset",
                () if gif.is_some() => "gif",
                () if sheet.is_some() => "sheet",
                () if frames.is_some() => "frames",
                () if clipboard => "clipboard",
                () => format.map_or("png", klad_render::formats::Format::extension),
            };
            let quality = klad_render::formats::Quality {
                quality: quality.unwrap_or(90.0),
                lossless,
                matte: klad_render::formats::matte_of(matte.as_deref())?,
            };
            if let Some(q) = Some(quality.quality).filter(|q| !(1.0..=100.0).contains(q)) {
                return Err(anyhow!("--quality takes 1 to 100, not {q}"));
            }
            let others = svg
                || aseprite
                || sheet.is_some()
                || frames.is_some()
                || gif.is_some()
                || tileset.is_some()
                || godot.is_some();
            if let (true, Some(f)) = (others, format.filter(|f| *f != klad_render::formats::Format::Png)) {
                return Err(anyhow!(
                    "--format {} is for a picture, a PDF or a video: leave out --svg, --gif, --sheet, --frames, --aseprite and the Godot exports",
                    f.extension()
                ));
            }
            let maps = maps.as_deref().map(Map::list).transpose()?.unwrap_or_default();
            let extras = sprites::Extras {
                occluders: occluders.then_some(tolerance),
                shaders: shaders
                    .as_deref()
                    .map(klad_render::shaders::Effect::list)
                    .transpose()?
                    .unwrap_or_default(),
            };
            if (occluders || !extras.shaders.is_empty())
                && godot.is_none()
                && godot_scene.is_none()
                && godot_rig.is_none()
            {
                return Err(anyhow!(
                    "--occluders and --shaders go with a Godot export: --godot, --godot-scene or --godot-rig"
                ));
            }
            let scenes = godot_scene.is_some() || godot_rig.is_some();
            if let Some(dir) = godot_scene {
                scene::parallax(&bundle, dir.or(out.clone()), frame, &extras)?
                    .iter()
                    .for_each(|f| println!("{}", f.display()));
            }
            if let Some(dir) = godot_rig {
                scene::rig(&bundle, dir.or(out.clone()), &extras)?
                    .iter()
                    .for_each(|f| println!("{}", f.display()));
            }
            let packing = sprites::Packing { padding, max };
            let names: Vec<Option<String>> = match variants {
                true => Bundle::open(&bundle)?
                    .doc
                    .variant_names()
                    .into_iter()
                    .map(|name| Some(name.to_string()))
                    .collect(),
                false => vec![variant],
            };
            let several = names.len() > 1;
            names.into_iter().try_for_each(|variant| {
                let tag = layers::variant_tag(variant.as_deref());
                let out = match (&out, several && !tag.is_empty() && godot.is_none()) {
                    (Some(given), true) if !given.is_dir() => Some(sprites::tagged(given, &tag)),
                    _ => out.clone(),
                };
                let look = sprites::Look {
                    layer: layer.clone(),
                    scale,
                    depth,
                    background,
                    variant: variant.clone(),
                    maps: maps.clone(),
                    invert,
                };
                match (&sheet, &frames, &godot) {
                    _ if svg => svgout::run(
                        &bundle,
                        &svgout::Export {
                            layer: layer.clone(),
                            frame,
                            frames: frames.clone(),
                            vectors_only,
                            outline_text,
                            only: only.clone(),
                            out,
                        },
                    ),
                    _ if aseprite => aseprite::export(&bundle, out, variant.as_deref()),
                    _ if format == Some(klad_render::formats::Format::Pdf) => formats::pdf(
                        &bundle,
                        formats::PdfArgs {
                            frame,
                            pages: pages.clone(),
                            dpi,
                            paper: paper.clone(),
                            background,
                            references,
                            variant: variant.clone(),
                            out,
                        },
                    ),
                    _ if format == Some(klad_render::formats::Format::Psd) => {
                        psdfile::export(&bundle, frame, references, background, out)
                    }
                    _ if format == Some(klad_render::formats::Format::Mp4) => sprites::animated(
                        &bundle,
                        animated.as_deref().unwrap_or("all"),
                        &look,
                        &sprites::Anim::Mp4(klad_render::video::Settings {
                            quality: if quality.quality == 90.0 { 80.0 } else { quality.quality },
                            matte: quality.matte,
                        }),
                        out,
                    ),
                    _ if format == Some(klad_render::formats::Format::Webp) && animated.is_some() => sprites::animated(
                        &bundle,
                        animated.as_deref().unwrap_or("all"),
                        &look,
                        &sprites::Anim::Webp(quality),
                        out,
                    ),
                    _ if tileset.is_some() => {
                        sprites::tileset(&bundle, tileset.clone().flatten().or(out), store, &look, frame)
                    }
                    _ if gif.is_some() => sprites::gif(&bundle, gif.as_deref().unwrap_or("all"), &look, dither, out),
                    (Some(spec), _, _) => sprites::sheet(&bundle, spec, &look, &packing, out),
                    (_, Some(spec), _) => sprites::frames(&bundle, spec, &look, out),
                    (_, _, Some(dir)) => sprites::godot(&bundle, dir.clone().or(out), store, &look, &packing, &extras),
                    _ if scenes => Ok(()),
                    _ if clipboard => {
                        let tmp = std::env::temp_dir().join(format!("klad-clipboard-{}.png", std::process::id()));
                        export::run(
                            &bundle,
                            export::Export {
                                layer: layer.clone(),
                                frame,
                                scale,
                                depth: 8,
                                background,
                                references,
                                variant,
                                out: Some(tmp.clone()),
                                maps: maps.clone(),
                                invert,
                                format: klad_render::formats::Format::Png,
                                quality,
                                only: only.clone(),
                            },
                        )?;
                        let read = std::fs::read(&tmp);
                        let _ = std::fs::remove_file(&tmp);
                        let picture = klad_render::pixelise::decode(&read?)?;
                        klad_render::clipboard::write(&picture)?;
                        eprintln!("copied a {}x{} picture to the clipboard", picture.width, picture.height);
                        Ok(())
                    }
                    _ => export::run(
                        &bundle,
                        export::Export {
                            layer: layer.clone(),
                            frame,
                            scale,
                            depth,
                            background,
                            references,
                            variant,
                            out,
                            maps: maps.clone(),
                            invert,
                            format: format.unwrap_or(klad_render::formats::Format::Png),
                            quality,
                            only: only.clone(),
                        },
                    ),
                }
            })?;
            trial::exported(kind);
        }
        Command::SaveAs { bundle, to } => {
            let to = match to.parent().is_none_or(|p| p.as_os_str().is_empty()) {
                true => bundle.with_file_name(klad_core::drawings::with_extension(&to)),
                false => to,
            };
            let made = klad_core::drawings::copy(&bundle, &to)?;
            Bundle::open(&made)?;
            println!("{}", made.display());
        }
        Command::Rename { bundle, to } => println!("{}", klad_core::drawings::rename(&bundle, &to)?.display()),
        Command::Brushes {
            bundle,
            show,
            json,
            set,
            picture,
            library,
            save,
            save_as,
            take,
            forget,
            rename,
            group,
            shift,
            export_library,
            import_library,
        } => match (bundle.as_deref(), set, picture) {
            (bundle, _, _)
                if brushes::Mine {
                    list: library,
                    save: save.clone(),
                    take: take.clone(),
                    forget: forget.clone(),
                    rename: rename.clone(),
                    group: group.clone(),
                    shift: shift.clone(),
                    export: export_library.clone(),
                    import: import_library.clone(),
                    ..Default::default()
                }
                .any() =>
            {
                brushes::mine(
                    bundle,
                    brushes::Mine {
                        list: library,
                        save,
                        save_as,
                        take,
                        forget,
                        rename,
                        group,
                        shift,
                        export: export_library,
                        import: import_library,
                    },
                    json,
                )?
            }
            (Some(b), Some(set), _) => brushes::set(b, &set[0], Path::new(&set[1]))?,
            (Some(b), None, Some(picture)) => brushes::picture(b, &picture[0], Path::new(&picture[1]))?,
            (None, Some(_), _) | (None, None, Some(_)) => anyhow::bail!("--set and --picture need a bundle"),
            (bundle, None, None) => brushes::list(bundle, show.as_deref(), json)?,
        },
        Command::Font { bundle, font } => fonts::font(&bundle, font.as_deref())?,
        Command::Fonts {
            bundle,
            group,
            search,
            get,
            json,
        } => fonts::list(
            bundle.as_deref(),
            group.as_deref(),
            search.as_deref(),
            get.as_deref(),
            json,
        )?,
        Command::Atmosphere {
            bundle,
            props,
            off,
            flags,
        } => looks::atmosphere(&bundle, &props, off, &output(&flags, 0))?,
        Command::Maps {
            bundle,
            props,
            on,
            off,
            flags,
        } => maps::maps(&bundle, &props, on, off, &output(&flags, 0))?,
        Command::Surface {
            bundle,
            args,
            directions,
            off,
            flags,
        } => maps::surface(&bundle, &args, directions, off, &output(&flags, 0))?,
        Command::Lights {
            bundle,
            add,
            change,
            rm,
            clear,
            at,
            height,
            color,
            energy,
            range,
            flags,
        } => maps::lights(
            &bundle,
            &maps::LightArgs {
                add,
                change,
                rm,
                clear,
                at,
                height,
                color,
                energy,
                range,
            },
            &output(&flags, 0),
        )?,
        Command::Effect {
            bundle,
            layer,
            rest,
            rm,
            clear,
            flags,
        } => {
            let change = match (rest.split_first(), rm, clear) {
                (_, _, true) => looks::Change::Clear,
                (_, Some(i), _) => looks::Change::Remove(i),
                (Some((kind, props)), None, false) => looks::Change::Add(kind.clone(), props.to_vec()),
                (None, None, false) => looks::Change::List,
            };
            looks::effect(&bundle, &layer, change, &output(&flags, 0))?;
        }
        Command::Reshape {
            bundle,
            stroke,
            path,
            flags,
        } => {
            let props: serde_json::Map<String, serde_json::Value> =
                [("path".to_string(), serde_json::json!(path))].into_iter().collect();
            agent::edit(&bundle, &[Op::Set { id: stroke, props }], &output(&flags, 0))?;
        }
        Command::Undo { bundle, flags } => history::walk(&bundle, Stack::Undo, &output(&flags, 0))?,
        Command::Redo { bundle, flags } => history::walk(&bundle, Stack::Redo, &output(&flags, 0))?,
        Command::Log { bundle, limit, json } => history::log(&bundle, limit, json)?,
        Command::Selection { bundle, json } => history::selection(&bundle, json)?,
        Command::Notes {
            bundle,
            done,
            all,
            clear_done,
            json,
        } => match clear_done {
            true => {
                let removed = klad_core::notes::clear_done(&Bundle::open(&bundle)?)?;
                println!("removed {removed} done note{}", if removed == 1 { "" } else { "s" });
            }
            false => history::notes(&bundle, done, all, json)?,
        },
        Command::Diff {
            bundle,
            step,
            frame,
            scale,
        } => history::diff(&bundle, step, frame, scale)?,
        Command::Info { bundle } => info(&bundle)?,
        Command::Repair { bundle, json } => repair(&bundle, json)?,
        Command::Strokes {
            bundle,
            layer,
            frame,
            after,
            entry,
            json,
        } => strokes(&bundle, &layer, frame, after, entry.as_deref(), json)?,
        Command::Hash {
            bundle,
            frame,
            all,
            map: Some(map),
            ..
        } => {
            let frames: Vec<u32> = match all {
                true => (0..Bundle::open(&bundle)?.doc.timeline.frames).collect(),
                false => vec![frame],
            };
            maps::hash(&bundle, &frames, &map)?
        }
        Command::Preview { bundles, all, changed } => {
            let drawings = match all {
                Some(folder) => preview::drawings_in(&folder)?,
                None => bundles,
            };
            let failed = drawings
                .iter()
                .filter(|path| match preview::write(path, changed) {
                    Ok(preview::Done::Written(png)) => {
                        println!("{}", png.display());
                        false
                    }
                    Ok(preview::Done::Unchanged(path)) => {
                        println!("unchanged {}", path.display());
                        false
                    }
                    Err(e) => {
                        eprintln!("error: {}: {e:#}", path.display());
                        true
                    }
                })
                .count();
            if failed > 0 {
                bail!("{failed} of {} drawings got no preview", drawings.len());
            }
        }
        Command::Hash {
            bundle,
            frame,
            all,
            no_cache,
            map: None,
        } => match all {
            true => hash_all(&bundle, !no_cache)?,
            false => hash(&bundle, frame, !no_cache)?,
        },
        Command::Demo {
            bundle,
            size,
            seed,
            force,
        } => {
            if force && bundle.join("doc.json").exists() {
                std::fs::remove_dir_all(&bundle)?;
            }
            anyhow::ensure!(
                !bundle.join("doc.json").exists(),
                "{} exists, use --force",
                bundle.display()
            );
            demo::write(&bundle, size, seed)?;
            println!("{}", bundle.display());
        }
        Command::Stress {
            bundle,
            size,
            layers,
            strokes,
            seed,
            frames,
            every,
        } => {
            edit::stress(&bundle, size, layers, strokes, seed, (frames, every))?;
            println!("{}", bundle.display());
        }
        Command::Scribble {
            bundle,
            layer,
            frame,
            count,
            seed,
            size,
            color,
        } => edit::scribble(
            &bundle,
            edit::Scribble {
                layer,
                frame,
                count,
                seed,
                size,
                color,
            },
        )?,
        Command::Watch { bundle, poll, seconds } => edit::watch(&bundle, poll, seconds)?,
        Command::Licences => print!("{}\n{}", klad_core::notices::LICENSE, klad_core::notices::NOTICES),
        Command::Install { dir } => install::install(dir.as_deref())?,
        Command::Skill { which } => match which.as_deref() {
            None | Some("klad") => print!("{}", include_str!("../../../docs/skill/SKILL.md")),
            Some("drawing") => print!("{}", include_str!("../../../docs/skill/drawing/SKILL.md")),
            Some("hands") => print!("{}", include_str!("../../../docs/skill/hands/SKILL.md")),
            Some("pixel") => print!("{}", include_str!("../../../docs/skill/pixel/SKILL.md")),
            Some(other) => bail!(
                "there is no skill named {other}: klad skill prints the klad skill, klad skill drawing how to work on a picture, klad skill hands how to draw a hand, klad skill pixel the craft of pixel art"
            ),
        },
        Command::Samples { copy, into, json } => samples(copy.as_deref(), into, json)?,
        Command::Reference => print!("{}", reference()),
        #[cfg(feature = "editor")]
        Command::Report { drawing } => {
            use klad_app::report;
            let (summary, attached) = match &drawing {
                Some(d) => {
                    let opened = Bundle::open(d)?;
                    (Some(report::summary(&opened.doc)), Some(report::zip_beside(d)?))
                }
                None => (None, None),
            };
            print!(
                "{}",
                report::Report {
                    from: "from the command line",
                    folder: drawing
                        .as_ref()
                        .and_then(|d| d.parent())
                        .map(std::path::Path::to_path_buf),
                    drawing: summary,
                    attached: attached
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string()),
                    messages: Vec::new(),
                    log: report::last_lines(report::LOG_LINES),
                }
                .text()
            );
            if let Some(zip) = attached {
                eprintln!("attach {} to the issue", zip.display());
            }
        }
        #[cfg(feature = "editor")]
        Command::Updates => {
            use klad_app::updates;
            let checked = updates::check(&updates::feed(), env!("CARGO_PKG_VERSION"));
            match &checked {
                Ok(Some(release)) => println!("{}\n{}", updates::outcome(&checked), release.url),
                Ok(None) => println!("{}", updates::outcome(&checked)),
                Err(_) => bail!(updates::outcome(&checked)),
            }
        }
        Command::Trial { json } => trial::show(json),
        Command::Bench { strokes, size, seed } => bench::run(strokes, size, seed)?,
        Command::Mcp {
            root,
            install,
            uninstall,
            print,
            status,
            client,
        } => mcp(root, install, uninstall, print, status, client)?,
        #[cfg(feature = "editor")]
        Command::Open { bundle } => klad_app::run(bundle)?,
    }
    Ok(())
}

fn parse_onion_counts(text: &str) -> Result<(u32, u32), String> {
    let (a, b) = text.split_once(',').ok_or("give before,after, for example 2,2")?;
    Ok((
        a.trim().parse().map_err(|e| format!("{e}"))?,
        b.trim().parse().map_err(|e| format!("{e}"))?,
    ))
}

fn parse_span(text: &str) -> Result<(u32, u32), String> {
    let (a, b) = text.split_once('-').ok_or("give from-to, for example 0-7")?;
    let span: (u32, u32) = (
        a.trim().parse().map_err(|e| format!("{e}"))?,
        b.trim().parse().map_err(|e| format!("{e}"))?,
    );
    match span.0 <= span.1 {
        true => Ok(span),
        false => Err("the loop must start before it ends".into()),
    }
}

fn parse_mark_pair(text: &str) -> Result<[u32; 2]> {
    let id = |v: &str| {
        v.trim()
            .trim_start_matches('s')
            .parse::<u32>()
            .map_err(|_| anyhow!("--pair takes s3=s7 (a mark of the first key = one of the second), not {text:?}"))
    };
    let (a, b) = text
        .split_once('=')
        .ok_or_else(|| anyhow!("--pair takes s3=s7, not {text:?}"))?;
    Ok([id(a)?, id(b)?])
}

fn parse_frames_span(text: &str) -> Result<(u32, u32), String> {
    let (a, b) = text.split_once('-').ok_or("give FROM-TO, for example 0-11")?;
    Ok((
        a.trim().parse().map_err(|e| format!("{e}"))?,
        b.trim().parse().map_err(|e| format!("{e}"))?,
    ))
}

fn parse_region(text: &str) -> Result<[i32; 4], String> {
    let parts: Vec<i32> = text
        .split(',')
        .map(|p| p.trim().parse::<i32>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    parts.try_into().map_err(|_| "region is x,y,w,h".to_string())
}

fn render(
    path: &Path,
    out: Option<PathBuf>,
    frame: u32,
    (scale, region): (Option<f32>, Option<[i32; 4]>),
    look: &Look,
    use_cache: bool,
) -> Result<()> {
    let start = Instant::now();
    let bundle = Bundle::open(path)?;
    note_memory(&bundle.doc);
    let view = match &look.focus {
        Some(id) => agent::focus_view(&bundle, id, frame, scale)?,
        None => {
            let longest = region.map_or(bundle.doc.canvas.width.max(bundle.doc.canvas.height) as f32, |r| {
                r[2].max(r[3]) as f32
            });
            View {
                scale: scale.or_else(|| agent::pixel_scale(&bundle, longest)).unwrap_or(1.0),
                region,
                references: false,
            }
        }
    };
    let done = agent::render_look(&bundle, frame, view, look, out, use_cache)?;
    println!("{}", done.path.display());
    eprintln!(
        "{}x{}  hash {:016x}  {}  {:.0} ms",
        done.frame.width,
        done.frame.height,
        done.frame.hash(),
        done.note,
        start.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}

fn hash_all(path: &Path, use_cache: bool) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let brushes = BrushSet::for_bundle(&bundle)?;
    (0..bundle.doc.timeline.frames).try_for_each(|frame| {
        let loaded = layers::load(&bundle, frame, &brushes, use_cache)?;
        let image = compose(&bundle.doc, frame, &loaded.rasters, View::scaled(1.0))?;
        println!("frame {frame:<4} {:016x}", image.hash());
        Ok(())
    })
}

fn hash(path: &Path, frame: u32, use_cache: bool) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let loaded = layers::load(&bundle, frame, &BrushSet::for_bundle(&bundle)?, use_cache)?;
    let image = compose(&bundle.doc, frame, &loaded.rasters, View::scaled(1.0))?;
    println!("frame  {:016x}", image.hash());
    bundle.doc.paint_content_at(frame).iter().for_each(|(layer, cel)| {
        if let Some(raster) = loaded.rasters.get(&cel.id) {
            println!("{:<6} {:016x}", layer.id, raster.hash());
        }
    });
    Ok(())
}

pub fn copy_tag(doc: &klad_core::doc::Document) -> String {
    match doc.here.tag.as_str() {
        "" => String::new(),
        tag => format!("  copy {tag} (new ids end in {tag})"),
    }
}

fn marks_of_colour(path: &Path, colour: &str, layer: Option<&str>, frame: Option<u32>) -> Result<Vec<String>> {
    let bundle = Bundle::open(path)?;
    let doc = &bundle.doc;
    let at = doc
        .swatch(colour)
        .ok_or_else(|| anyhow!("the palette has no {colour:?} (give a name, a colour, an index or an id)"))?;
    let entry = doc.palette[at].id.clone();
    let layers: Vec<&klad_core::doc::Layer> = match layer {
        Some(key) => vec![doc.find_layer(key)?],
        None => doc.all_layers().into_iter().filter(|l| l.pixel()).collect(),
    };
    if let Some(other) = layers.iter().find(|l| !l.pixel()) {
        bail!(
            "{} is a {} layer: --from picks pixel marks by their palette colour",
            other.id,
            other.kind_name()
        );
    }
    let found = layers
        .iter()
        .flat_map(|l| {
            l.cels()
                .iter()
                .filter(|c| c.link.is_none())
                .filter(|c| frame.is_none_or(|f| l.content_at(f).is_some_and(|shown| shown.id == c.id)))
                .map(move |c| (*l, c))
        })
        .map(|(l, c)| {
            Ok(bundle
                .read_marks(&l.id, &c.id)?
                .iter()
                .filter(|m| {
                    m.as_fill()
                        .is_some_and(|f| !entry.is_empty() && f.entry() == Some(entry.as_str()))
                })
                .map(|m| klad_core::markedit::address(&c.id, m.id()))
                .collect::<Vec<_>>())
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if found.is_empty() {
        bail!("no pixel mark is drawn in {colour:?} there");
    }
    Ok(found)
}

fn step_ops(path: &Path, ids: &[String], by: i32) -> Result<Vec<Op>> {
    if ids.is_empty() || by == 0 {
        return Err(anyhow!(
            "give the pixel marks to step, as <cel>:s<id>, and a number of steps: 1 one lighter, -1 one darker"
        ));
    }
    let bundle = Bundle::open(path)?;
    let doc = &bundle.doc;
    let ops = ids
        .iter()
        .map(|id| {
            let (cel, mark) =
                klad_core::markedit::parse_address(id).ok_or_else(|| anyhow!("{id} is not a mark: use <cel>:s<id>"))?;
            let owner = doc
                .all_layers()
                .into_iter()
                .find(|l| l.cels().iter().any(|c| c.id == cel))
                .ok_or_else(|| anyhow!("no drawing {cel}"))?;
            let marks = bundle.read_marks(&owner.id, cel)?;
            let fill = marks
                .iter()
                .find(|m| m.id() == mark)
                .ok_or_else(|| anyhow!("{id} does not exist"))?
                .as_fill()
                .filter(|f| f.on_grid() && !f.erases())
                .ok_or_else(|| {
                    anyhow!("{id} is not a pixel mark with a colour: --step moves pixel marks along their ramp")
                })?;
            let at = fill
                .entry()
                .and_then(|entry| doc.swatch(entry))
                .or_else(|| doc.swatch(&klad_core::color::to_hex(fill.color())));
            Ok(at.and_then(|at| doc.ramp_step(at, by)).map(|to| Op::Set {
                id: id.clone(),
                props: serde_json::Map::from_iter([("color".to_string(), serde_json::json!(to.to_string()))]),
            }))
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    if ops.is_empty() {
        bail!(
            "none of these marks can step {}: their colours are in no ramp, or already at its end (klad palette --ramp groups colours)",
            if by > 0 { "lighter" } else { "darker" }
        );
    }
    Ok(ops)
}

fn recolour_ops(path: &Path, ids: &[String], to: &str) -> Result<Vec<Op>> {
    if ids.is_empty() {
        return Err(anyhow!("give the strokes and fills to recolour, as <cel>:s<id>"));
    }
    let bundle = Bundle::open(path)?;
    let target = klad_core::color::parse_hex(&bundle.doc.resolve_color(to)?)?;
    let owner = |cel: &str| {
        bundle
            .doc
            .all_layers()
            .iter()
            .find(|l| l.cels().iter().any(|c| c.id == cel))
            .map(|l| l.id.clone())
            .ok_or_else(|| anyhow!("no drawing {cel}"))
    };
    let found = ids
        .iter()
        .map(|id| {
            let (cel, mark) = klad_core::markedit::parse_address(id)
                .ok_or_else(|| anyhow!("{id} is not a stroke or fill: use <cel>:s<id>"))?;
            let marks = bundle.read_marks(&owner(cel)?, cel)?;
            marks
                .iter()
                .find(|m| m.id() == mark)
                .map(|m| (m.color(), m.as_fill().is_some_and(|f| f.on_grid())))
                .ok_or_else(|| anyhow!("{id} does not exist"))
        })
        .collect::<Result<Vec<_>>>()?;
    let colours: Vec<klad_core::color::Rgba> = found.iter().map(|(c, _)| *c).collect();
    Ok(klad_core::color::recolour(&colours, target)
        .into_iter()
        .zip(ids)
        .zip(&found)
        .map(|((shade, id), (_, on_grid))| Op::Set {
            id: id.clone(),
            props: serde_json::Map::from_iter([(
                "color".to_string(),
                match on_grid {
                    true => serde_json::json!(to),
                    false => serde_json::json!(klad_core::color::to_hex(shade)),
                },
            )]),
        })
        .collect())
}

fn repair(path: &Path, as_json: bool) -> Result<()> {
    let repaired = Bundle::repair(path)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&repaired)?);
        return Ok(());
    }
    if repaired.renamed.is_empty() {
        println!("nothing to repair: every id is used once");
        return Ok(());
    }
    repaired
        .renamed
        .iter()
        .for_each(|r| println!("{} {:?}: {} is now {}", r.what, r.name, r.from, r.to));
    repaired
        .files
        .iter()
        .for_each(|f| println!("{} {} to {}", if f.copied { "copied" } else { "moved" }, f.from, f.to));
    Ok(())
}

fn info(path: &Path) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let doc = &bundle.doc;
    println!(
        "{}x{}  rev {}  {}  {} frames at {} fps{}",
        doc.canvas.width,
        doc.canvas.height,
        doc.rev,
        doc.format,
        doc.timeline.frames,
        doc.timeline.fps,
        copy_tag(doc)
    );
    doc.all_layers()
        .iter()
        .filter(|l| l.kind() == Kind::Paint)
        .try_for_each(|layer| {
            layer.cels().iter().filter(|c| c.link.is_none()).try_for_each(|cel| {
                let marks = bundle.read_marks(&layer.id, &cel.id)?;
                let strokes: Vec<_> = strokes_of(&marks).collect();
                let fills = marks.len() - strokes.len();
                let bytes = std::fs::metadata(bundle.strokes_path(&layer.id, &cel.id)).map_or(0, |m| m.len());
                let samples: usize = strokes.iter().map(|s| s.samples.len()).sum();
                println!(
                    "{:<7} {:<7} {:<14} {} strokes, {fills} fills, {} samples, {} B on disk ({:.0} B per mark)",
                    layer.id,
                    cel.id,
                    layer.name,
                    strokes.len(),
                    samples,
                    bytes,
                    bytes as f64 / marks.len().max(1) as f64
                );
                Ok::<_, anyhow::Error>(())
            })
        })
}

fn strokes(path: &Path, layer: &str, frame: u32, after: u32, entry: Option<&str>, as_json: bool) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let owner = bundle.doc.find_layer(layer)?;
    let layer = owner.id.as_str();
    let cel = owner
        .content_at(frame)
        .ok_or_else(|| anyhow!("layer {layer} has no cel at frame {frame}"))?;
    let all = bundle.read_marks(layer, &cel.id)?;
    let wanted = entry
        .map(|key| {
            bundle
                .doc
                .swatch(key)
                .map(|at| bundle.doc.palette[at].id.clone())
                .ok_or_else(|| anyhow!("the palette has no {key:?} (give a name, a colour, an index or an id)"))
        })
        .transpose()?;
    let marks: Vec<_> = all
        .iter()
        .filter(|m| m.id() > after)
        .filter(|m| match &wanted {
            Some(id) => m
                .as_fill()
                .is_some_and(|f| !id.is_empty() && f.entry() == Some(id.as_str())),
            None => true,
        })
        .cloned()
        .collect();
    let strokes: Vec<_> = strokes_of(&marks).collect();
    let fills: Vec<_> = fills_of(&marks).collect();
    if as_json {
        let hidden = klad_brush::scope::hidden(
            bundle.doc.canvas.width,
            bundle.doc.canvas.height,
            &all,
            &BrushSet::for_bundle(&bundle)?,
            None,
        );
        let attached = klad_core::attach::attached(&all);
        let links = |value: &mut serde_json::Value, id: u32, on: Vec<u32>| {
            let addresses = |ids: &[u32]| {
                ids.iter()
                    .map(|i| klad_core::markedit::address(&cel.id, *i))
                    .collect::<Vec<_>>()
            };
            if !on.is_empty() {
                value["on"] = serde_json::json!(addresses(&on));
            }
            if let Some(by) = attached.get(&id) {
                value["attached"] = serde_json::json!(addresses(by));
            }
            if hidden.contains(&id) {
                value["hidden"] = serde_json::json!(true);
            }
        };
        let list: Vec<serde_json::Value> = strokes
            .iter()
            .map(|s| {
                let mut value = stroke_json(&cel.id, s, true);
                links(&mut value, s.id, klad_core::attach::live_on(&all, s));
                value
            })
            .collect();
        let fills: Vec<serde_json::Value> = fills
            .iter()
            .map(|f| {
                let mut value = fill_json(&cel.id, f);
                links(&mut value, f.id, Vec::new());
                value
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({ "cel": cel.id, "strokes": list, "fills": fills, "order": marks.iter().map(|m| m.id()).collect::<Vec<_>>(), "parts": cel.parts })
        );
        return Ok(());
    }
    if owner.pixel() {
        println!(
            "cel {}: address a pixel mark as {}:s<id>, for example {}",
            cel.id,
            cel.id,
            klad_core::markedit::address(&cel.id, marks.first().map_or(1, |m| m.id()))
        );
        if !fills.is_empty() {
            println!("id     author colour    entry            cells  bounds");
        }
        fills.iter().for_each(|f| {
            let part = cel.part_of(f.id).map_or(String::new(), |p| format!("  part {p}"));
            let (colour, entry) = match (f.erases(), f.entry()) {
                (true, _) => ("erases   ".to_string(), String::new()),
                (false, Some(id)) => (
                    hex8(f.color()),
                    match bundle.doc.entry(id) {
                        Some(swatch) => format!("{id} {}", swatch.name).trim().to_string(),
                        None => format!("{id} (gone)"),
                    },
                ),
                (false, None) => (hex8(f.color()), "none".to_string()),
            };
            let [x0, y0, x1, y1] = f.bounds().unwrap_or_default();
            println!(
                "{:<6} {:<6} {colour} {entry:<14} {:>7}  {x0:.0},{y0:.0} {:.0}x{:.0}{}{part}",
                klad_core::doc::mark_name(f.id),
                f.author.name(),
                f.coverage.pixels(),
                x1 - x0,
                y1 - y0,
                marks::flags(f.lock, &f.cuts)
            );
        });
        println!(
            "{} pixel marks, {} cells",
            fills.len(),
            fills.iter().map(|f| f.coverage.pixels()).sum::<usize>()
        );
        return Ok(());
    }
    println!(
        "cel {}: address a stroke or fill as {}:s<id>, for example {}",
        cel.id,
        cel.id,
        klad_core::markedit::address(&cel.id, marks.first().map_or(1, |m| m.id()))
    );
    if !strokes.is_empty() {
        println!("id     author brush    size  samples    ms    Hz  pressure     tilt  bounds");
    }
    let attached = klad_core::attach::attached(&marks);
    let names = |ids: &[u32]| {
        ids.iter()
            .map(|i| klad_core::doc::mark_name(*i))
            .collect::<Vec<_>>()
            .join(" ")
    };
    strokes.iter().for_each(|s| {
        let on = klad_core::attach::live_on(&marks, s);
        let part = [
            cel.part_of(s.id).map_or(String::new(), |p| format!("  part {p}")),
            match on.is_empty() {
                true => String::new(),
                false => format!("  on {}", names(&on)),
            },
            attached
                .get(&s.id)
                .map_or(String::new(), |by| format!("  attached {}", names(by))),
        ]
        .concat();
        let ms: u32 = s.samples.iter().map(|v| v.dt_ms as u32).sum();
        let hz = s.samples.len().saturating_sub(1) as f64 / (ms.max(1) as f64 / 1000.0);
        let (lo, hi) = s.samples.iter().fold((f32::MAX, 0.0f32), |(lo, hi), v| {
            (lo.min(v.pressure()), hi.max(v.pressure()))
        });
        let tilt = s
            .samples
            .iter()
            .map(|v| v.tilt())
            .fold(0.0f32, |m, (x, y)| m.max(x.abs()).max(y.abs()));
        let [x0, y0, x1, y1] = s.bounds().unwrap_or_default();
        println!(
            "{:<6} {:<6} {:<7} {:>5.1} {:>8} {:>5} {:>5.0}  {lo:.2}-{hi:.2}  {tilt:>7.2}  {x0:.0},{y0:.0} {:.0}x{:.0}{}{part}",
            klad_core::doc::mark_name(s.id),
            s.author.name(),
            s.brush,
            s.size,
            s.samples.len(),
            ms,
            hz,
            x1 - x0,
            y1 - y0,
            marks::flags(s.lock, &s.cuts)
        );
    });
    if !fills.is_empty() {
        println!("fills: id     author colour     source                              pixels  bounds");
    }
    fills.iter().for_each(|f| {
        let part = cel.part_of(f.id).map_or(String::new(), |p| format!("  part {p}"));
        let source = match &f.source {
            FillSource::Seed { seed, reference } => format!(
                "at {:.0},{:.0} ref {} gap {} tol {}",
                seed.x,
                seed.y,
                reference.name(),
                seed.gap,
                seed.tolerance
            ),
            FillSource::Polygon(points) => format!("polygon of {} points", points.len()),
            FillSource::Cells { .. } => "cells".to_string(),
        };
        let [x0, y0, x1, y1] = f.bounds().unwrap_or_default();
        println!(
            "       {:<6} {:<6} {} {source:<35} {:>7}  {x0:.0},{y0:.0} {:.0}x{:.0}{}{part}",
            klad_core::doc::mark_name(f.id),
            f.author.name(),
            hex8(f.color()),
            f.coverage.pixels(),
            x1 - x0,
            y1 - y0,
            marks::flags(f.lock, &f.cuts)
        );
    });
    let samples: usize = strokes.iter().map(|s| s.samples.len()).sum();
    let packed = klad_core::stroke::encode_cel(&marks)?.len();
    println!(
        "{} strokes, {} fills, {samples} samples, {packed} B packed together ({:.0} B per mark)",
        strokes.len(),
        fills.len(),
        packed as f64 / marks.len().max(1) as f64,
    );
    Ok(())
}

fn palette(path: &Path, as_json: bool) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let palette = &bundle.doc.palette;
    if as_json {
        println!("{}", serde_json::to_string_pretty(palette)?);
        return Ok(());
    }
    if palette.is_empty() {
        println!("the palette is empty: klad palette <bundle> --add '#rrggbb' --name <name>");
    }
    let doc = &bundle.doc;
    if !doc.variants.is_empty() {
        println!("showing {}", doc.shown_variant());
    }
    palette.iter().enumerate().for_each(|(i, s)| {
        let ramp = match s.ramp.is_empty() {
            true => String::new(),
            false => format!("  ramp {}", s.ramp),
        };
        println!(
            "{}",
            format!("{i:<3} {:<10} {:<8} {}{ramp}", s.color, s.id, s.name).trim_end()
        );
    });
    doc.variants.sets.iter().for_each(|variant| {
        let own: Vec<String> = palette
            .iter()
            .filter_map(|s| variant.colors.get(&s.id).map(|colour| (s, colour)))
            .map(|(s, colour)| match s.name.is_empty() {
                true => format!("{} {colour}", s.id),
                false => format!("{} {colour}", s.name),
            })
            .collect();
        println!(
            "variant {}: {}",
            variant.name,
            match own.is_empty() {
                true => "the base colours".to_string(),
                false => own.join(", "),
            }
        );
    });
    Ok(())
}

fn pixels(path: &Path, layer: &str, frame: u32, plain: bool, as_json: bool, tile: Option<[i64; 2]>) -> Result<()> {
    let bundle = Bundle::open(path)?;
    let doc = &bundle.doc;
    let owner = doc.find_layer(layer)?;
    if !owner.pixel() {
        bail!(
            "{} is a {} layer: klad pixels reads pixel layers (klad strokes lists what a paint layer holds)",
            owner.id,
            owner.kind_name()
        );
    }
    let marks = match owner.content_at(frame) {
        Some(cel) => bundle.read_marks(&owner.id, &cel.id)?,
        None => Vec::new(),
    };
    let whole = klad_core::pixel::grid_of(&marks, doc.canvas.width, doc.canvas.height);
    let region = tile.map(|tile| tile_of(&doc.canvas, tile)).transpose()?;
    let grid = match region {
        None => whole,
        Some([x, y, w, h]) => klad_core::pixel::Grid {
            width: w,
            height: h,
            cells: (y..y + h)
                .flat_map(|row| (x..x + w).map(move |column| (column, row)))
                .map(|(column, row)| whole.at(column, row).map(String::from))
                .collect(),
        },
    };
    let legend = klad_core::pixel::legend(doc, &grid);
    if as_json {
        let named: serde_json::Map<String, serde_json::Value> = legend
            .iter()
            .map(|n| {
                let bound = doc.entry(&n.key).is_some();
                (
                    n.sign.to_string(),
                    serde_json::json!({
                        "name": n.name,
                        "color": n.color,
                        "entry": if bound { serde_json::json!(n.key) } else { serde_json::Value::Null },
                    }),
                )
            })
            .collect();
        println!(
            "{}",
            serde_json::json!({
                "layer": owner.id,
                "frame": frame,
                "width": grid.width,
                "height": grid.height,
                "empty": klad_core::pixel::EMPTY.to_string(),
                "legend": named,
                "rows": klad_core::pixel::rows(&grid, &legend),
            })
        );
        return Ok(());
    }
    if plain {
        println!("{}", klad_core::pixel::plain(&grid, &legend));
        return Ok(());
    }
    println!(
        "{}x{}  layer {} \"{}\"  frame {frame}{}",
        grid.width,
        grid.height,
        owner.id,
        owner.name,
        match (tile, region) {
            (Some([column, row]), Some([x, y, ..])) =>
                format!("  tile {column},{row} (its top left is canvas pixel {x},{y})"),
            _ => String::new(),
        }
    );
    println!("{}", klad_core::pixel::ruled(&grid, &legend));
    Ok(())
}

fn palette_source(source: &str) -> Result<Vec<klad_core::doc::Swatch>> {
    if let Some(shipped) = klad_core::palettes::shipped(source) {
        return Ok(shipped.swatches());
    }
    let path = Path::new(source);
    klad_core::roots::check(path)?;
    if !path.is_file() {
        bail!(
            "{source:?} is not a palette that comes with klad ({}) or a palette file (.hex or .gpl)",
            klad_core::palettes::names()
        );
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {source}"))?;
    klad_core::palettes::parse(&text).with_context(|| format!("reading {source}"))
}

fn palettes(as_json: bool) {
    use klad_core::palettes::SHIPPED;
    if as_json {
        let list: Vec<serde_json::Value> = SHIPPED
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.id,
                    "title": p.title,
                    "by": p.by,
                    "colors": p.swatches().iter().map(|s| s.color.clone()).collect::<Vec<_>>(),
                })
            })
            .collect();
        println!("{}", serde_json::Value::Array(list));
        return;
    }
    SHIPPED.iter().for_each(|p| {
        let by = match p.by.is_empty() {
            true => String::new(),
            false => format!(", by {}", p.by),
        };
        println!("{:<16} {:>2} colours  {}{by}", p.id, p.count(), p.title);
    });
    println!("load one with: klad palette <bundle> --load <name>");
}

const REFERENCE_HEAD: &str = "_Last updated: with the commands it lists. `just reference` writes it from `klad reference`; `cargo test -p klad-cli` fails when it is out of date._

# klad command reference

Every command of the `klad` command line with its options, as `klad <command> --help` prints them. A drawing is a `.klad` folder (`docs/format.md`); `klad apply` takes the same edits as JSON lines, one transaction per call. `docs/skill/SKILL.md` explains how an agent uses them, and the `klad-client` crate (`crates/client`) runs them from Rust.

This reference is licensed under the MIT License (`LICENSE-MIT`), unlike klad itself.

## Commands

";

fn samples(copy: Option<&str>, into: Option<PathBuf>, json: bool) -> Result<()> {
    use klad_core::samples;
    let dir = samples::dir().ok_or_else(|| {
        anyhow!("this klad has no samples next to it (a build from source has them after just samples)")
    })?;
    let found = samples::listed(&dir)?;
    let Some(name) = copy else {
        match json {
            true => println!(
                "{}",
                serde_json::to_string_pretty(
                    &found
                        .iter()
                        .map(|s| serde_json::json!({"name": s.name, "about": s.about, "path": s.path}))
                        .collect::<Vec<_>>()
                )?
            ),
            false => {
                found.iter().for_each(|s| println!("{:10} {}", s.name, s.about));
                println!("copy one to draw on: klad samples --copy <name>");
            }
        }
        return Ok(());
    };
    let sample = found.iter().find(|s| s.name == name).ok_or_else(|| {
        anyhow!(
            "no sample {name}; there are {}",
            found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
        )
    })?;
    let folder = match into {
        Some(f) => f,
        None => std::env::current_dir()?,
    };
    let made = samples::copy(sample, &folder)?;
    println!("copied {name} to {}", made.display());
    Ok(())
}

fn reference() -> String {
    use clap::CommandFactory;
    let mut cli = Cli::command();
    cli.build();
    let sections: Vec<(String, String, String)> = cli
        .get_subcommands_mut()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
        .map(|c| {
            let about = c.get_about().map(ToString::to_string).unwrap_or_default();
            (c.get_name().to_string(), about, c.render_long_help().to_string())
        })
        .collect();
    let index: String = sections
        .iter()
        .map(|(name, about, _)| format!("- [`klad {name}`](#klad-{name}): {about}\n"))
        .collect();
    let body: String = sections
        .iter()
        .map(|(name, _, help)| format!("\n## klad {name}\n\n```text\n{}\n```\n", trimmed(help)))
        .collect();
    format!("{REFERENCE_HEAD}{index}{body}")
}

fn trimmed(help: &str) -> String {
    help.trim_end()
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[cfg(feature = "editor")]
    #[test]
    fn the_command_reference_is_current() {
        let text = std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(reference)
            .unwrap()
            .join()
            .unwrap();
        let written = include_str!("../../../docs/cli.md").replace("\r\n", "\n");
        assert!(text == written, "docs/cli.md is out of date: just reference");
    }

    #[test]
    fn the_rig_commands_say_bones_are_a_preview_once() {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let cli = Cli::command();
                ["bone", "attach", "pose", "ik"].into_iter().for_each(|name| {
                    let help = cli
                        .find_subcommand(name)
                        .and_then(|c| c.get_long_about())
                        .map(|t| t.to_string())
                        .unwrap_or_default();
                    assert_eq!(help.matches("Bones are a preview").count(), 1, "klad {name} --help");
                });
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn every_command_parses_its_flags() {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(flags_parse)
            .unwrap()
            .join()
            .unwrap();
    }

    fn flags_parse() {
        Cli::command().debug_assert();
        let lasso = Cli::try_parse_from([
            "draw",
            "lasso",
            "a.klad",
            "l1",
            "--polygon",
            "0,0 9,0 9,9",
            "--cut",
            "--scale",
            "2",
            "--render",
        ])
        .unwrap();
        assert!(matches!(
            lasso.command,
            Command::Lasso {
                scale: Some(2.0),
                cut: true,
                ..
            }
        ));
    }
}
