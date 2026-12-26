use super::selection::Selected;
use super::tweens::{self, SpanAction};
use super::{Editor, Focus, Hand, Tool};
use crate::commands::{Cmd, Repeat};
use crate::jobs::{Spec, Tag};
use crate::layout::Pane;
use crate::messages::Tone;
use crate::stats::{Stats, lock};
use crate::theme::{self, Hint};
use crate::widgets::PenScroll;
use anyhow::Result;
use egui::{Key, RichText};
use klad_core::doc::{Kind as LayerKind, MASK, Shape};
use klad_core::history::Stack;
use klad_core::markedit::LassoAction;
use klad_core::ops::{ClipEdit, Op, PaletteEdit};
use klad_core::pathedit::PathEdit;
use klad_core::retime::Retime;
use klad_core::timing::OPEN;
use klad_render::align::{Across, Axis, Down};
use serde_json::{Map, json};
use std::collections::BTreeSet;

const RECENT: usize = 12;
const TIMELINE_KEYS: [Cmd; 6] = [
    Cmd::InsertFrame,
    Cmd::InsertFrameAll,
    Cmd::HoldLonger,
    Cmd::HoldShorter,
    Cmd::MoveEarlier,
    Cmd::MoveLater,
];
const ZOOM_STEP: f32 = 1.25;
const ON_THE_DRAWING: [Cmd; 13] = [
    Cmd::CutCells,
    Cmd::NewDrawing,
    Cmd::NewDrawingAfter,
    Cmd::Duplicate,
    Cmd::DeleteDrawing,
    Cmd::Link,
    Cmd::Unlink,
    Cmd::HoldLonger,
    Cmd::HoldShorter,
    Cmd::InsertFrame,
    Cmd::RemoveFrame,
    Cmd::MoveEarlier,
    Cmd::MoveLater,
];

const TEXT_KEYS: [Key; 12] = [
    Key::A,
    Key::Z,
    Key::C,
    Key::X,
    Key::V,
    Key::Enter,
    Key::Backspace,
    Key::Delete,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
];

fn typing_passes(e: &egui::Event) -> bool {
    match e {
        egui::Event::Key {
            key,
            modifiers,
            pressed: true,
            ..
        } => {
            let function = matches!(
                key,
                Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8
            );
            (modifiers.command || function) && !TEXT_KEYS.contains(key)
        }
        _ => false,
    }
}

fn undo_key(e: &egui::Event) -> bool {
    matches!(e, egui::Event::Key { key: Key::Z, modifiers, pressed: true, .. } if modifiers.command && !modifiers.shift)
}

impl Editor {
    fn drawing_here(&self) -> Option<(klad_core::doc::Cel, u32)> {
        self.here().and_then(|(_, c)| c)
    }

    fn carries_no_floods(&self) -> bool {
        let Some(span) = self.timeline.span.as_ref() else {
            return false;
        };
        let doc = &self.scene.bundle.doc;
        let cel = span
            .rows
            .first()
            .and_then(|layer| doc.layer(layer))
            .and_then(|l| l.cel_at(span.from))
            .map(|c| c.id.clone());
        cel.filter(|c| self.scene.knows_marks(c)).is_some_and(|c| {
            !self
                .scene
                .marks_of(&c)
                .iter()
                .filter_map(klad_core::stroke::Mark::as_fill)
                .any(|f| matches!(f.source, klad_core::fill::FillSource::Seed { .. }))
        })
    }

    pub(super) fn hand_of_def(def: &klad_core::brushes::BrushDef) -> Hand {
        match klad_core::attach::modifier(def) {
            Some(klad_core::attach::Modifier::Erase) => Hand::Eraser,
            Some(_) => Hand::Smudge,
            None => Hand::Paint,
        }
    }

    pub(super) fn hand_of(&self, brush: &str) -> Hand {
        match self.brushes.def(brush) {
            _ if brush == "eraser" => Hand::Eraser,
            Some(def) => Self::hand_of_def(def),
            None => Hand::Paint,
        }
    }

    pub(super) fn take_up(&mut self, brush: &str) {
        let (from, to) = (self.hand_of(&self.brush), self.hand_of(brush));
        match from {
            Hand::Paint => self.previous_brush = self.brush.clone(),
            Hand::Smudge => self.previous_smudge = self.brush.clone(),
            Hand::Eraser => {}
        }
        if from != to {
            self.hand_sizes.insert(from, (self.size, self.pixel_size));
            if let Some((size, pixel)) = self.hand_sizes.get(&to).copied() {
                self.size = size;
                self.pixel_size = pixel;
            }
        }
        match to {
            Hand::Paint => self.previous_brush = brush.to_string(),
            Hand::Smudge => self.previous_smudge = brush.to_string(),
            Hand::Eraser => {}
        }
        self.pick(brush);
    }

    pub(super) fn active_paint(&self) -> bool {
        self.scene.active_layer().is_some_and(|l| l.kind() == LayerKind::Paint)
    }

    fn timeline_edit(&self) -> Option<String> {
        if self.timeline.player.is_some() {
            return Some("stop playback first (Return)".into());
        }
        if self.holding_frame_keys() {
            return Some("let go of Q or W first".into());
        }
        if self.busy() {
            return Some("finish the stroke or drag first".into());
        }
        None
    }

    pub(super) fn on_timeline(&self) -> bool {
        let layout = &self.settings.layout;
        self.focus == Focus::Timeline && layout.shows_timeline() && !layout.timeline_folded
    }

    pub(super) fn for_focus(&self, cmd: Cmd) -> Cmd {
        match (self.on_timeline(), cmd) {
            (true, Cmd::Copy) => Cmd::CopyCells,
            (true, Cmd::Cut) => Cmd::CutCells,
            (true, Cmd::Paste) if self.cells_last || (self.clipboard.is_none() && self.shape_clip.is_none()) => {
                Cmd::PasteCells
            }
            (true, Cmd::DuplicateInPlace) => Cmd::Duplicate,
            (true, Cmd::Delete) => Cmd::DeleteDrawing,
            (true, Cmd::SelectAll) => Cmd::SelectAllFrames,
            (true, Cmd::EyedropperTool) => Cmd::InsertFrame,
            _ => cmd,
        }
    }

    fn timeline_key(&self, cmd: Cmd) -> Option<String> {
        (!self.on_timeline() && TIMELINE_KEYS.contains(&cmd)).then(|| {
            let layout = &self.settings.layout;
            let first = match (layout.shows_timeline(), layout.timeline_folded) {
                (true, false) => "click a frame in the timeline first",
                (true, true) => "open the timeline with the arrow at its left and click a frame first",
                (false, _) => "show the timeline (Window > Timeline) and click a frame first",
            };
            format!(
                "{} is a timeline key ({}): {first}, or use Frame > {}",
                self.bindings.label(cmd),
                cmd.spec().name,
                cmd.menu()
            )
        })
    }

    pub(super) fn say_saved(&mut self) {
        let at = crate::places::tilde(&self.scene.bundle.root);
        self.say(
            Tone::Done,
            format!("nothing to save: klad writes every change into the drawing as you make it. This drawing is {at}"),
        );
    }

    pub(super) fn can_run(&self, cmd: Cmd) -> Option<String> {
        let cmd = self.for_focus(cmd);
        let spec = cmd.spec();
        if spec.is_hold() {
            return Some(format!("{}: {}", spec.name, self.bindings.label(cmd)));
        }
        let layer = self.scene.active_layer();
        let pick_layer = || Some("pick a layer in the timeline or the layers panel first".to_string());
        let mask = layer.and_then(|l| l.mask.as_deref());
        let picked = self.picked.is_some() && self.on_marks();
        let need_strokes = || (!picked).then(|| "select strokes with S first".to_string());
        let direct = self.direct.as_ref();
        let span = self.timeline.span.as_ref();
        let need_span = || {
            span.is_none()
                .then(|| "select frames first: drag over them in the timeline".to_string())
        };
        let clip = self.current_clip();
        let need_clip = || {
            clip.is_none()
                .then(|| "no clip here: click a clip's bar above the frame numbers".to_string())
        };
        let editing = self.busy().then(|| "finish the stroke or drag first".to_string());
        let spanned = matches!(cmd, Cmd::Duplicate | Cmd::DeleteDrawing | Cmd::CutCells) && span.is_some();
        if let Some(locked) = layer.filter(|l| l.locked && ON_THE_DRAWING.contains(&cmd) && !spanned) {
            return Some(super::lock::Locked(vec![locked.name.clone()]).to_string());
        }
        if matches!(cmd, Cmd::SelectAll | Cmd::TransformLayer)
            && self.selected().is_none()
            && let Some(why) = self.take_target()
        {
            return Some(why);
        }
        if crate::commands::DEVELOPER.contains(&cmd) && !self.settings.developer {
            return Some(
                "the numbers are a developer tool: turn on developer tools in Settings > Layout first".to_string(),
            );
        }
        match cmd {
            Cmd::GetKlad => (!crate::trial::on()).then(|| "this is the full klad: there is nothing to buy".to_string()),
            Cmd::Undo | Cmd::Redo => editing,
            Cmd::CloseDocument => (!self.jobs.is_empty())
                .then(|| "wait for the running jobs, or cancel them in the status line".to_string())
                .or(editing),
            Cmd::Delete => match self.tool {
                Tool::Note => self
                    .note_open
                    .is_none()
                    .then(|| "right click a note's pin with N to select it first".to_string()),
                Tool::Strokes => need_strokes(),
                _ if picked => None,
                Tool::Direct => direct
                    .filter(|d| !d.points.is_empty())
                    .is_none()
                    .then(|| "select points with A first".to_string()),
                _ => self
                    .selection
                    .is_none()
                    .then(|| "select a shape or strokes with V first".to_string()),
            }
            .or(editing),
            Cmd::BringToFront | Cmd::BringForward | Cmd::SendBackward | Cmd::SendToBack => self.can_arrange(),
            Cmd::ClearGuides => {
                let g = &self.scene.bundle.doc.guides;
                (g.x.is_empty() && g.y.is_empty()).then(|| "there are no guides: drag one out of a ruler (cmd R shows them)".to_string())
            }
            Cmd::CropToSelection => match self.selected() {
                Some(Selected::Strokes | Selected::Shape(_)) => editing,
                _ => Some("select strokes (S) or shapes (V) first: the canvas becomes their box".to_string()),
            },
            Cmd::Trim
            | Cmd::CanvasRight
            | Cmd::CanvasLeft
            | Cmd::Canvas180
            | Cmd::CanvasFlipLevel
            | Cmd::CanvasFlipUpright
            | Cmd::CropTool => editing.or_else(|| self.timeline_edit()),
            Cmd::Ungroup => match layer {
                Some(l) if l.kind() == LayerKind::Group => None,
                _ => Some("pick a group in the layers panel first".to_string()),
            },
            Cmd::MergeDown | Cmd::LayerUp | Cmd::LayerDown | Cmd::ExportLayer => match layer {
                Some(_) if !self.scene.active_is_mask() => None,
                Some(_) => Some("this is the layer's mask: pick the layer itself".to_string()),
                None => pick_layer(),
            },
            Cmd::MergeSelected => (self.chosen_layers().len() < 2)
                .then(|| "select two layers or more: cmd click their rows in the layers panel".to_string()),
            Cmd::CopyLook => match self.selected() {
                Some(Selected::Shape(_)) => None,
                _ => Some("select a shape with V first: its fill, outline and opacity are copied".to_string()),
            },
            Cmd::PasteLook => match (self.look_from.is_some(), self.selected()) {
                (false, _) => Some("copy a shape's look first: select it with V and press alt cmd C".to_string()),
                (true, Some(Selected::Shape(_))) => editing,
                _ => Some("select the shapes to give the look to with V first".to_string()),
            },
            Cmd::Unite | Cmd::SubtractShapes | Cmd::Intersect | Cmd::Exclude => self.can_combine().or(editing),
            Cmd::Copy | Cmd::Cut | Cmd::MoveToNewLayer => match self.selected() {
                Some(Selected::Strokes | Selected::Shape(_)) => editing,
                _ => Some("select strokes (S) or a shape (V) first".to_string()),
            },
            Cmd::Paste => match (self.clipboard.is_some() || self.shape_clip.is_some(), self.drag.is_some()) {
                (false, _) => Some("nothing is copied yet: select strokes or a shape and press cmd C".into()),
                (_, true) => Some("finish the drag first".into()),
                _ => None,
            },
            Cmd::Save => None,
            Cmd::WeightPaint | Cmd::WeightAdd | Cmd::WeightRemove | Cmd::WeightSmooth | Cmd::PickWeight => {
                (self.tool != Tool::Bone || self.bones.mode != super::bones::Mode::Weights)
                    .then(|| "these are for the bone tool's weights: press the bone tool, then weights".to_string())
            }
            Cmd::RevertDrawing => (!klad_core::drawings::has_opened(&self.scene.bundle.root))
                .then(|| "klad has no copy of how the drawing was when it was opened".to_string()),
            Cmd::SelectAllFrames => self.timeline_edit(),
            Cmd::TransformLayer => self
                .scene
                .active_layer()
                .filter(|l| l.kind() != klad_core::doc::Kind::Adjust)
                .is_none()
                .then(|| "pick a layer or group with something on it".to_string()),
            Cmd::SelectSameColour => match self.scene.on_grid() {
                false => {
                    Some("make a pixel layer active first: it selects pixel marks by their palette colour".to_string())
                }
                true => self
                    .scene
                    .active_marks()
                    .is_empty()
                    .then(|| "this drawing has no pixels yet".to_string()),
            },
            Cmd::SelectAll if self.settings.pick_all_layers => (self.scene.active_marks().is_empty()
                && self
                    .pick_cels(true)
                    .iter()
                    .all(|(_, cel)| self.scene.marks_of(cel).is_empty()))
            .then(|| "no visible, unlocked layer has strokes on this frame".to_string()),
            Cmd::SelectAll => (!self.active_paint() || self.scene.active_marks().is_empty())
                .then(|| "the active layer has no strokes on this frame".to_string()),
            Cmd::Thinner | Cmd::Thicker if self.scene.on_grid() => {
                Some("pixel marks have no width to change: the pencil's size sets it for new ones".to_string())
            }
            Cmd::Recolour | Cmd::Thinner | Cmd::Thicker => need_strokes().or(editing),
            Cmd::NextDrawing => (!self.drawing_starts().iter().any(|f| *f > self.scene.frame))
                .then(|| "no later drawing on the active layer".to_string()),
            Cmd::PrevDrawing => (!self.drawing_starts().iter().any(|f| *f < self.scene.frame))
                .then(|| "no earlier drawing on the active layer".to_string()),
            Cmd::ShadeLighter | Cmd::ShadeDarker => match self.scene.on_grid() {
                true => need_strokes().or(editing),
                false => {
                    Some("select pixel marks on a pixel layer first: they step along their colour's ramp".to_string())
                }
            },
            Cmd::PixelOutline => match (self.scene.on_grid(), self.scene.active_marks().is_empty()) {
                (false, _) => Some("make a pixel layer active first".to_string()),
                (true, true) => Some("this drawing has no pixels to outline yet".to_string()),
                (true, false) => editing,
            },
            Cmd::AttachedOnly => need_strokes()
                .or_else(|| {
                    (self.attached_count() == 0)
                        .then(|| "no eraser, smudge or blend is attached to the selected strokes".to_string())
                })
                .or(editing),
            Cmd::Detach => need_strokes()
                .or_else(|| {
                    (!self.detachable())
                        .then(|| "no eraser, smudge or blend is attached to the selected strokes".to_string())
                })
                .or(editing),
            Cmd::FillShape | Cmd::OutlineShape => self
                .recolourable()
                .is_none()
                .then(|| "select a rectangle, ellipse, path or text with V first".to_string())
                .or(editing),
            Cmd::NoFill | Cmd::NoOutline => match (self.recolourable(), self.undyeable(cmd == Cmd::NoOutline).is_empty()) {
                (_, false) => None,
                (None, true) => Some("select a rectangle, ellipse, path or text with V first".to_string()),
                (Some(_), true) if cmd == Cmd::NoFill => Some("the selected shape has no fill already".to_string()),
                (Some(_), true) => Some("the selected shape has no outline already".to_string()),
            }
            .or(editing),
            Cmd::SoloLayer => match layer {
                None => pick_layer(),
                Some(_) if self.scene.active_is_mask() => Some("this is a mask: pick the layer it masks".to_string()),
                Some(_) => editing,
            },
            Cmd::FlipH | Cmd::FlipV | Cmd::TurnLeft90 | Cmd::TurnRight90 | Cmd::DuplicateInPlace => {
                match self.selected() {
                    Some(Selected::Strokes | Selected::Shape(_)) => editing,
                    _ => Some("select strokes (S) or a shape (V) first".to_string()),
                }
            }
            Cmd::AlignLeft
            | Cmd::AlignCentre
            | Cmd::AlignRight
            | Cmd::AlignTop
            | Cmd::AlignMiddle
            | Cmd::AlignBottom => match self.selected() {
                Some(Selected::Shape(_)) => editing,
                _ => Some("select a shape with V first; shift click adds more".to_string()),
            },
            Cmd::DistributeAcross | Cmd::DistributeDown => match self.selected() {
                Some(Selected::Shape(_)) if self.shapes().len() >= 3 => editing,
                _ => {
                    Some("select three shapes or more with V: shift click adds one, a lasso takes several".to_string())
                }
            },
            Cmd::NudgeLeft | Cmd::NudgeRight | Cmd::NudgeUp | Cmd::NudgeDown => match self.selected() {
                Some(_) => editing.or(self
                    .path_commit
                    .as_ref()
                    .map(|_| "the last edit is being written: try again in a moment".to_string())),
                None => Some("select strokes (S), a shape (V) or points (A) first".to_string()),
            },
            Cmd::FlipView | Cmd::ResetRotation => self
                .view
                .is_none()
                .then(|| "the canvas is not shown yet: wait a moment".to_string()),
            Cmd::UpdateSwatch => {
                let picked = self.swatch_picked.and_then(|at| self.scene.bundle.doc.palette.get(at));
                match picked {
                    None => Some("click a colour in the palette first, then change the colour".to_string()),
                    Some(swatch) if swatch.color.eq_ignore_ascii_case(&crate::color::hex(self.color)) => {
                        Some("the palette colour already is this colour: change the colour first".to_string())
                    }
                    Some(_) => editing,
                }
            }
            Cmd::WrapCanvas => editing,
            Cmd::CheckPixels if self.checks.pixels.is_none() && !self.scene.on_grid() => {
                Some("pick a pixel layer first: the check reads pixel art".to_string())
            }
            Cmd::NewVariant => match self.scene.bundle.doc.all_layers().iter().any(|l| l.pixel()) {
                true => editing,
                false => Some(
                    "palette variants recolour pixel layers, and this drawing has none: Layer > New pixel layer"
                        .to_string(),
                ),
            },
            Cmd::NextVariant if self.scene.bundle.doc.variants.is_empty() => {
                Some("the drawing has no palette variants yet: make one with new variant".to_string())
            }
            Cmd::NextVariant => editing,
            Cmd::RenameVariant | Cmd::RemoveVariant if self.scene.bundle.doc.variants.shown.is_empty() => Some(
                match self.scene.bundle.doc.variants.is_empty() {
                    true => "the drawing has no palette variants yet: make one with new variant",
                    false => "the palette itself is shown: show a variant first",
                }
                .to_string(),
            ),
            Cmd::RenameVariant if self.swatch_name.trim().is_empty() => {
                Some("type the new name in the name field first".to_string())
            }
            Cmd::RenameVariant | Cmd::RemoveVariant => editing,
            Cmd::PixelGrid => (!self.scene.bundle.doc.pixel_art())
                .then(|| "this drawing has no pixel layer: Layer > New pixel layer adds one".to_string()),
            Cmd::Corner | Cmd::Smooth => direct
                .filter(|d| !d.points.is_empty())
                .is_none()
                .then(|| "select points with A first".to_string())
                .or(self
                    .path_commit
                    .as_ref()
                    .map(|_| "the last edit is being written: try again in a moment".to_string())),
            Cmd::Simplify => direct
                .is_none()
                .then(|| "pick a shape with A first".to_string())
                .or(self
                    .path_commit
                    .as_ref()
                    .map(|_| "the last edit is being written: try again in a moment".to_string())),
            Cmd::MakePath if self.text_node().is_some() => None,
            Cmd::MakePath => match direct.and_then(|d| self.scene.bundle.doc.item(&d.node)) {
                Some(klad_core::doc::Item::Node(_, _, n)) if matches!(n.shape, Shape::Path { .. }) => {
                    Some("it is a path already".into())
                }
                Some(_) => None,
                None => Some("pick a rect or ellipse with A first".into()),
            },
            Cmd::ToggleClip if self.scene.active_is_mask() => {
                Some("a mask cannot be clipped: clip the layer it masks".to_string())
            }
            Cmd::ToggleVisible | Cmd::ToggleLocked | Cmd::ToggleClip => layer.is_none().then(pick_layer).flatten(),
            Cmd::ToggleLockAlpha => match layer {
                None => pick_layer(),
                Some(l) if l.kind() != LayerKind::Paint => Some("only paint layers lock their alpha".into()),
                _ => None,
            },
            Cmd::AddMask | Cmd::AddMaskHiding => match layer {
                None => pick_layer(),
                Some(_) if self.scene.active_is_mask() => Some("this is a mask already".into()),
                Some(l) if l.mask.is_some() => Some(format!("{} has a mask already", l.name)),
                _ => None,
            },
            Cmd::PaintMask | Cmd::ToggleMask | Cmd::RemoveMask | Cmd::TintMask => {
                match (mask.is_some(), self.scene.active_is_mask()) {
                    (_, true) if cmd == Cmd::PaintMask => Some("you are painting on the mask".into()),
                    (false, false) => Some("the active layer has no mask".into()),
                    _ => None,
                }
            }
            Cmd::BackToLayer => (!self.scene.active_is_mask()).then(|| "you are not painting on a mask".to_string()),
            Cmd::OnionLayer => match layer {
                None => pick_layer(),
                Some(l) if matches!(l.kind(), LayerKind::Paint | LayerKind::Vector) => None,
                Some(_) => Some("only paint and vector layers have an onion".into()),
            },
            Cmd::NewDrawing | Cmd::NewDrawingAfter | Cmd::InsertFrame | Cmd::InsertFrameAll => {
                self.timeline_edit().or_else(|| match self.here() {
                    None => Some("pick a paint or vector layer first".to_string()),
                    Some((_, Some((cel, _)))) if cmd == Cmd::NewDrawing && cel.frame == self.scene.frame => Some(
                        "this frame has a drawing already: shift K makes the next one after it".to_string(),
                    ),
                    Some(_) => None,
                })
            }
            Cmd::Duplicate | Cmd::DeleteDrawing => self.timeline_edit().or_else(|| {
                (span.is_none() && self.drawing_here().is_none())
                    .then(|| "no drawing on this frame of the active layer".to_string())
            }),
            Cmd::Unlink => self.timeline_edit().or_else(|| {
                self.drawing_here()
                    .filter(|(c, _)| c.link.is_some())
                    .is_none()
                    .then(|| "this frame does not show a link".to_string())
            }),
            Cmd::Link => self.timeline_edit().or_else(|| {
                layer
                    .filter(|l| l.cels().iter().any(|c| c.link.is_none()) && l.kind() != LayerKind::Group)
                    .is_none()
                    .then(|| "the active layer has no drawings to show".to_string())
            }),
            Cmd::HoldLonger => self.timeline_edit().or_else(|| {
                self.drawing_here()
                    .is_none()
                    .then(|| "no drawing on this frame".to_string())
            }),
            Cmd::HoldShorter => self.timeline_edit().or_else(|| match self.drawing_here() {
                None => Some("no drawing on this frame".into()),
                Some((cel, end)) if end != OPEN && end - cel.frame <= 1 => {
                    Some("this drawing already shows for one frame; delete it instead".to_string())
                }
                _ => None,
            }),
            Cmd::RemoveFrame | Cmd::RemoveFrameAll => self.timeline_edit().or_else(|| {
                if layer.is_none() {
                    pick_layer()
                } else {
                    (self.scene.bundle.doc.timeline.frames == 1)
                        .then(|| "the timeline has one frame: insert a frame first (I)".to_string())
                }
            }),
            Cmd::NewPaintLayer
            | Cmd::NewPixelLayer
            | Cmd::NewVectorLayer
            | Cmd::NewGroupLayer
            | Cmd::NewBonesLayer
            | Cmd::NewAdjustLayer
            | Cmd::NewMapLayer => self.timeline_edit(),
            Cmd::MakeMapLayer => match layer {
                None => pick_layer(),
                Some(_) if self.scene.active_is_mask() => Some("a mask stays a mask: pick the layer itself".into()),
                Some(l) if l.map.is_some() => Some(format!(
                    "{} is a map layer already: its layer settings switch what it draws",
                    l.name
                )),
                Some(l) if !matches!(l.kind(), LayerKind::Paint | LayerKind::Vector) => {
                    Some("only paint and vector layers can draw a map".into())
                }
                _ => self.timeline_edit(),
            },
            Cmd::MakeColourLayer => match layer {
                None => pick_layer(),
                Some(l) if l.map.is_none() => Some(format!("{} draws colour already", l.name)),
                _ => self.timeline_edit(),
            },
            Cmd::Unwrap => match self.selection.as_deref().map(|id| self.scene.bundle.doc.item(id)) {
                Some(Some(klad_core::doc::Item::Node(_, _, n))) if n.shape.generates() => None,
                _ => Some("select a repeat, scatter or mirror with V first".to_string()),
            },
            Cmd::MakeRepeat | Cmd::MakeScatter | Cmd::MakeMirror => match &self.selection {
                Some(id) if matches!(self.scene.bundle.doc.item(id), Some(klad_core::doc::Item::Node(..))) => None,
                _ => Some("select a shape with V first".to_string()),
            },
            Cmd::DuplicateLayer | Cmd::GroupLayer | Cmd::RenameLayer => match layer {
                None => pick_layer(),
                Some(_) if self.scene.active_is_mask() => {
                    Some("a mask goes with its layer: pick the layer itself".into())
                }
                _ => self.timeline_edit(),
            },
            Cmd::DeleteLayer => match layer {
                None => pick_layer(),
                Some(_) if self.scene.active_is_mask() => Some("this is a mask: remove the mask instead".into()),
                _ => self.timeline_edit(),
            },
            Cmd::MoveEarlier | Cmd::MoveLater => self.timeline_edit().or_else(|| match self.drawing_here() {
                None => Some("no drawing on this frame of the active layer".into()),
                Some((c, _)) if cmd == Cmd::MoveEarlier && c.frame == 0 => {
                    Some("the drawing starts at frame 0 already".into())
                }
                _ => None,
            }),
            Cmd::CopyCells => span.is_none().then_some(()).and_then(|_| {
                self.drawing_here()
                    .is_none()
                    .then(|| "select frames first: drag over them in the timeline".to_string())
            }),
            Cmd::CutCells => self.timeline_edit().or_else(|| {
                (span.is_none() && self.drawing_here().is_none())
                    .then(|| "select frames first: drag over them in the timeline".to_string())
            }),
            Cmd::PasteCells | Cmd::PasteCellsLinked => match &self.timeline.cells {
                None => Some("copy cells first: select them and copy the cells".into()),
                Some(_) => self.timeline_edit(),
            },
            Cmd::OnOnes | Cmd::OnTwos | Cmd::OnThrees | Cmd::FitFrames | Cmd::Reverse | Cmd::Pingpong => {
                need_span().or_else(|| self.timeline_edit())
            }
            Cmd::Inbetween if self.scene.on_grid() => Some(
                "this is a pixel layer: in-betweens move the points of strokes, and pixels have none. Draw the frames in between"
                    .to_string(),
            ),
            Cmd::Inbetween => need_span()
                .or_else(|| self.timeline_edit())
                .or_else(|| {
                    span.and_then(|s| tweens::keys(&self.scene.bundle.doc, s))
                        .is_none()
                        .then(|| {
                            "select from one drawing to the frame where another starts, on a paint layer".to_string()
                        })
                })
                .or_else(|| {
                    self.tweening().then(|| {
                        "in-betweens are being made: wait for them, or cancel them in the status line".to_string()
                    })
                }),
            Cmd::RedoInbetweens => self
                .tweening()
                .then(|| "in-betweens are being made: wait for them, or cancel them in the status line".to_string())
                .or_else(need_span),
            Cmd::NewClip => (span.is_none() && self.timeline.range.is_none())
                .then(|| "select frames or mark a loop range first".to_string()),
            Cmd::DeleteClip | Cmd::ClipLoops | Cmd::ClipOwnFps => need_clip(),
            Cmd::Refill | Cmd::ShowGaps if !self.active_paint() => {
                Some("pick a paint layer with fills first".to_string())
            }
            Cmd::Refill | Cmd::ShowGaps if self.scene.active_is_mask() => {
                Some("a mask has no lines or fills: pick the layer it masks".to_string())
            }
            Cmd::Refill | Cmd::ShowGaps if self.drawing_here().is_none() => {
                Some("no drawing on this frame of the active layer".to_string())
            }
            Cmd::ShowGaps if self.scene.on_grid() => {
                Some("a pixel layer has no painted lines to look for gaps in".to_string())
            }
            Cmd::ShowGaps if self.scene.active_marks().is_empty() && self.checks.gaps.is_none() => {
                Some("this drawing has no lines yet to look for gaps in".to_string())
            }
            Cmd::FillLike if self.carries_no_floods() => {
                Some("the first selected frame holds no flood fills to carry (lasso fills stay where they are drawn)".to_string())
            }
            Cmd::Refill => self
                .jobs
                .busy(crate::jobs::Tag::Edit)
                .then(|| "a change is being made: try again in a moment".to_string())
                .or(editing),
            Cmd::FillLike => need_span().or_else(|| {
                self.jobs
                    .busy(crate::jobs::Tag::Edit)
                    .then(|| "a change is being made: try again in a moment".to_string())
            }),
            Cmd::ShowGaps => self
                .jobs
                .busy(crate::jobs::Tag::Gaps)
                .then(|| "the gaps are being looked for: wait a moment".to_string()),
            Cmd::CheckMaps if self.checks.maps.is_some() => None,
            Cmd::CheckMaps if self.scene.bundle.doc.maps.is_none() => {
                Some("the light maps are off: turn them on in Window > Light maps first".to_string())
            }
            Cmd::CheckMaps => self
                .jobs
                .busy(crate::jobs::Tag::Maps)
                .then(|| "the light maps are being checked: wait a moment".to_string()),
            Cmd::ShowArcs if self.checks.arcs.is_some() => None,
            Cmd::ShowArcs => self.track().err().map(|e| e.to_string()),
            Cmd::CompareReference => super::compare::reference_image(&self.scene.bundle.root, &self.scene.bundle.doc)
                .is_none()
                .then(|| "add a reference picture first: a picture layer marked as a reference".to_string()),
            Cmd::ExportGodot => {
                if self.jobs.busy(crate::jobs::Tag::Export) {
                    Some("an export is running: wait for it, or cancel it in the status line".into())
                } else {
                    self.godot_folder()
                        .is_empty()
                        .then(|| "choose the Godot folder first: File > Export > Godot…".to_string())
                }
            }
            Cmd::Play => self.busy().then(|| "finish the stroke or drag first".to_string()),
            _ => None,
        }
    }

    fn tweening(&self) -> bool {
        self.jobs.busy(crate::jobs::Tag::Inbetween)
    }

    pub(crate) fn menu_state(&self) -> crate::menus::Shown {
        crate::menus::Shown {
            off: Cmd::ALL.into_iter().filter(|c| self.can_run(*c).is_some()).collect(),
            on: Cmd::ALL
                .into_iter()
                .filter(|c| c.ticks() && self.is_on(*c) == Some(true))
                .collect(),
        }
    }

    pub(super) fn cuts(&self) -> bool {
        match self.scene.on_grid() {
            true => self.cut_pixels,
            false => self.cut_lasso,
        }
    }

    pub(crate) fn run_later(&mut self, cmd: Cmd) {
        self.queued.push(cmd);
        self.ctx.request_repaint();
    }

    pub(super) fn is_on(&self, cmd: Cmd) -> Option<bool> {
        let layer = self.scene.active_layer();
        let layout = &self.settings.layout;
        let erasing = self.brush == "eraser" || (self.readout.eraser && self.readout.tablet);
        let on = match cmd {
            Cmd::Brush => self.tool == Tool::Brush && !erasing && self.hand_of(&self.brush) != Hand::Smudge,
            Cmd::Eraser => self.tool == Tool::Brush && erasing,
            Cmd::Smudge => self.tool == Tool::Brush && !erasing && self.hand_of(&self.brush) == Hand::Smudge,
            Cmd::FlipView => self.view.is_some_and(|v| v.flip),
            Cmd::PixelGrid => self.settings.pixel_grid,
            Cmd::WrapCanvas => self.scene.bundle.doc.canvas.wrap,
            Cmd::PreviewPane => self.shows_pane(Pane::Preview),
            Cmd::MapsPane => self.shows_pane(Pane::Maps),
            Cmd::LitView => self.maps.show == Some(super::maps::Show::Lit),
            Cmd::MapView => matches!(self.maps.show, Some(super::maps::Show::Map(_))),
            Cmd::ShowOccluders => self.maps.outlines,
            Cmd::CheckMaps => self.checks.maps.is_some(),
            Cmd::Fill => self.tool == Tool::Fill,
            Cmd::EyedropperTool => self.tool == Tool::Eyedropper,
            Cmd::Shapes => self.tool == Tool::Select,
            Cmd::Strokes => self.tool == Tool::Strokes,
            Cmd::Points => self.tool == Tool::Direct,
            Cmd::Pen => self.tool == Tool::Pen,
            Cmd::ShapeTool => self.tool == Tool::Shape,
            Cmd::TextTool => self.tool == Tool::Text,
            Cmd::BoneTool => self.tool == Tool::Bone,
            Cmd::Symmetry => self.mirror.is_some(),
            Cmd::Note => self.tool == Tool::Note,
            Cmd::CutLasso => self.cuts(),
            Cmd::ToggleVisible => layer.is_some_and(|l| l.visible),
            Cmd::ToggleLocked => layer.is_some_and(|l| l.locked),
            Cmd::ToggleClip => layer.is_some_and(|l| l.clip),
            Cmd::ToggleLockAlpha => layer.is_some_and(|l| l.lock_alpha),
            Cmd::ToggleMask => self.mask_of_active().is_some_and(|m| m.visible),
            Cmd::TintMask => self.scene.tint_mask,
            Cmd::OnionLayer => layer.is_some_and(|l| self.scene.onion_marked.contains(&l.id)),
            Cmd::ExposeOnes => self.timeline.on == 1,
            Cmd::ExposeTwos => self.timeline.on == 2,
            Cmd::ExposeThrees => self.timeline.on == 3,
            Cmd::Play => self.timeline.player.is_some(),
            Cmd::LoopRange => self.timeline.range.is_some(),
            Cmd::Prepare => self.buffering.preparing.is_some(),
            Cmd::Onion => self.scene.onion_on,
            Cmd::OnionSettings => self.windows.onion,
            Cmd::EveryLayer => self.timeline.ask.every_layer,
            Cmd::ClipLoops => self.current_clip().is_some_and(|c| c.looping),
            Cmd::ClipOwnFps => self.current_clip().is_some_and(|c| c.fps.is_some()),
            Cmd::HideAll => layout.hidden,
            Cmd::HideDock => !layout.dock,
            Cmd::LayersPane => self.shows_pane(Pane::Layers),
            Cmd::ToolPane => self.shows_pane(Pane::Tool),
            Cmd::BrushPane => self.shows_pane(Pane::Brush),
            Cmd::InspectorPane => self.shows_pane(Pane::Inspector),
            Cmd::NotesPane => self.shows_pane(Pane::Notes),
            Cmd::HistoryPane => self.shows_pane(Pane::History),
            Cmd::Timeline => layout.timeline,
            Cmd::PickAllLayers => self.settings.pick_all_layers,
            Cmd::SoloLayer => self
                .soloed
                .as_ref()
                .is_some_and(|(id, _)| Some(id) == self.scene.active_id().as_ref()),
            Cmd::FirstSteps => self.first.open,
            Cmd::Numbers => layout.numbers,
            Cmd::Settings => self.windows.settings,
            Cmd::About => self.windows.about,
            Cmd::ReportProblem => self.windows.report,
            Cmd::Export => self.exporting(super::export::What::Image),
            Cmd::ExportFrames => self.exporting(super::export::What::Frames),
            Cmd::ExportSheet => self.exporting(super::export::What::Sheet),
            Cmd::ExportGif => self.exporting(super::export::What::Gif),
            Cmd::ExportAseprite => self.exporting(super::export::What::Aseprite),
            Cmd::ExportSvg => self.exporting(super::export::What::Svg),
            Cmd::ExportPdf => self.exporting(super::export::What::Pdf),
            Cmd::ExportVideo => self.exporting(super::export::What::Video),
            Cmd::CanvasWindow => self.windows.canvas,
            Cmd::ShowGrid => {
                let g = &self.scene.bundle.doc.guides;
                g.show_grid && g.grid.is_some()
            }
            Cmd::Snap => self.scene.bundle.doc.guides.snap,
            Cmd::GridWindow => self.windows.grid,
            Cmd::Rulers => self.settings.rulers,
            Cmd::HideGuides => !self.scene.bundle.doc.guides.hidden,
            Cmd::LockGuides => self.scene.bundle.doc.guides.locked,
            Cmd::AssistsWindow => self.windows.assists,
            Cmd::ImportFrames => self.windows.frames,
            Cmd::FollowGuides => {
                let g = &self.scene.bundle.doc.guides;
                g.follow && !g.assists.is_empty()
            }
            Cmd::CropTool => self.cropping.is_some(),
            Cmd::ExportGodotWindow => self.exporting(super::export::What::Godot),
            Cmd::Pixelize => self.windows.pixels,
            Cmd::TileSize => self.windows.tiles,
            Cmd::AddFont => self.windows.font,
            Cmd::PaintOver => self.windows.paintover,
            Cmd::CompareReference => self.windows.compare,
            Cmd::ShowGaps => self.checks.gaps.is_some(),
            Cmd::CheckPixels => self.checks.pixels.is_some(),
            Cmd::ShowParts => self.checks.parts,
            Cmd::ShowArcs => self.checks.arcs.is_some(),
            Cmd::BrushWindow => self.windows.brush,
            Cmd::MessageLog => self.windows.log,
            Cmd::Spin => self.spin,
            Cmd::Link => self.windows.link,
            Cmd::ConnectAgent => self.windows.connect,
            _ => return None,
        };
        let other_tool =
            self.cropping.is_some() && cmd != Cmd::CropTool && cmd.spec().group == crate::commands::Group::Tools;
        Some(on && !other_tool)
    }

    fn mask_of_active(&self) -> Option<&klad_core::doc::Layer> {
        match self.scene.active_is_mask() {
            true => self.scene.active_layer(),
            false => self.scene.active_layer().and_then(|l| l.mask.as_deref()),
        }
    }

    fn owner_path(&self) -> Vec<usize> {
        match self.scene.active.last() {
            Some(&MASK) => self.scene.active[..self.scene.active.len() - 1].to_vec(),
            _ => self.scene.active.clone(),
        }
    }

    fn set_active(&mut self, key: &str, value: serde_json::Value) -> Result<()> {
        let Some(id) = self.scene.active_id() else {
            return Ok(());
        };
        self.set(&id, vec![(key.to_string(), value)])
    }

    pub(super) fn shows_pane(&self, pane: Pane) -> bool {
        self.settings.layout.shows(pane) && !self.folded_for_room.contains(&pane)
    }

    pub(super) fn show_pane(&mut self, pane: Pane) {
        if !self.shows_pane(pane) {
            self.pane(pane);
        }
    }

    fn pane(&mut self, pane: Pane) {
        if self.settings.layout.shows(pane) && self.folded_for_room.contains(&pane) {
            self.dock_kept = Some(pane);
            self.folded_for_room.retain(|p| *p != pane);
            return;
        }
        self.settings.layout.toggle(pane);
        self.settings_dirty = true;
        if !self.settings.layout.shows(pane) {
            return;
        }
        self.give_room(pane);
    }

    pub(super) fn give_room(&mut self, pane: Pane) {
        self.dock_kept = Some(pane);
        self.folded_for_room.retain(|p| *p != pane);
        let folded = self.settings.layout.make_room(pane, self.dock_room);
        if !folded.is_empty() {
            self.settings_dirty = true;
            let names: Vec<String> = folded.iter().map(|p| p.title().to_string()).collect();
            self.say(
                Tone::Info,
                format!(
                    "folded {} to make room for {}",
                    super::lock::and_list(&names),
                    pane.title()
                ),
            );
        }
    }

    fn retime(&mut self, how: Retime) -> Result<()> {
        self.span_action(SpanAction::Retime(how))
    }

    pub(super) fn invoke(&mut self, cmd: Cmd) -> Result<()> {
        self.follow_the_folder_between_acts()?;
        let cmd = self.for_focus(cmd);
        if let Some(reason) = self.can_run(cmd) {
            self.say(Tone::Refused, reason);
            return Ok(());
        }
        let id = cmd.spec().id.to_string();
        let recent = &mut self.settings.recent_commands;
        if recent.first() != Some(&id) {
            recent.retain(|r| *r != id);
            recent.insert(0, id);
            recent.truncate(RECENT);
            self.settings_dirty = true;
        }
        self.run(cmd)
    }

    pub(super) fn recent_commands(&self) -> Vec<Cmd> {
        self.settings
            .recent_commands
            .iter()
            .filter_map(|id| Cmd::find(id))
            .collect()
    }

    fn run(&mut self, cmd: Cmd) -> Result<()> {
        if cmd.spec().group == crate::commands::Group::Tools && cmd != Cmd::CropTool && self.cropping.is_some() {
            self.cropping = None;
        }
        let area = self.canvas_rect.size();
        let frame = self.shown_frame();
        let last = self.scene.bundle.doc.timeline.frames - 1;
        match cmd {
            Cmd::Brush => {
                self.tool = Tool::Brush;
                if self.hand_of(&self.brush) != Hand::Paint {
                    let back = self.previous_brush.clone();
                    self.take_up(&back);
                }
            }
            Cmd::Eraser => {
                self.tool = Tool::Brush;
                let back = match self.brush == "eraser" {
                    true => self.previous_brush.clone(),
                    false => "eraser".to_string(),
                };
                self.take_up(&back);
            }
            Cmd::Smudge => {
                self.tool = Tool::Brush;
                let next = match self.hand_of(&self.brush) {
                    Hand::Smudge => self.previous_brush.clone(),
                    _ => self.previous_smudge.clone(),
                };
                self.take_up(&next);
            }
            Cmd::Fill => self.tool = Tool::Fill,
            Cmd::EyedropperTool => self.tool = Tool::Eyedropper,
            Cmd::Shapes => self.tool = Tool::Select,
            Cmd::Strokes => self.tool = Tool::Strokes,
            Cmd::Points => self.tool = Tool::Direct,
            Cmd::Pen => self.tool = Tool::Pen,
            Cmd::ShapeTool => self.tool = Tool::Shape,
            Cmd::TextTool => self.tool = Tool::Text,
            Cmd::BoneTool => self.tool = Tool::Bone,
            Cmd::Symmetry => {
                self.mirror = match self.mirror {
                    Some(_) => None,
                    None => Some(self.scene.size().0 as f32 / 2.0),
                }
            }
            Cmd::MakeRepeat => self.wrap("repeat")?,
            Cmd::MakeScatter => self.wrap("scatter")?,
            Cmd::MakeMirror => self.wrap("mirror")?,
            Cmd::Unwrap => self.unwrap()?,
            Cmd::ImportPicture if crate::picker::NATIVE => self.choose_picture(),
            Cmd::ImportPicture => self.windows.import = !self.windows.import,
            Cmd::Pixelize => self.windows.pixels = !self.windows.pixels,
            Cmd::TileSize => {
                self.windows.tiles = !self.windows.tiles;
                if let Some(tile) = self.scene.bundle.doc.canvas.tile {
                    self.tile_size = tile;
                }
            }
            Cmd::LoadPalette => self.windows.palettes = !self.windows.palettes,
            Cmd::NewVariant => {
                let typed = self.swatch_name.trim().to_string();
                let doc = &self.scene.bundle.doc;
                let taken =
                    |name: &str| klad_core::doc::Variants::key(name).is_empty() || doc.variants.find(name).is_some();
                let name = match typed.is_empty() || taken(&typed) {
                    false => typed,
                    true => (doc.variants.sets.len() + 2..)
                        .map(|n| format!("variant {n}"))
                        .find(|n| !taken(n))
                        .unwrap_or(typed),
                };
                self.swatch_name.clear();
                self.apply(vec![Op::Palette(PaletteEdit::NewVariant { name })])?;
            }
            Cmd::NextVariant => {
                let doc = &self.scene.bundle.doc;
                let names = doc.variant_names();
                let at = names.iter().position(|n| *n == doc.shown_variant()).unwrap_or(0);
                let name = names[(at + 1) % names.len()].to_string();
                self.apply(vec![Op::Palette(PaletteEdit::Variant { name })])?;
            }
            Cmd::RenameVariant => {
                let edit = PaletteEdit::RenameVariant {
                    name: self.scene.bundle.doc.variants.shown.clone(),
                    to: self.swatch_name.trim().to_string(),
                };
                self.apply(vec![Op::Palette(edit)])?;
                self.swatch_name.clear();
            }
            Cmd::RemoveVariant => {
                let name = self.scene.bundle.doc.variants.shown.clone();
                self.apply(vec![Op::Palette(PaletteEdit::RemoveVariant { name })])?;
            }
            Cmd::UpdateSwatch => {
                if let Some(at) = self.swatch_picked {
                    let edit = PaletteEdit::Recolour {
                        key: at.to_string(),
                        color: crate::color::hex(self.color),
                    };
                    self.apply(vec![Op::Palette(edit)])?;
                }
            }
            Cmd::AddRamp => {
                let typed = self.swatch_name.trim().to_string();
                let doc = &self.scene.bundle.doc;
                let taken = |name: &str| {
                    doc.palette
                        .iter()
                        .any(|s| s.ramp == name || s.name.starts_with(&format!("{name}-")))
                };
                let name = match typed.is_empty() || taken(&typed) {
                    false => typed,
                    true => {
                        let stem = if typed.is_empty() { "ramp".to_string() } else { typed };
                        (2..)
                            .map(|n| format!("{stem} {n}"))
                            .chain(std::iter::once(stem.clone()))
                            .find(|n| !taken(n))
                            .unwrap_or(stem)
                    }
                };
                let swatches = klad_core::palettes::ramp_swatches(&name, &crate::color::hex(self.color), 5)?;
                let keys = swatches.iter().map(|s| s.color.clone()).collect();
                self.swatch_name.clear();
                self.apply(vec![
                    Op::Palette(PaletteEdit::Load { swatches }),
                    Op::Palette(PaletteEdit::Ramp { name, keys }),
                ])?;
            }
            Cmd::Parallax | Cmd::LightPreview => {}
            Cmd::MapView => self.next_map(),
            Cmd::LitView => self.toggle_lit(),
            Cmd::ShowOccluders => self.maps.outlines = !self.maps.outlines,
            Cmd::CheckMaps => self.check_maps(),
            Cmd::Note => self.tool = Tool::Note,
            Cmd::Smaller if self.scene.on_grid() => self.pixel_size = self.pixel_size.saturating_sub(1).max(1),
            Cmd::Bigger if self.scene.on_grid() => {
                self.pixel_size = (self.pixel_size + 1).min(klad_core::pixel::MAX_SIZE)
            }
            Cmd::Smaller => self.size = (self.size / 1.25).max(0.5),
            Cmd::Bigger => self.size = (self.size * 1.25).min(800.0),
            Cmd::Fit => {
                self.view = Some(self.fitted(area));
                self.fitted_to = Some(area);
                self.zoom_wanted = None;
            }
            Cmd::ZoomIn | Cmd::ZoomOut => {
                self.zoom_wanted = None;
                let ppp = self.ctx.pixels_per_point();
                let pixels = self.scene.bundle.doc.pixel_art();
                if let Some(view) = self.view.as_mut() {
                    let inwards = cmd == Cmd::ZoomIn;
                    let px = view.zoom * ppp;
                    let target = match (pixels && px >= 1.0, inwards) {
                        (true, true) => (px.floor() + 1.0).min(64.0) / ppp,
                        (true, false) => (px.ceil() - 1.0).max(1.0) / ppp,
                        (false, true) => view.zoom * ZOOM_STEP,
                        (false, false) => view.zoom / ZOOM_STEP,
                    };
                    view.zoom_at(target / view.zoom, area / 2.0, area);
                }
            }
            Cmd::ActualSize => {
                self.zoom_wanted = None;
                let ppp = self.ctx.pixels_per_point();
                if let Some(view) = self.view.as_mut() {
                    view.zoom_at(1.0 / (view.zoom * ppp), area / 2.0, area);
                }
            }
            Cmd::TurnRight | Cmd::TurnLeft => {
                if let Some(view) = self.view.as_mut() {
                    let to = crate::view::next_turn(view.angle, cmd == Cmd::TurnRight);
                    view.rotate_at(to - view.angle, area / 2.0, area);
                }
            }
            Cmd::Undo => self.step(Stack::Undo)?,
            Cmd::Redo => self.step(Stack::Redo)?,
            Cmd::Delete => match self.tool {
                Tool::Note => self.remove_open_pin()?,
                _ if self.on_marks() => self.edit_picked(LassoAction::Remove)?,
                Tool::Direct => {
                    let points: Vec<usize> = self
                        .direct
                        .as_ref()
                        .map_or(Vec::new(), |d| d.points.iter().copied().collect());
                    self.commit_path(PathEdit::Remove { points })?;
                }
                _ => self.remove_shapes()?,
            },
            Cmd::Cut => self.cut_picked()?,
            Cmd::BringToFront | Cmd::BringForward | Cmd::SendBackward | Cmd::SendToBack => {
                if let Some(to) = super::arrange::order_of(cmd) {
                    self.arrange(to)?;
                }
            }
            Cmd::CutCells => self.cut_selected_cells()?,
            Cmd::Deselect => {
                self.timeline.span = None;
                match self.tool {
                    Tool::Strokes => self.picked = None,
                    Tool::Direct => self.direct = None,
                    Tool::Select => {
                        self.selection = None;
                        self.group.clear();
                        self.picked = None;
                    }
                    _ => self.selection = None,
                }
                self.note_at = None;
                self.lasso = None;
                self.point_drag = None;
            }
            Cmd::Copy => {
                let ctx = self.ctx.clone();
                self.copy_picked(&ctx);
            }
            Cmd::Paste => self.paste()?,
            Cmd::MoveToNewLayer => self.move_to_new_layer()?,
            Cmd::Save => self.say_saved(),
            Cmd::SaveCopy => self.ask_name(super::drawingfile::Ask::SaveCopy),
            Cmd::RenameDrawing => self.ask_name(super::drawingfile::Ask::Rename),
            Cmd::DuplicateDrawing => {
                self.duplicate_drawing()?;
            }
            Cmd::RevertDrawing => self.revert_drawing()?,
            Cmd::NextOpen => self.wants = Some(super::Want::Cycle(1)),
            Cmd::WeightPaint => self.weight_mode(klad_core::rig::Mode::Paint),
            Cmd::WeightAdd => self.weight_mode(klad_core::rig::Mode::Add),
            Cmd::WeightRemove => self.weight_mode(klad_core::rig::Mode::Remove),
            Cmd::WeightSmooth => self.weight_mode(klad_core::rig::Mode::Smooth),
            Cmd::PickWeight => self.pick_weight(),
            Cmd::PreviousOpen => self.wants = Some(super::Want::Cycle(-1)),
            Cmd::SelectAllFrames => self.select_all_frames(),
            Cmd::ExportFrames => self.open_export(super::export::What::Frames),
            Cmd::ExportSheet => self.open_export(super::export::What::Sheet),
            Cmd::ExportGif => self.open_export(super::export::What::Gif),
            Cmd::ExportAseprite => self.open_export(super::export::What::Aseprite),
            Cmd::ExportSvg => self.open_export(super::export::What::Svg),
            Cmd::ExportPdf => self.open_export(super::export::What::Pdf),
            Cmd::ExportVideo => self.open_export(super::export::What::Video),
            Cmd::CopyLook => self.copy_look(),
            Cmd::PasteLook => self.paste_look()?,
            Cmd::Unite | Cmd::SubtractShapes | Cmd::Intersect | Cmd::Exclude => {
                if let Some(how) = super::outline::combine_of(cmd) {
                    self.combine_shapes(how)?;
                }
            }
            Cmd::ExportGodotWindow => self.open_export(super::export::What::Godot),
            Cmd::SelectAll => self.select_all_strokes()?,
            Cmd::SelectSameColour => self.select_same_colour(),
            Cmd::TransformLayer => self.start_shift()?,
            Cmd::CutLasso if self.scene.on_grid() => self.cut_pixels = !self.cut_pixels,
            Cmd::CutLasso => self.cut_lasso = !self.cut_lasso,
            Cmd::Recolour => self.recolour_picked()?,
            Cmd::FillShape => self.recolour_shape(false)?,
            Cmd::OutlineShape => self.recolour_shape(true)?,
            Cmd::NoFill => self.undye(false)?,
            Cmd::NoOutline => self.undye(true)?,
            Cmd::SoloLayer => {
                if let Some(id) = self.scene.active_id() {
                    self.solo(&id)?;
                }
            }
            Cmd::PickAllLayers => {
                self.settings.pick_all_layers = !self.settings.pick_all_layers;
                self.settings_dirty = true;
            }
            Cmd::ShadeLighter => self.step_picked(1)?,
            Cmd::ShadeDarker => self.step_picked(-1)?,
            Cmd::PixelOutline => {
                if let Some(spec) = self.pixel_spec(false) {
                    self.apply_pixels(klad_core::ops::PixelSpec {
                        outline: true,
                        shade: None,
                        dither: None,
                        second: None,
                        color: Some(crate::color::hex(self.color)),
                        ..spec
                    })?;
                }
            }
            Cmd::Thinner => self.size_picked(0.8)?,
            Cmd::Thicker => self.size_picked(1.25)?,
            Cmd::AttachedOnly => self.select_attached()?,
            Cmd::Detach => self.detach_picked()?,
            Cmd::FlipH => self.flip(true)?,
            Cmd::FlipV => self.flip(false)?,
            Cmd::TurnLeft90 => self.turn(-90.0)?,
            Cmd::TurnRight90 => self.turn(90.0)?,
            Cmd::DuplicateInPlace => self.duplicate_in_place()?,
            Cmd::AlignLeft => self.align(Some(Across::Left), None, None)?,
            Cmd::AlignCentre => self.align(Some(Across::Centre), None, None)?,
            Cmd::AlignRight => self.align(Some(Across::Right), None, None)?,
            Cmd::AlignTop => self.align(None, Some(Down::Top), None)?,
            Cmd::AlignMiddle => self.align(None, Some(Down::Middle), None)?,
            Cmd::AlignBottom => self.align(None, Some(Down::Bottom), None)?,
            Cmd::DistributeAcross => self.align(None, None, Some(Axis::X))?,
            Cmd::DistributeDown => self.align(None, None, Some(Axis::Y))?,
            Cmd::NudgeLeft => self.nudge(-1.0, 0.0)?,
            Cmd::NudgeRight => self.nudge(1.0, 0.0)?,
            Cmd::NudgeUp => self.nudge(0.0, -1.0)?,
            Cmd::NudgeDown => self.nudge(0.0, 1.0)?,
            Cmd::FlipView => {
                if let Some(view) = self.view.as_mut() {
                    view.flip_at(area / 2.0, area);
                }
            }
            Cmd::ResetRotation => {
                if let Some(view) = self.view.as_mut() {
                    let angle = view.angle;
                    view.rotate_at(-angle, area / 2.0, area);
                }
            }
            Cmd::SwapColours => self.swap_colours(),
            Cmd::Corner | Cmd::Smooth => {
                let points: Vec<usize> = self
                    .direct
                    .as_ref()
                    .map_or(Vec::new(), |d| d.points.iter().copied().collect());
                self.commit_path(match cmd {
                    Cmd::Corner => PathEdit::Corner { points },
                    _ => PathEdit::Smooth { points },
                })?;
            }
            Cmd::Simplify => self.commit_path(PathEdit::Simplify {
                tolerance: self.simplify_px,
            })?,
            Cmd::MakePath => match self.text_node() {
                Some(id) => self.text_to_path(&id)?,
                None => self.commit_path(PathEdit::Convert)?,
            },
            Cmd::AddSwatch => {
                let edit = PaletteEdit::Add {
                    color: crate::color::hex(self.color),
                    name: self.swatch_name.trim().to_string(),
                    index: None,
                };
                self.swatch_name.clear();
                self.apply(vec![Op::Palette(edit)])?;
            }
            Cmd::NewPaintLayer => self.add_layer("paint")?,
            Cmd::NewPixelLayer => {
                self.add_layer("pixel")?;
                self.settings_dirty |= self.settings.offer_real_size(true);
            }
            Cmd::NewGroupLayer => self.new_group(false)?,
            Cmd::NewBonesLayer => {
                self.new_skeleton()?;
            }
            Cmd::NewAdjustLayer => {
                self.add_layer_value(json!({"kind": "adjust", "name": "curves", "adjust": {"curves": {}}}))?;
                match self.shows_pane(Pane::Inspector) {
                    true => self.give_room(Pane::Inspector),
                    false => self.show_pane(Pane::Inspector),
                }
            }
            Cmd::NewMapLayer => self.new_map_layer()?,
            Cmd::MakeMapLayer => self.make_map_layer()?,
            Cmd::MakeColourLayer => self.make_colour_layer()?,
            Cmd::GroupLayer => {
                if !self.group_chosen()? {
                    self.new_group(true)?;
                }
            }
            Cmd::DuplicateLayer => {
                if !self.duplicate_chosen()? {
                    self.duplicate_layer()?;
                }
            }
            Cmd::DeleteLayer => {
                if !self.delete_chosen()? {
                    self.delete_layer()?;
                }
            }
            Cmd::Ungroup => self.ungroup()?,
            Cmd::ShowGrid => self.toggle_grid(false)?,
            Cmd::Snap => self.toggle_grid(true)?,
            Cmd::GridWindow => self.windows.grid = !self.windows.grid,
            Cmd::Rulers => {
                self.settings.rulers = !self.settings.rulers;
                self.settings_dirty = true;
            }
            Cmd::HideGuides => self.guides_switch(true)?,
            Cmd::LockGuides => self.guides_switch(false)?,
            Cmd::ClearGuides => self.clear_guides()?,
            Cmd::AssistsWindow => self.windows.assists = !self.windows.assists,
            Cmd::ImportFrames => self.windows.frames = !self.windows.frames,
            Cmd::FollowGuides => self.toggle_follow()?,
            Cmd::CanvasWindow
            | Cmd::CropTool
            | Cmd::CropToSelection
            | Cmd::Trim
            | Cmd::CanvasRight
            | Cmd::CanvasLeft
            | Cmd::Canvas180
            | Cmd::CanvasFlipLevel
            | Cmd::CanvasFlipUpright => self.run_canvas(cmd)?,
            Cmd::MergeDown => self.merge_down()?,
            Cmd::MergeSelected => {
                let ids = self.chosen_layers();
                self.merge_layers(ids)?;
            }
            Cmd::MergeVisible => self.merge_visible()?,
            Cmd::LayerUp => self.move_layer(true)?,
            Cmd::LayerDown => self.move_layer(false)?,
            Cmd::LayerAbove => self.step_layer(true)?,
            Cmd::LayerBelow => self.step_layer(false)?,
            Cmd::ExportLayer => {
                let layer = self.scene.active_id();
                self.open_export(super::export::What::Image);
                self.windows.export = true;
                self.export.layer = layer;
            }
            Cmd::RenameLayer => {
                if let Some(l) = self.scene.active_layer() {
                    let place = match self.settings.layout.is_open(crate::layout::Pane::Layers) {
                        true => super::layers::Where::Panel,
                        false => super::layers::Where::Timeline,
                    };
                    self.renaming = Some(super::layers::Rename {
                        id: l.id.clone(),
                        text: l.name.clone(),
                        place,
                        fresh: true,
                    });
                }
            }
            Cmd::MoveEarlier => self.move_drawing(-1)?,
            Cmd::MoveLater => self.move_drawing(1)?,
            Cmd::CopyCells => self.copy_selected_cells(),
            Cmd::PasteCells => self.paste_cells(false)?,
            Cmd::PasteCellsLinked => self.paste_cells(true)?,
            Cmd::ClipSettings => self.windows.clip = !self.windows.clip,
            Cmd::NewDocument => self.wants = Some(super::Want::New),
            Cmd::NewFromClipboard => self.new_from_clipboard()?,
            Cmd::CopyMerged => self.copy_merged()?,
            Cmd::CloseDocument => self.wants = Some(super::Want::Close),
            Cmd::FirstSteps => self.first.open = !self.first.open,
            Cmd::Welcome => self.wants = Some(super::Want::Welcome),
            Cmd::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::OpenDocument => self.wants = Some(super::Want::Open),
            Cmd::OpenRecent => self.wants = Some(super::Want::Recent),
            Cmd::About => self.windows.about = !self.windows.about,
            Cmd::Export => self.open_export(super::export::What::Image),
            Cmd::AddFont => self.windows.font = !self.windows.font,
            Cmd::PaintOver => self.windows.paintover = !self.windows.paintover,
            Cmd::CompareReference => self.compare_reference()?,
            Cmd::Refill => self.refill()?,
            Cmd::FillLike => self.fill_like()?,
            Cmd::ShowGaps => self.show_gaps()?,
            Cmd::CheckPixels => self.check_pixels(),
            Cmd::ShowParts => self.checks.parts = !self.checks.parts,
            Cmd::ShowArcs => self.show_arcs()?,
            Cmd::InstallCommand => self.start_job(install_job()),
            Cmd::ConnectAgent => self.windows.connect = !self.windows.connect,
            Cmd::ReportProblem => self.windows.report = !self.windows.report,
            Cmd::ContactSupport => self.contact_support(),
            Cmd::Guides => self.open_link(klad_core::contact::GUIDES.to_string()),
            Cmd::WhatsNew => self.open_link(klad_core::contact::CHANGES.to_string()),
            Cmd::CheckUpdates => self.check_for_updates(),
            Cmd::GetKlad => self.open_link(crate::trial::buying(klad_trial::Place::Help)),
            Cmd::CopyPath => {
                let path = self.scene.bundle.root.display().to_string();
                self.ctx.copy_text(path.clone());
                self.say(Tone::Done, format!("copied {path}"));
            }
            Cmd::NewVectorLayer => self.add_layer("vector")?,
            Cmd::ToggleVisible => {
                let on = self.is_on(cmd) == Some(true);
                if !self.chosen_set("visible", !on)? {
                    self.set_active("visible", json!(!on))?;
                }
            }
            Cmd::ToggleLocked => {
                let on = self.is_on(cmd) == Some(true);
                if !self.chosen_set("locked", !on)? {
                    self.set_active("locked", json!(!on))?;
                }
            }
            Cmd::ToggleClip => {
                let on = self.is_on(cmd) == Some(true);
                self.set_active("clip", json!(!on))?;
            }
            Cmd::ToggleLockAlpha => {
                let on = self.is_on(cmd) == Some(true);
                self.set_active("lockAlpha", json!(!on))?;
            }
            Cmd::AddMask | Cmd::AddMaskHiding => {
                if let Some(id) = self.scene.active_id() {
                    self.apply(vec![Op::AddMask {
                        mask: json!({}),
                        layer: id,
                        hide: cmd == Cmd::AddMaskHiding,
                    }])?;
                    let mut path = self.scene.active.clone();
                    path.push(MASK);
                    self.activate(path)?;
                }
            }
            Cmd::PaintMask => {
                let mut path = self.owner_path();
                path.push(MASK);
                self.activate(path)?;
            }
            Cmd::BackToLayer => {
                let path = self.owner_path();
                self.activate(path)?;
            }
            Cmd::RemoveMask => {
                if let Some(id) = self.mask_of_active().map(|m| m.id.clone()) {
                    let path = self.owner_path();
                    self.activate(path)?;
                    self.apply(vec![Op::Remove { ids: vec![id] }])?;
                }
            }
            Cmd::ToggleMask => {
                if let Some((id, on)) = self.mask_of_active().map(|m| (m.id.clone(), m.visible)) {
                    self.apply(vec![Op::Set {
                        id,
                        props: Map::from_iter([("visible".to_string(), json!(!on))]),
                    }])?;
                }
            }
            Cmd::TintMask => {
                self.scene.tint_mask = !self.scene.tint_mask;
                self.dirty.extend(self.scene.all_tiles());
            }
            Cmd::OnionLayer => {
                if let Some(id) = self.scene.active_id() {
                    if !self.scene.onion_marked.remove(&id) {
                        self.scene.onion_marked.insert(id);
                    }
                    self.onion_changed()?;
                }
            }
            Cmd::NextFrame => self.go_to((frame + 1).min(last))?,
            Cmd::PrevFrame => self.go_to(frame.saturating_sub(1))?,
            Cmd::NextDrawing => {
                if let Some(next) = self.drawing_starts().into_iter().find(|f| *f > frame) {
                    self.go_to(next)?;
                }
            }
            Cmd::PrevDrawing => {
                if let Some(previous) = self.drawing_starts().into_iter().rev().find(|f| *f < frame) {
                    self.go_to(previous)?;
                }
            }
            Cmd::FirstFrame => self.go_to(0)?,
            Cmd::LastFrame => self.go_to(last)?,
            Cmd::NewDrawing => self.new_drawing()?,
            Cmd::NewDrawingAfter => self.next_drawing()?,
            Cmd::Duplicate => self.duplicate_next()?,
            Cmd::Link => self.windows.link = !self.windows.link,
            Cmd::Unlink => self.unlink_here()?,
            Cmd::DeleteDrawing => self.delete_here()?,
            Cmd::HoldLonger => self.hold(1)?,
            Cmd::HoldShorter => self.hold(-1)?,
            Cmd::InsertFrame => self.frames_at(true, false)?,
            Cmd::InsertFrameAll => self.frames_at(true, true)?,
            Cmd::RemoveFrame => self.frames_at(false, false)?,
            Cmd::RemoveFrameAll => self.frames_at(false, true)?,
            Cmd::ExposeOnes => self.timeline.on = 1,
            Cmd::ExposeTwos => self.timeline.on = 2,
            Cmd::ExposeThrees => self.timeline.on = 3,
            Cmd::Play => self.play()?,
            Cmd::Prepare => self.prepare_frames()?,
            Cmd::LoopRange => {
                self.timeline.range = match self.timeline.range {
                    Some(_) => None,
                    None => {
                        let f = self.scene.frame;
                        Some((f.saturating_sub(3), (f + 4).min(last)))
                    }
                };
                self.onion_changed()?;
            }
            Cmd::Onion => self.toggle_onion()?,
            Cmd::OnionSettings => self.windows.onion = !self.windows.onion,
            Cmd::OnOnes => self.retime(Retime::On(1))?,
            Cmd::OnTwos => self.retime(Retime::On(2))?,
            Cmd::OnThrees => self.retime(Retime::On(3))?,
            Cmd::FitFrames => self.retime(Retime::Fit(self.timeline.ask.fit))?,
            Cmd::Reverse => self.retime(Retime::Reverse)?,
            Cmd::Pingpong => self.retime(Retime::Pingpong)?,
            Cmd::EveryLayer => self.timeline.ask.every_layer = !self.timeline.ask.every_layer,
            Cmd::Inbetween => self.span_action(SpanAction::Inbetween)?,
            Cmd::RedoInbetweens => self.span_action(SpanAction::Redo)?,
            Cmd::NewClip => {
                let (from, to) = match (&self.timeline.span, self.timeline.range) {
                    (Some(s), _) => (s.from, s.to),
                    (None, Some(range)) => range,
                    (None, None) => return Ok(()),
                };
                self.add_clip(from, to)?;
            }
            Cmd::DeleteClip | Cmd::ClipLoops | Cmd::ClipOwnFps => {
                if let Some(clip) = self.current_clip() {
                    let fps = self.scene.bundle.doc.timeline.fps;
                    let set = |looping, fps| {
                        Op::Clip(ClipEdit::Set {
                            name: clip.name.clone(),
                            rename: None,
                            from: None,
                            to: None,
                            looping,
                            fps,
                        })
                    };
                    let op = match cmd {
                        Cmd::DeleteClip => Op::Clip(ClipEdit::Remove {
                            name: clip.name.clone(),
                        }),
                        Cmd::ClipLoops => set(Some(!clip.looping), None),
                        _ => set(None, Some(clip.fps.is_none().then_some(fps))),
                    };
                    self.timeline_apply(vec![op])?;
                }
            }
            Cmd::ExportGodot => self.export_godot(),
            Cmd::Palette | Cmd::Keys => {
                self.palette = match self.palette {
                    Some(_) => None,
                    None => Some(super::PaletteState::default()),
                }
            }
            Cmd::HideAll => self.settings.layout.hidden = !self.settings.layout.hidden,
            Cmd::HideDock => {
                let layout = &mut self.settings.layout;
                layout.dock = !(layout.dock && !layout.hidden);
                layout.hidden = false;
                self.settings_dirty = true;
            }
            Cmd::LayersPane => self.pane(Pane::Layers),
            Cmd::ToolPane => self.pane(Pane::Tool),
            Cmd::BrushPane => self.pane(Pane::Brush),
            Cmd::InspectorPane => self.pane(Pane::Inspector),
            Cmd::NotesPane => self.pane(Pane::Notes),
            Cmd::HistoryPane => self.pane(Pane::History),
            Cmd::PreviewPane => self.pane(Pane::Preview),
            Cmd::MapsPane => self.pane(Pane::Maps),
            Cmd::PixelGrid => {
                self.settings.pixel_grid = !self.settings.pixel_grid;
                self.settings_dirty = true;
            }
            Cmd::WrapCanvas => {
                let wrap = !self.scene.bundle.doc.canvas.wrap;
                self.apply(vec![Op::Canvas {
                    wrap: Some(wrap),
                    tile: None,
                    size: None,
                    background: None,
                }])?;
                self.dirty.extend(self.scene.all_tiles());
            }
            Cmd::Timeline => {
                self.settings.layout.timeline = !self.settings.layout.timeline;
                self.settings_dirty = true;
            }
            Cmd::Numbers => {
                self.settings.layout.numbers = !self.settings.layout.numbers;
                self.settings_dirty = true;
            }
            Cmd::Settings => self.windows.settings = !self.windows.settings,
            Cmd::BrushWindow => self.windows.brush = !self.windows.brush,
            Cmd::MessageLog => self.windows.log = !self.windows.log,
            Cmd::Spin => self.spin = !self.spin,
            Cmd::ResetNumbers => *lock(&self.stats) = Stats::default(),
            Cmd::Eyedropper | Cmd::Pan | Cmd::Zoom | Cmd::FlipFrames | Cmd::Roll | Cmd::SizeDrag => {}
        }
        Ok(())
    }

    pub(super) fn command_keys(&mut self, ui: &egui::Ui) -> Result<()> {
        let typing = self.text_edit.is_some();
        let untyped = self.text_edit.as_ref().is_some_and(|t| t.undo.is_empty());
        let popup = egui::Popup::is_any_open(ui.ctx());
        if (ui.ctx().egui_wants_keyboard_input() || self.field_had_focus) && !typing {
            return Ok(());
        }
        if self.capturing.is_some() {
            self.capture_key(ui);
            return Ok(());
        }
        self.flip_and_roll(ui)?;
        let images: Vec<std::sync::Arc<egui::ColorImage>> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::PasteImage(image) => Some(image.clone()),
                    _ => None,
                })
                .collect()
        });
        if !typing && !self.windows.settings {
            images.iter().try_for_each(|image| self.paste_image(image))?;
        }
        let bindings = self.bindings.clone();
        let pressed: Vec<(Option<Cmd>, bool, bool)> = ui.input(|i| {
            i.events
                .iter()
                .filter(|e| !typing || typing_passes(e) || (untyped && undo_key(e)))
                .filter(|e| !(popup && matches!(e, egui::Event::Key { key: Key::Escape, .. })))
                .filter_map(|e| match e {
                    egui::Event::Copy => Some((Some(Cmd::Copy), false, false)),
                    egui::Event::Cut => Some((Some(Cmd::Cut), false, false)),
                    egui::Event::Paste(_) => Some((Some(Cmd::Paste), false, false)),
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } => Some((bindings.for_key(*key, *modifiers), *repeat, modifiers.shift)),
                    _ => None,
                })
                .collect()
        });
        let mut done = BTreeSet::new();
        let modal = self.windows.settings;
        pressed
            .into_iter()
            .filter_map(|(cmd, repeat, shift)| cmd.map(|c| (c, repeat, shift)))
            .filter(|(cmd, _, _)| !modal || *cmd == Cmd::Settings)
            .try_for_each(|(cmd, repeat, shift)| {
                self.key_shift = shift;
                if self.text_edit.is_some() {
                    self.finish_typing()?;
                }
                let skip = repeat
                    && match cmd.spec().repeat {
                        Repeat::No => true,
                        Repeat::Yes => false,
                        Repeat::WhenShown => self.waiting(),
                    };
                let once = matches!(cmd, Cmd::Copy | Cmd::Cut | Cmd::Paste);
                if skip || (once && !done.insert(cmd)) {
                    return Ok(());
                }
                match self.timeline_key(cmd) {
                    Some(why) => {
                        self.say(Tone::Refused, why);
                        Ok(())
                    }
                    None => self.invoke(cmd),
                }
            })
    }

    pub(super) fn tab_keys(&mut self) -> Result<()> {
        std::mem::take(&mut self.tabs)
            .into_iter()
            .try_for_each(|shift| self.invoke(if shift { Cmd::HideDock } else { Cmd::HideAll }))
    }

    pub(super) fn run_queued(&mut self) -> Result<()> {
        std::mem::take(&mut self.queued)
            .into_iter()
            .try_for_each(|cmd| match self.typing_command(cmd) {
                true => Ok(()),
                false => self.invoke(cmd),
            })
    }

    pub(super) fn command_hint(&self, cmd: Cmd) -> String {
        let hint = cmd.spec().hint_with(&self.bindings.label(cmd));
        match self.can_run(cmd) {
            Some(reason) if !cmd.spec().is_hold() => format!("{hint}\n\nnot now: {reason}"),
            _ => hint,
        }
    }

    pub(super) fn command_button(&mut self, ui: &mut egui::Ui, cmd: Cmd, label: Option<&str>) -> egui::Response {
        let size = match label {
            Some(_) => theme::BODY,
            None => theme::ICON,
        };
        self.command_sized(ui, cmd, label, size, egui::vec2(theme::CONTROL, theme::CONTROL))
    }

    pub(super) fn command_words(&mut self, ui: &mut egui::Ui, cmd: Cmd, words: &str) -> egui::Response {
        let button = crate::widgets::ghost_button(words)
            .selected(self.is_on(cmd) == Some(true))
            .min_size(egui::vec2(theme::CONTROL, theme::CONTROL));
        let enabled = self.can_run(cmd).is_none();
        let response = ui.add_enabled(enabled, button).hint(self.command_hint(cmd));
        let name = cmd.spec().name;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
        if response.clicked() {
            self.queued.push(cmd);
        }
        response
    }

    pub(super) fn command_plain(&mut self, ui: &mut egui::Ui, cmd: Cmd, words: &str) -> egui::Response {
        let button = crate::widgets::secondary_button(words).selected(self.is_on(cmd) == Some(true));
        let response = ui
            .add_enabled(self.can_run(cmd).is_none(), button)
            .hint(self.command_hint(cmd));
        if response.clicked() {
            self.queued.push(cmd);
        }
        response
    }

    pub(super) fn command_sized(
        &mut self,
        ui: &mut egui::Ui,
        cmd: Cmd,
        label: Option<&str>,
        size: f32,
        min: egui::Vec2,
    ) -> egui::Response {
        let spec = cmd.spec();
        let text = match label {
            Some(label) => format!("{} {label}", spec.icon),
            None => spec.icon.to_string(),
        };
        let button = egui::Button::new(RichText::new(text).size(size))
            .selected(self.is_on(cmd) == Some(true))
            .min_size(min);
        let button = match label {
            Some(_) => button,
            None => egui::class::HasClasses::with_class(button, theme::GHOST),
        };
        let response = ui
            .add_enabled(self.can_run(cmd).is_none(), button)
            .hint(self.command_hint(cmd));
        if response.clicked() {
            self.queued.push(cmd);
        }
        response
    }

    pub(super) fn command_check(&mut self, ui: &mut egui::Ui, cmd: Cmd, label: &str) -> egui::Response {
        let mut on = self.is_on(cmd) == Some(true);
        let response = ui
            .add_enabled(self.can_run(cmd).is_none(), egui::Checkbox::new(&mut on, label))
            .hint(self.command_hint(cmd));
        if response.changed() {
            self.queued.push(cmd);
        }
        response
    }
}

pub(crate) fn install_job() -> Spec {
    Spec {
        tag: Tag::Install,
        name: "install the klad command".into(),
        exe: std::path::PathBuf::new(),
        args: vec!["install".into()],
        env: Vec::new(),
        reruns: 0,
        summary: |out, _| out.lines().next().unwrap_or_default().to_string(),
        failure: |_, err| err.lines().last().unwrap_or_default().to_string(),
    }
}

impl Editor {
    pub(crate) fn problem_report(&self, attached: Option<&std::path::Path>) -> String {
        let messages: Vec<String> = self
            .messages
            .log()
            .rev()
            .take(crate::report::LOG_LINES)
            .map(|m| format!("{:?}: {}", m.tone, m.text))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        crate::report::Report {
            from: "from the editor",
            folder: self.scene.bundle.root.parent().map(std::path::Path::to_path_buf),
            drawing: Some(crate::report::summary(&self.scene.bundle.doc)),
            attached: attached
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string()),
            messages,
            log: crate::report::last_lines(crate::report::LOG_LINES),
        }
        .text()
    }

    pub(crate) fn open_link(&mut self, url: String) {
        #[cfg(test)]
        self.opened.push(url.clone());
        self.ctx.open_url(egui::OpenUrl::new_tab(url));
    }

    fn check_for_updates(&mut self) {
        if crate::sparkle::check_now() {
            return;
        }
        self.windows.about = true;
        if self.update_check.is_none() {
            self.update_check = Some(crate::updates::spawn(self.update_feed.clone()));
            self.update_said = None;
        }
    }

    fn contact_support(&mut self) {
        let body = format!(
            "What I need help with:\n\n\n\nklad {}, {}\n",
            crate::VERSION,
            crate::report::system()
        );
        self.open_link(klad_core::contact::mailto(&format!("klad {}", crate::VERSION), &body));
    }

    pub(super) fn report_panel(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::Label::new(format!(
                "Email this to support ({}) or paste it into a new issue on klad's GitHub page. It holds klad's version, your system, the last messages and the last lines of klad's log; klad sends this report only when you choose to share it.",
                klad_core::contact::SUPPORT
            ))
            .wrap(),
        );
        ui.checkbox(
            &mut self.report_drawing,
            "include the drawing: a zip next to it, to attach",
        )
        .hint("the drawing without its cache, so whoever reads the issue sees what you see");
        let text = self.problem_report(None);
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .pen_scroll(ui.ctx())
            .show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&text).monospace().size(theme::SMALL)).wrap());
            });
        ui.horizontal(|ui| {
            if ui
                .button(format!("{} copy the report", crate::theme::icon::COPY))
                .hint("to the clipboard, ready to paste into the issue")
                .clicked()
            {
                self.copy_report();
            }
            if ui
                .button("email it to support")
                .hint(format!(
                    "opens an email to {} with the report in it",
                    klad_core::contact::SUPPORT
                ))
                .clicked()
            {
                self.email_report();
            }
            ui.hyperlink_to("open klad's issues", crate::report::ISSUES)
                .hint("a new issue on GitHub, in your browser");
        });
    }

    fn report_zip(&mut self) -> Result<Option<std::path::PathBuf>, ()> {
        match self.report_drawing {
            true => match crate::report::zip_beside(&self.scene.bundle.root) {
                Ok(zip) => Ok(Some(zip)),
                Err(e) => {
                    self.failed(e.context("the drawing could not be zipped for the report"));
                    Err(())
                }
            },
            false => Ok(None),
        }
    }

    fn email_report(&mut self) {
        let Ok(attached) = self.report_zip() else {
            return;
        };
        let report = self.problem_report(attached.as_deref());
        self.open_link(klad_core::contact::mailto(
            &format!("klad {}: a problem", crate::VERSION),
            &report,
        ));
        match attached {
            Some(zip) => self.say(
                Tone::Done,
                format!(
                    "your email app opens with the report: attach {} and send it",
                    zip.display()
                ),
            ),
            None => self.say(
                Tone::Done,
                "your email app opens with the report: add what happened and send it",
            ),
        }
    }

    fn copy_report(&mut self) {
        let Ok(attached) = self.report_zip() else {
            return;
        };
        self.ctx.copy_text(self.problem_report(attached.as_deref()));
        match attached {
            Some(zip) => self.say(
                Tone::Done,
                format!(
                    "copied the report: paste it into the issue and attach {}",
                    zip.display()
                ),
            ),
            None => self.say(Tone::Done, "copied the report: paste it into a new issue"),
        }
    }
}
