use crate::{BrushSet, CelReplay, ENGINE_VERSION, Raster};
use anyhow::{Context, Result, bail};
use klad_core::bundle::{Bundle, write_atomic};
use klad_core::rng::{FNV_OFFSET, fnv};
use klad_core::stroke::{Mark, decode_cel, fingerprint};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

pub const BUDGET: u64 = 2 << 30;
pub const SLOW: Duration = Duration::from_millis(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Cached,
    Updated(usize),
    Replayed,
}

pub struct CelLoad {
    pub raster: Raster,
    pub replay: CelReplay,
    pub file_hash: u64,
    pub how: How,
    pub strokes: usize,
    pub dabs: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    Always,
    WhenSlow,
    Never,
}

#[derive(Clone, Debug)]
pub struct CelCache {
    dir: PathBuf,
    base: u64,
    size: (u32, u32),
    write: Write,
}

type Record = (Vec<(u32, u64)>, Vec<Vec<u32>>);

impl CelCache {
    pub fn new(bundle: &Bundle, brushes: &BrushSet, write: Write) -> Self {
        let size = (bundle.doc.canvas.width, bundle.doc.canvas.height);
        let base = fnv(
            fnv(
                FNV_OFFSET,
                &[ENGINE_VERSION, size.0, size.1].map(u32::to_le_bytes).concat(),
            ),
            &brushes.fingerprint().to_le_bytes(),
        );
        Self {
            dir: bundle.cache_dir().join("tiles"),
            base,
            size,
            write,
        }
    }

    pub fn key(&self, bytes: &[u8]) -> u64 {
        fnv(self.base, bytes)
    }

    pub fn holds_key(&self, cel: &str, key: u64) -> bool {
        let mut head = [0u8; 8];
        fs::File::open(self.paths(cel).0)
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
            .is_ok_and(|_| head == key.to_le_bytes())
    }

    pub fn holds(&self, bundle: &Bundle, layer: &str, cel: &str) -> bool {
        let bytes = fs::read(bundle.strokes_path(layer, cel)).unwrap_or_default();
        self.holds_key(cel, self.key(&bytes))
    }

    fn snapshots_path(&self, cel: &str) -> PathBuf {
        self.dir.join(format!("{cel}.snaps"))
    }

    fn stored(&self, cel: &str, key: u64) -> impl Fn() -> Option<Vec<u8>> + Send + Sync + 'static {
        let (path, base) = (self.snapshots_path(cel), self.base);
        move || {
            let mut bytes = fs::read(&path).ok()?;
            let fits = bytes.len() >= 16 && bytes[..8] == key.to_le_bytes() && bytes[8..16] == base.to_le_bytes();
            fits.then(|| bytes.split_off(16))
        }
    }

    fn paths(&self, cel: &str) -> (PathBuf, PathBuf) {
        (
            self.dir.join(format!("{cel}.raster")),
            self.dir.join(format!("{cel}.marks")),
        )
    }

    fn raster(&self, cel: &str, key: u64) -> Result<Raster> {
        let path = self.paths(cel).0;
        let bytes = fs::read(&path)?;
        if bytes.len() < 8 || bytes[..8] != key.to_le_bytes() {
            bail!("stale cache");
        }
        let raster = Raster::decode(&zstd::decode_all(&bytes[8..])?)?;
        let _ = fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(SystemTime::now()));
        Ok(raster)
    }

    fn record(&self, cel: &str) -> Result<(u64, Record)> {
        let bytes = fs::read(self.paths(cel).1)?;
        if bytes.len() < 16 || bytes[8..16] != self.base.to_le_bytes() {
            bail!("the record was made with other brushes or another canvas");
        }
        let key = u64::from_le_bytes(bytes[..8].try_into()?);
        Ok((key, serde_json::from_slice(&zstd::decode_all(&bytes[16..])?)?))
    }

    pub fn load(&self, bundle: &Bundle, brushes: &BrushSet, layer: &str, cel: &str, want: bool) -> Result<CelLoad> {
        let path = bundle.strokes_path(layer, cel);
        let bytes = if path.exists() { fs::read(&path)? } else { Vec::new() };
        let key = self.key(&bytes);
        let file_hash = fnv(FNV_OFFSET, &bytes);
        let marks = || -> Result<Vec<Mark>> {
            match bytes.is_empty() {
                true => Ok(Vec::new()),
                false => decode_cel(&bytes).with_context(|| format!("cel {cel}")),
            }
        };
        let (w, h) = self.size;
        if let Ok(raster) = self.raster(cel, key) {
            let replay = match want {
                false => Some(CelReplay::new(w, h)),
                true => self
                    .record(cel)
                    .ok()
                    .filter(|(k, _)| *k == key)
                    .and_then(|(_, (keys, footprints))| {
                        CelReplay::from_cache(w, h, keys, footprints)
                            .with_marks(marks().ok()?)
                            .map(|replay| replay.with_stored(self.stored(cel, key)))
                    }),
            };
            if let Some(replay) = replay {
                return Ok(CelLoad {
                    raster,
                    replay,
                    file_hash,
                    how: How::Cached,
                    strokes: 0,
                    dabs: 0,
                });
            }
        }
        let marks = marks()?;
        let start = Instant::now();
        let stale = self.record(cel).and_then(|(k, (keys, footprints))| {
            Ok((
                CelReplay::from_cache(w, h, keys, footprints).with_stored(self.stored(cel, k)),
                self.raster(cel, k)?,
            ))
        });
        let stale = stale.and_then(|(replay, raster)| {
            let known: std::collections::BTreeSet<(u32, u64)> = replay.keys().iter().copied().collect();
            let kept = marks
                .iter()
                .filter(|m| known.contains(&(m.id(), fingerprint(m))))
                .count();
            match kept * 2 >= marks.len() {
                true => Ok((replay, raster)),
                false => Err(anyhow::anyhow!("most marks are new")),
            }
        });
        let (replay, raster, how, strokes, dabs) = match stale {
            Ok((mut replay, mut raster)) => {
                let done = replay
                    .update(&mut raster, marks, brushes)
                    .with_context(|| format!("cel {cel}"))?;
                (replay, raster, How::Updated(done.replayed), done.replayed, 0)
            }
            Err(_) => {
                let count = marks.len();
                let (replay, raster, dabs) =
                    CelReplay::replay_tiled(w, h, marks, brushes).with_context(|| format!("cel {cel}"))?;
                (replay, raster, How::Replayed, count, dabs)
            }
        };
        let store = match self.write {
            Write::Always => true,
            Write::WhenSlow => start.elapsed() >= SLOW,
            Write::Never => false,
        };
        if store {
            self.store(cel, key, &raster, &replay)?;
        }
        Ok(CelLoad {
            raster,
            replay,
            file_hash,
            how,
            strokes,
            dabs,
        })
    }

    pub fn strokes(&self, bundle: &Bundle, layer: &str, cel: &str) -> Result<Option<(CelReplay, u64)>> {
        let path = bundle.strokes_path(layer, cel);
        let bytes = if path.exists() { fs::read(&path)? } else { Vec::new() };
        let Ok((key, (keys, footprints))) = self.record(cel) else {
            return Ok(None);
        };
        if key != self.key(&bytes) {
            return Ok(None);
        }
        let marks = match bytes.is_empty() {
            true => Vec::new(),
            false => decode_cel(&bytes).with_context(|| format!("cel {cel}"))?,
        };
        let (w, h) = self.size;
        Ok(CelReplay::from_cache(w, h, keys, footprints)
            .with_marks(marks)
            .map(|replay| (replay.with_stored(self.stored(cel, key)), fnv(FNV_OFFSET, &bytes))))
    }

    pub fn store(&self, cel: &str, key: u64, raster: &Raster, replay: &CelReplay) -> Result<()> {
        klad_core::bundle::make_folder(&self.dir)?;
        let (pixels, record) = self.paths(cel);
        let mut bytes = key.to_le_bytes().to_vec();
        bytes.extend(compress(raster)?);
        write_atomic(&pixels, &bytes)?;
        let mut bytes = [key.to_le_bytes(), self.base.to_le_bytes()].concat();
        let kept: (&[(u32, u64)], &[Vec<u32>]) = (replay.keys(), replay.footprints());
        bytes.extend(zstd::encode_all(&serde_json::to_vec(&kept)?[..], 1)?);
        write_atomic(&record, &bytes)?;
        let snapshots = self.snapshots_path(cel);
        match replay.encode_snapshots() {
            Some(packed) => {
                let mut bytes = Vec::with_capacity(packed.len() + 16);
                bytes.extend(key.to_le_bytes());
                bytes.extend(self.base.to_le_bytes());
                bytes.extend(packed);
                write_atomic(&snapshots, &bytes)?;
            }
            None => {
                let _ = fs::remove_file(&snapshots);
            }
        }
        prune(&self.dir, BUDGET);
        Ok(())
    }
}

pub fn compress(raster: &Raster) -> Result<Vec<u8>> {
    Ok(zstd::encode_all(&raster.encode()[..], 1)?)
}

pub fn prune(dir: &Path, budget: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    let total: u64 = files.iter().map(|(_, len, _)| len).sum();
    if total <= budget {
        return;
    }
    files.sort();
    files.into_iter().try_fold(total, |left, (_, len, path)| {
        if left <= budget {
            return None;
        }
        let _ = fs::remove_file(&path);
        Some(left - len)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use klad_core::doc::{Document, Layer};
    use klad_core::stroke::marks;
    use klad_core::synth::Synth;

    #[test]
    fn snapshots_kept_with_the_cache_let_an_edit_after_reopening_redraw_only_what_changed() {
        crate::replay::WORK_EVERY.set(crate::replay::WORK / 8.0);
        let dir = std::env::temp_dir().join(format!("draw-cel-snapshots-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (w, h) = (1024u32, 768u32);
        let mut doc = Document::new(w, h);
        doc.layers.push(Layer::paint("l1", "paint", "c1"));
        let bundle = Bundle::create(&dir, doc).unwrap();
        let brushes = BrushSet::for_bundle(&bundle).unwrap();
        let mut all = marks(Synth::canvas(w as f32, h as f32).strokes(30, 5));
        all.extend((0..6u32).map(|k| {
            let (x, y) = (60.0 + (k * 263 % 700) as f32, 60.0 + (k * 151 % 500) as f32);
            Mark::from(
                klad_core::stroke::Stroke::new(0, "smudge", [0.6, 0.3, 0.2, 1.0], 90.0, k)
                    .with_points(&[(x, y, 0.8), (x + 150.0, y + 50.0, 1.0), (x + 260.0, y, 0.7)], 4.0),
            )
        }));
        all.iter_mut().enumerate().for_each(|(i, m)| m.set_id(i as u32 + 1));
        bundle.write_marks("l1", "c1", &all).unwrap();
        let cache = CelCache::new(&bundle, &brushes, Write::Always);
        let first = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert_eq!(first.how, How::Replayed);
        let file = dir.join(".cache/tiles/c1.snaps");
        assert!(file.exists(), "the snapshots are kept with the cache");
        let recolour = |marks: &[Mark], id: u32, colour: &str| {
            let mut out = marks.to_vec();
            let mut change = klad_core::markedit::MarkChange::Set {
                id,
                props: serde_json::json!({ "color": colour }).as_object().unwrap().clone(),
            };
            klad_core::markedit::apply(
                &mut out,
                &mut change,
                "c1",
                Default::default(),
                klad_core::brushes::library_def,
            )
            .unwrap();
            out
        };
        let last = recolour(&all, all.len() as u32, "#2050c0");
        let (_, fresh, _) = CelReplay::replay(w, h, last.clone(), &brushes).unwrap();
        let mut opened = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert_eq!(opened.how, How::Cached);
        assert_eq!(
            opened.replay.checkpoints(),
            [0],
            "nothing is read until an edit needs it"
        );
        let done = opened
            .replay
            .update(&mut opened.raster, last.clone(), &brushes)
            .unwrap();
        assert_eq!(opened.raster.hash(), fresh.hash());
        assert!(
            done.replayed <= 1,
            "after reopening, a change to the last smudge paints only it: {done:?}"
        );
        bundle.write_marks("l1", "c1", &last).unwrap();
        let closing = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert!(matches!(closing.how, How::Updated(n) if n <= 1), "{:?}", closing.how);
        assert_eq!(closing.raster.hash(), fresh.hash());
        let mut painted = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        let mut more = last.clone();
        more.push(Mark::from(
            klad_core::stroke::Stroke::new(0, "ink", [0.1, 0.1, 0.1, 1.0], 200.0, 77)
                .with_points(&[(100.0, 640.0, 1.0), (500.0, 660.0, 1.0)], 4.0),
        ));
        let id = more.len() as u32 + 100;
        more.last_mut().unwrap().set_id(id);
        let undone = more[..more.len() - 1].to_vec();
        let (Mark::Stroke(stroke), Some(def)) = (more.last().unwrap().clone(), brushes.def("ink")) else {
            unreachable!("an ink stroke")
        };
        let brush = brushes.get("ink").unwrap();
        let mut buffer = crate::StrokeBuffer::new(w, h);
        crate::engine::draw_stroke_on(&mut buffer, brush, &stroke, Some(&painted.raster));
        painted
            .replay
            .commit_stroke(&mut painted.raster, stroke, &mut buffer, brush.blend, Some(def));
        assert!(
            painted.replay.checkpoints().len() > 1,
            "the wide stroke leaves a snapshot of its own: {:?}",
            painted.replay.checkpoints()
        );
        let undo = painted
            .replay
            .update(&mut painted.raster, undone.clone(), &brushes)
            .unwrap();
        let changed = recolour(&undone, all.len() as u32, "#c08020");
        let done = painted
            .replay
            .update(&mut painted.raster, changed.clone(), &brushes)
            .unwrap();
        let (_, expected, _) = CelReplay::replay(w, h, changed, &brushes).unwrap();
        assert_eq!(painted.raster.hash(), expected.hash());
        assert!(
            undo.replayed <= 1,
            "painting first still finds the kept snapshots: {undo:?}"
        );
        assert!(
            done.replayed <= 1,
            "a change to the smudge before it paints only it: {done:?}"
        );
        let mut bytes = fs::read(&file).unwrap();
        bytes[..8].copy_from_slice(&[0; 8]);
        fs::write(&file, &bytes).unwrap();
        let again = recolour(&last, all.len() as u32 - 1, "#20c080");
        let mut other = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        other.replay.update(&mut other.raster, again.clone(), &brushes).unwrap();
        let (_, expected, _) = CelReplay::replay(w, h, again, &brushes).unwrap();
        assert_eq!(
            other.raster.hash(),
            expected.hash(),
            "snapshots of another version are not used"
        );
        crate::replay::WORK_EVERY.set(f32::INFINITY);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cached_drawing_loads_its_pixels_and_edit_record_and_an_edited_one_updates() {
        let dir = std::env::temp_dir().join(format!("draw-cel-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut doc = Document::new(600, 400);
        doc.layers.push(Layer::paint("l1", "ink", "c1"));
        let bundle = Bundle::create(&dir, doc).unwrap();
        let brushes = BrushSet::for_bundle(&bundle).unwrap();
        let strokes = Synth::canvas(600.0, 400.0).strokes(40, 7);
        bundle.write_marks("l1", "c1", &marks(strokes.clone())).unwrap();
        let cache = CelCache::new(&bundle, &brushes, Write::Always);
        let first = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert_eq!(first.how, How::Replayed);
        assert!(cache.holds(&bundle, "l1", "c1"));
        let again = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert_eq!(again.how, How::Cached);
        assert_eq!(again.raster.hash(), first.raster.hash());
        assert_eq!(again.replay.marks(), first.replay.marks());
        assert_eq!(again.replay.keys(), first.replay.keys());
        assert_eq!(again.replay.footprints(), first.replay.footprints());
        let more = Synth::canvas(600.0, 400.0).strokes(3, 99);
        let edited = marks(strokes.into_iter().chain(more));
        bundle.write_marks("l1", "c1", &edited).unwrap();
        assert!(!cache.holds(&bundle, "l1", "c1"), "a changed drawing is not held");
        let updated = cache.load(&bundle, &brushes, "l1", "c1", true).unwrap();
        assert!(matches!(updated.how, How::Updated(n) if n < 43), "{:?}", updated.how);
        let (_, fresh, _) = CelReplay::replay(600, 400, edited.clone(), &brushes).unwrap();
        assert_eq!(updated.raster.hash(), fresh.hash());
        assert_eq!(updated.replay.marks(), &edited[..]);
        assert!(
            CelReplay::from_cache(
                600,
                400,
                again.replay.keys().to_vec(),
                again.replay.footprints().to_vec()
            )
            .with_marks(edited)
            .is_none()
        );
        let lazy = CelCache::new(&bundle, &brushes, Write::Never);
        fs::remove_dir_all(dir.join(".cache")).unwrap();
        assert_eq!(
            lazy.load(&bundle, &brushes, "l1", "c1", true).unwrap().how,
            How::Replayed
        );
        assert!(!dir.join(".cache/tiles/c1.raster").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_cache_keeps_to_its_budget_dropping_the_oldest_files() {
        let dir = std::env::temp_dir().join(format!("draw-cel-prune-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (0..5).for_each(|i| {
            fs::write(dir.join(format!("c{i}.raster")), vec![0u8; 1000]).unwrap();
            let when = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + i * 60);
            fs::File::options()
                .write(true)
                .open(dir.join(format!("c{i}.raster")))
                .unwrap()
                .set_modified(when)
                .unwrap();
        });
        prune(&dir, 2500);
        let left: Vec<bool> = (0..5).map(|i| dir.join(format!("c{i}.raster")).exists()).collect();
        assert_eq!(left, [false, false, false, true, true]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
