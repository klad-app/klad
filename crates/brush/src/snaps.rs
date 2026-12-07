use crate::replay::Checkpoint;
use crate::scope::{Held, Shares};
use crate::tiles::{TILE_PX, Tile};
use half::f16;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub(crate) const MAGIC: &[u8; 4] = b"KSN3";
const HEAD: usize = 12;
const NONE: u32 = u32::MAX;

pub(crate) struct Chunks {
    bytes: Vec<u8>,
    spans: Vec<(usize, usize, usize)>,
    planes: Mutex<Vec<Option<Weak<[f16]>>>>,
    pieces: Mutex<Vec<Option<Weak<Vec<f16>>>>>,
}

fn unpack(bytes: &[u8], (start, end, count): (usize, usize, usize)) -> Vec<f16> {
    zstd::bulk::decompress(&bytes[start..end], count * 2)
        .ok()
        .filter(|raw| raw.len() == count * 2)
        .map_or_else(|| vec![f16::ZERO; count], |raw| bytemuck::pod_collect_to_vec(&raw))
}

impl Chunks {
    fn plane(&self, i: u32) -> Arc<[f16]> {
        let mut loaded = self.planes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(plane) = loaded[i as usize].as_ref().and_then(Weak::upgrade) {
            return plane;
        }
        let plane: Arc<[f16]> = Arc::from(unpack(&self.bytes, self.spans[i as usize]));
        loaded[i as usize] = Some(Arc::downgrade(&plane));
        plane
    }

    fn piece(&self, i: u32) -> Arc<Vec<f16>> {
        let mut loaded = self.pieces.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(piece) = loaded[i as usize].as_ref().and_then(Weak::upgrade) {
            return piece;
        }
        let piece = Arc::new(unpack(&self.bytes, self.spans[i as usize]));
        loaded[i as usize] = Some(Arc::downgrade(&piece));
        piece
    }

    fn packed(&self, i: usize) -> &[u8] {
        let (start, end, _) = self.spans[i];
        &self.bytes[start..end]
    }

    fn count(&self, i: usize) -> usize {
        self.spans[i].2
    }

    #[cfg(test)]
    pub(crate) fn loaded(&self) -> (usize, usize) {
        let live = |list: &[Option<Weak<_>>]| list.iter().flatten().filter(|w| w.strong_count() > 0).count();
        let planes = live(&self.planes.lock().unwrap_or_else(|e| e.into_inner()));
        let pieces = self.pieces.lock().unwrap_or_else(|e| e.into_inner());
        let pieces = pieces.iter().flatten().filter(|w| w.strong_count() > 0).count();
        (planes + pieces, self.spans.len())
    }

    fn known(&self) -> BTreeMap<usize, usize> {
        let planes = self.planes.lock().unwrap_or_else(|e| e.into_inner());
        planes
            .iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let plane = w.as_ref()?.upgrade()?;
                Some((Arc::as_ptr(&plane) as *const f16 as usize, i))
            })
            .collect()
    }
}

#[derive(Clone)]
pub(crate) struct Piece {
    data: OnceLock<Arc<Vec<f16>>>,
    from: Option<(Arc<Chunks>, u32)>,
}

impl Piece {
    pub(crate) fn new(data: Vec<f16>) -> Self {
        Self {
            data: OnceLock::from(Arc::new(data)),
            from: None,
        }
    }

    fn fetch(&self) -> Arc<Vec<f16>> {
        match &self.from {
            Some((chunks, i)) => chunks.piece(*i),
            None => Arc::default(),
        }
    }

    pub(crate) fn get(&self) -> &[f16] {
        &self.data.get_or_init(|| self.fetch())[..]
    }

    pub(crate) fn make(&mut self) -> &mut [f16] {
        let data = self.data.take().unwrap_or_else(|| self.fetch());
        self.from = None;
        self.data = OnceLock::from(data);
        match self.data.get_mut() {
            Some(data) => &mut Arc::make_mut(data)[..],
            None => &mut [],
        }
    }

    pub(crate) fn len(&self) -> usize {
        match (self.data.get(), &self.from) {
            (_, Some((chunks, i))) => chunks.count(*i as usize),
            (Some(data), None) => data.len(),
            (None, None) => 0,
        }
    }

    pub(crate) fn key(&self) -> (usize, usize) {
        match (&self.from, self.data.get()) {
            (Some((chunks, i)), _) => (Arc::as_ptr(chunks) as usize, *i as usize),
            (None, Some(data)) => (Arc::as_ptr(data) as usize, usize::MAX),
            (None, None) => (0, usize::MAX),
        }
    }
}

impl PartialEq for Piece {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl std::fmt::Debug for Piece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Piece({})", self.len())
    }
}

#[derive(Clone)]
pub(crate) enum Plane {
    Here(Arc<[f16]>),
    Kept(Arc<Chunks>, u32),
}

impl Plane {
    fn load(&self) -> Arc<[f16]> {
        match self {
            Plane::Here(plane) => plane.clone(),
            Plane::Kept(chunks, i) => chunks.plane(*i),
        }
    }

    pub(crate) fn key(&self) -> (usize, usize) {
        match self {
            Plane::Here(plane) => (Arc::as_ptr(plane) as *const f16 as usize, usize::MAX),
            Plane::Kept(chunks, i) => (Arc::as_ptr(chunks) as usize, *i as usize),
        }
    }
}

pub(crate) type Slot = (Option<Plane>, Option<Plane>);

pub(crate) fn tile((colour, height): &Slot) -> Tile {
    (colour.as_ref().map(Plane::load), height.as_ref().map(Plane::load))
}

pub(crate) fn slot((colour, height): Tile) -> Slot {
    (colour.map(Plane::Here), height.map(Plane::Here))
}

enum Source<'a> {
    Copy(&'a Chunks, usize),
    Fresh(&'a [f16]),
}

struct Builder<'a> {
    known: Option<(&'a Chunks, BTreeMap<usize, usize>)>,
    seen: BTreeMap<(usize, usize), u32>,
    sources: Vec<Source<'a>>,
}

impl<'a> Builder<'a> {
    fn add(&mut self, key: (usize, usize), source: Source<'a>) -> u32 {
        let sources = &mut self.sources;
        *self.seen.entry(key).or_insert_with(|| {
            sources.push(source);
            sources.len() as u32 - 1
        })
    }

    fn piece(&mut self, piece: &'a Piece) -> u32 {
        match &piece.from {
            Some((chunks, i)) => self.add(
                (Arc::as_ptr(chunks) as usize, *i as usize),
                Source::Copy(chunks, *i as usize),
            ),
            None => {
                let data = piece.get();
                self.add((data.as_ptr() as usize, usize::MAX), Source::Fresh(data))
            }
        }
    }

    fn fresh(&mut self, ptr: usize, data: &'a [f16]) -> u32 {
        match self.known.as_ref().and_then(|(c, map)| Some((*c, *map.get(&ptr)?))) {
            Some((chunks, i)) => self.add((chunks as *const Chunks as usize, i), Source::Copy(chunks, i)),
            None => self.add((ptr, usize::MAX), Source::Fresh(data)),
        }
    }

    fn plane(&mut self, plane: &'a Option<Plane>) -> u32 {
        match plane {
            None => NONE,
            Some(Plane::Kept(chunks, i)) => self.add(
                (Arc::as_ptr(chunks) as usize, *i as usize),
                Source::Copy(chunks, *i as usize),
            ),
            Some(Plane::Here(data)) => self.fresh(Arc::as_ptr(data) as *const f16 as usize, data),
        }
    }
}

fn words(out: &mut Vec<u8>, values: &[u32]) {
    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
}

pub(crate) fn encode(
    (len, hash, work): (usize, u64, f32),
    tiles: usize,
    kept: &[&Checkpoint],
    known: Option<&Chunks>,
) -> Option<Vec<u8>> {
    let mut build = Builder {
        known: known.map(|c| (c, c.known())),
        seen: BTreeMap::new(),
        sources: Vec::new(),
    };
    let mut tables = Vec::new();
    kept.iter().for_each(|c| {
        words(&mut tables, &[c.at as u32]);
        c.tiles.iter().for_each(|(colour, height)| {
            let pair = [build.plane(colour), build.plane(height)];
            words(&mut tables, &pair);
        });
    });
    let mut held = Vec::new();
    kept.iter().for_each(|c| {
        words(&mut held, &[c.shares.len() as u32]);
        c.shares
            .iter()
            .for_each(|h| h.write(&mut held, &mut |piece| build.piece(piece)));
    });
    let packed: Vec<Cow<[u8]>> = build
        .sources
        .par_iter()
        .map(|source| match source {
            Source::Copy(chunks, i) => Some(Cow::Borrowed(chunks.packed(*i))),
            Source::Fresh(data) => zstd::bulk::compress(bytemuck::cast_slice(data), 1).ok().map(Cow::Owned),
        })
        .collect::<Option<_>>()?;
    let mut index = Vec::new();
    index.extend((len as u32).to_le_bytes());
    index.extend(hash.to_le_bytes());
    index.extend(work.to_le_bytes());
    words(&mut index, &[tiles as u32, kept.len() as u32, packed.len() as u32]);
    build.sources.iter().zip(&packed).for_each(|(source, bytes)| {
        let count = match source {
            Source::Copy(chunks, i) => chunks.count(*i),
            Source::Fresh(data) => data.len(),
        };
        words(&mut index, &[count as u32, bytes.len() as u32]);
    });
    index.extend(tables);
    index.extend(held);
    let squeezed = zstd::bulk::compress(&index, 1).ok()?;
    let mut out = MAGIC.to_vec();
    words(&mut out, &[squeezed.len() as u32, index.len() as u32]);
    out.extend(squeezed);
    out.reserve(packed.iter().map(|p| p.len()).sum());
    packed.iter().for_each(|p| out.extend_from_slice(p));
    Some(out)
}

pub(crate) struct Decoded {
    pub(crate) len: usize,
    pub(crate) hash: u64,
    pub(crate) work: f32,
    pub(crate) checkpoints: Vec<Checkpoint>,
    pub(crate) chunks: Arc<Chunks>,
}

struct Cursor<'b> {
    bytes: &'b [u8],
    at: usize,
}

impl Cursor<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let part = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(part)
    }

    fn word(&mut self) -> Option<usize> {
        self.take().map(u32::from_le_bytes).map(|v| v as usize)
    }
}

pub(crate) fn decode(bytes: Vec<u8>, tiles: usize, cols: usize) -> Option<Decoded> {
    if bytes.get(..4)? != MAGIC {
        return None;
    }
    let mut head = Cursor { bytes: &bytes, at: 4 };
    let (squeezed, raw) = (head.word()?, head.word()?);
    let index = zstd::bulk::decompress(bytes.get(HEAD..HEAD + squeezed)?, raw).ok()?;
    let mut read = Cursor { bytes: &index, at: 0 };
    let len = read.word()?;
    let hash = u64::from_le_bytes(read.take()?);
    let work = f32::from_le_bytes(read.take()?);
    if read.word()? != tiles {
        return None;
    }
    let (count, n) = (read.word()?, read.word()?);
    let mut start = HEAD + squeezed;
    let spans = (0..n)
        .map(|_| {
            let (values, size) = (read.word()?, read.word()?);
            let span = (start, start + size, values);
            start += size;
            let fits = bytes
                .get(span.0..span.1)
                .and_then(|b| zstd::zstd_safe::get_frame_content_size(b).ok().flatten())
                == Some(values as u64 * 2);
            fits.then_some(span)
        })
        .collect::<Option<Vec<_>>>()?;
    if start != bytes.len() {
        return None;
    }
    let chunks = Arc::new(Chunks {
        planes: Mutex::new(vec![None; n]),
        pieces: Mutex::new(vec![None; n]),
        bytes,
        spans,
    });
    let plane = |i: usize, channels: usize| match i {
        i if i == NONE as usize => Some(None),
        i => (chunks.spans.get(i)?.2 == TILE_PX * channels).then_some(Some(i as u32)),
    };
    let tables = (0..count)
        .map(|_| {
            let at = read.word()?;
            let table = (0..tiles)
                .map(|_| Some((plane(read.word()?, 4)?, plane(read.word()?, 1)?)))
                .collect::<Option<Vec<_>>>()?;
            Some((at, table))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut piece = |i: usize| {
        (i < n).then(|| Piece {
            data: OnceLock::new(),
            from: Some((chunks.clone(), i as u32)),
        })
    };
    let shares = (0..count)
        .map(|_| {
            let held = read.word()?;
            let mut word = || read.word().map(|v| v as u32);
            (0..held)
                .map(|_| Held::read(&mut word, &mut piece, cols))
                .collect::<Option<Vec<_>>>()
                .map(Arc::new)
        })
        .collect::<Option<Vec<Shares>>>()?;
    if read.at != index.len() {
        return None;
    }
    let kept = |i: Option<u32>| i.map(|i| Plane::Kept(chunks.clone(), i));
    let checkpoints: Vec<Checkpoint> = tables
        .into_iter()
        .zip(shares)
        .map(|((at, table), shares)| Checkpoint {
            at,
            tiles: table.into_iter().map(|(c, h)| (kept(c), kept(h))).collect(),
            shares,
        })
        .collect();
    let ordered = checkpoints.windows(2).all(|w| w[0].at < w[1].at)
        && checkpoints.first().is_none_or(|c| c.at > 0)
        && checkpoints.last().is_none_or(|c| c.at <= len);
    ordered.then_some(Decoded {
        len,
        hash,
        work,
        checkpoints,
        chunks,
    })
}
