use crate::brush::{BrushSet, StrokeBlend};
use crate::engine::{arc_length, commit, draw_stroke_on, land_stroke};
use crate::fill::{fill_tiles, paint_fill_where};
use crate::scope::{Held, Scope, Shares};
use crate::tiles::{Raster, StrokeBuffer, TILE, TILE_PX, Tile};
use anyhow::Result;
use half::f16;
use klad_core::brushes::{BrushDef, PaintDef};
use klad_core::rng::{FNV_OFFSET, fnv};
use klad_core::stroke::{Mark, Sample, Stroke, fingerprint};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

pub const EVERY: usize = 128;
const TILED_FROM: usize = 32;
const RETILE_FROM: usize = 512;
pub const BUDGET: usize = 128 << 20;
pub const SHARE_BUDGET: usize = 64 << 20;
pub(crate) const WORK: f32 = 40.0;
const KEEP: usize = 6;
const FILL_COST: f32 = 20.0;
const SNAPSHOTS: &[u8; 4] = b"KSN2";
const SNAPSHOTS_BEFORE: &[u8; 4] = b"KSN1";

#[cfg(not(test))]
fn work_every() -> f32 {
    WORK
}

#[cfg(test)]
thread_local! {
    pub(crate) static WORK_EVERY: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::INFINITY) };
}

#[cfg(test)]
fn work_every() -> f32 {
    WORK_EVERY.with(std::cell::Cell::get)
}

pub fn cost(mark: &Mark, def: Option<&BrushDef>) -> f32 {
    match mark {
        Mark::Fill(_) => FILL_COST,
        Mark::Stroke(stroke) => stroke_cost(stroke, def),
    }
}

fn stroke_cost(stroke: &Stroke, def: Option<&BrushDef>) -> f32 {
    let Some(def) = def else {
        return 0.0;
    };
    let dabs = arc_length(&stroke.samples) / (stroke.size * def.spacing).max(0.5) + 1.0;
    let weight = match def.paint {
        Some(PaintDef::Smudge { .. }) => 35.0,
        Some(PaintDef::Blend { .. }) => 80.0,
        Some(PaintDef::Wet { .. }) => 12.0,
        None => 8.0,
    };
    dabs * (stroke.size + 2.0).powi(2) * 1e-6 * weight
}

fn cost_in(mark: &Mark, brushes: &BrushSet) -> f32 {
    match mark {
        Mark::Stroke(stroke) => cost(mark, brushes.def(&stroke.brush)),
        Mark::Fill(_) => cost(mark, None),
    }
}

#[derive(Clone)]
struct Checkpoint {
    at: usize,
    tiles: Vec<Tile>,
    shares: Shares,
}

type Read = Box<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

struct Kept {
    len: usize,
    hash: u64,
    work: f32,
    checkpoints: Vec<Checkpoint>,
}

struct Stored {
    read: Read,
    kept: OnceLock<Option<Kept>>,
}

fn keys_hash(keys: &[(u32, u64)]) -> u64 {
    keys.iter().fold(FNV_OFFSET, |h, (id, f)| {
        fnv(fnv(h, &id.to_le_bytes()), &f.to_le_bytes())
    })
}

fn decode_snapshots(bytes: &[u8], tiles: usize, cols: usize) -> Option<Kept> {
    let mut at = 0usize;
    let mut take = |n: usize| -> Option<&[u8]> {
        let part = bytes.get(at..at + n)?;
        at += n;
        Some(part)
    };
    let magic = take(4)?;
    let erasers = match magic {
        m if m == SNAPSHOTS => true,
        m if m == SNAPSHOTS_BEFORE => false,
        _ => return None,
    };
    let word = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap_or([0; 4])) as usize;
    let len = word(take(4)?);
    let hash = u64::from_le_bytes(take(8)?.try_into().ok()?);
    let work = f32::from_le_bytes(take(4)?.try_into().ok()?);
    if word(take(4)?) != tiles {
        return None;
    }
    let (colours, heights, count) = (word(take(4)?), word(take(4)?), word(take(4)?));
    let tables: Vec<(usize, Vec<(u32, u32)>)> = (0..count)
        .map(|_| {
            let at = word(take(4)?);
            let table = (0..tiles)
                .map(|_| Some((word(take(4)?) as u32, word(take(4)?) as u32)))
                .collect::<Option<Vec<_>>>()?;
            Some((at, table))
        })
        .collect::<Option<_>>()?;
    let mut planes = |n: usize, channels: usize| -> Option<Vec<Arc<[f16]>>> {
        (0..n)
            .map(|_| {
                let raw = take(TILE_PX * channels * 2)?;
                Some(Arc::from(bytemuck::pod_collect_to_vec::<u8, f16>(raw)))
            })
            .collect()
    };
    let colour = planes(colours, 4)?;
    let height = planes(heights, 1)?;
    let pick = |planes: &[Arc<[f16]>], i: u32| match i {
        u32::MAX => Some(None),
        i => planes.get(i as usize).map(|t| Some(t.clone())),
    };
    let mut shares: Vec<Shares> = vec![Shares::default(); tables.len()];
    if erasers {
        let count = word(take(4)?);
        let pieces = (0..count)
            .map(|_| {
                let len = word(take(4)?);
                let raw = take(len * 2)?;
                Some(Arc::new(bytemuck::pod_collect_to_vec::<u8, f16>(raw)))
            })
            .collect::<Option<Vec<_>>>()?;
        shares = (0..tables.len())
            .map(|_| {
                let held = word(take(4)?);
                let mut next = || take(4).map(word).map(|v| v as u32);
                (0..held)
                    .map(|_| Held::read(&mut next, &pieces, cols))
                    .collect::<Option<Vec<_>>>()
                    .map(Arc::new)
            })
            .collect::<Option<Vec<_>>>()?;
    }
    let checkpoints = tables
        .into_iter()
        .zip(shares)
        .map(|((at, table), shares)| {
            let tiles = table
                .into_iter()
                .map(|(c, h)| Some((pick(&colour, c)?, pick(&height, h)?)))
                .collect::<Option<Vec<Tile>>>()?;
            Some(Checkpoint { at, tiles, shares })
        })
        .collect::<Option<Vec<_>>>()?;
    let ordered = checkpoints.windows(2).all(|w| w[0].at < w[1].at)
        && checkpoints.first().is_none_or(|c| c.at > 0)
        && checkpoints.last().is_none_or(|c| c.at <= len);
    ordered.then_some(Kept {
        len,
        hash,
        work,
        checkpoints,
    })
}

#[derive(Clone)]
pub struct CelReplay {
    width: u32,
    height: u32,
    marks: Vec<Mark>,
    keys: Vec<(u32, u64)>,
    footprints: Vec<Vec<u32>>,
    checkpoints: Vec<Checkpoint>,
    work: f32,
    stored: Option<Arc<Stored>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Updated {
    pub tiles: Vec<usize>,
    pub replayed: usize,
    pub full: bool,
    pub tiled: bool,
}

fn painted(
    raster: &mut Raster,
    buffer: &mut StrokeBuffer,
    brushes: &BrushSet,
    mark: &Mark,
    scope: &mut Scope,
    at: usize,
) -> Result<(Vec<usize>, usize)> {
    if !scope.is_empty() {
        return scope.paint(raster, buffer, brushes, mark, at);
    }
    Ok(match mark {
        Mark::Stroke(stroke) => {
            let brush = brushes.get(&stroke.brush)?;
            let dabs = draw_stroke_on(buffer, brush, stroke, Some(raster));
            (land_stroke(raster, buffer, stroke, brush), dabs)
        }
        Mark::Fill(fill) => (paint_fill_where(raster, fill, |i| buffer.allowed(i)), 0),
    })
}

fn reach(stroke: &Stroke, brushes: &BrushSet) -> Option<f32> {
    brushes
        .def(&stroke.brush)
        .map(|def| klad_core::attach::reach(stroke, def))
}

fn guess(raster: &Raster, brushes: &BrushSet, mark: &Mark) -> Vec<usize> {
    let (cols, rows) = (raster.cols, raster.rows);
    let span = |a: f32, b: f32, n: usize| {
        let last = n as f32 * TILE as f32 - 1.0;
        ((a.clamp(0.0, last) as usize) / TILE)..=((b.clamp(0.0, last) as usize) / TILE)
    };
    match mark {
        Mark::Fill(fill) => crate::fill::fill_tiles(raster, fill),
        Mark::Stroke(stroke) => {
            let points: Vec<(f32, f32)> = stroke.samples.iter().map(Sample::pos).collect();
            let Some(pad) = reach(stroke, brushes).filter(|_| !points.is_empty()) else {
                return (0..cols * rows).collect();
            };
            let (x0, x1) = points
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
            let (y0, y1) = points
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
            span(y0 - pad, y1 + pad, rows)
                .flat_map(|ty| span(x0 - pad, x1 + pad, cols).map(move |tx| ty * cols + tx))
                .collect()
        }
    }
}

type Tiled = (Raster, Vec<Vec<u32>>, usize);
type TileJob = (usize, Tile, Vec<(usize, Vec<usize>, usize)>);

fn reads_any(marks: &[Mark], brushes: &BrushSet) -> bool {
    marks.iter().any(|m| match m {
        Mark::Stroke(stroke) => brushes.def(&stroke.brush).is_none_or(|d| d.reads_pixels()),
        Mark::Fill(_) => false,
    })
}

fn tiled(width: u32, height: u32, marks: &[Mark], brushes: &BrushSet, only: Option<&[bool]>) -> Result<Option<Tiled>> {
    let mut raster = Raster::new(width, height);
    let tiles = raster.cols * raster.rows;
    if reads_any(marks, brushes) || tiles < 2 || marks.len() < TILED_FROM {
        return Ok(None);
    }
    let guesses: Vec<Vec<usize>> = marks.iter().map(|m| guess(&raster, brushes, m)).collect();
    let scope = Scope::plan(width, height, marks, brushes);
    let mut jobs: Vec<Vec<usize>> = vec![Vec::new(); tiles];
    guesses.iter().enumerate().for_each(|(i, g)| {
        g.iter()
            .filter(|&&t| only.is_none_or(|o| o[t]))
            .for_each(|&t| jobs[t].push(i))
    });
    let done: Vec<TileJob> = jobs
        .par_iter()
        .enumerate()
        .filter(|(_, job)| !job.is_empty())
        .map(|(t, job)| {
            let mut own = Raster::new(width, height);
            let mut buffer = StrokeBuffer::new(width, height);
            buffer.split = false;
            let mut only = vec![false; tiles];
            only[t] = true;
            buffer.set_mask(Some(only));
            let mut scope = scope.fresh();
            let seen = job
                .iter()
                .map(|&i| {
                    let (footprint, dabs) = painted(&mut own, &mut buffer, brushes, &marks[i], &mut scope, i)?;
                    Ok((i, footprint, dabs))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok((t, own.tile(t), seen))
        })
        .collect::<Result<Vec<_>>>()?;
    let mut footprints: Vec<Option<Vec<u32>>> = vec![None; marks.len()];
    let mut fills: Vec<Vec<u32>> = vec![Vec::new(); marks.len()];
    let mut dabs = 0;
    done.iter().for_each(|(_, _, seen)| {
        seen.iter().for_each(|(i, footprint, n)| match &marks[*i] {
            Mark::Fill(_) => fills[*i].extend(footprint.iter().map(|&t| t as u32)),
            Mark::Stroke(_) => {
                if footprints[*i].is_none() {
                    footprints[*i] = Some(footprint.iter().map(|&t| t as u32).collect());
                    dabs += n;
                }
            }
        })
    });
    let footprints: Vec<Vec<u32>> = marks
        .iter()
        .enumerate()
        .map(|(i, m)| match m {
            Mark::Fill(_) => {
                let mut f = std::mem::take(&mut fills[i]);
                f.sort_unstable();
                f
            }
            Mark::Stroke(_) => footprints[i].take().unwrap_or_default(),
        })
        .collect();
    let guessed = footprints
        .iter()
        .zip(&guesses)
        .all(|(f, g)| f.iter().all(|t| g.contains(&(*t as usize))));
    if !guessed {
        return Ok(None);
    }
    done.iter().for_each(|(t, tile, _)| put(&mut raster, *t, tile));
    Ok(Some((raster, footprints, dabs)))
}

fn put(raster: &mut Raster, index: usize, tile: &Tile) {
    raster.restore(index, tile);
}

pub fn painted_over(base: &Raster, marks: &[Mark], brushes: &BrushSet) -> Result<Raster> {
    let (width, height) = (base.width, base.height);
    let mut raster = base.clone();
    let mut buffer = StrokeBuffer::new(width, height);
    let mut scope = Scope::plan(width, height, marks, brushes);
    marks
        .iter()
        .enumerate()
        .try_for_each(|(at, mark)| painted(&mut raster, &mut buffer, brushes, mark, &mut scope, at).map(|_| ()))?;
    Ok(raster)
}

impl CelReplay {
    pub fn new(width: u32, height: u32) -> Self {
        let tiles = Raster::new(width, height);
        Self {
            width,
            height,
            marks: Vec::new(),
            keys: Vec::new(),
            footprints: Vec::new(),
            checkpoints: vec![Checkpoint {
                at: 0,
                tiles: vec![(None, None); tiles.cols * tiles.rows],
                shares: Shares::default(),
            }],
            work: 0.0,
            stored: None,
        }
    }

    pub fn with_stored(mut self, read: impl Fn() -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
        self.stored = Some(Arc::new(Stored {
            read: Box::new(read),
            kept: OnceLock::new(),
        }));
        self
    }

    pub fn encode_snapshots(&self) -> Option<Vec<u8>> {
        let kept: Vec<&Checkpoint> = self.checkpoints.iter().skip(1).collect();
        if kept.is_empty() {
            return None;
        }
        let tiles = self.checkpoints[0].tiles.len();
        let mut colours: Vec<Arc<[f16]>> = Vec::new();
        let mut heights: Vec<Arc<[f16]>> = Vec::new();
        let mut seen: BTreeMap<(bool, usize), u32> = BTreeMap::new();
        let mut index = |plane: &Option<Arc<[f16]>>, height: bool, list: &mut Vec<Arc<[f16]>>| -> u32 {
            match plane {
                None => u32::MAX,
                Some(data) => *seen
                    .entry((height, Arc::as_ptr(data) as *const f16 as usize))
                    .or_insert_with(|| {
                        list.push(data.clone());
                        list.len() as u32 - 1
                    }),
            }
        };
        let tables: Vec<(usize, Vec<(u32, u32)>)> = kept
            .iter()
            .map(|c| {
                let table = c
                    .tiles
                    .iter()
                    .map(|(colour, height)| (index(colour, false, &mut colours), index(height, true, &mut heights)))
                    .collect();
                (c.at, table)
            })
            .collect();
        let mut out = SNAPSHOTS.to_vec();
        out.extend((self.keys.len() as u32).to_le_bytes());
        out.extend(keys_hash(&self.keys).to_le_bytes());
        out.extend(self.work.to_le_bytes());
        [tiles, colours.len(), heights.len(), tables.len()]
            .iter()
            .for_each(|n| out.extend((*n as u32).to_le_bytes()));
        tables.iter().for_each(|(at, table)| {
            out.extend((*at as u32).to_le_bytes());
            table.iter().for_each(|(c, h)| {
                out.extend(c.to_le_bytes());
                out.extend(h.to_le_bytes());
            });
        });
        colours
            .iter()
            .chain(&heights)
            .for_each(|data| out.extend_from_slice(bytemuck::cast_slice(&data[..])));
        let mut pieces: Vec<Arc<Vec<f16>>> = Vec::new();
        let mut known: BTreeMap<usize, u32> = BTreeMap::new();
        let mut held = Vec::new();
        kept.iter().for_each(|c| {
            held.extend((c.shares.len() as u32).to_le_bytes());
            c.shares.iter().for_each(|h| {
                h.write(&mut held, &mut |tile| {
                    *known.entry(Arc::as_ptr(tile) as usize).or_insert_with(|| {
                        pieces.push(tile.clone());
                        pieces.len() as u32 - 1
                    })
                })
            });
        });
        out.extend((pieces.len() as u32).to_le_bytes());
        pieces.iter().for_each(|p| {
            out.extend((p.len() as u32).to_le_bytes());
            out.extend_from_slice(bytemuck::cast_slice(&p[..]));
        });
        out.extend(held);
        Some(out)
    }

    fn pull(&mut self) {
        let Some(stored) = self.stored.take() else {
            return;
        };
        let tiles = self.checkpoints[0].tiles.len();
        let kept = stored.kept.get_or_init(|| {
            (stored.read)().and_then(|bytes| decode_snapshots(&bytes, tiles, (self.width as usize).div_ceil(TILE)))
        });
        let Some(kept) = kept
            .as_ref()
            .filter(|k| k.len <= self.keys.len() && keys_hash(&self.keys[..k.len]) == k.hash)
        else {
            return;
        };
        let later: Vec<Checkpoint> = self.checkpoints.drain(1..).filter(|c| c.at > kept.len).collect();
        if later.is_empty() {
            self.work += kept.work;
        }
        self.checkpoints.extend(kept.checkpoints.iter().cloned());
        self.checkpoints.extend(later);
        self.thin();
    }

    pub fn replay(width: u32, height: u32, marks: Vec<Mark>, brushes: &BrushSet) -> Result<(Self, Raster, usize)> {
        let mut cel = Self::new(width, height);
        let mut raster = Raster::new(width, height);
        let mut buffer = StrokeBuffer::new(width, height);
        let mut scope = Scope::plan(width, height, &marks, brushes);
        let dabs = marks.into_iter().enumerate().try_fold(0usize, |dabs, (at, mark)| {
            let cost = cost_in(&mark, brushes);
            cel.ahead(&raster, cost, Some(&scope));
            let (footprint, more) = painted(&mut raster, &mut buffer, brushes, &mark, &mut scope, at)?;
            cel.record(&raster, mark, &footprint, cost, Some(&scope));
            Ok::<_, anyhow::Error>(dabs + more)
        })?;
        Ok((cel, raster, dabs))
    }

    pub fn replay_tiled(
        width: u32,
        height: u32,
        marks: Vec<Mark>,
        brushes: &BrushSet,
    ) -> Result<(Self, Raster, usize)> {
        match tiled(width, height, &marks, brushes, None)? {
            Some((raster, footprints, dabs)) => {
                let mut cel = Self::new(width, height);
                cel.keys = marks.iter().map(|m| (m.id(), fingerprint(m))).collect();
                cel.footprints = footprints;
                cel.marks = marks;
                Ok((cel, raster, dabs))
            }
            None => Self::replay(width, height, marks, brushes),
        }
    }

    pub fn from_cache(width: u32, height: u32, keys: Vec<(u32, u64)>, footprints: Vec<Vec<u32>>) -> Self {
        Self {
            keys,
            footprints,
            ..Self::new(width, height)
        }
    }

    pub fn with_marks(mut self, marks: Vec<Mark>) -> Option<Self> {
        let same = marks.len() == self.keys.len()
            && marks
                .iter()
                .zip(&self.keys)
                .all(|(m, k)| (m.id(), fingerprint(m)) == *k)
            && self.footprints.len() == self.keys.len();
        same.then(|| {
            self.marks = marks;
            self
        })
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub fn keys(&self) -> &[(u32, u64)] {
        &self.keys
    }

    pub fn footprints(&self) -> &[Vec<u32>] {
        &self.footprints
    }

    pub fn checkpoints(&self) -> Vec<usize> {
        self.checkpoints.iter().map(|c| c.at).collect()
    }

    fn record(&mut self, raster: &Raster, mark: Mark, footprint: &[usize], cost: f32, scope: Option<&Scope>) {
        self.keys.push((mark.id(), fingerprint(&mark)));
        self.footprints.push(footprint.iter().map(|&t| t as u32).collect());
        self.marks.push(mark);
        self.work += cost;
        self.maybe_checkpoint(raster, scope);
    }

    fn ahead(&mut self, raster: &Raster, cost: f32, scope: Option<&Scope>) {
        if cost >= work_every() {
            self.snapshot(raster, scope);
        }
    }

    fn maybe_checkpoint(&mut self, raster: &Raster, scope: Option<&Scope>) {
        let Some(last) = self.checkpoints.last() else {
            return;
        };
        if self.keys.len() >= last.at + EVERY || self.work >= work_every() {
            self.snapshot(raster, scope);
        }
    }

    fn snapshot(&mut self, raster: &Raster, scope: Option<&Scope>) {
        let Some(last) = self.checkpoints.last() else {
            return;
        };
        if last.at >= self.keys.len() {
            return;
        }
        let changed: BTreeSet<u32> = self.footprints[last.at..].iter().flatten().copied().collect();
        let mut tiles = last.tiles.clone();
        changed
            .iter()
            .for_each(|&t| tiles[t as usize] = raster.tile(t as usize));
        self.checkpoints.push(Checkpoint {
            at: self.keys.len(),
            tiles,
            shares: scope.map(|s| s.saved(self.keys.len())).unwrap_or_default(),
        });
        self.work = 0.0;
        self.thin();
    }

    fn thin(&mut self) {
        while self.tile_bytes() > BUDGET && self.checkpoints.len() > KEEP + 1 {
            let older = self.checkpoints.len() - KEEP;
            let before = self.checkpoints.len();
            let mut n = 0;
            self.checkpoints.retain(|_| {
                n += 1;
                n == 1 || n > older || n % 2 == 0
            });
            if self.checkpoints.len() == before {
                break;
            }
        }
        while self.tile_bytes() > BUDGET && self.checkpoints.len() > 2 {
            self.checkpoints.remove(1);
        }
        while self.share_bytes() > SHARE_BUDGET {
            let holding: Vec<usize> = (0..self.checkpoints.len())
                .filter(|&i| !self.checkpoints[i].shares.is_empty())
                .collect();
            let dropped: Vec<usize> = match holding.len() {
                0 => break,
                1 => holding,
                _ => holding.into_iter().skip(1).step_by(2).collect(),
            };
            dropped
                .into_iter()
                .for_each(|i| self.checkpoints[i].shares = Shares::default());
        }
    }

    fn settle(&mut self, brushes: &BrushSet) {
        let last = self.checkpoints.last().map_or(0, |c| c.at);
        self.work = self
            .marks
            .get(last..)
            .map_or(0.0, |rest| rest.iter().map(|m| cost_in(m, brushes)).sum());
    }

    pub fn drop_checkpoints(&mut self) {
        self.checkpoints.truncate(1);
        self.work = 0.0;
        self.stored = None;
    }

    pub fn checkpoint_bytes(&self) -> usize {
        self.tile_bytes() + self.share_bytes()
    }

    pub fn tile_bytes(&self) -> usize {
        let unique: BTreeSet<(usize, usize)> = self
            .checkpoints
            .iter()
            .flat_map(|c| c.tiles.iter())
            .flat_map(|(colour, height)| {
                let colour = colour.as_ref().map(|t| (Arc::as_ptr(t) as *const f16 as usize, 4));
                let height = height.as_ref().map(|t| (Arc::as_ptr(t) as *const f16 as usize, 1));
                colour.into_iter().chain(height)
            })
            .collect();
        unique.iter().map(|(_, c)| c).sum::<usize>() * TILE_PX * std::mem::size_of::<f16>()
    }

    pub fn share_bytes(&self) -> usize {
        let unique: BTreeMap<usize, usize> = self
            .checkpoints
            .iter()
            .flat_map(|c| c.shares.iter())
            .flat_map(|h| h.parts().iter().flat_map(|p| p.tiles()))
            .map(|t| (Arc::as_ptr(t) as usize, t.len()))
            .collect();
        unique.values().sum::<usize>() * std::mem::size_of::<f16>()
    }

    pub fn commit_stroke(
        &mut self,
        raster: &mut Raster,
        stroke: Stroke,
        buffer: &mut StrokeBuffer,
        blend: StrokeBlend,
        def: Option<&BrushDef>,
    ) -> Vec<usize> {
        let cost = stroke_cost(&stroke, def);
        self.ahead(raster, cost, None);
        let touched = commit(raster, buffer, stroke.color(), stroke.opacity, blend);
        self.record(raster, Mark::Stroke(stroke), &touched, cost, None);
        touched
    }

    pub fn paint(&mut self, raster: &mut Raster, mark: Mark, brushes: &BrushSet) -> Result<Vec<usize>> {
        let mut buffer = StrokeBuffer::new(self.width, self.height);
        let cost = cost_in(&mark, brushes);
        self.ahead(raster, cost, None);
        let (footprint, _) = painted(raster, &mut buffer, brushes, &mark, &mut Scope::default(), 0)?;
        self.record(raster, mark, &footprint, cost, None);
        Ok(footprint)
    }

    fn rebuild(&mut self, raster: &mut Raster, next: Vec<Mark>, brushes: &BrushSet, tiled: bool) -> Result<Updated> {
        let before: BTreeSet<usize> = raster.occupied().map(|(i, _)| i).collect();
        let replayed = next.len();
        let (cel, fresh, _) = match tiled {
            true => Self::replay_tiled(self.width, self.height, next, brushes)?,
            false => Self::replay(self.width, self.height, next, brushes)?,
        };
        let tiles = before
            .into_iter()
            .chain(fresh.occupied().map(|(i, _)| i))
            .collect::<BTreeSet<_>>();
        *self = cel;
        *raster = fresh;
        Ok(Updated {
            tiles: tiles.into_iter().collect(),
            replayed,
            full: true,
            tiled,
        })
    }

    fn redraw_from(
        &mut self,
        raster: &mut Raster,
        next: Vec<Mark>,
        base: usize,
        brushes: &BrushSet,
    ) -> Result<Updated> {
        let before: BTreeSet<usize> = raster.occupied().map(|(i, _)| i).collect();
        let start = self.checkpoints[base].at;
        let origin = self.checkpoints[base].tiles.clone();
        origin.iter().enumerate().for_each(|(t, tile)| put(raster, t, tile));
        self.checkpoints.truncate(base + 1);
        self.keys.truncate(start);
        self.footprints.truncate(start);
        self.marks = next[..start].to_vec();
        self.work = 0.0;
        let replayed = next.len() - start;
        let mut buffer = StrokeBuffer::new(self.width, self.height);
        let mut scope = Scope::plan(self.width, self.height, &next, brushes);
        let place: BTreeMap<u32, usize> = next.iter().enumerate().map(|(i, m)| (m.id(), i)).collect();
        scope.restore(start, &self.checkpoints[base].shares, &|id| {
            place.get(&id).is_some_and(|&i| i < start)
        });
        next.into_iter().enumerate().skip(start).try_for_each(|(at, mark)| {
            let cost = cost_in(&mark, brushes);
            self.ahead(raster, cost, Some(&scope));
            let (footprint, _) = painted(raster, &mut buffer, brushes, &mark, &mut scope, at)?;
            self.record(raster, mark, &footprint, cost, Some(&scope));
            Ok::<_, anyhow::Error>(())
        })?;
        let tiles = before
            .into_iter()
            .chain(raster.occupied().map(|(i, _)| i))
            .collect::<BTreeSet<_>>();
        Ok(Updated {
            tiles: tiles.into_iter().collect(),
            replayed,
            full: start == 0,
            tiled: false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn widen(
        &self,
        scope: &Scope,
        start: usize,
        base: usize,
        dirty: &[bool],
        cols: usize,
        place: &BTreeMap<u32, usize>,
    ) -> usize {
        let holds =
            |p: usize, c: &Checkpoint| scope.holds(p, &c.shares, &|id| place.get(&id).is_some_and(|&i| i < c.at));
        scope
            .crossing(start, dirty, cols)
            .into_iter()
            .filter(|&p| !holds(p, &self.checkpoints[base]))
            .map(|p| {
                self.checkpoints[..base]
                    .iter()
                    .rev()
                    .find(|c| c.at > scope.first(p) && holds(p, c))
                    .map_or(scope.first(p), |c| c.at)
            })
            .min()
            .unwrap_or(start)
    }

    fn close_over_readers(
        &self,
        next: &[Mark],
        kept: &[Option<usize>],
        raster: &Raster,
        start: usize,
        dirty: &mut [bool],
        brushes: &BrushSet,
    ) {
        let reach: Vec<Vec<usize>> = next
            .iter()
            .enumerate()
            .skip(start)
            .filter(|(_, m)| reads_any(std::slice::from_ref(*m), brushes))
            .map(|(i, m)| {
                let mut tiles = guess(raster, brushes, m);
                if let Some(j) = kept[i] {
                    tiles.extend(self.footprints[j].iter().map(|&t| t as usize));
                    tiles.sort_unstable();
                    tiles.dedup();
                }
                tiles
            })
            .collect();
        loop {
            let pulled: Vec<usize> = reach
                .iter()
                .filter(|tiles| tiles.iter().any(|&t| dirty[t]))
                .flat_map(|tiles| tiles.iter().copied().filter(|&t| !dirty[t]))
                .collect();
            if pulled.is_empty() {
                return;
            }
            pulled.into_iter().for_each(|t| dirty[t] = true);
        }
    }

    fn retile(
        &mut self,
        raster: &mut Raster,
        next: &[Mark],
        kept: &[Option<usize>],
        dirty: &[bool],
        start: usize,
        brushes: &BrushSet,
    ) -> Result<Option<Updated>> {
        if next.len() < TILED_FROM || reads_any(next, brushes) {
            return Ok(None);
        }
        let blank = Raster::new(self.width, self.height);
        let guessed: Vec<Option<Vec<usize>>> = next
            .iter()
            .zip(kept)
            .map(|(m, k)| k.is_none().then(|| guess(&blank, brushes, m)))
            .collect();
        let mut redo = dirty.to_vec();
        guessed.iter().flatten().flatten().for_each(|&t| redo[t] = true);
        let reach: Vec<Vec<usize>> = kept
            .iter()
            .zip(&guessed)
            .map(|(k, g)| match (k, g) {
                (Some(j), _) => self.footprints[*j]
                    .iter()
                    .map(|&t| t as usize)
                    .filter(|&t| redo[t])
                    .collect(),
                (None, Some(g)) => g.iter().copied().filter(|&t| redo[t]).collect(),
                (None, None) => Vec::new(),
            })
            .collect();
        let serial = reach[start..].iter().filter(|r| !r.is_empty()).count();
        let mut load = vec![0usize; redo.len()];
        reach.iter().flatten().for_each(|&t| load[t] += 1);
        let widest = load.iter().copied().max().unwrap_or(0);
        let spread = load.iter().sum::<usize>().div_ceil(rayon::current_num_threads().max(1));
        if serial < RETILE_FROM || widest.max(spread) >= serial {
            return Ok(None);
        }
        let sent = next.iter().zip(kept).zip(&reach).all(|((mark, k), reach)| {
            k.is_none() || reach.is_empty() || {
                let to = guess(&blank, brushes, mark);
                reach.iter().all(|t| to.contains(t))
            }
        });
        if !sent {
            return Ok(None);
        }
        let Some((fresh, seen, _)) = tiled(self.width, self.height, next, brushes, Some(&redo))? else {
            return Ok(None);
        };
        let changed: Vec<usize> = (0..redo.len()).filter(|&t| redo[t]).collect();
        changed.iter().for_each(|&t| put(raster, t, &fresh.tile(t)));
        let footprints: Vec<Vec<u32>> = seen
            .into_iter()
            .zip(kept)
            .zip(next)
            .map(|((seen, k), mark)| match (k, mark) {
                (None, _) => seen,
                (Some(j), Mark::Stroke(_)) if seen.is_empty() => self.footprints[*j].clone(),
                (Some(_), Mark::Stroke(_)) => seen,
                (Some(j), Mark::Fill(_)) => {
                    let mut all: Vec<u32> = self.footprints[*j]
                        .iter()
                        .copied()
                        .filter(|&t| !redo[t as usize])
                        .chain(seen)
                        .collect();
                    all.sort_unstable();
                    all
                }
            })
            .collect();
        self.footprints = footprints;
        self.keys = next.iter().map(|m| (m.id(), fingerprint(m))).collect();
        self.marks = next.to_vec();
        self.checkpoints.retain(|c| c.at <= start);
        self.settle(brushes);
        self.maybe_checkpoint(raster, None);
        Ok(Some(Updated {
            tiles: changed,
            replayed: reach.iter().filter(|r| !r.is_empty()).count(),
            full: false,
            tiled: true,
        }))
    }

    pub fn update(&mut self, raster: &mut Raster, next: Vec<Mark>, brushes: &BrushSet) -> Result<Updated> {
        self.pull();
        let keys: Vec<(u32, u64)> = next.iter().map(|m| (m.id(), fingerprint(m))).collect();
        let old: BTreeMap<(u32, u64), usize> = self.keys.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        let kept: Vec<Option<usize>> = keys.iter().map(|k| old.get(k).copied()).collect();
        let unchanged = kept.iter().enumerate().take_while(|(i, k)| **k == Some(*i)).count();
        let reads = next[unchanged..].iter().any(|m| match m {
            Mark::Stroke(stroke) => brushes.def(&stroke.brush).is_some_and(|d| d.reads_pixels()),
            Mark::Fill(_) => false,
        });
        if next.len() >= TILED_FROM && kept.iter().all(Option::is_none) {
            return self.rebuild(raster, next, brushes, true);
        }
        if !kept.iter().flatten().is_sorted_by(|a, b| a < b) || self.footprints.len() != self.keys.len() {
            return self.rebuild(raster, next, brushes, false);
        }
        let mut kept_old = vec![false; self.keys.len()];
        kept.iter().flatten().for_each(|&j| kept_old[j] = true);
        let prefix = kept.iter().enumerate().take_while(|(i, k)| **k == Some(*i)).count();
        let mut base = self.checkpoints.iter().rposition(|c| c.at <= prefix).unwrap_or(0);
        let mut start = self.checkpoints[base].at;
        let tiles = raster.cols * raster.rows;
        let mut dirty = vec![false; tiles];
        self.footprints
            .iter()
            .zip(&kept_old)
            .filter(|(_, kept)| !**kept)
            .flat_map(|(f, _)| f)
            .for_each(|&t| dirty[t as usize] = true);
        let mut scope = Scope::plan(self.width, self.height, &next, brushes);
        let mut known: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if !scope.is_empty() {
            let mut scratch = StrokeBuffer::new(self.width, self.height);
            next.iter()
                .enumerate()
                .filter(|(i, _)| kept[*i].is_none())
                .try_for_each(|(i, mark)| {
                    let footprint = match mark {
                        Mark::Stroke(stroke) => {
                            draw_stroke_on(&mut scratch, brushes.get(&stroke.brush)?, stroke, Some(raster));
                            let touched = scratch.touched().to_vec();
                            scratch.reset();
                            touched
                        }
                        Mark::Fill(fill) => fill_tiles(raster, fill),
                    };
                    footprint.iter().for_each(|&t| dirty[t] = true);
                    known.insert(i, footprint);
                    Ok::<_, anyhow::Error>(())
                })?;
        }
        if reads {
            next.iter()
                .enumerate()
                .filter(|(i, _)| kept[*i].is_none() && !known.contains_key(i))
                .for_each(|(_, m)| guess(raster, brushes, m).into_iter().for_each(|t| dirty[t] = true));
        }
        let reads_from = |start: usize| reads_any(&next[start..], brushes);
        let place: BTreeMap<u32, usize> = next.iter().enumerate().map(|(i, m)| (m.id(), i)).collect();
        loop {
            if reads_from(start) {
                self.close_over_readers(&next, &kept, raster, start, &mut dirty, brushes);
            }
            let need = match scope.is_empty() {
                true => start,
                false => self.widen(&scope, start, base, &dirty, raster.cols, &place),
            };
            if need >= start {
                break;
            }
            base = self.checkpoints.iter().rposition(|c| c.at <= need).unwrap_or(0);
            start = self.checkpoints[base].at;
        }
        let held: Vec<usize> = raster.occupied().map(|(i, _)| i).collect();
        let most = held.iter().filter(|&&t| dirty[t]).count() * 2 >= held.len();
        if reads_from(start) && (most || dirty.iter().all(|d| *d)) {
            let all = vec![true; tiles];
            while !scope.is_empty() {
                let need = self.widen(&scope, start, base, &all, raster.cols, &place);
                if need >= start {
                    break;
                }
                base = self.checkpoints.iter().rposition(|c| c.at <= need).unwrap_or(0);
                start = self.checkpoints[base].at;
            }
            return self.redraw_from(raster, next, base, brushes);
        }
        if let Some(done) = self.retile(raster, &next, &kept, &dirty, start, brushes)? {
            return Ok(done);
        }
        let origin = self.checkpoints[base].tiles.clone();
        scope.restore(start, &self.checkpoints[base].shares, &|id| {
            place.get(&id).is_some_and(|&i| i < start)
        });
        (0..tiles)
            .filter(|&t| dirty[t])
            .for_each(|t| put(raster, t, &origin[t]));
        let positions: Vec<usize> = kept
            .iter()
            .enumerate()
            .filter(|(_, k)| k.is_some())
            .map(|(i, _)| i)
            .collect();
        let mut later = self.checkpoints[base + 1..]
            .iter()
            .map(|c| {
                let before = kept_old[..c.at.min(kept_old.len())].iter().filter(|k| **k).count();
                let at = if before == 0 { 0 } else { positions[before - 1] + 1 };
                (at, c.tiles.clone(), c.shares.clone())
            })
            .collect::<Vec<_>>()
            .into_iter()
            .peekable();
        let mut snapshots: Vec<Checkpoint> = Vec::new();
        let snapshot = |at: usize,
                        (old, held): (Vec<Tile>, Shares),
                        dirty: &[bool],
                        raster: &Raster,
                        scope: &Scope,
                        out: &mut Vec<Checkpoint>| {
            if out.last().is_some_and(|c| c.at == at) {
                return;
            }
            let mut tiles = old;
            (0..dirty.len())
                .filter(|&t| dirty[t])
                .for_each(|t| tiles[t] = raster.tile(t));
            let shares = scope.merged(at, &held, dirty, &|id| place.get(&id).is_some_and(|&i| i < at));
            out.push(Checkpoint { at, tiles, shares });
        };
        let mut last_kept = vec![0usize; tiles];
        kept.iter().enumerate().skip(start).for_each(|(i, k)| {
            if let Some(j) = k {
                self.footprints[*j].iter().for_each(|&t| last_kept[t as usize] = i);
            }
        });
        let mut footprints: Vec<Vec<u32>> = self.footprints[..start].to_vec();
        let mut buffer = StrokeBuffer::new(self.width, self.height);
        let mut catchup = StrokeBuffer::new(self.width, self.height);
        buffer.set_mask(Some(dirty.clone()));
        let mut replayed = 0;
        for (i, mark) in next.iter().enumerate().skip(start) {
            while let Some((_, old, held)) = later.next_if(|(at, _, _)| *at == i) {
                snapshot(i, (old, held), &dirty, raster, &scope, &mut snapshots);
            }
            if let Some(j) = kept[i] {
                let footprint = &self.footprints[j];
                if footprint.iter().any(|&t| dirty[t as usize]) {
                    painted(raster, &mut buffer, brushes, mark, &mut scope, i)?;
                    replayed += 1;
                }
                footprints.push(footprint.clone());
                continue;
            }
            if let Some(footprint) = known.get(&i) {
                painted(raster, &mut buffer, brushes, mark, &mut scope, i)?;
                footprints.push(footprint.iter().map(|&t| t as u32).collect());
                replayed += 1;
                continue;
            }
            buffer.set_mask(None);
            let footprint: Vec<usize> = match mark {
                Mark::Stroke(stroke) => {
                    draw_stroke_on(&mut buffer, brushes.get(&stroke.brush)?, stroke, Some(raster));
                    buffer.touched().to_vec()
                }
                Mark::Fill(fill) => fill_tiles(raster, fill),
            };
            let (fresh, settled): (Vec<usize>, Vec<usize>) = footprint
                .iter()
                .copied()
                .filter(|&t| !dirty[t])
                .partition(|&t| last_kept[t] > i);
            settled.iter().for_each(|&t| dirty[t] = true);
            if !fresh.is_empty() {
                let mut only = vec![false; tiles];
                fresh.iter().for_each(|&t| {
                    only[t] = true;
                    put(raster, t, &origin[t]);
                });
                catchup.set_mask(Some(only.clone()));
                (start..i)
                    .filter(|&k| footprints[k].iter().any(|&t| only[t as usize]))
                    .try_for_each(|k| {
                        painted(raster, &mut catchup, brushes, &next[k], &mut Scope::default(), k).map(|_| ())
                    })?;
                fresh.iter().for_each(|&t| dirty[t] = true);
            }
            buffer.set_mask(Some(dirty.clone()));
            match mark {
                Mark::Stroke(stroke) => {
                    land_stroke(raster, &mut buffer, stroke, brushes.get(&stroke.brush)?);
                }
                Mark::Fill(fill) => {
                    paint_fill_where(raster, fill, |t| dirty[t]);
                }
            }
            footprints.push(footprint.iter().map(|&t| t as u32).collect());
            replayed += 1;
        }
        later.for_each(|(at, old, held)| {
            snapshot(at.min(next.len()), (old, held), &dirty, raster, &scope, &mut snapshots)
        });
        self.checkpoints.truncate(base + 1);
        self.checkpoints.extend(snapshots.into_iter().filter(|c| c.at > start));
        self.marks = next;
        self.keys = keys;
        self.footprints = footprints;
        self.settle(brushes);
        self.maybe_checkpoint(raster, None);
        Ok(Updated {
            tiles: (0..tiles).filter(|&t| dirty[t]).collect(),
            replayed,
            full: false,
            tiled: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::replay;
    use klad_core::fill::{Coverage, Fill, FillRef, FillSource, Seed};
    use klad_core::markedit::{self, MarkChange, MarkTransform};
    use klad_core::stroke::marks;
    use klad_core::synth::Synth;
    use serde_json::json;

    const W: u32 = 1024;
    const H: u32 = 768;

    fn sample(n: usize) -> Vec<Mark> {
        let mut synth = Synth::canvas(W as f32, H as f32);
        synth.brushes = vec![
            "ink".into(),
            "pencil".into(),
            "chalk".into(),
            "eraser".into(),
            "marker".into(),
        ];
        let mut all = marks(synth.strokes(n, 7));
        let mut mask = vec![0u8; (W * H) as usize];
        (300..420).for_each(|y| (200..700).for_each(|x| mask[y * W as usize + x] = 200));
        let fill = Fill::new(
            0,
            [0.2, 0.5, 0.9, 1.0],
            FillSource::Seed {
                seed: Seed {
                    x: 300.0,
                    y: 350.0,
                    tolerance: 0.1,
                    gap: 0.0,
                    expand: 2.0,
                },
                reference: FillRef::This,
            },
            Coverage::from_mask(W, H, &mask),
        );
        all.insert(n / 3, Mark::Fill(fill));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        all
    }

    fn brushes() -> BrushSet {
        BrushSet::presets()
    }

    #[test]
    fn tiles_replayed_on_their_own_match_one_replay_for_every_dry_brush() {
        let set = brushes();
        let mut synth = Synth::canvas(W as f32, H as f32);
        synth.brushes = set
            .defs()
            .filter(|(_, d)| !d.reads_pixels())
            .map(|(id, _)| id.to_string())
            .collect();
        assert!(synth.brushes.len() > 10, "{:?}", synth.brushes);
        let mut all = sample(30);
        all.extend(marks(synth.strokes(260, 11)));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        let (one, raster, dabs) = CelReplay::replay(W, H, all.clone(), &set).unwrap();
        let (tiled, fast, fast_dabs) = CelReplay::replay_tiled(W, H, all.clone(), &set).unwrap();
        assert_eq!(fast.hash(), raster.hash());
        assert_eq!(
            (fast_dabs, tiled.footprints(), tiled.keys()),
            (dabs, one.footprints(), one.keys())
        );
        assert_eq!(tiled.checkpoints(), [0], "the tiled path was taken");
        let mut wet = all.clone();
        let mut synth = Synth::canvas(W as f32, H as f32);
        synth.brushes = vec!["wet".into()];
        wet.extend(marks(synth.strokes(2, 5)));
        wet.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        let (serial, _, _) = CelReplay::replay_tiled(W, H, wet, &set).unwrap();
        assert!(
            serial.checkpoints().len() > 1,
            "a brush that reads pixels replays in order"
        );
    }

    fn edited(marks: &[Mark], changes: Vec<MarkChange>) -> Vec<Mark> {
        let mut out = marks.to_vec();
        changes.into_iter().for_each(|mut c| {
            markedit::apply(
                &mut out,
                &mut c,
                "c1",
                Default::default(),
                klad_core::brushes::library_def,
            )
            .unwrap()
        });
        out
    }

    fn check(cel: &CelReplay, raster: &Raster, expected: &[Mark]) {
        let full = replay(W, H, expected, &brushes()).unwrap().raster;
        assert_eq!(raster.hash(), full.hash());
        let fresh = CelReplay::replay(W, H, expected.to_vec(), &brushes()).unwrap().0;
        assert_eq!(cel.footprints(), fresh.footprints());
        assert_eq!(cel.keys(), fresh.keys());
    }

    fn set(id: u32, props: serde_json::Value) -> MarkChange {
        MarkChange::Set {
            id,
            props: props.as_object().unwrap().clone(),
        }
    }

    #[test]
    fn a_large_move_redraws_its_tiles_side_by_side_to_the_same_pixels() {
        let set = brushes();
        let mut synth = Synth::canvas(W as f32, H as f32);
        synth.brushes = vec!["ink".into(), "oil".into(), "pencil".into(), "chalk".into()];
        let mut all = sample(40);
        all.extend(marks(synth.strokes(1400, 13)));
        all.iter_mut().enumerate().for_each(|(i, m)| {
            m.set_id(i as u32 + 1);
            if let Mark::Stroke(s) = m
                && i > 60
                && i % 3 == 0
            {
                s.lock = true;
            }
        });
        let (mut cel, mut raster, _) = CelReplay::replay_tiled(W, H, all.clone(), &set).unwrap();
        assert!(raster.has_height(), "oil leaves paint height");
        let moved = edited(
            &all,
            vec![MarkChange::Transform {
                ids: (300..900).collect(),
                transform: MarkTransform {
                    x: 40.0,
                    y: -24.0,
                    ..MarkTransform::default()
                },
            }],
        );
        let done = cel.update(&mut raster, moved.clone(), &set).unwrap();
        assert!(done.tiled && !done.full, "{done:?}");
        let full = replay(W, H, &moved, &set).unwrap().raster;
        assert_eq!(
            raster.hash(),
            full.hash(),
            "the same pixels and paint height as one replay"
        );
        let fresh = CelReplay::replay(W, H, moved.clone(), &set).unwrap().0;
        assert_eq!(cel.footprints(), fresh.footprints());
        assert_eq!(cel.keys(), fresh.keys());
        let late = edited(&moved, vec![set_color(1400, "#204060")]);
        cel.update(&mut raster, late.clone(), &set).unwrap();
        check(&cel, &raster, &late);
    }

    fn set_color(id: u32, color: &str) -> MarkChange {
        set(id, json!({ "color": color }))
    }

    fn smudged(seed: u64) -> (BrushSet, Vec<Mark>) {
        let kit = brushes();
        let mut synth = Synth::canvas(W as f32, H as f32);
        synth.brushes = ["ink", "pencil", "eraser", "oil"].map(String::from).to_vec();
        let mut all = marks(synth.strokes(40, seed));
        all.extend((0..8u32).map(|k| {
            let (x, y) = (60.0 + (k * 263 % 760) as f32, 60.0 + (k * 151 % 560) as f32);
            let brush = ["smudge", "blender", "wet", "smudge"][k as usize % 4];
            Mark::from(Stroke::new(0, brush, [0.6, 0.3, 0.2, 1.0], 90.0, k).with_points(
                &[(x, y, 0.8), (x + 120.0, y + 40.0, 1.0), (x + 240.0, y + 10.0, 0.7)],
                4.0,
            ))
        }));
        all.extend(marks(synth.strokes(6, seed + 1)));
        all.push(Mark::from(
            Stroke::new(0, "smudge", [0.6, 0.3, 0.2, 1.0], 110.0, 99)
                .with_points(&[(300.0, 300.0, 0.8), (520.0, 380.0, 1.0)], 4.0),
        ));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        (0..all.len()).for_each(|i| klad_core::attach::attach(&mut all, i, |id| kit.def(id)));
        (kit, all)
    }

    #[test]
    fn costly_marks_get_snapshots_so_undo_redo_and_changing_the_last_ones_redraw_little_to_the_same_pixels() {
        WORK_EVERY.set(WORK / 8.0);
        let (kit, all) = smudged(21);
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, all.clone(), &kit).unwrap();
        let points = cel.checkpoints();
        let costly: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, m)| cost_in(m, &kit) >= work_every())
            .map(|(i, _)| i)
            .collect();
        assert!(
            costly.len() >= 6,
            "the smudges cost more than the threshold: {costly:?}"
        );
        assert!(
            costly.iter().all(|i| points.contains(i)),
            "a snapshot before every costly mark: {points:?}, costly {costly:?}"
        );
        let n = all.len();
        let fewer = all[..n - 1].to_vec();
        let undo = cel.update(&mut raster, fewer.clone(), &kit).unwrap();
        check(&cel, &raster, &fewer);
        let redo = cel.update(&mut raster, all.clone(), &kit).unwrap();
        check(&cel, &raster, &all);
        let last = edited(&all, vec![set(n as u32, json!({"color":"#2050c0"}))]);
        let changed = cel.update(&mut raster, last.clone(), &kit).unwrap();
        check(&cel, &raster, &last);
        let middle = edited(&last, vec![set(44, json!({"color":"#c02050"}))]);
        cel.update(&mut raster, middle.clone(), &kit).unwrap();
        check(&cel, &raster, &middle);
        WORK_EVERY.set(f32::INFINITY);
        assert_eq!(undo.replayed, 0, "undoing the last smudge restores its snapshot");
        assert!(redo.replayed <= 1, "redo paints only the smudge: {redo:?}");
        assert!(
            changed.replayed <= 1,
            "a change to the last smudge paints only it: {changed:?}"
        );
    }

    #[test]
    fn a_layer_opened_without_snapshots_gets_them_from_its_first_large_redraw() {
        WORK_EVERY.set(WORK / 8.0);
        let kit = brushes();
        let mut all: Vec<Mark> = (0..12u32)
            .map(|i| {
                let (x, y) = (128.0 + 256.0 * (i % 4) as f32, 128.0 + 256.0 * (i / 4) as f32);
                Mark::from(
                    Stroke::new(0, "ink", [0.2, 0.2, 0.6, 1.0], 120.0, i)
                        .with_points(&[(x - 50.0, y, 1.0), (x + 50.0, y + 10.0, 1.0)], 4.0),
                )
            })
            .collect();
        all.push(Mark::from(
            Stroke::new(0, "smudge", [0.6, 0.3, 0.2, 1.0], 200.0, 7)
                .with_points(&[(100.0, 120.0, 0.9), (500.0, 380.0, 1.0), (900.0, 140.0, 0.8)], 4.0),
        ));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        let (fresh, start, _) = CelReplay::replay(W, H, all.clone(), &kit).unwrap();
        let mut cel = CelReplay::from_cache(W, H, fresh.keys().to_vec(), fresh.footprints().to_vec())
            .with_marks(all.clone())
            .unwrap();
        let mut raster = start;
        assert_eq!(cel.checkpoints(), [0]);
        let held = raster.occupied().count();
        let smudged = fresh.footprints().last().unwrap().len();
        assert!(
            smudged * 2 >= held && smudged < held,
            "the smudge covers most but not all: {smudged} of {held}"
        );
        let recoloured = edited(&all, vec![set(1, json!({"color":"#40a040"}))]);
        let first = cel.update(&mut raster, recoloured.clone(), &kit).unwrap();
        check(&cel, &raster, &recoloured);
        let last = edited(&recoloured, vec![set(13, json!({"color":"#a04040"}))]);
        let second = cel.update(&mut raster, last.clone(), &kit).unwrap();
        check(&cel, &raster, &last);
        WORK_EVERY.set(f32::INFINITY);
        assert_eq!(
            first.replayed, 13,
            "the first edit redraws the layer from the blank snapshot: {first:?}"
        );
        assert!(
            cel.checkpoints().contains(&12),
            "and leaves one before the smudge: {:?}",
            cel.checkpoints()
        );
        assert!(
            second.replayed <= 1,
            "so a change to the smudge paints only it: {second:?}"
        );
    }

    #[test]
    fn edits_on_a_layer_with_smudges_blends_and_wet_paint_redraw_only_what_they_reach_to_the_same_pixels() {
        let (w, h) = (2048u32, 1536u32);
        let kit = brushes();
        let mut synth = Synth::canvas(w as f32, h as f32);
        synth.brushes = ["ink", "oil", "pencil", "eraser", "ink", "oil"]
            .map(String::from)
            .to_vec();
        let mut all = marks(synth.strokes(200, 11));
        all.extend((0..30u32).map(|k| {
            let (x, y) = (80.0 + (k * 337 % 1800) as f32, 80.0 + (k * 211 % 1300) as f32);
            let brush = ["smudge", "blender", "wet"][k as usize % 3];
            Mark::from(
                Stroke::new(0, brush, [0.6, 0.3, 0.2, 1.0], 24.0 + (k % 4) as f32 * 6.0, k)
                    .with_points(&[(x, y, 0.8), (x + 30.0, y + 12.0, 1.0), (x + 70.0, y + 6.0, 0.7)], 4.0),
            )
        }));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        (0..all.len()).for_each(|i| klad_core::attach::attach(&mut all, i, |id| kit.def(id)));
        let readers: Vec<u32> = all
            .iter()
            .filter(|m| reads_any(std::slice::from_ref(*m), &kit))
            .map(Mark::id)
            .collect();
        assert_eq!(readers.len(), 30, "the smudges, blends and wet strokes read paint");
        let (mut cel, mut raster, _) = CelReplay::replay(w, h, all.clone(), &kit).unwrap();
        let tiles = raster.cols * raster.rows;
        let same = |cel: &CelReplay, raster: &Raster, expected: &[Mark]| {
            let full = replay(w, h, expected, &kit).unwrap().raster;
            assert_eq!(
                raster.hash(),
                full.hash(),
                "the same pixels and paint height as one replay"
            );
            let fresh = CelReplay::replay(w, h, expected.to_vec(), &kit).unwrap().0;
            assert_eq!(cel.footprints(), fresh.footprints());
            assert_eq!(cel.keys(), fresh.keys());
        };
        let shift = |ids: Vec<u32>, x: f32, y: f32| MarkChange::Transform {
            ids,
            transform: MarkTransform {
                x,
                y,
                ..MarkTransform::default()
            },
        };
        let steps: Vec<MarkChange> = vec![
            shift(vec![10], 30.0, 8.0),
            set_color(150, "#c83030"),
            shift(vec![readers[readers.len() / 2]], -20.0, 15.0),
            MarkChange::Remove { id: 200 },
            set(50, json!({"size": 30.0})),
            shift(vec![190], 12.0, -6.0),
            set_color(readers[3], "#30c060"),
        ];
        let mut current = all;
        let local = steps
            .into_iter()
            .map(|change| {
                current = edited(&current, vec![change]);
                let done = cel.update(&mut raster, current.clone(), &kit).unwrap();
                same(&cel, &raster, &current);
                !done.full && done.tiles.len() < tiles / 2
            })
            .filter(|l| *l)
            .count();
        assert!(local >= 4, "only {local} edits redrew less than half the layer");
        let next = current.iter().map(Mark::id).max().unwrap() + 1;
        let smear = Stroke::new(next, "smudge", [0.0, 0.0, 0.0, 1.0], 40.0, 3)
            .with_points(&[(900.0, 600.0, 1.0), (1000.0, 640.0, 1.0), (1060.0, 720.0, 0.8)], 4.0);
        current.push(smear.into());
        let at = current.len() - 1;
        klad_core::attach::attach(&mut current, at, |id| kit.def(id));
        let done = cel.update(&mut raster, current.clone(), &kit).unwrap();
        same(&cel, &raster, &current);
        assert!(
            !done.full && done.tiles.len() < tiles / 2,
            "a new smudge redraws only what it reaches: {done:?}"
        );
    }

    fn erased_layer() -> (u32, u32, BrushSet, Vec<Mark>, Vec<usize>) {
        let (w, h) = (1024u32, 768u32);
        let kit = brushes();
        let mut synth = Synth::canvas(w as f32, h as f32);
        synth.brushes = ["ink", "oil", "pencil", "ink", "chalk"].map(String::from).to_vec();
        let mut all = marks(synth.strokes(560, 21));
        all.extend((0..6u32).map(|k| {
            let (x, y) = (90.0 + (k * 263 % 800) as f32, 90.0 + (k * 151 % 560) as f32);
            let brush = ["smudge", "blender", "wet"][k as usize % 3];
            Mark::from(
                Stroke::new(0, brush, [0.6, 0.3, 0.2, 1.0], 30.0, k)
                    .with_points(&[(x, y, 0.8), (x + 40.0, y + 10.0, 1.0), (x + 80.0, y, 0.7)], 4.0),
            )
        }));
        if let Some(Mark::Stroke(s)) = all.get_mut(300) {
            s.lock = true;
        }
        all.extend((0..5u32).map(|k| {
            let (x, y) = (120.0 + k as f32 * 170.0, 140.0 + (k * 97 % 420) as f32);
            Mark::from(
                Stroke::new(0, "eraser", [0.0, 0.0, 0.0, 1.0], 26.0, 40 + k).with_points(
                    &[(x, y, 1.0), (x + 60.0, y + 90.0, 1.0), (x + 20.0, y + 180.0, 0.9)],
                    4.0,
                ),
            )
        }));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        let erasers: Vec<usize> = (all.len() - 5..all.len()).collect();
        erasers
            .iter()
            .for_each(|&i| klad_core::attach::attach(&mut all, i, |id| kit.def(id)));
        (w, h, kit, all, erasers)
    }

    fn beside_an_eraser(all: &[Mark], erasers: &[usize], cel: &CelReplay) -> u32 {
        let erased: BTreeSet<u32> = erasers
            .iter()
            .filter_map(|&i| all[i].as_stroke())
            .flat_map(|s| s.on.iter().copied())
            .collect();
        let eraser_tiles: BTreeSet<u32> = erasers.iter().flat_map(|&i| cel.footprints()[i].clone()).collect();
        (480..560)
            .rev()
            .find(|&i| !erased.contains(&all[i].id()) && cel.footprints()[i].iter().any(|t| eraser_tiles.contains(t)))
            .map(|i| all[i].id())
            .expect("a late stroke beside an eraser that it does not erase")
    }

    fn shifted(ids: Vec<u32>, x: f32, y: f32) -> MarkChange {
        MarkChange::Transform {
            ids,
            transform: MarkTransform {
                x,
                y,
                ..MarkTransform::default()
            },
        }
    }

    #[test]
    fn eraser_state_kept_with_the_snapshots_lets_an_edit_after_reopening_restart_near_itself() {
        let (w, h, kit, all, erasers) = erased_layer();
        let (fresh, raster, _) = CelReplay::replay(w, h, all.clone(), &kit).unwrap();
        let near = beside_an_eraser(&all, &erasers, &fresh);
        let bytes = fresh.encode_snapshots().expect("snapshots to keep");
        assert_eq!(&bytes[..4], SNAPSHOTS);
        let reopened = |bytes: Vec<u8>| {
            CelReplay::from_cache(w, h, fresh.keys().to_vec(), fresh.footprints().to_vec())
                .with_marks(all.clone())
                .unwrap()
                .with_stored(move || Some(bytes.clone()))
        };
        let moved = edited(&all, vec![shifted(vec![near], 6.0, -3.0)]);
        let expected = replay(w, h, &moved, &kit).unwrap().raster.hash();
        let mut cel = reopened(bytes.clone());
        let mut drawn = raster.clone();
        let done = cel.update(&mut drawn, moved.clone(), &kit).unwrap();
        assert_eq!(drawn.hash(), expected);
        assert!(
            done.replayed < 40,
            "after reopening it restarts near the stroke: {done:?}"
        );
        let mut older = bytes;
        older[..4].copy_from_slice(SNAPSHOTS_BEFORE);
        let mut cel = reopened(older);
        let mut drawn = raster.clone();
        cel.update(&mut drawn, moved, &kit).unwrap();
        assert_eq!(
            drawn.hash(),
            expected,
            "snapshots from before still open, without the erasers"
        );
    }

    #[test]
    fn edits_under_erasers_attached_to_early_strokes_restart_near_themselves_to_the_same_pixels() {
        let (w, h, kit, all, erasers) = erased_layer();
        let first_targets: Vec<u32> = erasers
            .iter()
            .filter_map(|&i| all[i].as_stroke().and_then(|s| s.on.iter().min().copied()))
            .collect();
        assert!(
            first_targets.len() >= 4 && first_targets.iter().all(|&id| id < 200),
            "the erasers reach back to early strokes: {first_targets:?}"
        );
        let (mut cel, mut raster, _) = CelReplay::replay(w, h, all.clone(), &kit).unwrap();
        assert!(cel.checkpoints().len() >= 4, "{:?}", cel.checkpoints());
        let same = |cel: &CelReplay, raster: &Raster, expected: &[Mark]| {
            let full = replay(w, h, expected, &kit).unwrap().raster;
            assert_eq!(
                raster.hash(),
                full.hash(),
                "the same pixels and paint height as one replay"
            );
            let fresh = CelReplay::replay(w, h, expected.to_vec(), &kit).unwrap().0;
            assert_eq!(cel.footprints(), fresh.footprints());
            assert_eq!(cel.keys(), fresh.keys());
        };
        let late_target = erasers
            .iter()
            .filter_map(|&i| all[i].as_stroke())
            .flat_map(|s| s.on.iter().copied())
            .filter(|&id| (id as usize) < 560 && (id as usize) > 520)
            .max()
            .expect("an eraser erases a late stroke too");
        let shift = |ids: Vec<u32>, x: f32, y: f32| MarkChange::Transform {
            ids,
            transform: MarkTransform {
                x,
                y,
                ..MarkTransform::default()
            },
        };
        let near = beside_an_eraser(&all, &erasers, &cel);
        let mut current = edited(&all, vec![shift(vec![near], 6.0, -3.0)]);
        let done = cel.update(&mut raster, current.clone(), &kit).unwrap();
        same(&cel, &raster, &current);
        assert!(
            done.replayed < 40,
            "a late stroke beside the erasers restarts near itself, not at their first targets: {done:?}"
        );
        current = edited(&current, vec![shift(vec![late_target], 9.0, -4.0)]);
        cel.update(&mut raster, current.clone(), &kit).unwrap();
        same(&cel, &raster, &current);
        let eraser_id = all[erasers[1]].id();
        let steps: Vec<MarkChange> = vec![
            shift(vec![late_target], -9.0, 4.0),
            set_color(late_target - 1, "#c83030"),
            shift(vec![first_targets[0]], 12.0, 6.0),
            MarkChange::Remove { id: 540 },
            shift(vec![eraser_id], 20.0, 0.0),
            set(301, json!({"size": 30.0})),
            set_color(late_target, "#3060c0"),
            shift(vec![555, 556], -14.0, 9.0),
        ];
        let restarts: Vec<usize> = steps
            .into_iter()
            .map(|change| {
                current = edited(&current, vec![change]);
                let done = cel.update(&mut raster, current.clone(), &kit).unwrap();
                same(&cel, &raster, &current);
                done.replayed
            })
            .collect();
        let next = current.iter().map(Mark::id).max().unwrap() + 1;
        current.push(Mark::from(
            Stroke::new(next, "ink", [0.1, 0.5, 0.2, 1.0], 12.0, 7)
                .with_points(&[(300.0, 300.0, 1.0), (420.0, 360.0, 1.0)], 4.0),
        ));
        cel.update(&mut raster, current.clone(), &kit).unwrap();
        same(&cel, &raster, &current);
        assert!(
            restarts.iter().filter(|&&r| r < 200).count() >= 4,
            "most edits restart near themselves: {restarts:?}"
        );
    }

    #[test]
    fn edits_replay_from_the_nearest_checkpoint_to_the_same_pixels() {
        let brushes = brushes();
        let start = sample(400);
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, start.clone(), &brushes).unwrap();
        assert_eq!(cel.checkpoints(), [0, 128, 256, 384]);
        let steps: Vec<Vec<MarkChange>> = vec![
            vec![set(390, json!({"color":"#ff0000"}))],
            vec![set(395, json!({"color":"#00ffff"}))],
            vec![set(5, json!({"color":"#00ff00","size":30}))],
            vec![MarkChange::Remove { id: 200 }],
            vec![
                MarkChange::Remove { id: 150 },
                set(300, json!({"brush":"chalk","size":40})),
            ],
            vec![set(151, json!({"opacity":0.3}))],
            vec![MarkChange::Transform {
                ids: vec![10, 11, 12, 140],
                transform: MarkTransform {
                    x: 120.0,
                    y: -40.0,
                    rotate: 20.0,
                    ..Default::default()
                },
            }],
            vec![MarkChange::Transform {
                ids: vec![134],
                transform: MarkTransform {
                    x: 31.0,
                    y: 7.0,
                    ..Default::default()
                },
            }],
            vec![MarkChange::Add(sample(3)[..2].to_vec())],
        ];
        assert!(start[133].as_fill().is_some());
        let late = edited(&start, vec![set(390, json!({"color":"#ff0000"}))]);
        let mut probe = cel.clone();
        let mut probe_raster = raster.clone();
        let done = probe.update(&mut probe_raster, late, &brushes).unwrap();
        assert!(done.replayed <= 401 - 384, "{}", done.replayed);
        let mut current = start;
        steps.into_iter().for_each(|changes| {
            current = edited(&current, changes);
            let done = cel.update(&mut raster, current.clone(), &brushes).unwrap();
            assert!(!done.full);
            check(&cel, &raster, &current);
        });
        assert_eq!(cel.marks(), &current[..]);
        let back = sample(400);
        let done = cel.update(&mut raster, back.clone(), &brushes).unwrap();
        assert!(!done.full);
        check(&cel, &raster, &back);
    }

    #[test]
    fn checkpoints_survive_edits_and_reordered_marks_fall_back_to_a_full_replay() {
        let brushes = brushes();
        let start = sample(300);
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, start.clone(), &brushes).unwrap();
        let fewer = edited(&start, vec![MarkChange::Remove { id: 3 }, MarkChange::Remove { id: 4 }]);
        cel.update(&mut raster, fewer.clone(), &brushes).unwrap();
        assert_eq!(cel.checkpoints(), [0, 126, 254]);
        let late = edited(&fewer, vec![set(290, json!({"color":"#123456"}))]);
        let done = cel.update(&mut raster, late.clone(), &brushes).unwrap();
        assert!(done.replayed < 50, "{}", done.replayed);
        check(&cel, &raster, &late);
        let mut swapped = late.clone();
        swapped.swap(10, 20);
        let done = cel.update(&mut raster, swapped.clone(), &brushes).unwrap();
        assert!(done.full);
        check(&cel, &raster, &swapped);
    }

    #[test]
    fn appending_paints_only_the_new_marks() {
        let brushes = brushes();
        let start = sample(300);
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, start[..290].to_vec(), &brushes).unwrap();
        let done = cel.update(&mut raster, start.clone(), &brushes).unwrap();
        assert_eq!(done.replayed, 11);
        check(&cel, &raster, &start);
        let mut inserted = start.clone();
        let mut extra = sample(2)[1].clone();
        extra.set_id(900);
        inserted.insert(150, extra);
        cel.update(&mut raster, inserted.clone(), &brushes).unwrap();
        check(&cel, &raster, &inserted);
    }

    #[test]
    fn a_cache_without_marks_or_checkpoints_still_updates_exactly() {
        let brushes = brushes();
        let start = sample(150);
        let (cel, mut raster, _) = CelReplay::replay(W, H, start.clone(), &brushes).unwrap();
        let mut restored = CelReplay::from_cache(W, H, cel.keys().to_vec(), cel.footprints().to_vec());
        let next = edited(&start, vec![set(20, json!({"size":3})), MarkChange::Remove { id: 90 }]);
        let done = restored.update(&mut raster, next.clone(), &brushes).unwrap();
        assert!(!done.full && done.replayed < 150);
        check(&restored, &raster, &next);
    }

    #[test]
    fn appended_and_committed_strokes_extend_the_record() {
        let brushes = brushes();
        let start = sample(130);
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, start[..100].to_vec(), &brushes).unwrap();
        start[100..]
            .iter()
            .for_each(|m| drop(cel.paint(&mut raster, m.clone(), &brushes).unwrap()));
        check(&cel, &raster, &start);
        assert_eq!(cel.checkpoints(), [0, 128]);
    }

    #[test]
    #[ignore = "timing: cargo test --release -p klad-brush edit_timing -- --ignored --nocapture"]
    fn edit_timing() {
        let brushes = brushes();
        let dense = std::env::var("DENSE").is_ok();
        let side = if dense { 640.0 } else { 2048.0 };
        let mut synth = Synth::canvas(side, side);
        synth.brushes = vec!["ink".into(), "pencil".into(), "marker".into()];
        let mut start = marks(synth.strokes(1000, 3));
        start.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        let t = std::time::Instant::now();
        let (cel, raster, _) = CelReplay::replay(2048, 2048, start.clone(), &brushes).unwrap();
        println!(
            "replay of 1000 strokes on 2048: {:.0} ms, checkpoints {:?}, {} MB",
            t.elapsed().as_secs_f64() * 1000.0,
            cel.checkpoints(),
            cel.checkpoint_bytes() >> 20
        );
        [1u32, 250, 500, 750, 990, 1000].iter().for_each(|&id| {
            let next = edited(&start, vec![set(id, json!({"color":"#ff0000"}))]);
            let (mut c, mut r) = (cel.clone(), raster.clone());
            let t = std::time::Instant::now();
            let done = c.update(&mut r, next, &brushes).unwrap();
            println!(
                "recolour stroke {id}: {:.1} ms, {} marks replayed, {} tiles",
                t.elapsed().as_secs_f64() * 1000.0,
                done.replayed,
                done.tiles.len()
            );
        });
        let ids: Vec<u32> = (940..990).collect();
        let next = edited(
            &start,
            vec![MarkChange::Transform {
                ids,
                transform: MarkTransform {
                    x: 40.0,
                    y: 25.0,
                    ..Default::default()
                },
            }],
        );
        let (mut c, mut r) = (cel.clone(), raster.clone());
        let t = std::time::Instant::now();
        let done = c.update(&mut r, next, &brushes).unwrap();
        println!(
            "move 50 strokes: {:.1} ms, {} replayed, {} tiles",
            t.elapsed().as_secs_f64() * 1000.0,
            done.replayed,
            done.tiles.len()
        );
    }

    fn px(raster: &Raster, x: usize, y: usize) -> [f32; 4] {
        raster
            .get(x / crate::TILE, y / crate::TILE)
            .map(|t| {
                let at = ((y % crate::TILE) * crate::TILE + x % crate::TILE) * 4;
                [t[at], t[at + 1], t[at + 2], t[at + 3]].map(|v| v.to_f32())
            })
            .unwrap_or([0.0; 4])
    }

    #[test]
    fn locked_strokes_only_land_where_the_layer_has_alpha() {
        let mut mask = vec![0u8; (W * H) as usize];
        (100..200).for_each(|y| (100..400).for_each(|x| mask[y * W as usize + x] = 255));
        let flat = Fill::new(
            1,
            [0.9, 0.8, 0.2, 1.0],
            FillSource::Polygon(vec![[100.0, 100.0], [400.0, 100.0], [400.0, 200.0]]),
            Coverage::from_mask(W, H, &mask),
        );
        let mut shade = klad_core::stroke::Stroke::new(2, "ink", [0.1, 0.1, 0.4, 1.0], 40.0, 3)
            .with_points(&[(50.0, 150.0, 1.0), (450.0, 150.0, 1.0)], 4.0);
        shade.lock = true;
        let mut eraser = klad_core::stroke::Stroke::new(3, "eraser", [0.0, 0.0, 0.0, 1.0], 30.0, 3)
            .with_points(&[(50.0, 120.0, 1.0), (450.0, 120.0, 1.0)], 4.0);
        eraser.lock = true;
        let marks = vec![Mark::Fill(flat), Mark::Stroke(shade), Mark::Stroke(eraser)];
        let raster = replay(W, H, &marks, &brushes()).unwrap().raster;
        let inside = px(&raster, 250, 150);
        assert!(
            (inside[3] - 1.0).abs() < 1e-3 && inside[2] > 0.35 && inside[0] < 0.15,
            "{inside:?}"
        );
        assert_eq!(px(&raster, 60, 150), [0.0; 4]);
        assert_eq!(px(&raster, 420, 150), [0.0; 4]);
        assert!((px(&raster, 250, 120)[3] - 1.0).abs() < 1e-3);
        let (cel, mut live, _) = CelReplay::replay(W, H, marks[..1].to_vec(), &brushes()).unwrap();
        let mut cel = cel;
        cel.update(&mut live, marks.clone(), &brushes()).unwrap();
        assert_eq!(live.hash(), raster.hash());
    }

    #[test]
    fn a_cut_and_moved_lasso_leaves_everything_outside_alone() {
        let all = sample(60);
        let polygon = vec![[300.0, 200.0], [620.0, 220.0], [600.0, 520.0], [280.0, 480.0]];
        let before = replay(W, H, &all, &brushes()).unwrap().raster;
        let mut split = all.clone();
        let chosen = markedit::split(&mut split, &polygon, true, Default::default());
        assert!(chosen.len() > all.len() / 10, "{} chosen", chosen.len());
        let unmoved = replay(W, H, &split, &brushes()).unwrap().raster;
        let far = |x: usize, y: usize| !(270..=630).contains(&x) || !(190..=530).contains(&y);
        let worst = (0..H as usize)
            .step_by(3)
            .flat_map(|y| (0..W as usize).step_by(3).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (a, b) = (px(&before, x, y), px(&unmoved, x, y));
                (0..4).map(|c| (a[c] - b[c]).abs()).fold(0.0f32, f32::max)
            })
            .fold(0.0f32, f32::max);
        assert!(worst < 0.3, "splitting without moving changed a pixel by {worst}");
        let moved = edited(
            &all,
            vec![MarkChange::Lasso {
                polygon: polygon.clone(),
                cut: true,
                action: markedit::LassoAction::Transform(MarkTransform {
                    x: 300.0,
                    y: 150.0,
                    ..Default::default()
                }),
                chosen: Vec::new(),
            }],
        );
        let after = replay(W, H, &moved, &brushes()).unwrap().raster;
        let reference = replay(
            W,
            H,
            &split
                .iter()
                .filter(|m| !chosen.contains(&m.id()))
                .cloned()
                .collect::<Vec<_>>(),
            &brushes(),
        )
        .unwrap()
        .raster;
        (0..H as usize)
            .step_by(2)
            .flat_map(|y| (0..W as usize).step_by(2).map(move |x| (x, y)))
            .filter(|&(x, y)| far(x, y) && (x < 570 || y < 340))
            .for_each(|(x, y)| assert_eq!(px(&after, x, y), px(&reference, x, y), "({x},{y})"));
        let (mut cel, mut raster, _) = CelReplay::replay(W, H, all.clone(), &brushes()).unwrap();
        cel.update(&mut raster, moved.clone(), &brushes()).unwrap();
        check(&cel, &raster, &moved);
    }
}
