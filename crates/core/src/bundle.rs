use crate::attach;
use crate::brushes::{self, BrushDef};
use crate::doc::{Document, Layer, Loc};
use crate::here;
use crate::history::checkpoint;
use crate::markedit::{self, LassoAction, MarkChange};
use crate::migrate::migrate;
use crate::ops::{Applied, ClipEdit, FillSpec, Op, PendingMarks, apply_all};
use crate::repair;
use crate::stroke::{Mark, Stroke, decode_cel, encode_cel, strokes_of};
use crate::timing::{CelAction, FrameSpec};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStamp {
    pub rev: u64,
    pub author: String,
    pub at_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blank {
    pub width: u32,
    pub height: u32,
    pub layers: usize,
    pub background: Option<String>,
    pub fps: u32,
    pub frames: u32,
    pub sketch: bool,
    pub pixel: bool,
    pub palette: bool,
}

impl Default for Blank {
    fn default() -> Self {
        Self {
            width: 2048,
            height: 2048,
            layers: 1,
            background: None,
            fps: 12,
            frames: 1,
            sketch: false,
            pixel: false,
            palette: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed;

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the drawing changed on disk while this edit was being made; nothing was written, run it again"
        )
    }
}

impl std::error::Error for Changed {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere(pub PathBuf);

impl std::fmt::Display for Elsewhere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the drawing's folder is no longer at {}: it was moved, renamed or deleted, so nothing was written. Open the drawing from where it is now",
            self.0.display()
        )
    }
}

impl std::error::Error for Elsewhere {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder {
    device: u64,
    node: u64,
}

impl Folder {
    pub fn at(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok().filter(fs::Metadata::is_dir)?;
        #[cfg(unix)]
        let (device, node) = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        #[cfg(windows)]
        let (device, node) = {
            use std::os::windows::fs::OpenOptionsExt;
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::{
                BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
            };
            let _ = meta;
            let folder = fs::OpenOptions::new()
                .read(true)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                .open(path)
                .ok()?;
            let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
            if unsafe { GetFileInformationByHandle(folder.as_raw_handle(), &mut info) } == 0 {
                return None;
            }
            (
                u64::from(info.dwVolumeSerialNumber),
                (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            )
        };
        #[cfg(not(any(unix, windows)))]
        let (device, node) = {
            let _ = meta;
            (0, 0)
        };
        Some(Self { device, node })
    }

    fn beside(self, root: &Path) -> Option<PathBuf> {
        if !cfg!(any(unix, windows)) {
            return None;
        }
        let beside = root.parent().filter(|p| !p.as_os_str().is_empty());
        let mut found: Vec<PathBuf> = fs::read_dir(beside.unwrap_or(Path::new(".")))
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| Self::at(p) == Some(self))
            .collect();
        found.sort();
        found.into_iter().next()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whereabouts {
    Here,
    Renamed(PathBuf),
    Replaced,
    Gone,
}

fn highest_number(doc: &Document) -> u64 {
    doc.ids()
        .iter()
        .filter_map(|id| {
            let digits: String = id.chars().skip(1).take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .max()
        .unwrap_or(0)
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Moved {
    pub from: String,
    pub to: String,
    pub copied: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Repaired {
    pub renamed: Vec<repair::Renamed>,
    pub files: Vec<Moved>,
}

pub struct Bundle {
    pub root: PathBuf,
    pub doc: Document,
    pub seen: u64,
    pub folder: Option<Folder>,
}

fn name_parts(doc: &mut Document, pending: &[PendingMarks]) {
    let source_part = |doc: &Document, cel: &str, id: u32| -> Option<String> {
        match doc.locate(cel) {
            Some(Loc::Cel(path, c)) => doc.layer_at(&path).cels()[c].part_of(id).map(String::from),
            _ => None,
        }
    };
    pending.iter().for_each(|p| {
        let named: Vec<(String, Vec<u32>)> = p
            .changes
            .iter()
            .flat_map(|change| match change {
                MarkChange::Part { name, ids, .. } => vec![(name.clone(), ids.clone())],
                MarkChange::Paste { made, .. } => made
                    .iter()
                    .filter_map(|c| source_part(doc, &c.cel, c.from).map(|name| (name, vec![c.to])))
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        if named.is_empty() {
            return;
        }
        if let Some(Loc::Cel(path, c)) = doc.locate(&p.cel)
            && let Some(cels) = doc.layer_at_mut(&path).cels_mut()
        {
            named.iter().for_each(|(name, ids)| cels[c].set_part(name, ids));
        }
    });
}

impl Bundle {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let bundle = Self::read(root)?;
        bundle
            .doc
            .validate()
            .with_context(|| format!("checking {}", bundle.root.join("doc.json").display()))?;
        Ok(bundle)
    }

    fn read(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        remember(&root);
        let seen = here::fingerprint(&root);
        let path = root.join("doc.json");
        if !within(&root, &path) {
            bail!("{} is a link that leads outside the drawing", path.display());
        }
        let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let raw: serde_json::Value =
            serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        let counted = |key: &str| raw.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0);
        let (rev, next) = (counted("rev"), counted("nextId"));
        let value = migrate(raw).with_context(|| format!("opening {}", root.display()))?;
        let mut doc: Document = serde_json::from_value(value).with_context(|| format!("reading {}", path.display()))?;
        let (mut state, fresh) = here::load(&root);
        state.rev = state.rev.max(rev);
        state.next = state.next.max(next).max(highest_number(&doc));
        if fresh {
            let _ = here::write(&root, &state);
        }
        doc.rev = state.rev;
        doc.next_id = state.next;
        doc.here = state.here();
        let folder = Folder::at(&root);
        Ok(Self {
            root,
            doc,
            seen,
            folder,
        })
    }

    pub fn whereabouts(&self) -> Whereabouts {
        let Some(folder) = self.folder else {
            return Whereabouts::Here;
        };
        if Folder::at(&self.root) == Some(folder) {
            return Whereabouts::Here;
        }
        if let Some(to) = folder
            .beside(&self.root)
            .or_else(|| crate::drawings::renamed(&self.root, &self.doc))
        {
            return Whereabouts::Renamed(to);
        }
        let same = here::read(&self.root).is_some_and(|state| state.tag == self.doc.here.tag);
        match same && self.root.join("doc.json").is_file() {
            true => Whereabouts::Replaced,
            false => Whereabouts::Gone,
        }
    }

    pub fn adopt(&mut self) {
        self.folder = Folder::at(&self.root);
    }

    pub fn ensure_here(&self) -> Result<()> {
        match self.folder.is_none() || Folder::at(&self.root) == self.folder {
            true => Ok(()),
            false => Err(Elsewhere(self.root.clone()).into()),
        }
    }

    pub fn follow(&mut self, to: PathBuf) {
        remember(&to);
        self.root = to;
        self.settle();
    }

    pub fn repair(root: impl AsRef<Path>) -> Result<Repaired> {
        let mut bundle = Self::read(root)?;
        let before = repair::cel_files(&bundle.doc);
        let renamed = repair::ids(&mut bundle.doc);
        bundle
            .doc
            .validate()
            .with_context(|| format!("checking {}", bundle.root.join("doc.json").display()))?;
        if renamed.is_empty() {
            return Ok(Repaired::default());
        }
        let after = repair::cel_files(&bundle.doc);
        let used = |layer: &str, cel: Option<&str>| {
            after
                .iter()
                .any(|(l, cels)| l == layer && cel.is_none_or(|c| cels.iter().any(|x| x == c)))
        };
        let moves: Vec<(PathBuf, PathBuf, bool)> = before
            .iter()
            .zip(&after)
            .flat_map(|((old, old_cels), (new, new_cels))| {
                old_cels
                    .iter()
                    .zip(new_cels)
                    .map(|(from, to)| {
                        (
                            bundle.strokes_path(old, from),
                            bundle.strokes_path(new, to),
                            used(old, Some(from)),
                        )
                    })
                    .chain((old != new).then(|| (bundle.weights_path(old), bundle.weights_path(new), used(old, None))))
                    .collect::<Vec<_>>()
            })
            .filter(|(from, to, _)| from != to && from.is_file())
            .collect();
        let relative = |p: &Path| {
            p.strip_prefix(&bundle.root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        };
        let files = moves
            .iter()
            .map(|(from, to, keep)| {
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent)?;
                }
                match keep {
                    true => fs::copy(from, to).map(|_| ())?,
                    false => fs::rename(from, to)?,
                }
                Ok(Moved {
                    from: relative(from),
                    to: relative(to),
                    copied: *keep,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        bundle.save()?;
        bundle.stamp("repair")?;
        Ok(Repaired { renamed, files })
    }

    pub fn brush_path(&self, id: &str) -> PathBuf {
        self.root.join("brushes").join(format!("{id}.json"))
    }

    pub fn brushes(&self) -> Result<BTreeMap<String, BrushDef>> {
        let dir = self.root.join("brushes");
        if !dir.exists() {
            return Ok(BTreeMap::new());
        }
        fs::read_dir(&dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "json") && within(&self.root, p))
            .map(|path| {
                let id = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let text = fs::read_to_string(&path)?;
                let def = BrushDef::parse(&text).with_context(|| format!("brush {}", path.display()))?;
                Ok((id, def))
            })
            .collect()
    }

    pub fn brush(&self, id: &str) -> Result<Option<BrushDef>> {
        let path = self.brush_path(id);
        if path.exists() && within(&self.root, &path) {
            let def = BrushDef::parse(&fs::read_to_string(&path)?).with_context(|| format!("brush {id}"))?;
            return Ok(Some(def));
        }
        Ok(brushes::library(id))
    }

    pub fn embed_brush(&self, id: &str, def: &BrushDef) -> Result<bool> {
        let path = self.brush_path(id);
        if path.exists() {
            return Ok(false);
        }
        if !crate::doc::valid_id(id) {
            bail!("brush id {id:?} may only use letters, digits, - and _");
        }
        def.validate().with_context(|| format!("brush {id}"))?;
        write_atomic(&path, def.to_json()?.as_bytes())?;
        Ok(true)
    }

    pub fn brush_ids(&self) -> Result<Vec<String>> {
        let embedded = self.brushes()?;
        let mut ids: Vec<String> = embedded.keys().cloned().collect();
        ids.extend(
            brushes::library_ids()
                .into_iter()
                .filter(|id| !embedded.contains_key(*id))
                .map(String::from),
        );
        Ok(ids)
    }

    pub fn embed_brushes_of(&self, marks: &[Mark]) -> Result<()> {
        self.embed_library(strokes_of(marks).map(|s| s.brush.as_str()))
    }

    fn embed_library<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Result<()> {
        let wanted: BTreeSet<&str> = ids.collect();
        let missing = wanted
            .into_iter()
            .filter(|id| !self.brush_path(id).exists())
            .map(|id| match brushes::library(id) {
                Some(def) => Ok((id, def)),
                None => bail!("unknown brush {id:?}: brushes are {}", self.brush_ids()?.join(", ")),
            })
            .collect::<Result<Vec<_>>>()?;
        missing
            .iter()
            .try_for_each(|(id, def)| self.embed_brush(id, def).map(|_| ()))
    }

    pub fn create(root: impl AsRef<Path>, doc: Document) -> Result<Self> {
        doc.validate()?;
        let root = root.as_ref().to_path_buf();
        remember(&root);
        fs::create_dir_all(&root)?;
        write_atomic(&root.join(".gitignore"), b".cache/\nQuickLook/\nfolder.jpg\n")?;
        let mut doc = doc;
        doc.here = here::start().here();
        let folder = Folder::at(&root);
        let mut bundle = Self {
            root,
            doc,
            seen: 0,
            folder,
        };
        bundle.save()?;
        Ok(bundle)
    }

    pub fn blank(root: impl AsRef<Path>, blank: &Blank, author: &str) -> Result<Self> {
        let root = root.as_ref();
        if root.join("doc.json").exists() {
            bail!("{} already exists", root.display());
        }
        let fit = crate::memory::fit(blank.width, blank.height);
        if let (crate::memory::Fit::TooBig { .. }, Some(words)) = (fit, fit.words(blank.width, blank.height)) {
            bail!(words);
        }
        let mut doc = Document::new(blank.width, blank.height);
        doc.canvas.background = blank.background.clone();
        doc.timeline.fps = blank.fps;
        doc.timeline.frames = blank.frames;
        doc.layers = (1..=blank.layers)
            .map(|i| {
                let (layer, cel) = (doc.alloc_id('l'), doc.alloc_id('c'));
                match blank.pixel {
                    true => Layer::pixels(&layer, &format!("pixel {i}"), &cel),
                    false => Layer::paint(&layer, &format!("paint {i}"), &cel),
                }
            })
            .collect();
        if blank.palette {
            doc.palette = crate::palettes::starter()?;
        }
        if blank.sketch {
            let (layer, cel) = (doc.alloc_id('l'), doc.alloc_id('c'));
            doc.layers.push(Layer::vector(&layer, "sketch", &cel, Vec::new()));
        }
        let bundle = Self::create(root, doc)?;
        bundle.stamp(author)?;
        Ok(bundle)
    }

    pub fn save(&mut self) -> Result<()> {
        self.ensure_here()?;
        let disk = here::read(&self.root).filter(|s| s.tag == self.doc.here.tag);
        self.doc.rev = disk.as_ref().map_or(0, |s| s.rev).max(self.doc.rev) + 1;
        let mut text = serde_json::to_string_pretty(&self.doc)?;
        text.push('\n');
        write_atomic(&self.root.join("doc.json"), text.as_bytes())?;
        let state = here::write(&self.root, &here::State::of(&self.doc))?;
        self.doc.next_id = state.next;
        self.doc.here = state.here();
        self.settle();
        Ok(())
    }

    pub fn settle(&mut self) {
        self.seen = here::fingerprint(&self.root);
    }

    pub fn changed_on_disk(&self) -> bool {
        here::fingerprint(&self.root) != self.seen
    }

    pub fn strokes_path(&self, layer: &str, cel: &str) -> PathBuf {
        self.root.join("strokes").join(layer).join(format!("{cel}.strokes"))
    }

    pub fn cel_bytes(&self, layer: &str, cel: &str) -> Result<Vec<u8>> {
        let path = self.strokes_path(layer, cel);
        match path.exists() && within(&self.root, &path) {
            true => fs::read(&path).with_context(|| format!("reading {}", path.display())),
            false => Ok(Vec::new()),
        }
    }

    pub fn read_marks(&self, layer: &str, cel: &str) -> Result<Vec<Mark>> {
        let path = self.strokes_path(layer, cel);
        if !path.exists() || !within(&self.root, &path) {
            return Ok(Vec::new());
        }
        decode_cel(&fs::read(&path)?).with_context(|| format!("reading {}", path.display()))
    }

    pub fn read_strokes(&self, layer: &str, cel: &str) -> Result<Vec<Stroke>> {
        Ok(strokes_of(&self.read_marks(layer, cel)?).cloned().collect())
    }

    pub fn weights_path(&self, layer: &str) -> PathBuf {
        self.root.join("weights").join(format!("{layer}.weights"))
    }

    pub fn read_weights(&self, layer: &str) -> Result<crate::rig::Weights> {
        let path = self.weights_path(layer);
        let canvas = (self.doc.canvas.width, self.doc.canvas.height);
        match path.is_file() && within(&self.root, &path) {
            true => {
                crate::rig::Weights::decode(&fs::read(&path)?).with_context(|| format!("reading {}", path.display()))
            }
            false => Ok(crate::rig::Weights::new(canvas)),
        }
    }

    pub fn write_marks(&self, layer: &str, cel: &str, marks: &[Mark]) -> Result<u64> {
        self.ensure_here()?;
        self.embed_brushes_of(marks)?;
        let bytes = encode_cel(marks)?;
        write_atomic(&self.strokes_path(layer, cel), &bytes)?;
        Ok(bytes.len() as u64)
    }

    pub fn apply(&mut self, ops: &[Op]) -> Result<Applied> {
        self.apply_as(ops, "cli")
    }

    fn shown(
        &self,
        doc: &Document,
        plan: &[PendingMarks],
        spec: &crate::ops::PixelSpec,
        reference: Option<&str>,
    ) -> Result<crate::pixel::Grid> {
        use crate::pixel;
        let own = doc
            .layer(&spec.layer)
            .ok_or_else(|| anyhow!("no layer {}", spec.layer))?;
        let layers: Vec<&Layer> = match reference.map(str::trim) {
            None | Some("this") => vec![own],
            Some("all") => doc
                .all_layers()
                .into_iter()
                .filter(|l| l.pixel() && l.visible)
                .collect(),
            Some(key) => vec![
                doc.find_layer(key)
                    .map_err(|e| anyhow!("reference: {e}; or use this or all"))?,
            ],
        };
        if let Some(other) = layers.iter().find(|l| !l.pixel()) {
            bail!(
                "{} is a {} layer: a pixel fill, outline or shade reads pixel layers",
                other.id,
                other.kind_name()
            );
        }
        let (w, h) = (doc.canvas.width, doc.canvas.height);
        let grids = layers
            .iter()
            .map(|layer| {
                let marks = match layer.content_at(spec.frame) {
                    Some(cel) => self.marks_after(doc, plan, &layer.id, &cel.id, usize::MAX)?,
                    None => Vec::new(),
                };
                Ok(pixel::grid_of(&marks, w, h))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(pixel::merged(&grids).unwrap_or_else(|| pixel::grid_of(&[], w, h)))
    }

    fn settled(
        &self,
        doc: &Document,
        plan: &[PendingMarks],
        spec: &crate::ops::PixelSpec,
    ) -> Result<Vec<crate::ops::PixelSpec>> {
        use crate::ops::PixelSpec;
        use crate::pixel;
        spec.check()?;
        let (w, h) = (doc.canvas.width, doc.canvas.height);
        let placed = match (spec.fill, spec.outline) {
            (Some(seed), _) => {
                let grid = self.shown(doc, plan, spec, spec.reference.as_deref())?;
                let cells = spec.twinned(pixel::flood(&grid, seed, spec.diagonal, doc.canvas.wrap));
                if cells.is_empty() {
                    bail!(
                        "the fill starts at {},{}, which is off the {w}x{h} canvas",
                        seed[0],
                        seed[1]
                    );
                }
                cells
            }
            (None, true) => {
                let grid = self.shown(doc, plan, spec, spec.reference.as_deref())?;
                let cells = pixel::outline(&grid, spec.inside, spec.diagonal, doc.canvas.wrap);
                if cells.is_empty() {
                    bail!("there are no pixels to outline at frame {}", spec.frame);
                }
                cells
            }
            (None, false) => PixelSpec {
                shade: None,
                dither: None,
                ..spec.clone()
            }
            .drawn()?,
        };
        let plain = PixelSpec {
            cells: Vec::new(),
            path: None,
            line: None,
            rect: None,
            ellipse: None,
            filled: false,
            fill: None,
            diagonal: false,
            reference: None,
            outline: false,
            inside: false,
            shade: None,
            dither: None,
            second: None,
            mirror_x: None,
            mirror_y: None,
            size: 1,
            ..spec.clone()
        };
        let placed = match doc.canvas.wrap {
            true => pixel::wrapped(&placed, w, h),
            false => placed,
        };
        if let Some(by) = spec.shade {
            let grid = self.shown(doc, plan, spec, None)?;
            let mut stepped: BTreeMap<usize, Vec<pixel::Cell>> = BTreeMap::new();
            placed
                .iter()
                .filter(|c| c[0] >= 0 && c[1] >= 0 && c[0] < w as i64 && c[1] < h as i64)
                .for_each(|c| {
                    let to = grid
                        .at(c[0] as u32, c[1] as u32)
                        .and_then(|key| doc.swatch(key))
                        .and_then(|at| doc.ramp_step(at, by));
                    if let Some(to) = to {
                        stepped.entry(to).or_default().push(*c);
                    }
                });
            if stepped.is_empty() {
                bail!(
                    "none of these pixels can step {}: their colours are in no ramp, or already at its end (klad palette --ramp groups colours)",
                    if by > 0 { "lighter" } else { "darker" }
                );
            }
            return Ok(stepped
                .into_iter()
                .map(|(to, cells)| PixelSpec {
                    color: Some(to.to_string()),
                    cells,
                    ..plain.clone()
                })
                .collect());
        }
        let Some(percent) = spec.dither else {
            return Ok(vec![PixelSpec { cells: placed, ..plain }]);
        };
        let (on, off): (Vec<pixel::Cell>, Vec<pixel::Cell>) =
            placed.into_iter().partition(|c| pixel::dithered(*c, percent));
        let first = (!on.is_empty()).then(|| PixelSpec {
            cells: on,
            ..plain.clone()
        });
        let second = spec
            .second
            .as_ref()
            .filter(|_| !off.is_empty())
            .map(|colour| PixelSpec {
                color: Some(colour.clone()),
                cells: off,
                ..plain.clone()
            });
        let both: Vec<PixelSpec> = first.into_iter().chain(second).collect();
        if both.is_empty() {
            bail!("a dither of {percent}% with no second colour leaves no pixel to draw");
        }
        Ok(both)
    }

    pub fn settle_pixels(&self, ops: &[Op]) -> Result<Vec<Op>> {
        if !ops.iter().any(|op| matches!(op, Op::Pixel(spec) if !spec.settled())) {
            return Ok(ops.to_vec());
        }
        let mut doc = self.doc.clone();
        let mut applied = Applied::default();
        let mut out = Vec::with_capacity(ops.len());
        ops.iter().enumerate().try_for_each(|(i, op)| {
            let made = match op {
                Op::Pixel(spec) if !spec.settled() => self
                    .settled(&doc, &applied.marks, spec)
                    .with_context(|| format!("op {}: pixels on {}", i + 1, spec.layer))?
                    .into_iter()
                    .map(Op::Pixel)
                    .collect(),
                other => vec![other.clone()],
            };
            made.iter().try_for_each(|op| {
                crate::ops::apply(&mut doc, op, &mut applied).with_context(|| format!("op {}", i + 1))?;
                crate::timing::grow(&mut doc);
                Ok::<_, anyhow::Error>(())
            })?;
            out.extend(made);
            Ok::<_, anyhow::Error>(())
        })?;
        Ok(out)
    }

    pub fn apply_as(&mut self, ops: &[Op], author: &str) -> Result<Applied> {
        self.ensure_here()?;
        let ops = &self.settle_pixels(ops)?[..];
        let (mut doc, mut applied) = apply_all(&self.doc, ops)?;
        self.embed_library(
            applied
                .marks
                .iter()
                .flat_map(|p| p.changes.iter().flat_map(MarkChange::brushes)),
        )?;
        let plan = applied.marks.clone();
        let written = applied
            .marks
            .iter_mut()
            .map(|pending| {
                let mut marks = self.read_marks(&pending.layer, &pending.cel)?;
                pending
                    .changes
                    .iter_mut()
                    .try_for_each(|change| self.apply_change(&doc, &plan, &mut marks, change, &pending.cel))?;
                Ok((pending.layer.clone(), pending.cel.clone(), marks))
            })
            .collect::<Result<Vec<_>>>()?;
        name_parts(&mut doc, &applied.marks);
        let mut weights = applied.weights.clone();
        applied
            .renamed_bones
            .iter()
            .try_for_each(|(layer, old, new)| -> Result<()> {
                if !weights.iter().any(|(l, _)| l == layer) {
                    weights.push((layer.clone(), self.read_weights(layer)?));
                }
                if let Some((_, w)) = weights.iter_mut().find(|(l, _)| l == layer)
                    && let Some(map) = w.maps.remove(old)
                {
                    w.maps.insert(new.clone(), map);
                }
                Ok(())
            })?;
        written.iter().for_each(|(_, cel, marks)| doc.note_marks(cel, marks));
        let touched: Vec<PathBuf> = written
            .iter()
            .map(|(layer, cel, _)| self.strokes_path(layer, cel))
            .chain(applied.dropped_cels.iter().map(|(l, c)| self.strokes_path(l, c)))
            .chain(weights.iter().map(|(l, _)| self.weights_path(l)))
            .collect();
        checkpoint(self, &doc, author, &summarize(ops), &touched)?;
        self.doc = doc;
        written
            .iter()
            .try_for_each(|(layer, cel, marks)| self.write_marks(layer, cel, marks).map(|_| ()))?;
        weights
            .iter()
            .try_for_each(|(layer, w)| write_atomic(&self.weights_path(layer), &w.encode()?))?;
        applied.dropped_cels.iter().for_each(|(layer, cel)| {
            let _ = fs::remove_file(self.strokes_path(layer, cel));
        });
        self.save()?;
        Ok(applied)
    }

    pub fn apply_change(
        &self,
        doc: &Document,
        plan: &[PendingMarks],
        marks: &mut Vec<Mark>,
        change: &mut MarkChange,
        cel: &str,
    ) -> Result<()> {
        self.change_marks(doc, plan, marks, change, cel)?;
        crate::pixel::bake(marks);
        Ok(())
    }

    fn change_marks(
        &self,
        doc: &Document,
        plan: &[PendingMarks],
        marks: &mut Vec<Mark>,
        change: &mut MarkChange,
        cel: &str,
    ) -> Result<()> {
        match change {
            MarkChange::Copy { layer, cel, upto } => {
                *marks = self.marks_after(doc, plan, layer, cel, *upto)?;
                Ok(())
            }
            MarkChange::Paste {
                sources,
                held,
                transform,
                cut,
                made,
            } => {
                let copies = sources
                    .iter()
                    .map(|source| {
                        let from = self.marks_after(doc, plan, &source.layer, &source.cel, source.upto)?;
                        source
                            .ids
                            .iter()
                            .try_for_each(|id| match from.iter().any(|m| m.id() == *id) {
                                true => Ok(()),
                                false => bail!("{} does not exist", markedit::address(&source.cel, *id)),
                            })?;
                        let chosen: BTreeSet<u32> = source.ids.iter().copied().collect();
                        let taken: BTreeSet<u32> = strokes_of(&from)
                            .filter(|s| s.on.iter().any(|id| chosen.contains(id)))
                            .map(|s| s.id)
                            .chain(chosen.iter().copied())
                            .collect();
                        Ok(from
                            .into_iter()
                            .filter(|m| taken.contains(&m.id()))
                            .map(|m| (source.cel.clone(), m))
                            .collect::<Vec<_>>())
                    })
                    .collect::<Result<Vec<_>>>()?
                    .into_iter()
                    .flatten()
                    .chain(held.iter().cloned())
                    .collect();
                *made = markedit::paste(marks, copies, transform.as_ref(), cut.as_deref(), doc.mark_ids(cel))?;
                Ok(())
            }
            MarkChange::Add(_) => {
                let from = marks.len();
                markedit::apply(marks, change, cel, doc.mark_ids(cel), |_| None)?;
                self.attach_added(marks, from)
            }
            _ => {
                let defs = match strokes_of(marks).any(|s| !s.on.is_empty()) {
                    true => self.brush_defs(strokes_of(marks).map(|s| s.brush.as_str()))?,
                    false => BTreeMap::new(),
                };
                let alone = markedit::apply_following(marks, change, cel, doc.mark_ids(cel), |id| defs.get(id))?;
                self.reattach(marks, &alone)
            }
        }
    }

    fn reattach(&self, marks: &mut [Mark], alone: &[u32]) -> Result<()> {
        if alone.is_empty() {
            return Ok(());
        }
        let defs = self.brush_defs(strokes_of(marks).map(|s| s.brush.as_str()))?;
        marks.iter_mut().for_each(|m| {
            if let Mark::Stroke(s) = m
                && alone.contains(&s.id)
            {
                s.on.clear();
            }
        });
        let at: Vec<usize> = (0..marks.len()).filter(|&i| alone.contains(&marks[i].id())).collect();
        at.into_iter().for_each(|i| attach::attach(marks, i, |id| defs.get(id)));
        Ok(())
    }

    pub fn brush_defs<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Result<BTreeMap<String, BrushDef>> {
        ids.into_iter()
            .collect::<BTreeSet<&str>>()
            .into_iter()
            .filter_map(|id| self.brush(id).map(|def| def.map(|d| (id.to_string(), d))).transpose())
            .collect()
    }

    fn attach_added(&self, marks: &mut [Mark], from: usize) -> Result<()> {
        let added = self.brush_defs(strokes_of(&marks[from..]).map(|s| s.brush.as_str()))?;
        let attaching = strokes_of(&marks[from..])
            .any(|s| s.on.is_empty() && added.get(&s.brush).and_then(attach::modifier).is_some());
        if !attaching {
            return Ok(());
        }
        let defs = self.brush_defs(strokes_of(marks).map(|s| s.brush.as_str()))?;
        (from..marks.len()).for_each(|at| attach::attach(marks, at, |id| defs.get(id)));
        Ok(())
    }

    fn marks_after(
        &self,
        doc: &Document,
        plan: &[PendingMarks],
        layer: &str,
        cel: &str,
        upto: usize,
    ) -> Result<Vec<Mark>> {
        let mut marks = self.read_marks(layer, cel)?;
        if let Some(pending) = plan.iter().find(|p| p.layer == layer && p.cel == cel) {
            pending
                .changes
                .iter()
                .take(upto)
                .try_for_each(|c| self.apply_change(doc, plan, &mut marks, &mut c.clone(), cel))?;
        }
        Ok(marks)
    }

    pub fn replace_marks(&mut self, layer: &str, cel: &str, marks: &[Mark], author: &str, summary: &str) -> Result<()> {
        checkpoint(self, &self.doc, author, summary, &[self.strokes_path(layer, cel)])?;
        self.write_marks(layer, cel, marks)?;
        self.doc.note_marks(cel, marks);
        self.save()
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join(".cache")
    }

    pub fn reload(&mut self) -> Result<()> {
        let rev = self.doc.rev;
        let opened = Self::open(&self.root)?;
        self.doc = opened.doc;
        self.doc.rev = self.doc.rev.max(rev + 1);
        self.seen = opened.seen;
        Ok(())
    }

    pub fn ensure_unchanged(&self) -> Result<()> {
        match self.changed_on_disk() {
            true => Err(Changed.into()),
            false => Ok(()),
        }
    }

    pub fn stamp_path(&self) -> PathBuf {
        self.cache_dir().join("sync.json")
    }

    pub fn stamp(&self, author: &str) -> Result<SyncStamp> {
        self.ensure_here()?;
        let stamp = SyncStamp {
            rev: self.doc.rev,
            author: author.to_string(),
            at_ms: now_ms(),
        };
        write_atomic(&self.stamp_path(), serde_json::to_string(&stamp)?.as_bytes())?;
        Ok(stamp)
    }

    pub fn read_stamp(&self) -> Option<SyncStamp> {
        serde_json::from_str(&fs::read_to_string(self.stamp_path()).ok()?).ok()
    }
}

pub fn summarize(ops: &[Op]) -> String {
    let parts: Vec<String> = ops
        .iter()
        .map(|op| match op {
            Op::AddLayer { layer, .. } => format!("add layer {}", layer["kind"].as_str().unwrap_or("")),
            Op::AddNode { node, .. } => format!("add {}", node["type"].as_str().unwrap_or("node")),
            Op::AddCel { layer, .. } => format!("add cel to {layer}"),
            Op::AddMask { layer, .. } => format!("add mask to {layer}"),
            Op::Lasso(spec) => format!(
                "lasso {}on {}",
                match (spec.cut, &spec.action) {
                    (true, LassoAction::Remove) => "cut and delete ",
                    (false, LassoAction::Remove) => "delete ",
                    (true, _) => "cut and move ",
                    (false, _) => "move ",
                },
                spec.layer
            ),
            Op::Set { id, .. } => format!("set {id}"),
            Op::Remove { ids } => format!("rm {}", ids.join(" ")),
            Op::Move { id, .. } => format!("mv {id}"),
            Op::Stroke(spec) => format!("stroke on {}", spec.layer),
            Op::Fill(FillSpec {
                like: Some(cel), layer, ..
            }) => format!("fills on {layer} like {cel}"),
            Op::Fill(spec) => format!("fill on {}", spec.layer),
            Op::Pixel(spec) if spec.erase => format!("erase pixels on {}", spec.layer),
            Op::Pixel(spec) => format!("pixels on {}", spec.layer),
            Op::PixelGrid(grid) => format!("pixel grid on {}", grid.layer),
            Op::Palette(_) => "palette".to_string(),
            Op::Transform { ids, .. } => format!("transform {}", ids.join(" ")),
            Op::Detach { ids } => format!("detach {}", ids.join(" ")),
            Op::Style { from, ids } => format!("the look of {from} on {}", ids.join(" ")),
            Op::Order { ids, to } => format!(
                "order {} to the {}",
                ids.join(" "),
                match to {
                    crate::markedit::Order::Front => "front",
                    crate::markedit::Order::Back => "back",
                    crate::markedit::Order::Forward => "next place up",
                    crate::markedit::Order::Backward => "next place down",
                }
            ),
            Op::Shift(spec) => format!("transform {}", spec.layer),
            Op::Path { id, .. } => format!("path {id}"),
            Op::Copy(spec) => format!(
                "copy {} mark{} to {}",
                spec.ids.len() + spec.held.len(),
                if spec.ids.len() + spec.held.len() == 1 { "" } else { "s" },
                match &spec.to {
                    crate::ops::CopyTarget::Cel(cel) => cel.clone(),
                    crate::ops::CopyTarget::Frame { frame, .. } => format!("frame {frame}"),
                }
            ),
            Op::Timeline { origin: Some(_), .. } => "timeline origin".to_string(),
            Op::Timeline { .. } => "timeline".to_string(),
            Op::Canvas { size: Some([w, h]), .. } => format!("the canvas, {w} by {h} px"),
            Op::Canvas {
                background: Some(Some(hex)),
                ..
            } => format!("the paper, {hex}"),
            Op::Canvas {
                background: Some(None), ..
            } => "a see-through paper".to_string(),
            Op::Canvas {
                tile: Some(Some([w, h])),
                ..
            } => format!("tiles of {w}x{h}"),
            Op::Canvas { tile: Some(None), .. } => "no tiles".to_string(),
            Op::Canvas { wrap: Some(true), .. } => "the canvas wraps".to_string(),
            Op::Canvas { .. } => "the canvas stops at its edges".to_string(),
            Op::Grid(_) => "the grid".to_string(),
            Op::Guides(_) => "the guides".to_string(),
            Op::Assists(_) => "the drawing guides".to_string(),
            Op::Atmosphere(Some(_)) => "atmosphere".to_string(),
            Op::Atmosphere(None) => "atmosphere off".to_string(),
            Op::Maps(Some(_)) => "maps".to_string(),
            Op::Maps(None) => "maps off".to_string(),
            Op::Clip(edit) => match edit {
                ClipEdit::Add(clip) => format!("add clip {}", clip.name),
                ClipEdit::Set { name, .. } => format!("set clip {name}"),
                ClipEdit::Remove { name } => format!("rm clip {name}"),
            },
            Op::Export { .. } => "export folder".to_string(),
            Op::Frames(FrameSpec { insert, at, count, .. }) => format!(
                "{} {count} frame{} at {at}",
                if *insert { "insert" } else { "remove" },
                if *count == 1 { "" } else { "s" }
            ),
            Op::Duplicate { layer } => format!("duplicate layer {layer}"),
            Op::Part { ids, name } if name.is_empty() => format!("take {} out of their part", ids.join(", ")),
            Op::Part { ids, name } => format!("part {name}: {}", ids.join(", ")),
            Op::Ink(spec) => format!("ink {} on {}", spec.from.join(", "), spec.layer),
            Op::Light(spec) => format!("light {}", spec.from.join(", ")),
            Op::Hatch(spec) => format!("hatch on {}", spec.layer),
            Op::Paint(spec) => format!("paint on {}", spec.layer),
            Op::Scatter(spec) => format!("scatter on {}", spec.layer),
            Op::Foliage(spec) => format!("foliage on {}", spec.layer),
            Op::PaintOver(spec) => format!("paint over on {}", spec.layer),
            Op::Bone(spec) => format!("bones on {}", spec.layer),
            Op::Ik(spec) => format!("IK on {}", spec.layer),
            Op::Attach(spec) => format!("{} attached", spec.layer),
            Op::Key(spec) => format!("keys on {} at frame {}", spec.id, spec.frame),
            Op::Weights(spec) => format!("weights on {}", spec.layer),
            Op::Pose(spec) => format!("pose on {} at frame {}", spec.layer, spec.to),
            Op::Grass(spec) => format!("grass on {}", spec.layer),
            Op::Inbetween(spec) if spec.redo => "redo in-betweens".to_string(),
            Op::Inbetween(spec) => format!(
                "in-between {} frames {} to {}",
                spec.layers.join(","),
                spec.from.unwrap_or_default(),
                spec.to.unwrap_or_default()
            ),
            Op::Retime(spec) => format!(
                "retime frames {} to {} {}",
                spec.from,
                spec.to,
                match spec.action {
                    crate::retime::Retime::On(n) => format!("on {n}s"),
                    crate::retime::Retime::Fit(n) => format!("into {n} frames"),
                    crate::retime::Retime::Reverse => "reversed".to_string(),
                    crate::retime::Retime::Pingpong => "ping-pong".to_string(),
                }
            ),
            Op::Cel(spec) => match &spec.action {
                CelAction::New { layer } => format!("new drawing on {layer}"),
                CelAction::Dup { cel } => format!("duplicate {cel}"),
                CelAction::Link { cel } => format!("link {cel}"),
                CelAction::Unlink { cel } => format!("unlink {cel}"),
                CelAction::Move { cel } => format!("move {cel} to frame {}", spec.frame.unwrap_or(0)),
            },
        })
        .collect();
    let grouped = parts.iter().fold(Vec::<(String, usize)>::new(), |mut acc, part| {
        match acc.last_mut() {
            Some((last, n)) if last == part => *n += 1,
            _ => acc.push((part.clone(), 1)),
        }
        acc
    });
    let text = grouped
        .iter()
        .map(|(part, n)| if *n > 1 { format!("{part} x{n}") } else { part.clone() })
        .collect::<Vec<_>>()
        .join(", ");
    if text.chars().count() > 120 {
        format!("{}...", text.chars().take(117).collect::<String>())
    } else {
        text
    }
}

static OPENED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn remember(root: &Path) {
    let mut opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    if !opened.iter().any(|r| r == root) {
        opened.push(root.to_path_buf());
    }
}

pub fn opened() -> Vec<PathBuf> {
    OPENED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn within(root: &Path, path: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(root) else {
        return false;
    };
    if !rest.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        return false;
    }
    let linked = rest
        .components()
        .scan(root.to_path_buf(), |at, part| {
            at.push(part);
            Some(at.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()))
        })
        .any(|link| link);
    !linked
        || match (path.canonicalize(), root.canonicalize()) {
            (Ok(to), Ok(root)) => to.starts_with(root),
            _ => false,
        }
}

pub fn make_folder(dir: &Path) -> Result<()> {
    if let Some(root) = opened()
        .into_iter()
        .filter(|root| dir.starts_with(root))
        .find(|root| !within(root, dir))
    {
        bail!(
            "{} is a link that leads outside the drawing {}; klad does not write through it",
            dir.display(),
            root.display()
        );
    }
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(root) = opened()
        .into_iter()
        .find(|root| dir.starts_with(root) && !root.is_dir())
    {
        return Err(Elsewhere(root).into());
    }
    fs::create_dir_all(dir).with_context(|| format!("making the folder {}", dir.display()))
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        make_folder(parent)?;
    }
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".tmp-{}-{n}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("renaming into {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Kind;
    use crate::fill::Fill;
    use crate::synth::Synth;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("draw-bundle-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_writer_finds_out_when_the_document_changed_under_it() {
        use crate::ops::parse_lines;
        let dir = scratch("changed");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let mut first = Bundle::create(&dir, doc).unwrap();
        let mut second = Bundle::open(&dir).unwrap();
        assert!(first.ensure_unchanged().is_ok());
        second
            .apply(&parse_lines(r#"{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}"#).unwrap())
            .unwrap();
        let refused = first.ensure_unchanged().unwrap_err();
        assert_eq!(refused.downcast_ref::<Changed>(), Some(&Changed));
        let rev = first.doc.rev;
        first.reload().unwrap();
        assert!(first.ensure_unchanged().is_ok());
        assert!(first.doc.rev > rev, "a reload is a new revision for the caches");
        let checked_out = fs::read(first.strokes_path("l1", "c1")).unwrap();
        write_atomic(&first.strokes_path("l1", "c1"), &checked_out).unwrap();
        assert!(
            first.ensure_unchanged().is_err(),
            "a stroke file replaced from outside, as git checkout does, with doc.json untouched"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_drawing_whose_folder_was_renamed_is_found_and_its_old_place_is_never_made_again() {
        use crate::ops::parse_lines;
        let dir = scratch("renamed");
        fs::create_dir_all(&dir).unwrap();
        let (old, new, away) = (dir.join("first.klad"), dir.join("second.klad"), dir.join("away"));
        let mut bundle = Bundle::blank(
            &old,
            &Blank {
                layers: 2,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let stroke = |layer: &str| parse_lines(&format!(r#"{{"op":"stroke","layer":"{layer}","path":"M1 1 L60 60"}}"#));
        let places: Vec<(String, String)> = bundle
            .doc
            .all_layers()
            .iter()
            .map(|l| (l.id.clone(), l.cels()[0].id.clone()))
            .collect();
        let [(l1, c1), (l2, c2)] = [places[0].clone(), places[1].clone()];
        let (l1, c1, l2, c2) = (l1.as_str(), c1.as_str(), l2.as_str(), c2.as_str());
        let marks =
            |root: &Path, layer: &str, cel: &str| Bundle::open(root).unwrap().read_marks(layer, cel).unwrap().len();
        bundle.apply(&stroke(l1).unwrap()).unwrap();
        bundle.apply(&stroke(l2).unwrap()).unwrap();
        assert_eq!(bundle.whereabouts(), Whereabouts::Here);
        fs::rename(&old, &new).unwrap();
        let refused = bundle.apply(&stroke(l1).unwrap()).unwrap_err();
        assert_eq!(refused.downcast_ref::<Elsewhere>(), Some(&Elsewhere(old.clone())));
        assert!(bundle.write_marks(l1, c1, &[]).is_err());
        assert!(bundle.stamp("cli").is_err());
        assert!(crate::history::step(&mut bundle, crate::history::Stack::Undo).is_err());
        assert!(write_atomic(&old.join(".cache").join("picture"), b"x").is_err());
        assert!(make_folder(&old.join("fonts")).is_err());
        assert!(!old.exists(), "nothing makes the old folder again");
        assert_eq!(bundle.whereabouts(), Whereabouts::Renamed(new.clone()));
        Bundle::blank(&old, &Blank::default(), "cli").unwrap();
        assert_eq!(
            bundle.whereabouts(),
            Whereabouts::Renamed(new.clone()),
            "another drawing under the old name is not this one"
        );
        assert!(bundle.apply(&stroke(l1).unwrap()).is_err());
        assert!(Bundle::open(&old).unwrap().doc.all_layers().len() == 1);
        fs::remove_dir_all(&old).unwrap();
        bundle.follow(new.clone());
        assert_eq!(bundle.whereabouts(), Whereabouts::Here);
        bundle.apply(&stroke(l1).unwrap()).unwrap();
        assert_eq!((marks(&new, l1, c1), marks(&new, l2, c2)), (2, 1));
        crate::history::step(&mut bundle, crate::history::Stack::Undo)
            .unwrap()
            .unwrap();
        assert_eq!((marks(&new, l1, c1), marks(&new, l2, c2)), (1, 1));
        fs::create_dir_all(&away).unwrap();
        fs::rename(&new, away.join("second.klad")).unwrap();
        assert_eq!(bundle.whereabouts(), Whereabouts::Gone);
        assert!(bundle.apply(&stroke(l2).unwrap()).is_err());
        assert!(!new.exists() && !old.exists());
        assert_eq!(marks(&away.join("second.klad"), l2, c2), 1);
        let other = Bundle::blank(&new, &Blank::default(), "cli").unwrap();
        let mut state = here::read(&new).unwrap();
        state.tag = format!("{}x", bundle.doc.here.tag);
        fs::write(here::path(&new), serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(
            bundle.whereabouts(),
            Whereabouts::Gone,
            "another drawing at the old place is not this one: {:?}",
            other.doc.here.tag
        );
        fs::remove_dir_all(&new).unwrap();
        let copy = |from: &Path, to: &Path| {
            fn walk(from: &Path, to: &Path) {
                fs::create_dir_all(to).unwrap();
                fs::read_dir(from)
                    .unwrap()
                    .filter_map(|e| e.ok())
                    .for_each(|e| match e.path().is_dir() {
                        true => walk(&e.path(), &to.join(e.file_name())),
                        false => fs::copy(e.path(), to.join(e.file_name())).map(|_| ()).unwrap(),
                    });
            }
            walk(from, to)
        };
        copy(&away.join("second.klad"), &new);
        assert_eq!(
            bundle.whereabouts(),
            Whereabouts::Replaced,
            "the same drawing put back as a new folder, as a restore from a backup does"
        );
        assert!(
            bundle.apply(&stroke(l2).unwrap()).is_err(),
            "until it is taken as the drawing's folder"
        );
        bundle.adopt();
        bundle.reload().unwrap();
        bundle.apply(&stroke(l2).unwrap()).unwrap();
        assert_eq!((marks(&new, l2, c2), marks(&away.join("second.klad"), l2, c2)), (2, 1));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn marks_held_by_a_copy_are_pasted_when_their_source_is_gone() {
        use crate::ops::{CopySpec, CopyTarget, parse_lines};
        let dir = scratch("held");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                layers: 2,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let places: Vec<(String, String)> = bundle
            .doc
            .all_layers()
            .iter()
            .map(|l| (l.id.clone(), l.cels()[0].id.clone()))
            .collect();
        let [(from, source), (to, target)] = [places[0].clone(), places[1].clone()];
        bundle
            .apply(
                &parse_lines(&format!(
                    r#"{{"op":"stroke","layer":"{from}","path":"M10 10 L90 10"}}
{{"op":"stroke","layer":"{from}","path":"M10 40 L90 40"}}"#
                ))
                .unwrap(),
            )
            .unwrap();
        let held: Vec<(String, Mark)> = bundle
            .read_marks(&from, &source)
            .unwrap()
            .into_iter()
            .map(|m| (source.clone(), m))
            .collect();
        let starts = |marks: &[Mark]| -> Vec<(f32, f32)> { strokes_of(marks).map(|s| s.samples[0].pos()).collect() };
        let copied = starts(&held.iter().map(|(_, m)| m.clone()).collect::<Vec<_>>());
        let gone: Vec<String> = held.iter().map(|(cel, m)| markedit::address(cel, m.id())).collect();
        bundle.apply(&[Op::Remove { ids: gone }]).unwrap();
        assert!(bundle.read_marks(&from, &source).unwrap().is_empty());
        let paste = |cut: Option<Vec<[f32; 2]>>| {
            Op::Copy(CopySpec {
                ids: Vec::new(),
                held: held.clone(),
                to: CopyTarget::Frame {
                    frame: 0,
                    layer: Some(to.clone()),
                },
                transform: None,
                cut,
            })
        };
        bundle.apply(&[paste(None)]).unwrap();
        let pasted = bundle.read_marks(&to, &target).unwrap();
        assert_eq!(starts(&pasted), copied, "the marks are pasted as they were held");
        assert!(pasted.iter().all(|m| m.cuts().is_empty()));
        let half = vec![[0.0, 0.0], [50.0, 0.0], [50.0, 100.0], [0.0, 100.0]];
        bundle.apply(&[paste(Some(half))]).unwrap();
        let pasted = bundle.read_marks(&to, &target).unwrap();
        assert_eq!(pasted.len(), 4);
        assert!(
            pasted[2..].iter().all(|m| m.cuts().len() == 1),
            "with a loop, the part inside it"
        );
        let ids: BTreeSet<u32> = pasted.iter().map(Mark::id).collect();
        assert_eq!(ids.len(), 4, "every pasted mark has an id of its own");
        crate::history::step(&mut bundle, crate::history::Stack::Undo)
            .unwrap()
            .unwrap();
        assert_eq!(bundle.read_marks(&to, &target).unwrap().len(), 2);
        let nothing = Op::Copy(CopySpec {
            ids: Vec::new(),
            held: Vec::new(),
            to: CopyTarget::Cel(target.clone()),
            transform: None,
            cut: None,
        });
        assert!(bundle.apply(&[nothing]).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn edits_leave_the_lines_of_doc_json_they_did_not_change() {
        use crate::ops::parse_lines;
        let dir = scratch("lines");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                layers: 2,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let read = || fs::read_to_string(dir.join("doc.json")).unwrap();
        assert!(!read().contains("\"rev\"") && !read().contains("nextId"), "{}", read());
        let before = read();
        bundle
            .apply(&parse_lines(r#"{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}"#).unwrap())
            .unwrap();
        assert_eq!(read(), before, "a stroke changes its stroke file only");
        bundle
            .apply(&parse_lines(r#"{"op":"set","id":"l3","opacity":0.5}"#).unwrap())
            .unwrap();
        let after = read();
        let new: Vec<&str> = after.lines().filter(|l| !before.lines().any(|b| b == *l)).collect();
        assert_eq!(new, vec!["      \"opacity\": 0.5,"], "only the opacity line: {after}");
        assert!(after.lines().count() - before.lines().count() <= 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copies_of_a_drawing_never_make_the_same_id() {
        use crate::ops::parse_lines;
        let made = scratch("copy-ids");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 1;
        Bundle::create(&made, doc).unwrap();
        let edit = r#"{"op":"add","layer":{"kind":"paint","name":"more"}}
{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}
{"op":"stroke","layer":"l1","path":"M2 1 L50 60"}"#;
        let copy = |n: usize| {
            let to = scratch(&format!("copy-ids-{n}"));
            fs::create_dir_all(to.join("strokes")).unwrap();
            fs::copy(made.join("doc.json"), to.join("doc.json")).unwrap();
            to
        };
        let ids = |dir: &Path| {
            let mut bundle = Bundle::open(dir).unwrap();
            bundle.apply(&parse_lines(edit).unwrap()).unwrap();
            let marks: Vec<u32> = bundle.read_marks("l1", "c1").unwrap().iter().map(Mark::id).collect();
            (bundle.doc.ids(), marks, bundle.doc.here.tag.clone())
        };
        let (mine, my_marks, my_tag) = ids(&made);
        assert_eq!(my_tag, "", "the copy it was made in keeps plain ids");
        assert!(mine.contains("l2") && my_marks == vec![1, 2], "{mine:?} {my_marks:?}");
        (0..40).for_each(|n| {
            let dir = copy(n);
            let (theirs, their_marks, tag) = ids(&dir);
            let fresh: Vec<&String> = theirs.difference(&mine).collect();
            assert_eq!(fresh.len(), 2, "{theirs:?}");
            assert!(
                fresh.iter().all(|id| id.ends_with(&tag) && !mine.contains(*id)),
                "{fresh:?} against {mine:?}"
            );
            assert!(their_marks.iter().all(|id| !my_marks.contains(id)), "{their_marks:?}");
            assert_eq!(
                their_marks
                    .iter()
                    .map(|id| markedit::address("c1", *id))
                    .collect::<Vec<_>>(),
                vec![format!("c1:s1{tag}"), format!("c1:s2{tag}")]
            );
            let again = ids(&dir);
            assert_eq!(again.2, tag, "a copy keeps its tag");
            fs::remove_dir_all(&dir).unwrap();
        });
        fs::remove_dir_all(&made).unwrap();
    }

    #[test]
    fn a_copy_keeps_counting_after_a_branch_switch() {
        use crate::ops::parse_lines;
        let dir = scratch("branch");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 1;
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        let main_doc = fs::read(dir.join("doc.json")).unwrap();
        bundle
            .apply(
                &parse_lines(
                    r#"{"op":"add","layer":{"kind":"paint","name":"branch"}}
{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}"#,
                )
                .unwrap(),
            )
            .unwrap();
        fs::write(dir.join("doc.json"), &main_doc).unwrap();
        fs::remove_file(bundle.strokes_path("l1", "c1")).unwrap();
        let mut back = Bundle::open(&dir).unwrap();
        back.apply(
            &parse_lines(
                r#"{"op":"add","layer":{"kind":"paint","name":"main"}}
{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            !back.doc.ids().contains("l2"),
            "l2 went to the other branch: {:?}",
            back.doc.ids()
        );
        assert_eq!(back.read_marks("l1", "c1").unwrap()[0].id(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_drawing_with_an_id_used_twice_is_refused_then_repaired() {
        use crate::ops::parse_lines;
        let dir = scratch("twice");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l48qa", "mine", "c49qa"));
        doc.layers.push(Layer::paint("l70", "theirs", "c50qa"));
        doc.next_id = 70;
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        bundle
            .apply(
                &parse_lines(
                    r#"{"op":"stroke","layer":"l48qa","path":"M1 1 L60 60"}
{"op":"stroke","layer":"l70","path":"M60 1 L1 60"}
{"op":"stroke","layer":"l70","path":"M30 1 L30 60"}"#,
                )
                .unwrap(),
            )
            .unwrap();
        let text = fs::read_to_string(dir.join("doc.json"))
            .unwrap()
            .replace("\"l70\"", "\"l48qa\"");
        fs::write(dir.join("doc.json"), text).unwrap();
        fs::rename(
            dir.join("strokes/l70/c50qa.strokes"),
            dir.join("strokes/l48qa/c50qa.strokes"),
        )
        .unwrap();
        let refused = Bundle::open(&dir).err().unwrap();
        assert!(refused.downcast_ref::<repair::UsedTwice>().is_some(), "{refused:#}");
        assert!(
            format!("{refused:#}").contains("id l48qa is used twice: klad repair"),
            "{refused:#}"
        );
        let repaired = Bundle::repair(&dir).unwrap();
        let to = repaired.renamed[0].to.clone();
        assert_eq!(
            (repaired.renamed[0].what, repaired.renamed[0].name.as_str()),
            ("layer", "theirs")
        );
        assert_eq!(
            repaired.files,
            vec![Moved {
                from: "strokes/l48qa/c50qa.strokes".into(),
                to: format!("strokes/{to}/c50qa.strokes"),
                copied: false
            }]
        );
        let opened = Bundle::open(&dir).unwrap();
        assert_eq!(opened.read_marks("l48qa", "c49qa").unwrap().len(), 1);
        assert_eq!(
            opened.read_marks(&to, "c50qa").unwrap().len(),
            2,
            "their strokes came along"
        );
        assert_eq!(
            Bundle::repair(&dir).unwrap(),
            Repaired::default(),
            "nothing left to repair"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawings_from_before_keep_their_ids_and_count_on() {
        let dir = scratch("before");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("doc.json"),
            r#"{"format": "klad/4", "rev": 31, "canvas": {"width": 64, "height": 64},
"layers": [{"id": "l6", "kind": "paint", "name": "ink", "cels": [{"id": "c12", "frame": 0}]}], "nextId": 12}"#,
        )
        .unwrap();
        let mut bundle = Bundle::open(&dir).unwrap();
        assert_eq!((bundle.doc.rev, bundle.doc.next_id), (31, 12));
        let id = bundle.doc.alloc_id('l');
        assert!(id.starts_with("l13") && id.len() == 5, "{id}");
        assert!(bundle.doc.locate("l6").is_some() && bundle.doc.locate("c12").is_some());
        bundle.save().unwrap();
        let text = fs::read_to_string(dir.join("doc.json")).unwrap();
        assert!(text.contains(crate::doc::FORMAT) && !text.contains("nextId"), "{text}");
        assert_eq!(Bundle::open(&dir).unwrap().doc.rev, 32);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_moved_drawing_pushes_the_drawings_it_lands_on_and_leaves_its_frames_blank() {
        use crate::ops::parse_lines;
        let dir = scratch("move");
        let mut doc = Document::new(64, 64);
        doc.timeline.frames = 12;
        let mut layer = Layer::paint("l1", "ink", "c1");
        if let Some(cels) = layer.cels_mut() {
            cels[0].hold = Some(2);
            cels.push(crate::doc::Cel::at("c2", 2));
            cels[1].hold = Some(2);
            cels.push(crate::doc::Cel::at("c3", 4));
            cels[2].hold = Some(3);
            cels.push(crate::doc::Cel::at("c4", 7));
        }
        doc.layers.push(layer);
        doc.next_id = 10;
        let mut b = Bundle::create(&dir, doc).unwrap();
        let starts = |b: &Bundle| -> Vec<(String, u32, Option<u32>)> {
            b.doc
                .layer("l1")
                .unwrap()
                .cels()
                .iter()
                .map(|c| (c.id.clone(), c.frame, c.hold))
                .collect()
        };
        b.apply(&parse_lines(r#"{"op":"cel","move":"c1","frame":9}"#).unwrap())
            .unwrap();
        assert_eq!(starts(&b)[0], ("c2".into(), 2, Some(2)));
        assert!(starts(&b).contains(&("c1".into(), 9, Some(2))));
        assert!(starts(&b).contains(&("c4".into(), 7, Some(2))), "{:?}", starts(&b));
        b.apply(&parse_lines(r#"{"op":"cel","move":"c1","frame":5}"#).unwrap())
            .unwrap();
        let after = starts(&b);
        assert!(after.contains(&("c3".into(), 4, Some(1))), "{after:?}");
        assert!(after.contains(&("c1".into(), 5, Some(2))), "{after:?}");
        assert!(after.contains(&("c4".into(), 7, Some(2))), "{after:?}");
        b.apply(&parse_lines(r#"{"op":"cel","move":"c1","frame":6}"#).unwrap())
            .unwrap();
        let after = starts(&b);
        assert!(after.contains(&("c1".into(), 6, Some(2))), "{after:?}");
        assert!(after.contains(&("c4".into(), 8, Some(2))), "{after:?}");
        (0..3).for_each(|_| {
            crate::history::step(&mut b, crate::history::Stack::Undo).unwrap();
        });
        assert_eq!(starts(&b)[0], ("c1".into(), 0, Some(2)));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parts_name_marks_and_follow_them_through_dup_unlink_and_copy() {
        use crate::ops::parse_lines;
        let dir = scratch("parts");
        let mut doc = Document::new(64, 64);
        doc.timeline.frames = 6;
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let mut b = Bundle::create(&dir, doc).unwrap();
        let run = |b: &mut Bundle, text: &str| b.apply(&parse_lines(text).unwrap()).map(|_| ());
        let parts = |b: &Bundle, cel: &str| -> Vec<(String, Vec<u32>)> {
            match b.doc.locate(cel) {
                Some(Loc::Cel(path, c)) => b.doc.layer_at(&path).cels()[c].parts.clone().into_iter().collect(),
                _ => panic!("no cel {cel}"),
            }
        };
        let named = |pairs: &[(&str, &[u32])]| -> Vec<(String, Vec<u32>)> {
            pairs.iter().map(|(n, ids)| (n.to_string(), ids.to_vec())).collect()
        };
        run(
            &mut b,
            r#"{"op":"stroke","layer":"l1","path":"M1 1 L30 30","part":"leaf"}
{"op":"stroke","layer":"l1","path":"M30 1 L1 30"}
{"op":"stroke","layer":"l1","path":"M5 5 L9 9","part":"leaf"}
{"op":"part","ids":["c1:s2"],"name":"stem"}"#,
        )
        .unwrap();
        assert_eq!(parts(&b, "c1"), named(&[("leaf", &[1, 3]), ("stem", &[2])]));
        run(&mut b, r#"{"op":"part","ids":["c1:s2"],"name":"leaf"}"#).unwrap();
        assert_eq!(parts(&b, "c1"), named(&[("leaf", &[1, 3, 2])]));
        let refused = format!(
            "{:#}",
            run(&mut b, r#"{"op":"part","ids":["c1:s9"],"name":"x"}"#).unwrap_err()
        );
        assert!(refused.contains("c1:s9 does not exist"), "{refused}");
        run(
            &mut b,
            r#"{"op":"cel","dup":"c1","frame":2,"id":"c2"}
{"op":"cel","link":"c1","frame":4,"id":"c3"}"#,
        )
        .unwrap();
        run(&mut b, r#"{"op":"cel","unlink":"c3"}"#).unwrap();
        assert_eq!(parts(&b, "c2"), parts(&b, "c1"));
        assert_eq!(parts(&b, "c3"), parts(&b, "c1"));
        run(
            &mut b,
            r#"{"op":"part","ids":["c2:s3"],"name":""}
{"op":"copy","ids":["c1:s1","c1:s3"],"to":"c2","x":4}"#,
        )
        .unwrap();
        assert_eq!(parts(&b, "c2"), named(&[("leaf", &[1, 2, 4, 5])]));
        crate::history::step(&mut b, crate::history::Stack::Undo).unwrap();
        assert_eq!(parts(&b, "c2"), parts(&b, "c1"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_duplicated_layer_copies_its_drawings_links_and_mask_with_new_ids() {
        use crate::ops::parse_lines;
        let dir = scratch("duplicate");
        let mut doc = Document::new(64, 64);
        doc.timeline.frames = 6;
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let mut b = Bundle::create(&dir, doc).unwrap();
        b.apply(
            &parse_lines(
                r#"{"op":"stroke","layer":"l1","path":"M1 1 L60 60"}
{"op":"set","id":"c1","hold":2}
{"op":"cel","link":"c1","frame":3}
{"op":"add","mask":{"name":"m"},"in":"l1"}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let made = b
            .apply(&parse_lines(r#"{"op":"duplicate","layer":"l1"}"#).unwrap())
            .unwrap();
        let copy = made.added[0].clone();
        let layers: Vec<String> = b.doc.layers.iter().map(|l| l.id.clone()).collect();
        assert_eq!(layers, ["l1".to_string(), copy.clone()]);
        let dup = b.doc.layer(&copy).unwrap().clone();
        assert_eq!(dup.name, "ink copy");
        let cels = dup.cels();
        assert_eq!(cels.len(), 2);
        assert_ne!(cels[0].id, "c1");
        assert_eq!(cels[1].link.as_deref(), Some(cels[0].id.as_str()));
        assert_eq!(
            b.read_marks(&copy, &cels[0].id).unwrap(),
            b.read_marks("l1", "c1").unwrap()
        );
        assert!(
            dup.mask
                .as_ref()
                .is_some_and(|m| m.id != b.doc.layer("l1").unwrap().mask.as_ref().unwrap().id)
        );
        b.doc.validate().unwrap();
        crate::history::step(&mut b, crate::history::Stack::Undo).unwrap();
        assert_eq!(b.doc.layers.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drawings_copy_their_strokes_keep_ids_and_undo() {
        use crate::history::{Stack, step};
        use crate::ops::parse_lines;
        let dir = scratch("drawings");
        let mut doc = Document::new(256, 256);
        doc.timeline.frames = 4;
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        let mut marks = crate::stroke::marks(Synth::canvas(256.0, 256.0).strokes(3, 2));
        marks[1].set_id(7);
        bundle.write_marks("l1", "c1", &marks).unwrap();
        let ops = parse_lines(
            r#"{"op":"stroke","layer":"l1","path":"M10 10 L90 90"}
{"op":"cel","dup":"c1","frame":2}
{"op":"stroke","layer":"l1","path":"M20 10 L20 90"}"#,
        )
        .unwrap();
        let applied = bundle.apply(&ops).unwrap();
        let copy = applied.added[0].clone();
        let source = bundle.read_marks("l1", "c1").unwrap();
        let copied = bundle.read_marks("l1", &copy).unwrap();
        assert_eq!(source.len(), 5);
        assert_eq!(copied, source[..4].to_vec());
        assert_eq!(copied.iter().map(Mark::id).collect::<Vec<_>>(), [0, 7, 2, 8]);
        bundle
            .apply(
                &parse_lines(&format!(
                    r#"{{"op":"cel","link":"{copy}","frame":3}}
{{"op":"rm","id":"{copy}"}}"#
                ))
                .unwrap(),
            )
            .unwrap();
        let heir = bundle.doc.layer("l1").unwrap().cels()[1].clone();
        assert_eq!((heir.frame, heir.link.clone()), (3, None));
        assert_eq!(bundle.read_marks("l1", &heir.id).unwrap(), copied);
        assert!(!bundle.strokes_path("l1", &copy).exists());
        step(&mut bundle, Stack::Undo).unwrap();
        assert_eq!(bundle.read_marks("l1", &copy).unwrap(), copied);
        assert!(!bundle.strokes_path("l1", &heir.id).exists());
        step(&mut bundle, Stack::Undo).unwrap();
        assert!(!bundle.strokes_path("l1", &copy).exists());
        assert_eq!(bundle.read_marks("l1", "c1").unwrap(), marks);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_copy_onto_a_held_frame_gives_the_frame_its_own_drawing_first() {
        use crate::ops::parse_lines;
        let dir = scratch("copy-held");
        let mut doc = Document::new(256, 256);
        doc.timeline.frames = 8;
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        bundle
            .apply(&parse_lines(r#"{"op":"stroke","layer":"l1","path":"M10 10 L90 10"}"#).unwrap())
            .unwrap();
        bundle
            .apply(&parse_lines(r#"{"op":"copy","ids":["c1:s1"],"frame":5,"y":20}"#).unwrap())
            .unwrap();
        let cels = bundle.doc.layer("l1").unwrap().cels().to_vec();
        assert_eq!(cels.iter().map(|c| c.frame).collect::<Vec<_>>(), [0, 5]);
        assert_eq!(
            bundle.read_marks("l1", "c1").unwrap().len(),
            1,
            "frames 0 to 4 keep their drawing"
        );
        assert_eq!(
            bundle.read_marks("l1", &cels[1].id).unwrap().len(),
            2,
            "frame 5 holds a copy of the drawing it showed, and the copied stroke"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copies_take_new_ids_move_on_the_way_and_undo_in_one_step() {
        use crate::history::{Stack, step};
        use crate::markedit::{Copied, MarkChange};
        use crate::ops::parse_lines;
        let dir = scratch("copies");
        let mut doc = Document::new(256, 256);
        doc.timeline.frames = 4;
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.layers.push(Layer::paint("l2", "other", "c2"));
        doc.next_id = 10;
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        let ops = parse_lines(
            r#"{"op":"set","id":"c1","hold":1}
{"op":"stroke","layer":"l1","path":"M10 10 L90 10"}
{"op":"stroke","layer":"l1","path":"M10 40 L90 40"}
{"op":"stroke","layer":"l1","path":"M10 70 L90 70"}"#,
        )
        .unwrap();
        bundle.apply(&ops).unwrap();
        let source = bundle.read_marks("l1", "c1").unwrap();
        let copy = parse_lines(
            r#"{"op":"copy","ids":["c1:s3","c1:s1"],"frame":2,"x":5,"y":-4}
{"op":"stroke","layer":"l1","path":"M50 50 L60 60"}
{"op":"copy","ids":["c1:s4"],"to":"c2"}"#,
        )
        .unwrap();
        let applied = bundle.apply(&copy).unwrap();
        let target = bundle.doc.layer("l1").unwrap().cels()[1].clone();
        assert_eq!((target.frame, applied.added.clone()), (2, vec![target.id.clone()]));
        let made: Vec<Copied> = applied
            .marks
            .iter()
            .flat_map(|p| p.changes.iter())
            .flat_map(|c| match c {
                MarkChange::Paste { made, .. } => made.clone(),
                _ => Vec::new(),
            })
            .collect();
        let pair = |cel: &str, from: u32, to: u32| Copied {
            cel: cel.to_string(),
            from,
            to,
        };
        assert_eq!(made, [pair("c1", 1, 1), pair("c1", 3, 2), pair("c1", 4, 1)]);
        let copied = bundle.read_marks("l1", &target.id).unwrap();
        let first = copied[0].as_stroke().unwrap().samples[0].pos();
        assert_eq!((copied.len(), first), (2, (15.0, 6.0)));
        assert_eq!(copied[1].as_stroke().unwrap().samples[0].pos(), (15.0, 66.0));
        let other = bundle.read_marks("l2", "c2").unwrap();
        assert_eq!(other[0].as_stroke().unwrap().samples, {
            let s = bundle.read_marks("l1", "c1").unwrap();
            s[3].as_stroke().unwrap().samples.clone()
        });
        step(&mut bundle, Stack::Undo).unwrap();
        assert_eq!(bundle.read_marks("l1", "c1").unwrap(), source);
        assert!(bundle.read_marks("l2", "c2").unwrap().is_empty());
        assert_eq!(bundle.doc.layer("l1").unwrap().cels().len(), 1);
        let cut =
            parse_lines(r#"{"op":"copy","ids":["c1:s1"],"to":"c1","cut":[[0,0],[50,0],[50,100],[0,100]]}"#).unwrap();
        bundle.apply(&cut).unwrap();
        let marks = bundle.read_marks("l1", "c1").unwrap();
        assert_eq!((marks.len(), marks[3].cuts().len()), (4, 1));
        let link = parse_lines(r#"{"op":"cel","link":"c1","frame":3,"id":"k"}"#).unwrap();
        bundle.apply(&link).unwrap();
        let refused = bundle.apply(&parse_lines(r#"{"op":"copy","ids":["c1:s1"],"to":"k"}"#).unwrap());
        assert!(format!("{:#}", refused.unwrap_err()).contains("copy into c1 instead"));
        let missing = bundle.apply(&parse_lines(r#"{"op":"copy","ids":["c1:s9"],"to":"c2"}"#).unwrap());
        assert!(format!("{:#}", missing.unwrap_err()).contains("c1:s9 does not exist"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bundle_round_trip() {
        let dir = scratch("trip");
        let mut doc = Document::new(256, 256);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        let bundle = Bundle::create(&dir, doc.clone()).unwrap();
        let strokes = Synth::canvas(256.0, 256.0).strokes(10, 2);
        bundle
            .write_marks("l1", "c1", &crate::stroke::marks(strokes.clone()))
            .unwrap();
        let opened = Bundle::open(&dir).unwrap();
        assert_eq!(opened.doc.rev, 1);
        assert_eq!(opened.doc.layers, doc.layers);
        assert_eq!(opened.read_strokes("l1", "c1").unwrap(), strokes);
        assert!(opened.read_strokes("l1", "missing").unwrap().is_empty());
        let stamp = opened.stamp("cli").unwrap();
        assert_eq!(opened.read_stamp(), Some(stamp));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_drawing_in_the_old_format_is_refused_and_left_alone() {
        let dir = scratch("old-format");
        fs::create_dir_all(&dir).unwrap();
        let old = r##"{"format":"draw-anything/9","rev":3,"canvas":{"width":128,"height":128},"layers":[]}"##;
        fs::write(dir.join("doc.json"), old).unwrap();
        let error = format!("{:#}", Bundle::open(&dir).err().unwrap());
        assert!(error.contains("old .draw format"), "{error}");
        assert_eq!(fs::read_to_string(dir.join("doc.json")).unwrap(), old);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn strokes_embed_their_brush_on_first_use() {
        let dir = scratch("embed");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        let stroke = |brush: &str| {
            crate::ops::parse_lines(&format!(
                r#"{{"op":"stroke","layer":"l1","brush":"{brush}","path":"M1 1 L40 40"}}"#
            ))
            .unwrap()
        };
        bundle.apply(&stroke("marker")).unwrap();
        assert_eq!(bundle.brushes().unwrap()["marker"], brushes::library("marker").unwrap());
        let rev = bundle.doc.rev;
        let err = bundle.apply(&stroke("nope")).unwrap_err().to_string();
        assert!(err.contains("unknown brush") && err.contains("marker"), "{err}");
        assert_eq!(Bundle::open(&dir).unwrap().doc.rev, rev);
        assert_eq!(bundle.read_strokes("l1", "c1").unwrap().len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn masks_clips_locks_and_lassos_go_through_ops() {
        let dir = scratch("masks");
        let mut doc = Document::new(128, 64);
        doc.layers.push(Layer::paint("l1", "flat", "c1"));
        doc.layers.push(Layer::paint("l2", "shade", "c2"));
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        let run = |bundle: &mut Bundle, text: &str| bundle.apply(&crate::ops::parse_lines(text).unwrap());
        let added = run(&mut bundle, r#"{"op":"add","mask":{},"in":"l2","hide":true}"#).unwrap();
        let mask = added.added[0].clone();
        let shade = bundle.doc.layer("l2").unwrap();
        let mask_cel = shade.mask.as_ref().unwrap().cels()[0].id.clone();
        assert_eq!(shade.mask.as_ref().unwrap().name, "mask");
        let hidden = bundle.read_marks(&mask, &mask_cel).unwrap();
        assert_eq!(hidden[0].as_fill().unwrap().coverage.pixels(), 128 * 64);
        assert!(run(&mut bundle, r#"{"op":"add","mask":{},"in":"l2"}"#).is_err());
        assert!(
            run(
                &mut bundle,
                r#"{"op":"mv","id":"l1","above":"MASK"}"#.replace("MASK", &mask).as_str()
            )
            .is_err()
        );
        assert!(run(&mut bundle, r#"{"op":"set","id":"l2","mask":null}"#).is_err());
        run(&mut bundle, r#"{"op":"set","id":"l2","clip":true,"lockAlpha":true}"#).unwrap();
        run(
            &mut bundle,
            r#"{"op":"stroke","layer":"l2","path":"M0 30 L120 30","size":6}
{"op":"stroke","layer":"l1","path":"M0 10 L120 10","size":6}"#,
        )
        .unwrap();
        assert!(bundle.read_marks("l2", "c2").unwrap()[0].locked());
        assert!(!bundle.read_marks("l1", "c1").unwrap()[0].locked());
        let line = format!(r#"{{"op":"stroke","layer":"{mask}","path":"M0 0 L10 10","brush":"eraser"}}"#);
        run(&mut bundle, &line).unwrap();
        assert_eq!(bundle.read_marks(&mask, &mask_cel).unwrap().len(), 2);
        let lasso = run(
            &mut bundle,
            r#"{"op":"lasso","layer":"l2","polygon":[[40,0],[80,0],[80,64],[40,64]],"cut":true,"x":0,"y":20}"#,
        )
        .unwrap();
        assert_eq!(lasso.marks[0].changes[0].ids(), vec![2]);
        let marks = bundle.read_marks("l2", "c2").unwrap();
        assert_eq!(marks.len(), 2);
        assert!(marks.iter().all(|m| m.locked() && m.cuts().len() == 1));
        assert!(
            run(
                &mut bundle,
                r#"{"op":"lasso","layer":"l2","polygon":[[40,0],[80,0],[80,8]],"rm":true}"#
            )
            .unwrap_err()
            .to_string()
            .contains("holds no strokes")
        );
        run(&mut bundle, &format!(r#"{{"op":"rm","id":"{mask}"}}"#)).unwrap();
        assert!(bundle.doc.layer("l2").unwrap().mask.is_none());
        assert!(!bundle.strokes_path(&mask, &mask_cel).exists());
        crate::history::step(&mut bundle, crate::history::Stack::Undo).unwrap();
        assert_eq!(bundle.read_marks(&mask, &mask_cel).unwrap().len(), 2);
        assert_eq!(
            Bundle::open(&dir).unwrap().doc.layer(&mask).map(|m| m.id.clone()),
            Some(mask)
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn apply_saves_and_drops_removed_stroke_files() {
        let dir = scratch("apply");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        let mut bundle = Bundle::create(&dir, doc).unwrap();
        bundle
            .write_marks(
                "l1",
                "c1",
                &crate::stroke::marks(Synth::canvas(64.0, 64.0).strokes(2, 1)),
            )
            .unwrap();
        let ops = crate::ops::parse_lines(r#"{"op":"rm","id":"l1"}"#).unwrap();
        let applied = bundle.apply(&ops).unwrap();
        assert_eq!(applied.removed, vec!["l1"]);
        assert!(!bundle.strokes_path("l1", "c1").exists());
        assert_eq!(Bundle::open(&dir).unwrap().doc.rev, 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pixel_layer_takes_whole_pixels_bound_to_the_palette() {
        use crate::ops::parse_lines;
        let dir = scratch("pixels");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 16,
                height: 12,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].clone();
        assert!(layer.pixel() && layer.kind() == Kind::Paint && layer.kind_name() == "pixel");
        let cel = layer.cels()[0].id.clone();
        bundle
            .apply(
                &parse_lines(&format!(
                    "{}\n{}\n{}",
                    r##"{"op":"palette","add":"#f0c8a0","name":"skin"}"##,
                    format_args!(
                        r##"{{"op":"pixel","layer":"{}","color":"skin","cells":[[2,3],[3,3],[4,3],[-1,3],[99,3]]}}"##,
                        layer.id
                    ),
                    format_args!(
                        r##"{{"op":"pixel","layer":"{}","color":"#2b2d42","cells":[[3,3],[3,4]]}}"##,
                        layer.id
                    ),
                ))
                .unwrap(),
            )
            .unwrap();
        let skin = bundle.doc.palette[0].clone();
        let ink = bundle.doc.palette[1].clone();
        assert!(!skin.id.is_empty() && !ink.id.is_empty() && skin.id != ink.id);
        assert_eq!(
            (ink.color.as_str(), ink.name.as_str()),
            ("#2b2d42", ""),
            "a new colour joins the palette"
        );
        let marks = bundle.read_marks(&layer.id, &cel).unwrap();
        let fills: Vec<&Fill> = crate::stroke::fills_of(&marks).collect();
        assert_eq!(fills.len(), 2);
        assert_eq!(fills[0].entry(), Some(skin.id.as_str()));
        assert_eq!(
            fills[0].coverage.cells().collect::<Vec<_>>(),
            [[2, 3], [3, 3], [4, 3]],
            "cells off the canvas are dropped"
        );
        assert!(fills[0].coverage.alpha.iter().all(|a| *a == 0 || *a == 255));
        assert_eq!(fills[1].color(), crate::color::parse_hex("#2b2d42").unwrap());
        let address = crate::markedit::address(&cel, fills[0].id);
        bundle
            .apply(
                &parse_lines(&format!(
                    "{}\n{}\n{}",
                    format_args!(r##"{{"op":"set","id":"{address}","color":"#2b2d42"}}"##),
                    format_args!(r##"{{"op":"transform","ids":["{address}"],"x":1.4,"y":0}}"##),
                    format_args!(
                        r##"{{"op":"pixel","layer":"{}","erase":true,"cells":[[3,4]]}}"##,
                        layer.id
                    ),
                ))
                .unwrap(),
            )
            .unwrap();
        let marks = bundle.read_marks(&layer.id, &cel).unwrap();
        let fills: Vec<&Fill> = crate::stroke::fills_of(&marks).collect();
        assert_eq!(
            fills[0].entry(),
            Some(ink.id.as_str()),
            "a recoloured mark is bound to the new entry"
        );
        assert_eq!(
            fills[0].coverage.cells().collect::<Vec<_>>(),
            [[3, 3], [4, 3], [5, 3]],
            "moves are whole pixels"
        );
        assert_eq!(fills.len(), 2, "an eraser leaves no mark of its own");
        assert_eq!(
            fills[1].coverage.cells().collect::<Vec<_>>(),
            [[3, 3]],
            "it takes its pixels out of the marks under it"
        );
        assert_eq!(
            bundle.doc.palette.len(),
            2,
            "a colour the palette has is not added again"
        );
        fn refuse(doc: &Document, line: String) -> String {
            format!(
                "{:#}",
                crate::ops::apply_all(doc, &parse_lines(&line).unwrap()).unwrap_err()
            )
        }
        assert!(
            refuse(
                &bundle.doc,
                format!(r##"{{"op":"stroke","layer":"{}","path":"M1 1 L9 9"}}"##, layer.id)
            )
            .contains("pixel layer"),
            "brush strokes stay off the grid"
        );
        assert!(
            refuse(
                &bundle.doc,
                format!(
                    r##"{{"op":"fill","layer":"{}","polygon":[[1,1],[9,1],[9,9]]}}"##,
                    layer.id
                )
            )
            .contains("pixel layer")
        );
        assert!(
            refuse(
                &bundle.doc,
                format!(
                    r##"{{"op":"pixel","layer":"{}","color":"teal","cells":[[1,1]]}}"##,
                    layer.id
                )
            )
            .contains("teal")
        );
        assert!(
            refuse(
                &bundle.doc,
                format!(
                    r##"{{"op":"pixel","layer":"{}","color":"skin","cells":[[40,40]]}}"##,
                    layer.id
                )
            )
            .contains("none of the 1 cells")
        );
        let paint = bundle
            .apply(&parse_lines(r##"{"op":"add","layer":{"kind":"paint","name":"paint"}}"##).unwrap())
            .unwrap()
            .added[0]
            .clone();
        let wrong = refuse(
            &bundle.doc,
            format!(r##"{{"op":"pixel","layer":"{paint}","color":"skin","cells":[[1,1]]}}"##),
        );
        assert!(wrong.contains("pixels go into pixel layers"), "{wrong}");
        bundle
            .apply(&parse_lines(r##"{"op":"add","layer":{"kind":"pixel","name":"more"}}"##).unwrap())
            .unwrap();
        assert!(bundle.doc.find_layer("more").unwrap().pixel());
        assert!(Bundle::open(&dir).unwrap().doc.find_layer("more").unwrap().pixel());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn palette_variants_swap_colours_keep_their_own_edits_and_leave_the_base_alone() {
        use crate::ops::parse_lines;
        let dir = scratch("variants");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 8,
                height: 8,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let cel = bundle.doc.layers[0].cels()[0].id.clone();
        let run = |bundle: &mut Bundle, lines: &str| bundle.apply(&parse_lines(lines).unwrap()).unwrap();
        let fails = |bundle: &mut Bundle, line: &str| -> String {
            format!("{:#}", bundle.apply(&parse_lines(line).unwrap()).unwrap_err())
        };
        run(
            &mut bundle,
            &format!(
                "{}\n{}\n{}\n{}\n{}",
                r##"{"op":"palette","add":"#c0392b","name":"team"}"##,
                r##"{"op":"palette","add":"#2b2d42","name":"ink"}"##,
                r##"{"op":"palette","add":"#f0c8a0","name":"skin"}"##,
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"team","cells":[[1,1],[2,1]]}}"##),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","cells":[[3,3]]}}"##),
            ),
        );
        let shown = |bundle: &Bundle| -> Vec<String> {
            crate::stroke::fills_of(&bundle.read_marks(&layer, &cel).unwrap())
                .map(|f| crate::color::to_hex(f.color()))
                .collect()
        };
        let palette = |bundle: &Bundle| -> Vec<String> { bundle.doc.palette.iter().map(|s| s.color.clone()).collect() };
        let team = bundle.doc.palette[0].id.clone();
        assert!(bundle.doc.variants.is_empty() && bundle.doc.shown_variant() == "base");

        run(&mut bundle, r##"{"op":"palette","newVariant":"blue"}"##);
        assert_eq!(bundle.doc.shown_variant(), "blue", "a new variant is shown at once");
        assert!(
            bundle.doc.palette.iter().all(|s| !s.id.is_empty()),
            "every colour has an id now"
        );
        assert_eq!(shown(&bundle), ["#c0392b", "#2b2d42"], "it starts as what was shown");
        run(&mut bundle, r##"{"op":"palette","recolour":"team","to":"#2a6fdb"}"##);
        assert_eq!(shown(&bundle), ["#2a6fdb", "#2b2d42"]);
        assert_eq!(
            bundle.doc.variants.sets[0].colors.get(&team).map(String::as_str),
            Some("#2a6fdb")
        );
        assert_eq!(bundle.doc.variants.base.get(&team).map(String::as_str), Some("#c0392b"));

        run(&mut bundle, r##"{"op":"palette","variant":"base"}"##);
        assert_eq!(shown(&bundle), ["#c0392b", "#2b2d42"], "the base kept its colour");
        assert_eq!(palette(&bundle)[0], "#c0392b");
        assert!(bundle.doc.variants.base.is_empty());
        run(&mut bundle, r##"{"op":"palette","recolour":"ink","to":"#101020"}"##);
        run(&mut bundle, r##"{"op":"palette","recolour":"team","to":"#d0402b"}"##);
        run(&mut bundle, r##"{"op":"palette","variant":"Blue"}"##);
        assert_eq!(
            shown(&bundle),
            ["#2a6fdb", "#101020"],
            "a variant follows the base where it has no colour of its own, and keeps the ones it has"
        );
        assert_eq!(bundle.doc.variants.base.get(&team).map(String::as_str), Some("#d0402b"));

        run(&mut bundle, r##"{"op":"palette","newVariant":"green"}"##);
        run(&mut bundle, r##"{"op":"palette","recolour":"team","to":"#3a9d5d"}"##);
        assert_eq!(bundle.doc.variant_names(), ["base", "blue", "green"]);
        let colour_of = |bundle: &Bundle, name: &str| -> String {
            bundle
                .doc
                .variant_colours(name)
                .unwrap()
                .into_iter()
                .find(|(id, _)| *id == team)
                .unwrap()
                .1
        };
        assert_eq!(
            (
                colour_of(&bundle, "base"),
                colour_of(&bundle, "blue"),
                colour_of(&bundle, "green")
            ),
            ("#d0402b".to_string(), "#2a6fdb".to_string(), "#3a9d5d".to_string())
        );
        let dress = bundle.doc.dress("blue").unwrap();
        assert_eq!(dress.len(), 1, "only the colours that differ from what is shown");
        assert!(dress.contains_key(&team));
        assert!(bundle.doc.dress("green").unwrap().is_empty());

        run(&mut bundle, r##"{"op":"palette","recolour":"team","to":"#d0402b"}"##);
        assert!(
            bundle.doc.variants.sets[1].colors.is_empty() && bundle.doc.variants.base.is_empty(),
            "set back to the base colour, it is no longer the variant's own"
        );
        run(&mut bundle, r##"{"op":"palette","recolour":"team","to":"#3a9d5d"}"##);
        crate::history::step(&mut bundle, crate::history::Stack::Undo).unwrap();
        assert_eq!(shown(&bundle)[0], "#d0402b", "undo takes the variant's colour back");
        assert!(bundle.doc.variants.sets[1].colors.is_empty());
        crate::history::step(&mut bundle, crate::history::Stack::Redo).unwrap();

        run(
            &mut bundle,
            r##"{"op":"palette","renameVariant":"green","to":"forest"}"##,
        );
        assert_eq!(bundle.doc.shown_variant(), "forest");
        assert!(
            fails(
                &mut bundle,
                r##"{"op":"palette","renameVariant":"forest","to":"blue"}"##
            )
            .contains("already has")
        );
        assert!(fails(&mut bundle, r##"{"op":"palette","newVariant":"Base"}"##).contains("other than base"));
        assert!(fails(&mut bundle, r##"{"op":"palette","variant":"pink"}"##).contains("base, blue, forest"));
        assert!(fails(&mut bundle, r##"{"op":"palette","rmVariant":"base"}"##).contains("cannot be removed"));

        run(&mut bundle, r##"{"op":"palette","rm":"team"}"##);
        assert!(
            bundle.doc.variants.sets.iter().all(|v| v.colors.is_empty()) && bundle.doc.variants.base.is_empty(),
            "a removed colour leaves the variants too"
        );
        run(&mut bundle, r##"{"op":"palette","recolour":"skin","to":"#ffe0c0"}"##);
        run(&mut bundle, r##"{"op":"palette","rmVariant":"forest"}"##);
        assert_eq!(
            bundle.doc.shown_variant(),
            "base",
            "removing the shown variant shows the base"
        );
        assert_eq!(palette(&bundle)[1], "#f0c8a0", "with the base's colours");
        let reopened = Bundle::open(&dir).unwrap();
        assert_eq!(reopened.doc.variants, bundle.doc.variants);
        assert_eq!(reopened.doc.variant_names(), ["base", "blue"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_swatch_change_recolours_the_marks_bound_to_it_and_ramps_and_loads_shape_the_palette() {
        use crate::ops::parse_lines;
        let dir = scratch("palette");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 16,
                height: 16,
                pixel: true,
                frames: 2,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let first = bundle.doc.layers[0].cels()[0].id.clone();
        let run = |bundle: &mut Bundle, lines: &str| bundle.apply(&parse_lines(lines).unwrap()).unwrap();
        run(
            &mut bundle,
            &format!(
                "{}\n{}\n{}\n{}\n{}",
                r##"{"op":"palette","add":"#f0c8a0","name":"skin"}"##,
                r##"{"op":"palette","add":"#2b2d42","name":"ink"}"##,
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"skin","cells":[[1,1],[2,1]]}}"##),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","cells":[[3,3]]}}"##),
                format_args!(r##"{{"op":"add","cel":{{"frame":1}},"in":"{layer}"}}"##),
            ),
        );
        run(
            &mut bundle,
            &format!(r##"{{"op":"pixel","layer":"{layer}","frame":1,"color":"skin","cells":[[5,5]]}}"##),
        );
        let second = bundle.doc.layers[0].cels()[1].id.clone();
        let colours = |bundle: &Bundle, cel: &str| -> Vec<(String, Option<String>)> {
            crate::stroke::fills_of(&bundle.read_marks(&layer, cel).unwrap())
                .map(|f| (crate::color::to_hex(f.color()), f.entry().map(String::from)))
                .collect()
        };
        let skin = bundle.doc.palette[0].id.clone();
        let ink = bundle.doc.palette[1].id.clone();
        run(&mut bundle, r##"{"op":"palette","recolour":"skin","to":"#e8b796"}"##);
        assert_eq!(
            colours(&bundle, &first),
            [
                ("#e8b796".to_string(), Some(skin.clone())),
                ("#2b2d42".to_string(), Some(ink.clone()))
            ],
            "the marks of the changed swatch follow it, the others stay"
        );
        assert_eq!(
            colours(&bundle, &second),
            [("#e8b796".to_string(), Some(skin.clone()))],
            "on every drawing"
        );
        crate::history::step(&mut bundle, crate::history::Stack::Undo).unwrap();
        assert_eq!(
            colours(&bundle, &second),
            [("#f0c8a0".to_string(), Some(skin.clone()))],
            "and undo brings it back"
        );
        assert_eq!(bundle.doc.palette[0].color, "#f0c8a0");
        run(&mut bundle, r##"{"op":"palette","add":"#ffd9b3","name":"skin"}"##);
        assert_eq!(
            colours(&bundle, &first)[0].0,
            "#ffd9b3",
            "adding a name again changes its colour, and its marks"
        );
        run(
            &mut bundle,
            r##"{"op":"palette","set":[{"color":"#101020","name":"ink"},{"color":"#ffd9b3","name":"skin"}]}"##,
        );
        let ids: Vec<&str> = bundle.doc.palette.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            ids,
            [ink.as_str(), skin.as_str()],
            "a rewritten palette keeps the ids by name"
        );
        assert_eq!(colours(&bundle, &first)[1], ("#101020".to_string(), Some(ink.clone())));
        run(&mut bundle, r##"{"op":"palette","rm":"ink"}"##);
        assert_eq!(
            colours(&bundle, &first)[1],
            ("#101020".to_string(), None),
            "a mark whose swatch is removed keeps its colour and is bound to nothing"
        );
        run(&mut bundle, r##"{"op":"palette","load":"pico-8"}"##);
        assert_eq!(bundle.doc.palette.len(), 17);
        run(&mut bundle, r##"{"op":"palette","load":"pico-8"}"##);
        assert_eq!(
            bundle.doc.palette.len(),
            17,
            "colours the palette holds are not loaded twice"
        );
        run(
            &mut bundle,
            r##"{"op":"palette","load":[{"color":"#123456","name":"skin"},{"color":"#abcdef","name":"sky","ramp":"blues"}]}"##,
        );
        let last: Vec<(&str, &str, &str)> = bundle.doc.palette[17..]
            .iter()
            .map(|s| (s.color.as_str(), s.name.as_str(), s.ramp.as_str()))
            .collect();
        assert_eq!(
            last,
            [("#123456", "", ""), ("#abcdef", "sky", "blues")],
            "a name already taken is dropped"
        );
        run(
            &mut bundle,
            r##"{"op":"palette","ramp":"reds","of":["#ff004d","#7e2553","#ab5236"]}"##,
        );
        let reds: Vec<&str> = bundle.doc.ramp("reds").iter().map(|s| s.color.as_str()).collect();
        assert_eq!(
            reds,
            ["#ff004d", "#7e2553", "#ab5236"],
            "a ramp keeps the order it is given"
        );
        let at = bundle.doc.swatch("#ff004d").unwrap();
        assert_eq!(
            bundle.doc.palette[at..at + 3]
                .iter()
                .map(|s| s.ramp.as_str())
                .collect::<Vec<_>>(),
            ["reds", "reds", "reds"],
            "and its colours sit side by side"
        );
        run(&mut bundle, r##"{"op":"palette","ramp":"reds","of":[]}"##);
        assert!(bundle.doc.ramp("reds").is_empty());
        let refuse = |line: &str| {
            format!(
                "{:#}",
                crate::ops::apply_all(&bundle.doc, &parse_lines(line).unwrap()).unwrap_err()
            )
        };
        assert!(format!("{:#}", parse_lines(r##"{"op":"palette","load":"nes"}"##).unwrap_err()).contains("comes with"));
        assert!(refuse(r##"{"op":"palette","recolour":"teal","to":"#000000"}"##).contains("teal"));
        assert!(
            format!(
                "{:#}",
                parse_lines(r##"{"op":"palette","recolour":"skin"}"##).unwrap_err()
            )
            .contains("\"to\"")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_pixel_fill_reads_the_drawing_as_the_batch_leaves_it() {
        use crate::ops::parse_lines;
        let dir = scratch("pixel-fill");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 12,
                height: 10,
                pixel: true,
                layers: 2,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let (colour, lines) = (bundle.doc.layers[0].id.clone(), bundle.doc.layers[1].id.clone());
        let cel = |bundle: &Bundle, layer: &str| bundle.doc.layer(layer).unwrap().cels()[0].id.clone();
        bundle
            .apply(
                &parse_lines(&format!(
                    "{}\n{}\n{}\n{}",
                    format_args!(r##"{{"op":"pixel","layer":"{lines}","color":"#22223b","rect":[2,2,6,5]}}"##),
                    format_args!(r##"{{"op":"pixel","layer":"{lines}","color":"#f2c14e","fill":[4,4]}}"##),
                    format_args!(
                        r##"{{"op":"pixel","layer":"{colour}","color":"#ef233c","fill":[4,4],"ref":"{lines}"}}"##
                    ),
                    format_args!(r##"{{"op":"pixel","layer":"{colour}","color":"#8ecae6","fill":[0,0],"ref":"all"}}"##),
                ))
                .unwrap(),
            )
            .unwrap();
        let cells = |bundle: &Bundle, layer: &str, at: usize| -> Vec<[u32; 2]> {
            crate::stroke::fills_of(&bundle.read_marks(layer, &cel(bundle, layer)).unwrap())
                .nth(at)
                .unwrap()
                .coverage
                .cells()
                .collect()
        };
        assert_eq!(cells(&bundle, &lines, 0).len(), 18, "the outline of a 6 by 5 rectangle");
        assert_eq!(
            cells(&bundle, &lines, 1).len(),
            12,
            "a fill in the same batch sees the rectangle drawn just before it"
        );
        assert_eq!(
            cells(&bundle, &colour, 0).len(),
            12,
            "a fill on another layer reads the layer it is pointed at: the inside again, now one colour"
        );
        assert_eq!(
            cells(&bundle, &colour, 1).len(),
            120 - 30,
            "reading every layer, the outside stops at the rectangle"
        );
        let fill = crate::stroke::fills_of(&bundle.read_marks(&lines, &cel(&bundle, &lines)).unwrap())
            .nth(1)
            .unwrap()
            .clone();
        assert!(fill.on_grid() && fill.entry().is_some());
        let refuse = |line: String| format!("{:#}", bundle.settle_pixels(&parse_lines(&line).unwrap()).unwrap_err());
        assert!(
            refuse(format!(
                r##"{{"op":"pixel","layer":"{lines}","color":"#000000","fill":[40,4]}}"##
            ))
            .contains("off the 12x10 canvas")
        );
        assert!(
            format!(
                "{:#}",
                parse_lines(&format!(
                    r##"{{"op":"pixel","layer":"{lines}","color":"#000000","fill":[4,4],"rect":[0,0,2,2]}}"##
                ))
                .unwrap_err()
            )
            .contains("not several")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_grid_of_several_colours_lands_on_one_new_drawing_past_the_last_frame() {
        use crate::ops::parse_lines;
        let dir = scratch("pixel-grid-frame");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 8,
                height: 8,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let grid = |frame: u32| {
            format!(
                r##"{{"op":"pixel","layer":"{layer}","frame":{frame},"rows":["ab","ba"],"legend":{{"a":"#112233","b":"#aabbcc"}}}}"##
            )
        };
        bundle.apply(&parse_lines(&grid(0)).unwrap()).unwrap();
        bundle.apply(&parse_lines(&grid(3)).unwrap()).unwrap();
        let cels = bundle.doc.layers[0].cels();
        assert_eq!(
            cels.iter().map(|c| c.frame).collect::<Vec<_>>(),
            [0, 3],
            "both colours of the grid go on one drawing at frame 3"
        );
        assert_eq!(bundle.read_marks(&layer, &cels[1].id).unwrap().len(), 2);
        assert_eq!(bundle.doc.timeline.frames, 4);
    }

    #[test]
    fn an_eraser_on_a_pixel_layer_waits_for_nothing() {
        use crate::fill::{Coverage, Fill};
        use crate::ops::parse_lines;
        let dir = scratch("pixel-eraser");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 12,
                height: 8,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let cel = bundle.doc.layers[0].cels()[0].id.clone();
        let run = |bundle: &mut Bundle, lines: String| bundle.apply(&parse_lines(&lines).unwrap()).unwrap();
        let grid = |bundle: &Bundle| {
            let marks = bundle.read_marks(&layer, &cel).unwrap();
            crate::pixel::grid_of(&marks, 12, 8)
        };
        let count = |bundle: &Bundle| bundle.read_marks(&layer, &cel).unwrap().len();
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"#aa3344","cells":[[1,1],[2,1],[3,1]]}}"##),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","erase":true,"cells":[[7,1],[8,1],[2,1]]}}"##),
            ),
        );
        assert_eq!(count(&bundle), 1, "the eraser is not kept as a mark");
        assert_eq!(
            (
                grid(&bundle).at(1, 1).is_some(),
                grid(&bundle).at(2, 1),
                grid(&bundle).at(3, 1).is_some()
            ),
            (true, None, true),
            "it took its pixel out of the mark under it"
        );
        let first = crate::markedit::address(&cel, bundle.read_marks(&layer, &cel).unwrap()[0].id());
        run(
            &mut bundle,
            format!(r##"{{"op":"transform","ids":["{first}"],"x":6,"y":0}}"##),
        );
        assert_eq!(
            [7, 8, 9].map(|x| grid(&bundle).at(x, 1).is_some()),
            [true, false, true],
            "pixels moved to where an eraser once went stay whole, and their hole moves with them"
        );
        let mut marks = bundle.read_marks(&layer, &cel).unwrap();
        marks.push(
            Fill::cells(
                900,
                [0.0, 0.0, 0.0, 1.0],
                "",
                true,
                Coverage::from_cells(&[[1, 5], [2, 5]]),
            )
            .into(),
        );
        bundle.write_marks(&layer, &cel, &marks).unwrap();
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"#aa3344","cells":[[1,6]]}}"##),
                format_args!(r##"{{"op":"transform","ids":["{first}"],"x":-6,"y":4}}"##),
            ),
        );
        assert_eq!(
            count(&bundle),
            2,
            "an eraser saved by an earlier build goes with the next edit"
        );
        assert!(
            grid(&bundle).at(1, 5).is_some(),
            "and erases nothing that comes by later"
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(r##"{{"op":"set","id":"{layer}","lockAlpha":true}}"##),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"#223355","cells":[[1,5],[2,5],[5,5]]}}"##),
            ),
        );
        let marks = bundle.read_marks(&layer, &cel).unwrap();
        let last = marks.last().and_then(Mark::as_fill).unwrap();
        assert_eq!(
            (last.coverage.cells().collect::<Vec<_>>(), last.lock),
            (vec![[1, 5]], false),
            "with alpha locked a mark keeps only the pixels it landed on"
        );
    }

    #[test]
    fn pixels_shade_along_their_ramp_dither_between_two_colours_and_take_an_outline() {
        use crate::ops::parse_lines;
        let dir = scratch("pixel-shade");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 12,
                height: 8,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let ramp = crate::palettes::ramp_swatches("green", "#4c9a54", 3).unwrap();
        let keys: Vec<String> = ramp.iter().map(|s| format!("\"{}\"", s.color)).collect();
        let run = |bundle: &mut Bundle, lines: String| bundle.apply(&parse_lines(&lines).unwrap()).unwrap();
        run(
            &mut bundle,
            format!(
                "{}\n{}\n{}\n{}\n{}",
                format_args!(
                    r##"{{"op":"palette","load":{}}}"##,
                    serde_json::to_string(&ramp).unwrap()
                ),
                format_args!(r##"{{"op":"palette","ramp":"green","of":[{}]}}"##, keys.join(",")),
                r##"{"op":"palette","add":"#22223b","name":"ink"}"##,
                format_args!(
                    r##"{{"op":"pixel","layer":"{layer}","color":"green-2","rect":[2,2,4,4],"filled":true}}"##
                ),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","cells":[[9,2]]}}"##),
            ),
        );
        let rows = |bundle: &Bundle| -> Vec<String> {
            let cel = bundle.doc.layers[0].cels()[0].id.clone();
            let grid = crate::pixel::grid_of(&bundle.read_marks(&layer, &cel).unwrap(), 12, 8);
            let legend = crate::pixel::legend(&bundle.doc, &grid);
            crate::pixel::rows(&grid, &legend)
        };
        assert_eq!(
            rows(&bundle)[2],
            "..GGGG...i..",
            "green-1 is g, green-2 is G, green-3 is a"
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(r##"{{"op":"pixel","layer":"{layer}","shade":-1,"rect":[2,4,10,2],"filled":true}}"##),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","shade":1,"cells":[[2,2],[3,2],[9,2],[0,0]]}}"##),
            ),
        );
        assert_eq!(
            rows(&bundle)[..6],
            [
                "............",
                "............",
                "..aaGG...i..",
                "..GGGG......",
                "..gggg......",
                "..gggg......"
            ],
            "the lower half is a step darker and two pixels a step lighter; ink is in no ramp and the empty pixel stays empty"
        );
        let marks = |bundle: &Bundle| {
            let cel = bundle.doc.layers[0].cels()[0].id.clone();
            bundle.read_marks(&layer, &cel).unwrap().len()
        };
        assert_eq!(marks(&bundle), 4, "each shade is one mark per colour it makes");
        run(
            &mut bundle,
            format!(r##"{{"op":"pixel","layer":"{layer}","shade":1,"rect":[2,4,4,2],"filled":true}}"##),
        );
        assert_eq!(rows(&bundle)[4], "..GGGG......", "and a step back up");
        let stuck = bundle
            .settle_pixels(
                &parse_lines(&format!(
                    r##"{{"op":"pixel","layer":"{layer}","shade":1,"cells":[[9,2]]}}"##
                ))
                .unwrap(),
            )
            .unwrap_err();
        assert!(format!("{stuck:#}").contains("in no ramp"), "{stuck:#}");
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(
                    r##"{{"op":"pixel","layer":"{layer}","color":"ink","second":"green-3","dither":50,"rect":[7,4,4,4],"filled":true}}"##
                ),
                format_args!(
                    r##"{{"op":"pixel","layer":"{layer}","color":"ink","dither":25,"rect":[0,6,4,2],"filled":true}}"##
                ),
            ),
        );
        let after = rows(&bundle);
        assert_eq!(&after[4][7..11], "aiai", "a checkerboard of the two colours: {after:?}");
        assert_eq!(&after[5][7..11], "iaia");
        assert_eq!(
            (&after[6][..4], &after[7][..4]),
            ("i.i.", "...."),
            "a quarter of the pixels, the rest left alone"
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                format_args!(r##"{{"op":"rm","ids":["{layer}"]}}"##),
                r##"{"op":"add","layer":{"kind":"pixel","name":"blob","id":"lb"}}"##,
            ),
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                r##"{"op":"pixel","layer":"lb","color":"green-2","rect":[4,3,3,2],"filled":true}"##,
                r##"{"op":"pixel","layer":"lb","color":"ink","outline":true}"##,
            ),
        );
        let blob = |bundle: &Bundle| -> Vec<String> {
            let cel = bundle.doc.layer("lb").unwrap().cels()[0].id.clone();
            let grid = crate::pixel::grid_of(&bundle.read_marks("lb", &cel).unwrap(), 12, 8);
            crate::pixel::rows(&grid, &crate::pixel::legend(&bundle.doc, &grid))
        };
        assert_eq!(
            blob(&bundle)[1..7],
            [
                "............",
                "....iii.....",
                "...iGGGi....",
                "...iGGGi....",
                "....iii.....",
                "............"
            ],
            "one pixel around the block, corners left open"
        );
        run(
            &mut bundle,
            r##"{"op":"pixel","layer":"lb","color":"green-3","outline":true,"inside":true,"diagonal":true}"##
                .to_string(),
        );
        assert_eq!(
            blob(&bundle)[2],
            "....aaa.....",
            "an inside outline recolours the edge pixels: here the ink ring's own edge"
        );
        let wrong = |line: &str| format!("{:#}", parse_lines(line).unwrap_err());
        assert!(
            wrong(r##"{"op":"pixel","layer":"lb","color":"ink","shade":1,"cells":[[1,1]]}"##)
                .contains("leave out color")
        );
        assert!(
            wrong(r##"{"op":"pixel","layer":"lb","color":"ink","second":"ink","cells":[[1,1]]}"##)
                .contains("give dither too")
        );
        assert!(
            wrong(r##"{"op":"pixel","layer":"lb","color":"ink","dither":140,"cells":[[1,1]]}"##).contains("0 to 100")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wrapping_canvas_brings_pixels_fills_and_outlines_round_its_edges_and_a_mirror_twins_them() {
        use crate::ops::parse_lines;
        let dir = scratch("pixel-wrap");
        let mut bundle = Bundle::blank(
            &dir,
            &Blank {
                width: 8,
                height: 6,
                pixel: true,
                ..Blank::default()
            },
            "cli",
        )
        .unwrap();
        let layer = bundle.doc.layers[0].id.clone();
        let rows = |bundle: &Bundle| -> Vec<String> {
            let cel = bundle.doc.layers[0].cels()[0].id.clone();
            let grid = crate::pixel::grid_of(&bundle.read_marks(&layer, &cel).unwrap(), 8, 6);
            crate::pixel::rows(&grid, &crate::pixel::legend(&bundle.doc, &grid))
        };
        let run = |bundle: &mut Bundle, lines: String| bundle.apply(&parse_lines(&lines).unwrap()).unwrap();
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                r##"{"op":"palette","add":"#22223b","name":"ink"}"##,
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","line":[6,1,9,1]}}"##),
            ),
        );
        assert_eq!(
            rows(&bundle)[1],
            "......ii",
            "without wrap the pixels past the edge are dropped"
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}\n{}\n{}",
                r##"{"op":"canvas","wrap":true}"##,
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","line":[6,3,9,3]}}"##),
                format_args!(
                    r##"{{"op":"pixel","layer":"{layer}","color":"ink","cells":[[1,-1],[2,5]],"mirrorX":4}}"##
                ),
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"ink","line":[0,4,7,4]}}"##),
            ),
        );
        assert!(bundle.doc.canvas.wrap);
        assert_eq!(
            rows(&bundle),
            ["........", "......ii", "........", "ii....ii", "iiiiiiii", ".ii..ii."],
            "the line comes back in on the left; the pixel above the top lands on the bottom row; both have a twin across x 4"
        );
        run(
            &mut bundle,
            format!(
                "{}\n{}",
                r##"{"op":"palette","add":"#8ecae6","name":"sky"}"##,
                format_args!(r##"{{"op":"pixel","layer":"{layer}","color":"sky","fill":[3,0]}}"##),
            ),
        );
        assert_eq!(
            rows(&bundle),
            ["ssssssss", "ssssssii", "ssssssss", "iissssii", "iiiiiiii", "siissiis"],
            "the fill goes over the top edge into the bottom row, and stops at the wall of row 4"
        );
        run(&mut bundle, r##"{"op":"canvas","wrap":false}"##.to_string());
        assert!(!bundle.doc.canvas.wrap);
        assert!(
            !fs::read_to_string(dir.join("doc.json")).unwrap().contains("wrap"),
            "wrap off is not written"
        );
        let wrong = format!("{:#}", parse_lines(r##"{"op":"canvas","wrap":"yes"}"##).unwrap_err());
        assert!(wrong.contains("true or false"), "{wrong}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_drawing_reads_and_writes_only_files_that_stay_inside_it() {
        let dir = scratch("within");
        let root = dir.join("art.klad");
        fs::create_dir_all(root.join("images")).unwrap();
        fs::create_dir_all(dir.join("outside")).unwrap();
        fs::write(dir.join("outside/x.png"), b"x").unwrap();
        fs::write(root.join("images/own.png"), b"own").unwrap();
        let link = |to: &Path, at: &str| std::os::unix::fs::symlink(to, root.join(at)).unwrap();
        link(&dir.join("outside/x.png"), "images/out.png");
        link(&root.join("images/own.png"), "images/alias.png");
        link(&dir.join("outside"), "fonts");
        let inside = |rel: &str| within(&root, &root.join(rel));
        assert!(inside("images/own.png"));
        assert!(inside("images/not-yet.png"), "a file not made yet");
        assert!(inside("images/alias.png"), "a link that stays inside");
        assert!(!inside("images/out.png"), "a link that leads out");
        assert!(!inside("fonts/x.png"), "a folder that links out");
        assert!(!inside("../outside/x.png"));
        assert!(!within(&root, &dir.join("outside/x.png")));
        std::os::unix::fs::symlink(&root, dir.join("door.klad")).unwrap();
        assert!(
            within(&dir.join("door.klad"), &dir.join("door.klad/images/own.png")),
            "a drawing opened through a link"
        );

        let drawing = dir.join("mine.klad");
        let mut doc = Document::new(64, 64);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        doc.next_id = 10;
        let bundle = Bundle::create(&drawing, doc).unwrap();
        bundle.write_marks("l1", "c1", &[]).unwrap();
        let theirs = fs::read(bundle.strokes_path("l1", "c1")).unwrap();
        fs::create_dir_all(dir.join("outside/dump")).unwrap();
        fs::write(dir.join("outside/dump/c1.strokes"), &theirs).unwrap();
        fs::remove_dir_all(drawing.join("strokes/l1")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside/dump"), drawing.join("strokes/l1")).unwrap();
        assert!(
            bundle.cel_bytes("l1", "c1").unwrap().is_empty(),
            "a cel that links out reads as empty"
        );
        assert!(bundle.read_marks("l1", "c1").unwrap().is_empty());
        let refused = bundle.write_marks("l1", "c1", &[]).unwrap_err().to_string();
        assert!(refused.contains("leads outside the drawing"), "{refused}");
        assert_eq!(
            fs::read_dir(dir.join("outside/dump")).unwrap().count(),
            1,
            "nothing new lands outside"
        );
        assert_eq!(fs::read(dir.join("outside/dump/c1.strokes")).unwrap(), theirs);
        let _ = fs::remove_dir_all(&dir);
    }
}
