use super::{Editor, Tool};
use crate::color;
use crate::commands::Cmd;
use crate::messages::Tone;
use crate::theme::{self, Hint, icon};
use anyhow::{Result, anyhow};
use egui::{Color32, ColorImage, RichText, Sense, TextureHandle, TextureOptions, Vec2, vec2};
use klad_brush::{BrushSet, Raster, TILE, replay};
use klad_core::brushes::BrushDef;
use klad_core::ops::{Op, PaletteEdit, parse_lines};
use klad_core::rng::{FNV_OFFSET, fnv};
use klad_core::stroke::Mark;
use std::collections::BTreeMap;

pub const SAMPLE: (u32, u32) = (132, 30);
pub const SIZES: [f32; 8] = [2.0, 4.0, 8.0, 12.0, 20.0, 32.0, 64.0, 128.0];

const NOTE_ROOM: f32 = 160.0;
const BAR_SLIDERS: f32 = 6.0;
const BAR_SLIDER_LEAST: f32 = 64.0;

fn at_row_start(ui: &egui::Ui) -> bool {
    ui.available_size_before_wrap().x >= ui.max_rect().width() - 0.5
}

pub(super) fn whole(ui: &mut egui::Ui, key: &str, add: impl FnOnce(&mut egui::Ui) -> egui::Response) -> egui::Response {
    let id = ui.scope_id().with(("whole", key));
    let named = egui::WidgetText::from(key)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x;
    let spacing = ui.spacing();
    let guess = spacing.slider_width + spacing.interact_size.x + 2.0 * spacing.item_spacing.x + named;
    let width = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(guess);
    if width > ui.available_size_before_wrap().x + 0.5 && !at_row_start(ui) {
        ui.end_row();
    }
    let before = ui.cursor().min;
    let response = add(ui);
    let after = ui.cursor().min;
    let drawn = match (after.y - before.y).abs() < 0.5 {
        true => after.x - before.x - ui.spacing().item_spacing.x,
        false => response.rect.width(),
    };
    if (drawn - width).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, drawn));
        ui.ctx().request_repaint();
    }
    response
}

pub(super) fn note(ui: &mut egui::Ui, text: RichText) -> egui::Response {
    let full = egui::WidgetText::from(text.clone())
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x;
    if full > ui.available_size_before_wrap().x && ui.available_size_before_wrap().x < NOTE_ROOM && !at_row_start(ui) {
        ui.end_row();
    }
    let width = full.min(ui.available_size_before_wrap().x).ceil();
    ui.add_sized([width, ui.spacing().interact_size.y], egui::Label::new(text).truncate())
}

pub fn size_from_drag(start: f32, dx: f32) -> f32 {
    (start * 2f32.powf(dx / 120.0)).clamp(0.5, 800.0)
}

pub fn moved<T: Clone>(items: &[T], from: usize, to: usize) -> Vec<T> {
    let mut out = items.to_vec();
    if from >= out.len() {
        return out;
    }
    let item = out.remove(from);
    out.insert(to.min(out.len()), item);
    out
}

pub fn sample(brushes: &BrushSet, id: &str) -> Result<Raster> {
    sample_sized(brushes, id, SAMPLE, 14.0)
}

pub fn sample_sized(brushes: &BrushSet, id: &str, (w, h): (u32, u32), largest: f32) -> Result<Raster> {
    let def = brushes.def(id).ok_or_else(|| anyhow!("no brush {id}"))?;
    let size = (h as f32 * 0.42).min(largest);
    let second = match def.color.is_some_and(|c| c.uses_second()) {
        true => r##","second":"#6a8cff""##,
        false => "",
    };
    let bands = match def.paint.is_some() {
        true => format!(
            r##"{{"op":"stroke","layer":"sample","brush":"ink","size":{s},"color":"#c0603c","path":"M{x0} 0 L{x0} {h}","seed":1}}
{{"op":"stroke","layer":"sample","brush":"ink","size":{s},"color":"#3c68c0","path":"M{x1} 0 L{x1} {h}","seed":2}}
"##,
            s = w as f32 * 0.18,
            x0 = w as f32 * 0.35,
            x1 = w as f32 * 0.65,
        ),
        false => String::new(),
    };
    let line = format!(
        r##"{bands}{{"op":"stroke","layer":"sample","brush":"{id}","size":{size},"color":"#e6e6e6","path":"M6 {a} C {b} {c} {d} {e} {f} {g}","pressure":[0.15,0.9,1,0.55,0.2],"taper":[{t0},{t1}],"seed":7{second}}}"##,
        a = h as f32 * 0.7,
        b = w as f32 * 0.3,
        c = h as f32 * 0.05,
        d = w as f32 * 0.6,
        e = h as f32 * 1.05,
        f = w as f32 - 6.0,
        g = h as f32 * 0.3,
        t0 = def.taper[0].min(30.0),
        t1 = def.taper[1].min(40.0),
    );
    let marks: Vec<Mark> = parse_lines(&line)?
        .into_iter()
        .map(|op| match op {
            Op::Stroke(spec) => spec.build(),
            _ => Err(anyhow!("the sample stroke did not parse")),
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, mut stroke)| {
            stroke.id = i as u32 + 1;
            Mark::Stroke(stroke)
        })
        .collect();
    Ok(replay(w, h, &marks, brushes)?.raster)
}

pub fn image_of(raster: &Raster, (w, h): (u32, u32), background: Color32) -> ColorImage {
    let bg = background.to_array().map(|c| c as f32 / 255.0);
    let pixels = (0..h as usize)
        .flat_map(|y| (0..w as usize).map(move |x| (x, y)))
        .map(|(x, y)| {
            let rgba = raster.get(x / TILE, y / TILE).map_or([0.0; 4], |t| {
                let i = ((y % TILE) * TILE + x % TILE) * 4;
                [t[i].to_f32(), t[i + 1].to_f32(), t[i + 2].to_f32(), t[i + 3].to_f32()]
            });
            let [r, g, b] =
                [0, 1, 2].map(|k| ((rgba[k] + bg[k] * (1.0 - rgba[3])).clamp(0.0, 1.0) * 255.0).round() as u8);
            Color32::from_rgb(r, g, b)
        })
        .collect();
    ColorImage {
        size: [w as usize, h as usize],
        source_size: vec2(w as f32, h as f32),
        pixels,
    }
}

fn def_key(id: &str, def: &BrushDef) -> u64 {
    fnv(
        FNV_OFFSET,
        format!("{id}{}", serde_json::to_string(def).unwrap_or_default()).as_bytes(),
    )
}

#[derive(Default)]
pub(super) struct Samples {
    textures: BTreeMap<String, (u64, Option<TextureHandle>)>,
}

impl Samples {
    pub(super) fn texture(
        &mut self,
        ctx: &egui::Context,
        brushes: &BrushSet,
        id: &str,
        def: &BrushDef,
    ) -> Option<TextureHandle> {
        let key = def_key(id, def);
        if let Some((k, texture)) = self.textures.get(id).filter(|(k, _)| *k == key) {
            let _ = k;
            return texture.clone();
        }
        let texture = sample(brushes, id)
            .ok()
            .map(|raster| image_of(&raster, SAMPLE, theme::PANEL))
            .map(|image| ctx.load_texture(format!("brush sample {id}"), image, TextureOptions::LINEAR));
        self.textures.insert(id.to_string(), (key, texture.clone()));
        texture
    }
}

pub(super) fn label_of(id: &str, def: &BrushDef) -> String {
    match id.rsplit_once('-') {
        Some((base, tail)) if tail.len() == 6 && tail.chars().all(|c| c.is_ascii_hexdigit()) => {
            format!("{base} variant {tail}")
        }
        _ => def.name.clone(),
    }
}

impl Editor {
    pub(super) fn pick_new_colour(&mut self, rgba: [f32; 4]) {
        if rgba != self.color {
            self.second = self.color;
            self.set_colour(rgba);
        }
    }

    pub(super) fn swap_colours(&mut self) {
        let (a, b) = (self.color, self.second);
        self.second = a;
        self.set_colour(b);
    }

    pub(super) fn colour_pair(&mut self, ui: &mut egui::Ui) {
        let side = theme::CONTROL;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(side + theme::space::MD), Sense::hover());
        let back = egui::Rect::from_min_size(rect.min + Vec2::splat(theme::space::MD), Vec2::splat(side));
        let front = egui::Rect::from_min_size(rect.min, Vec2::splat(side));
        let swap = ui
            .interact(back, ui.scope_id().with("second colour"), Sense::click())
            .hint(Cmd::SwapColours.spec().hint());
        swap.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "the second colour"));
        let current = ui
            .interact(front, ui.scope_id().with("current colour"), Sense::click())
            .hint("the current colour; the one behind it is the second, X swaps them");
        current.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "the current colour"));
        let painter = ui.painter();
        [(back, self.second), (front, self.color)].iter().for_each(|(r, c)| {
            painter.rect_filled(*r, theme::radius::CONTROL, theme::CHECK_DARK);
            painter.rect_filled(*r, theme::radius::CONTROL, color::color32(*c));
            painter.rect_stroke(
                *r,
                theme::radius::CONTROL,
                egui::Stroke::new(theme::HAIRLINE, theme::PANEL),
                egui::StrokeKind::Outside,
            );
            painter.rect_stroke(
                *r,
                theme::radius::CONTROL,
                egui::Stroke::new(theme::HAIRLINE, theme::WEAK),
                egui::StrokeKind::Inside,
            );
        });
        if swap.clicked() || current.clicked() {
            self.queued.push(Cmd::SwapColours);
        }
    }

    pub(super) fn brush_choices(&self) -> Vec<(String, String)> {
        let smudging = self.hand_of(&self.brush) == super::Hand::Smudge;
        self.brushes
            .defs()
            .filter(|(_, d)| (Self::hand_of_def(d) == super::Hand::Smudge) == smudging)
            .map(|(id, d)| (id.to_string(), label_of(id, d)))
            .collect()
    }

    fn brush_main(&mut self, ui: &mut egui::Ui) {
        let current = self.brush.clone();
        let choices = self.brush_choices();
        let shown = choices
            .iter()
            .find(|(id, _)| *id == current)
            .map_or(current.clone(), |(_, l)| l.clone());
        let mut picked = None;
        if !self.shows_pane(crate::layout::Pane::Brush) {
            egui::ComboBox::from_id_salt("options.brush")
                .selected_text(shown)
                .width(150.0)
                .show_ui(ui, |ui| {
                    choices.iter().for_each(|(id, text)| {
                        if ui.selectable_label(*id == current, text).clicked() {
                            picked = Some(id.clone());
                        }
                    });
                })
                .response
                .hint("the brush, while the Brush pane is folded or the panels are hidden; the pane shows them with a sample stroke");
        }
        if let Some(id) = picked {
            self.take_up(&id);
        }
        whole(ui, "size", |ui| {
            crate::widgets::labelled_slider(
                ui,
                "size",
                egui::Slider::new(&mut self.size, 0.5..=800.0).logarithmic(true),
            )
        })
        .hint("brush size in canvas px ([ and ], or hold cmd alt and drag sideways on the canvas)");
        if let Some(mut feather) = self.eraser_feather() && whole(ui, "feather", |ui| {
            crate::widgets::labelled_slider(ui, "feather", egui::Slider::new(&mut feather, 0.0..=1.0))
        })
        .hint(
            "how far in the eraser's edge fades: 0 cuts clean, 1 fades out like an airbrush; the pen's eraser end too",
        )
        .changed()
        {
            self.set_eraser_feather(feather);
        }
        whole(ui, "opacity", |ui| {
            crate::widgets::labelled_slider(
                ui,
                "opacity",
                crate::widgets::percent(egui::Slider::new(&mut self.opacity, 0.05..=1.0)),
            )
        })
        .hint("a stroke never gets darker than this on its own");
        whole(ui, "flow", |ui| {
            crate::widgets::labelled_slider(
                ui,
                "flow",
                crate::widgets::percent(egui::Slider::new(&mut self.flow, 0.02..=1.0)),
            )
        })
        .hint("how much each dab lays down");
    }

    fn figure_choice(&mut self, ui: &mut egui::Ui) {
        let figure = self.brush_figure;
        egui::ComboBox::from_id_salt("brush-figure")
            .width(64.0)
            .selected_text(figure.label())
            .show_ui(ui, |ui| {
                super::straight::Figure::ALL.iter().for_each(|(f, label)| {
                    ui.selectable_value(&mut self.brush_figure, *f, *label);
                });
            })
            .response
            .hint(super::straight::HINT);
    }

    pub(super) fn string_options(&mut self, ui: &mut egui::Ui) {
        let key = self.string_key();
        let mut px = self.string_px();
        let pulled = crate::widgets::labelled_slider(ui, "string px", egui::Slider::new(&mut px, 0.0..=200.0))
            .hint("the brush hangs this far behind the pen on a string and moves only when the string is taut, so the line stays smooth while the hand wobbles; 0 is off; kept for this brush")
            .changed();
        let finished = ui
            .checkbox(&mut self.settings.string_finish, "finish at the pointer")
            .hint("with a string: on lifting, the line runs on to where the pen is; off, it ends at the brush")
            .changed();
        if pulled {
            match px > 0.0 {
                true => self.settings.strings.insert(key, px),
                false => self.settings.strings.remove(&key),
            };
        }
        self.settings_dirty |= pulled || finished;
    }

    fn brush_more(&mut self, ui: &mut egui::Ui) -> Result<()> {
        ui.horizontal(|ui| {
            ui.label("draws");
            super::straight::Figure::ALL.iter().for_each(|(f, label)| {
                ui.selectable_value(&mut self.brush_figure, *f, *label)
                    .hint(super::straight::HINT);
            });
        });
        let current = self.brush.clone();
        let erasing = self.is_on(Cmd::Eraser) == Some(true);
        let t = &mut self.tuning;
        if let Some(hardness) = t.hardness.as_mut().filter(|_| !erasing) {
            crate::widgets::labelled_slider(ui, "hardness", egui::Slider::new(hardness, 0.0..=1.0))
                .hint("soft to hard edge; changing it draws as a variant of the brush");
            crate::widgets::labelled_slider(ui, "feather", egui::Slider::new(&mut t.feather, 0.0..=1.0))
                .hint("how far in the edge fades out like an airbrush, without dabs building it back up");
        }
        crate::widgets::labelled_slider(ui, "lightest size", egui::Slider::new(&mut t.size_min, 0.0..=1.0))
            .hint("the size at the lightest press, as a part of the full size");
        ui.add(
            egui::Slider::new(&mut t.size_gamma, 0.3..=3.0)
                .logarithmic(true)
                .text("pressure curve"),
        )
        .hint("below 1 light presses get wider sooner, above 1 later");
        crate::widgets::labelled_slider(ui, "taper in px", egui::Slider::new(&mut t.taper[0], 0.0..=200.0))
            .hint("how long the start of a stroke takes to reach full size");
        crate::widgets::labelled_slider(ui, "taper out px", egui::Slider::new(&mut t.taper[1], 0.0..=200.0))
            .hint("how long the end of a stroke takes to come to a point");
        crate::widgets::labelled_slider(ui, "stabiliser ms", egui::Slider::new(&mut t.stabilizer, 0.0..=200.0))
            .hint("the line follows the average of the pen's last this many ms; it catches up when you lift");
        crate::widgets::labelled_slider(
            ui,
            "pressure smoothing ms",
            egui::Slider::new(&mut t.smoothing, 0.0..=100.0),
        )
        .hint("evens out pressure over this many ms");
        self.string_options(ui);
        if ui
            .button("reset brush")
            .hint("the brush's own settings again")
            .clicked()
        {
            self.pick(&current);
        }
        let (id, _) = self.shaped()?;
        if id != self.brush {
            ui.small(format!(
                "hardness, feather or curve changed: draws as {id}, kept in the bundle"
            ));
        }
        Ok(())
    }

    fn vector_colours(&mut self, ui: &mut egui::Ui, fill: &str, outline: &str) {
        [(true, self.color, fill), (false, self.second, outline)]
            .into_iter()
            .for_each(|(first, rgba, hint)| {
                let label = if first { "fill" } else { "outline" };
                let on = if first {
                    &mut self.pen_fill
                } else {
                    &mut self.pen_stroke
                };
                ui.checkbox(on, label).hint(hint);
                if color::swatch(ui, rgba, false, theme::CONTROL)
                    .hint(format!(
                        "the {label} colour, {}; click (or X) swaps the two colours",
                        color::hex(rgba)
                    ))
                    .clicked()
                {
                    self.queued.push(Cmd::SwapColours);
                }
            });
    }

    pub(super) fn tool_options(&mut self, ui: &mut egui::Ui) -> Result<()> {
        let narrow = (ui.available_width() / BAR_SLIDERS).max(BAR_SLIDER_LEAST);
        ui.spacing_mut().slider_width = ui.spacing().slider_width.min(narrow);
        if self.cropping.is_some() {
            return ui.horizontal_wrapped(|ui| self.crop_bar(ui)).inner;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = theme::space::XS;
            let (cmd, name) = match self.tool {
                Tool::Brush if self.is_on(Cmd::Eraser) == Some(true) => (Cmd::Eraser, "eraser"),
                Tool::Brush if self.is_on(Cmd::Smudge) == Some(true) => (Cmd::Smudge, "smudge and blend"),
                Tool::Brush => (Cmd::Brush, "brush"),
                Tool::Fill => (Cmd::Fill, "fill"),
                Tool::Eyedropper => (Cmd::EyedropperTool, "eyedropper"),
                Tool::Strokes => (Cmd::Strokes, "select strokes"),
                Tool::Select => (Cmd::Shapes, "select and move"),
                Tool::Direct => (Cmd::Points, "edit points"),
                Tool::Pen => (Cmd::Pen, "pen"),
                Tool::Shape => (Cmd::ShapeTool, "rectangles and ellipses"),
                Tool::Text => (Cmd::TextTool, "text"),
                Tool::Note => (Cmd::Note, "note"),
                Tool::Bone => (Cmd::BoneTool, "bones"),
            };
            let name = match (self.tool, self.scene.on_grid()) {
                (Tool::Brush, true) if cmd == Cmd::Brush => "pixel pencil",
                (Tool::Brush, true) => "pixel eraser",
                _ => name,
            };
            ui.label(RichText::new(format!("{} {name}", cmd.spec().icon)).strong());
            ui.separator();
            match self.tool {
                Tool::Brush if self.scene.on_grid() => {
                    let label = ui.label("size");
                    ui.add(
                        egui::DragValue::new(&mut self.pixel_size)
                            .range(1..=klad_core::pixel::MAX_SIZE)
                            .suffix(" px"),
                    )
                    .labelled_by(label.id)
                    .hint("the pencil is a square of this many pixels a side; [ and ] change it");
                    ui.checkbox(&mut self.pixel_perfect, "pixel perfect")
                        .hint("a one-pixel line drops the corner pixels a hand leaves, so curves stay one pixel thin");
                    self.string_options(ui);
                    self.pixel_inks(ui);
                    note(ui, RichText::new("draws whole pixels in the palette colour; shift click: a straight line from the last pixel")
                            .color(theme::WEAK));
                    self.paint_note(ui);
                }
                Tool::Brush => {
                    self.brush_main(ui);
                    theme::held_menu(ui, format!("{} more", icon::MORE), |ui| {
                        self.check(|e| e.brush_more(ui));
                    })
                    .response
                    .hint("hardness, feather, pressure curve, taper, stabiliser, string and smoothing");
                    self.command_button(ui, Cmd::BrushWindow, Some("edit"));
                    if self.brush_figure != super::straight::Figure::Free {
                        self.figure_choice(ui);
                    }
                    self.command_check(ui, Cmd::Symmetry, "mirror");
                    if !self.scene.bundle.doc.guides.assists.is_empty() {
                        self.command_check(ui, Cmd::FollowGuides, "follow");
                    }
                    if let Some(axis) = self.mirror.as_mut() {
                        ui.add(egui::DragValue::new(axis).speed(1.0).prefix("axis x ").suffix(" px"))
                            .hint("where the mirror line stands, in canvas px");
                    }
                    if self.custom.is_some() {
                        note(ui, RichText::new("edited, not saved").color(theme::WEAK));
                    }
                    if self.scene.active_is_mask() {
                        note(ui, RichText::new(self.mask_hint()).color(theme::WEAK));
                    }
                    self.paint_note(ui);
                }
                Tool::Fill if self.scene.on_grid() => {
                    ui.checkbox(&mut self.pixel_diagonal, "across corners")
                        .hint("the fill also spreads to pixels that only touch at a corner");
                    ui.checkbox(&mut self.pixel_fill_all, "read all pixel layers")
                        .hint("the fill stops at the pixels of every visible pixel layer, not only this one's: colour on a layer under the lines");
                    self.pixel_inks(ui);
                    note(ui, RichText::new("click a pixel: every pixel joined to it with exactly its colour takes the current colour")
                            .color(theme::WEAK));
                    self.paint_note(ui);
                }
                Tool::Fill => self.fill_panel(ui),
                Tool::Strokes if self.scene.on_grid() => {
                    self.box_or_loop(ui, "pixels");
                    self.command_check(ui, Cmd::CutLasso, "takes pixels, not whole marks");
                    self.command_button(ui, Cmd::SelectSameColour, Some("same colour"));
                    self.command_button(ui, Cmd::SelectAll, Some("select all"));
                    note(ui, RichText::new("click a mark or drag around pixels; drag them to move by whole pixels; the bar under them edits them")
                            .color(theme::WEAK));
                }
                Tool::Strokes => {
                    self.box_or_loop(ui, "strokes");
                    self.pick_scope(ui);
                    self.command_check(ui, Cmd::CutLasso, "a box or loop cuts strokes at its edge");
                    self.command_button(ui, Cmd::SelectAll, Some("select all"));
                    note(ui, RichText::new("click strokes, or drag around them; the bar under them edits them").color(theme::WEAK));
                }
                Tool::Select if self.shifting.is_some() => self.shift_options(ui),
                Tool::Select => {
                    self.pick_scope(ui);
                    note(ui, RichText::new("click what you see and drag it; alt drag: a copy; drag on empty canvas: a lasso")
                            .color(theme::WEAK));
                }
                Tool::Direct => {
                    note(ui, RichText::new("click a stroke or a shape's outline, then drag its points").color(theme::WEAK));
                    self.command_button(ui, Cmd::Corner, Some("corner"));
                    self.command_button(ui, Cmd::Smooth, Some("smooth"));
                    ui.add(
                        egui::DragValue::new(&mut self.simplify_px)
                            .speed(0.05)
                            .range(0.1..=20.0)
                            .suffix(" px"),
                    )
                    .hint("how far simplified points may stray from the outline");
                    self.command_button(ui, Cmd::Simplify, Some("simplify"));
                    self.command_button(ui, Cmd::MakePath, Some("make it a path"));
                }
                Tool::Shape if self.scene.on_grid() => {
                    [
                        (super::PixelShape::Rect, "rectangle"),
                        (super::PixelShape::Ellipse, "ellipse"),
                        (super::PixelShape::Line, "line"),
                    ]
                    .iter()
                    .for_each(|(kind, label)| {
                        if ui
                            .selectable_label(self.pixel_shape == *kind, *label)
                            .hint(format!("draw {label}s of whole pixels"))
                            .clicked()
                        {
                            self.pixel_shape = *kind;
                        }
                    });
                    let closed = self.pixel_shape != super::PixelShape::Line;
                    ui.add_enabled(closed, egui::Checkbox::new(&mut self.pixel_filled, "filled"))
                        .hint("every pixel inside, not only the outline")
                        .on_disabled_hover_text("a line has no inside: pick rectangle or ellipse to fill one");
                    self.pixel_inks(ui);
                    let label = ui.label("size");
                    ui.add(
                        egui::DragValue::new(&mut self.pixel_size)
                            .range(1..=klad_core::pixel::MAX_SIZE)
                            .suffix(" px"),
                    )
                    .labelled_by(label.id)
                    .hint("how thick the line or outline is, in whole pixels");
                    note(ui, RichText::new("drag on the pixel layer; shift for a square or circle").color(theme::WEAK));
                }
                Tool::Shape => {
                    [(super::make::ShapeKind::Rect, "rectangle"), (super::make::ShapeKind::Ellipse, "ellipse")]
                        .iter()
                        .for_each(|(kind, label)| {
                            if ui
                                .selectable_label(self.shapes.kind == *kind, *label)
                                .hint(format!("draw {label}s"))
                                .clicked()
                            {
                                self.shapes.kind = *kind;
                            }
                        });
                    if self.shapes.kind == super::make::ShapeKind::Rect {
                        ui.add(
                            egui::DragValue::new(&mut self.shapes.radius)
                                .speed(0.2)
                                .range(0.0..=500.0)
                                .prefix("corners ")
                                .suffix(" px"),
                        )
                        .hint("how round the rectangle's corners are");
                    }
                    self.vector_colours(ui, "fill the shape with the first colour", "outline the shape in the second colour");
                    ui.add(
                        egui::DragValue::new(&mut self.pen_width)
                            .speed(0.1)
                            .range(0.25..=100.0)
                            .suffix(" px"),
                    )
                    .hint("the outline's width");
                    note(ui, RichText::new(match self.draws_on_vector() {
                            true => "drag for a shape; shift for a square or circle, alt from the centre",
                            false => "drag for a shape: it goes on a new vector layer above this one; shift for a square or circle, alt from the centre",
                        })
                        .color(theme::WEAK));
                }
                Tool::Text => self.check(|e| e.text_options(ui)),
                Tool::Bone => self.check(|e| e.bone_options(ui)),
                Tool::Pen => {
                    self.vector_colours(
                        ui,
                        "closed paths are filled with the first colour",
                        "paths get an outline in the second colour; open paths always do",
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.pen_width)
                            .speed(0.1)
                            .range(0.25..=100.0)
                            .suffix(" px"),
                    )
                    .hint("the outline's width");
                    note(ui, RichText::new(match self.draws_on_vector() {
                            true => "click for corners, drag for curves, click the first point to close, Return finishes, Esc drops it",
                            false => "the path goes on a new vector layer above this one: click for corners, drag for curves, click the first point to close, Return finishes, Esc drops it",
                        })
                        .color(theme::WEAK));
                }
                Tool::Eyedropper => {
                    note(ui, RichText::new(
                            "click or drag on the canvas and let go to take the colour you see; shift takes it from this layer only; on a pixel layer it takes the palette colour",
                        )
                        .color(theme::WEAK));
                }
                Tool::Note => {
                    note(ui, RichText::new(
                            "click the canvas to pin a note for the agent; right click a pin (any frame's) to go to it, Delete removes it",
                        )
                        .color(theme::WEAK));
                }
            }
        });
        Ok(())
    }

    pub(super) fn paint_note(&self, ui: &mut egui::Ui) {
        let erasing = self.tool == Tool::Brush && self.is_on(Cmd::Eraser) == Some(true);
        match self.paint_target(erasing) {
            super::Target::Here => {}
            super::Target::NewLayer => {
                let words = match self.scene.active_layer() {
                    Some(layer) => format!("paints on a new paint layer above {}", layer.name),
                    None => "paints on a new paint layer".to_string(),
                };
                note(ui, RichText::new(words).color(theme::WEAK));
            }
            super::Target::Refused(why) => {
                note(ui, RichText::new(why).color(theme::REFUSED));
            }
        }
    }

    fn box_or_loop(&mut self, ui: &mut egui::Ui, what: &str) {
        super::marquee::Marquee::ALL.iter().for_each(|kind| {
            if ui
                .selectable_label(self.marquee == *kind, kind.label())
                .hint(kind.hint(what))
                .clicked()
            {
                self.marquee = *kind;
            }
        });
        if self.marquee == super::marquee::Marquee::Wand && !self.scene.on_grid() {
            ui.add(
                egui::DragValue::new(&mut self.wand_tolerance)
                    .range(0.0..=1.0)
                    .speed(0.01)
                    .prefix("tolerance "),
            )
            .hint("how far a colour may be from the one you click and still be taken");
        }
    }

    fn pick_scope(&mut self, ui: &mut egui::Ui) {
        let all = self.settings.pick_all_layers;
        let picked = crate::widgets::segmented(
            ui,
            all,
            &[
                (false, "this layer", "a click picks strokes on the active layer only"),
                (
                    true,
                    "all layers",
                    "a click picks what you see, on any layer, and makes its layer active",
                ),
            ],
        );
        if picked.is_some() {
            self.queued.push(Cmd::PickAllLayers);
        }
        ui.separator();
    }

    pub(super) fn brush_tiles(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            crate::widgets::form_label(ui, "size");
            SIZES.iter().for_each(|s| {
                if crate::widgets::chip(ui, (self.size - s).abs() < 0.01, format!("{s:.0}"))
                    .hint(format!("brush size {s:.0} px"))
                    .clicked()
                {
                    self.size = *s;
                }
            });
        });
        let smudging = self.hand_of(&self.brush) == super::Hand::Smudge;
        let defs: Vec<(String, BrushDef)> = self
            .brushes
            .defs()
            .filter(|(_, d)| (Self::hand_of_def(d) == super::Hand::Smudge) == smudging)
            .map(|(id, d)| (id.to_string(), d.clone()))
            .collect();
        let (own, library): (Vec<_>, Vec<_>) = defs.into_iter().partition(|(id, _)| self.embedded.contains_key(id));
        let ctx = ui.ctx().clone();
        let mut picked = None;
        [("in this document", own), ("library", library)]
            .into_iter()
            .filter(|(_, list)| !list.is_empty())
            .for_each(|(title, list)| {
                let own = title == "in this document";
                ui.label(RichText::new(title).color(theme::WEAK).small());
                list.iter().for_each(|(id, def)| {
                    let response = self.brush_tile(ui, &ctx, id, id, def, false);
                    if response.clicked() {
                        picked = Some(id.clone());
                    }
                    if own {
                        response.context_menu(|ui| self.own_brush_menu(ui, id));
                    }
                });
            });
        self.yours_tiles(ui);
        if let Some(id) = picked {
            self.tool = Tool::Brush;
            self.take_up(&id);
        }
    }

    pub(super) fn palette_row(&mut self, ui: &mut egui::Ui) -> Option<PaletteEdit> {
        let palette = self.scene.bundle.doc.palette.clone();
        let current = color::hex(self.color);
        let mut edit = None;
        let mut picked = None;
        let mut rects = Vec::new();
        ui.horizontal_wrapped(|ui| {
            palette.iter().enumerate().for_each(|(i, swatch)| {
                let rgba = color::rgba_of(&swatch.color).unwrap_or([0.0; 4]);
                let name = match swatch.name.is_empty() {
                    true => swatch.color.clone(),
                    false => format!("{}  {}", swatch.name, swatch.color),
                };
                let name = match swatch.ramp.is_empty() {
                    true => name,
                    false => format!("{name}  (ramp {})", swatch.ramp),
                };
                let edge = i > 0 && palette[i - 1].ramp != swatch.ramp;
                if edge {
                    ui.add_space(6.0);
                }
                let response = color::swatch_with(
                    ui,
                    rgba,
                    swatch.color.eq_ignore_ascii_case(&current),
                    28.0,
                    Sense::click_and_drag(),
                )
                .hint(format!(
                    "{name}\nclick to use it, drag to move it, the x in its corner removes it"
                ));
                rects.push(response.rect);
                let corner = egui::Rect::from_min_size(response.rect.right_top() - vec2(11.0, -1.0), vec2(10.0, 10.0));
                if response.hovered() && self.swatch_drag.is_none() {
                    ui.painter()
                        .circle_filled(corner.center(), 5.0, Color32::from_black_alpha(200));
                    ui.painter().text(
                        corner.center(),
                        egui::Align2::CENTER_CENTER,
                        icon::CLOSE,
                        theme::regular(theme::ICON_TINY),
                        Color32::WHITE,
                    );
                }
                if response.clicked() {
                    let on_corner = response
                        .interact_pointer_pos()
                        .is_some_and(|p| corner.expand(2.0).contains(p));
                    match on_corner {
                        true => {
                            let mut rest = palette.clone();
                            rest.remove(i);
                            edit = Some(PaletteEdit::Set { swatches: rest });
                        }
                        false => {
                            picked = Some(rgba);
                            self.swatch_picked = Some(i);
                        }
                    }
                }
                if response.secondary_clicked() {
                    let mut rest = palette.clone();
                    rest.remove(i);
                    edit = Some(PaletteEdit::Set { swatches: rest });
                }
                if response.drag_started() {
                    self.swatch_drag = Some(i);
                }
            });
        });
        if let (Some(from), true) = (self.swatch_drag, ui.input(|i| i.pointer.any_released())) {
            let at = ui.input(|i| i.pointer.interact_pos());
            let to = at.and_then(|p| rects.iter().position(|r| r.expand(3.0).contains(p)));
            if let Some(to) = to.filter(|to| *to != from) {
                edit = Some(PaletteEdit::Set {
                    swatches: moved(&palette, from, to),
                });
            }
            self.swatch_drag = None;
        }
        if let Some(rgba) = picked {
            self.pick_new_colour(rgba);
        }
        if edit.is_some() {
            self.swatch_picked = None;
        }
        edit
    }

    fn pixel_inks(&mut self, ui: &mut egui::Ui) {
        self.command_check(ui, Cmd::Symmetry, "mirror");
        if let Some(axis) = self.mirror.as_mut() {
            ui.add(
                egui::DragValue::new(axis)
                    .speed(0.5)
                    .prefix("at x ")
                    .custom_formatter(|v, _| format!("{:.1}", (v * 2.0).round() / 2.0)),
            )
            .hint("where the mirror line stands: a whole number is between two pixels, .5 runs through a column");
        }
        ui.separator();
        [
            (super::PixelMode::Draw, "colour", "draw in the current colour"),
            (
                super::PixelMode::Lighter,
                "lighter",
                "the pixels you go over take the next lighter colour of their ramp",
            ),
            (
                super::PixelMode::Darker,
                "darker",
                "the pixels you go over take the next darker colour of their ramp",
            ),
        ]
        .iter()
        .for_each(|(mode, label, hint)| {
            if ui
                .selectable_label(self.pixel_mode == *mode, *label)
                .hint(*hint)
                .clicked()
            {
                self.pixel_mode = *mode;
            }
        });
        if self.pixel_mode == super::PixelMode::Draw {
            let shown = match self.pixel_dither {
                100 => "solid".to_string(),
                percent => format!("dither {percent}%"),
            };
            egui::ComboBox::from_id_salt("pixel dither")
                .selected_text(shown)
                .width(96.0)
                .show_ui(ui, |ui| {
                    [
                        (100, "solid"),
                        (75, "dither 75%"),
                        (50, "dither 50%"),
                        (25, "dither 25%"),
                    ]
                    .iter()
                    .for_each(|(percent, label)| {
                        ui.selectable_value(&mut self.pixel_dither, *percent, *label);
                    });
                })
                .response
                .hint("draw only a share of the pixels in an even pattern: 50% is a checkerboard");
            if self.pixel_dither < 100 {
                ui.checkbox(&mut self.pixel_two, "second colour")
                    .hint("the pixels the pattern leaves out take the second colour (X swaps the two)");
            }
        }
    }

    pub(super) fn palettes_window(&mut self, ctx: &egui::Context) {
        if !self.windows.palettes {
            return;
        }
        let mut open = true;
        let mut load: Option<Vec<klad_core::doc::Swatch>> = None;
        egui::Window::new("palettes")
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("Add the colours of a palette to this drawing's palette:");
                klad_core::palettes::SHIPPED.iter().for_each(|shipped| {
                    ui.horizontal(|ui| {
                        let by = match shipped.by.is_empty() {
                            true => String::new(),
                            false => format!(", by {}", shipped.by),
                        };
                        if ui
                            .add(egui::Button::new(shipped.title).min_size(vec2(130.0, theme::CONTROL)))
                            .hint(format!("{} colours{by}", shipped.count()))
                            .clicked()
                        {
                            load = Some(shipped.swatches());
                        }
                        let swatches = shipped.swatches();
                        let side = (300.0 / swatches.len() as f32).clamp(4.0, 14.0);
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(side * swatches.len() as f32, 14.0), Sense::hover());
                        swatches.iter().enumerate().for_each(|(i, swatch)| {
                            let [r, g, b, _] = color::rgba_of(&swatch.color).unwrap_or([0.0; 4]);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(rect.min + vec2(i as f32 * side, 0.0), vec2(side, 14.0)),
                                0.0,
                                Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8),
                            );
                        });
                    });
                });
                ui.separator();
                let label = ui.label("or a palette file");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.palette_path).desired_width(240.0))
                        .labelled_by(label.id)
                        .hint("a list of hex colours, one per line (.hex), or a GIMP palette (.gpl)");
                    if crate::picker::NATIVE
                        && ui.button("Choose").hint("pick the palette file").clicked()
                        && let Some(file) = crate::picker::choose_file(None, "Choose")
                    {
                        self.palette_path = file.display().to_string();
                    }
                    if ui
                        .button("load")
                        .hint("add the file's colours to the palette")
                        .clicked()
                    {
                        let path = self.palette_path.trim().to_string();
                        let read = std::fs::read_to_string(&path)
                            .map_err(|e| format!("could not read {path}: {}", crate::report::io_words(&e)))
                            .and_then(|text| klad_core::palettes::parse(&text).map_err(|e| format!("{path}: {e:#}")));
                        match read {
                            Ok(swatches) => load = Some(swatches),
                            Err(why) => self.say(Tone::Refused, why),
                        }
                    }
                });
            });
        if let Some(swatches) = load {
            let before = self.scene.bundle.doc.palette.len();
            self.check(|e| e.apply(vec![Op::Palette(PaletteEdit::Load { swatches })]));
            let added = self.scene.bundle.doc.palette.len() - before;
            self.say(
                Tone::Done,
                match added {
                    0 => "the palette already has all of these colours".to_string(),
                    1 => "1 colour added to the palette".to_string(),
                    n => format!("{n} colours added to the palette"),
                },
            );
            self.windows.palettes = false;
        }
        if !open {
            self.windows.palettes = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klad_core::bundle::Bundle;
    use klad_core::doc::Document;

    #[test]
    fn dragging_sideways_doubles_the_size_every_120_pt() {
        assert_eq!(size_from_drag(10.0, 0.0), 10.0);
        assert!((size_from_drag(10.0, 120.0) - 20.0).abs() < 1e-4);
        assert!((size_from_drag(10.0, -120.0) - 5.0).abs() < 1e-4);
        assert_eq!(size_from_drag(10.0, 10_000.0), 800.0);
        assert_eq!(size_from_drag(1.0, -10_000.0), 0.5);
    }

    #[test]
    fn a_swatch_moves_to_where_it_is_dropped() {
        assert_eq!(moved(&[0, 1, 2, 3], 0, 2), [1, 2, 0, 3]);
        assert_eq!(moved(&[0, 1, 2, 3], 3, 0), [3, 0, 1, 2]);
        assert_eq!(moved(&[0, 1, 2], 1, 9), [0, 2, 1]);
        assert_eq!(moved(&[0, 1, 2], 7, 0), [0, 1, 2]);
    }

    #[test]
    fn brush_samples_are_drawn_the_same_every_time_and_differ_between_brushes() {
        let dir = std::env::temp_dir().join(format!("draw-samples-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bundle = Bundle::create(&dir, Document::new(64, 64)).unwrap();
        let brushes = BrushSet::for_bundle(&bundle).unwrap();
        let hashes: Vec<u64> = ["ink", "pencil", "marker", "airbrush"]
            .iter()
            .map(|id| sample(&brushes, id).unwrap().hash())
            .collect();
        assert_eq!(hashes[0], sample(&brushes, "ink").unwrap().hash());
        let distinct: std::collections::BTreeSet<u64> = hashes.iter().copied().collect();
        assert_eq!(distinct.len(), 4);
        let image = image_of(&sample(&brushes, "ink").unwrap(), SAMPLE, Color32::BLACK);
        assert_eq!(image.size, [SAMPLE.0 as usize, SAMPLE.1 as usize]);
        assert!(image.pixels.iter().any(|p| p.r() > 120));
        assert!(sample(&brushes, "no-such").is_err());
        assert_eq!(
            label_of("ink-3f0c9e", brushes.def("ink").unwrap()),
            "ink variant 3f0c9e"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
