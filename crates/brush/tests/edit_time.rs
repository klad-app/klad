use klad_brush::{BrushSet, CelReplay};
use klad_core::bundle::Bundle;
use klad_core::markedit::{self, MarkChange, MarkTransform};
use std::time::Instant;

#[test]
#[ignore]
fn edit_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE, KLAD_EDIT_LAYER and KLAD_EDIT_MARK (an address like c8:s120)");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let mark = std::env::var("KLAD_EDIT_MARK").unwrap();
    let (cel, id) = markedit::parse_address(&mark).unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let marks = bundle.read_marks(&layer, cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let start = Instant::now();
    let (mut replay, mut raster, _) = CelReplay::replay(w, h, marks.clone(), &brushes).unwrap();
    println!(
        "replay in order: {:.0} ms for {} marks, snapshots {} at {:.1} MB ({:.1} MB of it erasers)",
        start.elapsed().as_secs_f64() * 1000.0,
        marks.len(),
        replay.checkpoints().len(),
        replay.checkpoint_bytes() as f64 / (1 << 20) as f64,
        replay.share_bytes() as f64 / (1 << 20) as f64
    );
    let mut current = marks;
    let times: Vec<(f64, usize, bool)> = [6.0f32, -6.0, 6.0, -6.0, 6.0]
        .iter()
        .map(|dx| {
            let mut change = MarkChange::Transform {
                ids: vec![id],
                transform: MarkTransform {
                    x: *dx,
                    ..Default::default()
                },
            };
            markedit::apply(&mut current, &mut change, cel, bundle.doc.mark_ids(cel), |id| {
                brushes.def(id)
            })
            .unwrap();
            let start = Instant::now();
            let updated = replay.update(&mut raster, current.clone(), &brushes).unwrap();
            (start.elapsed().as_secs_f64() * 1000.0, updated.replayed, updated.full)
        })
        .collect();
    let mut ms: Vec<f64> = times.iter().map(|t| t.0).collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "move {mark} by 6 px: median {:.1} ms, {} marks replayed, full rebuild {}",
        ms[ms.len() / 2],
        times[0].1,
        times[0].2
    );
}

#[test]
#[ignore]
fn attach_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let owner = bundle.doc.layer(&layer).unwrap();
    let cel = owner.content_at(0).unwrap().id.clone();
    let marks = bundle.read_marks(&layer, &cel).unwrap();
    let probes: Vec<(usize, klad_core::stroke::Stroke)> = marks
        .iter()
        .enumerate()
        .filter_map(|(i, m)| m.as_stroke().map(|s| (i, s)))
        .filter(|(_, s)| brushes.def(&s.brush).and_then(klad_core::attach::modifier).is_some())
        .map(|(i, s)| (i, s.clone()))
        .collect();
    probes.iter().for_each(|(at, stroke)| {
        let start = Instant::now();
        let found = (0..5)
            .map(|_| klad_core::attach::targets(&marks, *at, stroke, |id| brushes.def(id)).len())
            .fold(0, |_, n| n);
        println!(
            "attach {} ({}, size {:.0}) over {} earlier marks: {:.2} ms, {found} targets",
            klad_core::markedit::address(&cel, stroke.id),
            stroke.brush,
            stroke.size,
            at,
            start.elapsed().as_secs_f64() * 1000.0 / 5.0
        );
    });
}

#[test]
#[ignore]
fn move_all_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let (mut replay, mut raster, _) = CelReplay::replay(w, h, marks.clone(), &brushes).unwrap();
    let mut moved = marks.clone();
    let mut change = MarkChange::Transform {
        ids: marks.iter().map(|m| m.id()).collect(),
        transform: MarkTransform {
            x: 40.0,
            y: 16.0,
            ..Default::default()
        },
    };
    markedit::apply(&mut moved, &mut change, &cel, bundle.doc.mark_ids(&cel), |id| {
        brushes.def(id)
    })
    .unwrap();
    let start = Instant::now();
    let (_, in_order, _) = CelReplay::replay(w, h, moved.clone(), &brushes).unwrap();
    let ordered = start.elapsed().as_secs_f64() * 1000.0;
    let start = Instant::now();
    let updated = replay.update(&mut raster, moved, &brushes).unwrap();
    let now = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(raster.hash(), in_order.hash(), "the same picture either way");
    println!(
        "every one of {} marks moved: {now:.0} ms (full {}), against {ordered:.0} ms replayed in order",
        marks.len(),
        updated.full
    );
}

#[test]
#[ignore]
fn replay_time_by_brush() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let mut raster = klad_brush::Raster::new(w, h);
    let mut buffer = klad_brush::StrokeBuffer::new(w, h);
    let mut by: std::collections::BTreeMap<String, (usize, f64, usize)> = std::collections::BTreeMap::new();
    let mut shape: std::collections::BTreeMap<String, Vec<(f32, f32)>> = std::collections::BTreeMap::new();
    marks.iter().for_each(|mark| {
        let name = match mark {
            klad_core::stroke::Mark::Stroke(s) => s.brush.clone(),
            klad_core::stroke::Mark::Fill(_) => "fill".to_string(),
        };
        if let klad_core::stroke::Mark::Stroke(s) = mark {
            let length = s
                .samples
                .windows(2)
                .map(|w| ((w[1].x - w[0].x) as f32).hypot((w[1].y - w[0].y) as f32) / 16.0)
                .sum::<f32>();
            shape.entry(name.clone()).or_default().push((s.size, length));
        }
        let start = Instant::now();
        let tiles = klad_brush::paint_mark(&mut raster, &mut buffer, &brushes, mark)
            .unwrap()
            .len();
        let took = start.elapsed().as_secs_f64() * 1000.0;
        buffer.reset();
        let entry = by.entry(name).or_default();
        *entry = (entry.0 + 1, entry.1 + took, entry.2 + tiles);
    });
    let median = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    by.iter().for_each(|(brush, (n, ms, tiles))| {
        let s = shape.get(brush).cloned().unwrap_or_default();
        println!(
            "{brush}: {n} marks, {ms:.0} ms, {:.1} ms each, {:.1} tiles each, size {:.0} px, path {:.0} px (medians)",
            ms / *n as f64,
            *tiles as f64 / *n as f64,
            median(s.iter().map(|x| x.0).collect()),
            median(s.iter().map(|x| x.1).collect()),
        );
    });
}

#[test]
#[ignore]
fn replay_hashes() {
    let brushes = BrushSet::presets();
    let mut synth = klad_core::synth::Synth::canvas(1024.0, 768.0);
    brushes.defs().for_each(|(id, _)| {
        synth.brushes = vec![id.to_string()];
        let marks = klad_core::stroke::marks(synth.strokes(40, 3));
        let raster = klad_brush::replay(1024, 768, &marks, &brushes).unwrap().raster;
        println!("brush {id}: {:016x}", raster.hash());
    });
    if let Ok(paths) = std::env::var("KLAD_HASH_BUNDLES") {
        paths.split(',').for_each(|path| {
            let bundle = Bundle::open(path).unwrap();
            let brushes = BrushSet::for_bundle(&bundle).unwrap();
            let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
            bundle.doc.all_layers().iter().for_each(|layer| {
                layer.cels().iter().for_each(|cel| {
                    let Ok(marks) = bundle.read_marks(&layer.id, &cel.id) else {
                        return;
                    };
                    if marks.is_empty() {
                        return;
                    }
                    let raster = klad_brush::replay(w, h, &marks, &brushes).unwrap().raster;
                    println!("{path} {} {}: {:016x}", layer.name, cel.id, raster.hash());
                });
            });
        });
    }
}

#[test]
#[ignore]
fn full_replay_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE");
        return;
    };
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    bundle.doc.all_layers().iter().for_each(|layer| {
        layer.cels().iter().for_each(|cel| {
            let Ok(marks) = bundle.read_marks(&layer.id, &cel.id) else {
                return;
            };
            if marks.len() < 50 {
                return;
            }
            let start = Instant::now();
            klad_brush::replay(w, h, &marks, &brushes).unwrap();
            println!(
                "{} {}: {} marks, {:.0} ms",
                layer.name,
                cel.id,
                marks.len(),
                start.elapsed().as_secs_f64() * 1000.0
            );
        });
    });
}

#[test]
#[ignore]
fn mark_times() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let mut raster = klad_brush::Raster::new(w, h);
    let mut buffer = klad_brush::StrokeBuffer::new(w, h);
    let mut total = 0.0;
    marks.iter().enumerate().for_each(|(i, mark)| {
        let (name, size, length, on) = match mark {
            klad_core::stroke::Mark::Stroke(s) => (
                s.brush.clone(),
                s.size,
                s.samples
                    .windows(2)
                    .map(|w| ((w[1].x - w[0].x) as f32).hypot((w[1].y - w[0].y) as f32) / 16.0)
                    .sum::<f32>(),
                s.on.len(),
            ),
            klad_core::stroke::Mark::Fill(_) => ("fill".to_string(), 0.0, 0.0, 0),
        };
        let start = Instant::now();
        let tiles = klad_brush::paint_mark(&mut raster, &mut buffer, &brushes, mark)
            .unwrap()
            .len();
        let took = start.elapsed().as_secs_f64() * 1000.0;
        total += took;
        buffer.reset();
        println!(
            "{i} {} {name} size {size:.0} path {length:.0} on {on} tiles {tiles} {took:.1} ms total {total:.0} ms",
            mark.id()
        );
    });
}

#[test]
#[ignore]
fn edit_kinds() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let n = marks.len();
    let moved = |at: usize| {
        let mut next = marks.clone();
        let mut change = MarkChange::Transform {
            ids: vec![marks[at].id()],
            transform: MarkTransform {
                x: 6.0,
                ..Default::default()
            },
        };
        markedit::apply(&mut next, &mut change, &cel, bundle.doc.mark_ids(&cel), |id| {
            brushes.def(id)
        })
        .unwrap();
        next
    };
    let edits: Vec<(String, Vec<klad_core::stroke::Mark>)> = vec![
        ("undo the last mark".into(), marks[..n - 1].to_vec()),
        (format!("move the last mark ({})", n - 1), moved(n - 1)),
        (format!("move mark {}", n / 2), moved(n / 2)),
        ("move the first mark".into(), moved(0)),
    ];
    let (fresh, raster, _) = CelReplay::replay(w, h, marks.clone(), &brushes).unwrap();
    println!(
        "{} marks, {} snapshots after a full redraw ({:?}), {} MB",
        n,
        fresh.checkpoints().len(),
        fresh.checkpoints().iter().rev().take(6).collect::<Vec<_>>(),
        fresh.checkpoint_bytes() >> 20
    );
    let cache = klad_brush::cache::CelCache::new(&bundle, &brushes, klad_brush::cache::Write::Always);
    let bytes = std::fs::read(bundle.strokes_path(&found.id, &cel)).unwrap();
    let start = Instant::now();
    cache.store(&cel, cache.key(&bytes), &raster, &fresh).unwrap();
    let kept = std::fs::metadata(bundle.cache_dir().join("tiles").join(format!("{cel}.snaps"))).map_or(0, |m| m.len());
    println!(
        "stored with the cache in {:.0} ms, snapshots file {} MB",
        start.elapsed().as_secs_f64() * 1000.0,
        kept >> 20
    );
    [
        ("after a full redraw", 0),
        ("opened from the cache", 1),
        ("reopened with kept snapshots", 2),
    ]
    .iter()
    .for_each(|(how, mode)| {
            edits.iter().for_each(|(label, next)| {
                let (mut replay, mut raster) = match mode {
                    1 => (
                        CelReplay::from_cache(w, h, fresh.keys().to_vec(), fresh.footprints().to_vec())
                            .with_marks(marks.clone())
                            .unwrap(),
                        raster.clone(),
                    ),
                    2 => {
                        let load = cache.load(&bundle, &brushes, &found.id, &cel, true).unwrap();
                        (load.replay, load.raster)
                    }
                    _ => (CelReplay::replay(w, h, marks.clone(), &brushes).unwrap().0, raster.clone()),
                };
                let start = Instant::now();
                let there = replay.update(&mut raster, next.clone(), &brushes).unwrap();
                let took = start.elapsed().as_secs_f64() * 1000.0;
                let start = Instant::now();
                let back = replay.update(&mut raster, marks.clone(), &brushes).unwrap();
                let undo = start.elapsed().as_secs_f64() * 1000.0;
                let start = Instant::now();
                let again = replay.update(&mut raster, next.clone(), &brushes).unwrap();
                let twice = start.elapsed().as_secs_f64() * 1000.0;
                println!(
                    "{how}: {label}: {took:.0} ms ({} replayed, full {}), back: {undo:.0} ms ({} replayed), again: {twice:.0} ms ({} replayed)",
                    there.replayed, there.full, back.replayed, again.replayed
                );
            })
        });
}

#[test]
#[ignore]
fn move_growth() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let brush_of = |m: &klad_core::stroke::Mark| match m {
        klad_core::stroke::Mark::Stroke(s) => s.brush.clone(),
        klad_core::stroke::Mark::Fill(_) => "fill".into(),
    };
    [0, marks.len() / 2, marks.len() - 1].iter().for_each(|&at| {
        let mut next = marks.clone();
        let mut change = MarkChange::Transform {
            ids: vec![marks[at].id()],
            transform: MarkTransform {
                x: 6.0,
                ..Default::default()
            },
        };
        markedit::apply(&mut next, &mut change, &cel, bundle.doc.mark_ids(&cel), |id| {
            brushes.def(id)
        })
        .unwrap();
        let old: std::collections::BTreeSet<u32> = marks.iter().map(|m| m.id()).collect();
        let added: Vec<String> = next.iter().filter(|m| !old.contains(&m.id())).map(brush_of).collect();
        let changed = next
            .iter()
            .filter(|m| old.contains(&m.id()))
            .filter(|m| marks.iter().find(|o| o.id() == m.id()).is_some_and(|o| o != *m))
            .count();
        println!(
            "move mark {at} ({}, id {}): {} -> {} marks, {} changed, added {:?}",
            brush_of(&marks[at]),
            marks[at].id(),
            marks.len(),
            next.len(),
            changed,
            added
                .iter()
                .fold(std::collections::BTreeMap::<&str, usize>::new(), |mut m, b| {
                    *m.entry(b.as_str()).or_default() += 1;
                    m
                })
        );
    });
}

#[test]
#[ignore]
fn cost_fit() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let marks = bundle.read_marks(&found.id, &cel).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let mut raster = klad_brush::Raster::new(w, h);
    let mut buffer = klad_brush::StrokeBuffer::new(w, h);
    let mut by: std::collections::BTreeMap<String, (f64, f64, usize)> = std::collections::BTreeMap::new();
    marks.iter().for_each(|mark| {
        let (kind, work) = match mark {
            klad_core::stroke::Mark::Stroke(s) => {
                let def = brushes.def(&s.brush).unwrap();
                let kind = match def.paint {
                    Some(klad_core::brushes::PaintDef::Smudge { .. }) => "smudge",
                    Some(klad_core::brushes::PaintDef::Blend { .. }) => "blend",
                    Some(klad_core::brushes::PaintDef::Wet { .. }) => "wet",
                    None if def.body > 0.0 => "body",
                    None => "plain",
                };
                let length = klad_brush::engine::arc_length(&s.samples);
                let dabs = length / (s.size * def.spacing).max(0.5) + 1.0;
                (kind.to_string(), dabs as f64 * ((s.size + 2.0) as f64).powi(2))
            }
            klad_core::stroke::Mark::Fill(_) => ("fill".to_string(), 0.0),
        };
        let start = Instant::now();
        klad_brush::paint_mark(&mut raster, &mut buffer, &brushes, mark).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        buffer.reset();
        let e = by.entry(kind).or_default();
        *e = (e.0 + work, e.1 + ms, e.2 + 1);
    });
    by.iter().for_each(|(kind, (work, ms, n))| {
        println!(
            "{kind}: {n} marks, {:.1} Mpx of dab boxes, {ms:.0} ms, {:.2} ms per Mpx",
            work / 1e6,
            ms / (work / 1e6).max(1e-9)
        );
    });
}

#[test]
#[ignore]
fn reopen_first() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let cel = found.cels()[0].id.clone();
    let cache = klad_brush::cache::CelCache::new(&bundle, &brushes, klad_brush::cache::Write::Never);
    let start = Instant::now();
    let mut load = cache.load(&bundle, &brushes, &found.id, &cel, true).unwrap();
    let opened = start.elapsed().as_secs_f64() * 1000.0;
    let marks = load.replay.marks().to_vec();
    let start = Instant::now();
    let done = load
        .replay
        .update(&mut load.raster, marks[..marks.len() - 1].to_vec(), &brushes)
        .unwrap();
    println!(
        "opened as {:?} in {opened:.0} ms; first undo after reopening: {:.0} ms ({} replayed), snapshots {:?}",
        load.how,
        start.elapsed().as_secs_f64() * 1000.0,
        done.replayed,
        load.replay.checkpoints().iter().rev().take(4).collect::<Vec<_>>()
    );
}

#[test]
#[ignore]
fn cli_edit_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE (a copy: it is written), KLAD_EDIT_LAYER and KLAD_EDIT_MARK");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let mark = std::env::var("KLAD_EDIT_MARK").unwrap();
    let (cel, id) = markedit::parse_address(&mark).unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap().id.clone();
    let cache = klad_brush::cache::CelCache::new(&bundle, &brushes, klad_brush::cache::Write::Always);
    let start = Instant::now();
    let first = cache.load(&bundle, &brushes, &found, cel, true).unwrap();
    println!(
        "first load {:?} in {:.0} ms",
        first.how,
        start.elapsed().as_secs_f64() * 1000.0
    );
    let mut current = bundle.read_marks(&found, cel).unwrap();
    let times: Vec<(f64, String)> = [6.0f32, -6.0, 6.0, -6.0, 6.0]
        .iter()
        .map(|dx| {
            let mut change = MarkChange::Transform {
                ids: vec![id],
                transform: MarkTransform {
                    x: *dx,
                    ..Default::default()
                },
            };
            markedit::apply(&mut current, &mut change, cel, bundle.doc.mark_ids(cel), |id| {
                brushes.def(id)
            })
            .unwrap();
            bundle.write_marks(&found, cel, &current).unwrap();
            let start = Instant::now();
            let load = cache.load(&bundle, &brushes, &found, cel, true).unwrap();
            (start.elapsed().as_secs_f64() * 1000.0, format!("{:?}", load.how))
        })
        .collect();
    let mut ms: Vec<f64> = times.iter().map(|t| t.0).collect();
    ms.sort_by(f64::total_cmp);
    println!(
        "as the CLI, move {mark} by 6 px and keep the cache: median {:.1} ms, {}",
        ms[ms.len() / 2],
        times[1].1
    );
}

#[test]
#[ignore]
fn snapshot_io_time() {
    let Ok(path) = std::env::var("KLAD_EDIT_BUNDLE") else {
        eprintln!("set KLAD_EDIT_BUNDLE and KLAD_EDIT_LAYER");
        return;
    };
    let layer = std::env::var("KLAD_EDIT_LAYER").unwrap();
    let bundle = Bundle::open(&path).unwrap();
    let brushes = BrushSet::for_bundle(&bundle).unwrap();
    let found = bundle.doc.find_layer(&layer).unwrap();
    let marks = bundle.read_marks(&found.id, &found.cels()[0].id).unwrap();
    let (w, h) = (bundle.doc.canvas.width, bundle.doc.canvas.height);
    let (replay, _, _) = CelReplay::replay(w, h, marks, &brushes).unwrap();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let packed = replay.encode_snapshots().unwrap();
    let encoded = ms(t);
    let kept = packed.clone();
    let t = Instant::now();
    let mut reopened = CelReplay::from_cache(w, h, replay.keys().to_vec(), replay.footprints().to_vec())
        .with_marks(replay.marks().to_vec())
        .unwrap()
        .with_stored(move || Some(kept.clone()));
    let mut raster = klad_brush::Raster::new(w, h);
    let _ = reopened.update(&mut raster, replay.marks().to_vec(), &brushes);
    let pulled = ms(t);
    let t = Instant::now();
    let again = reopened.encode_snapshots().unwrap();
    let copied = ms(t);
    println!(
        "snapshots {} MB in memory, {} MB in the file; packing them all {encoded:.0} ms, reading back {pulled:.0} ms, writing back unchanged {copied:.0} ms ({})",
        replay.checkpoint_bytes() >> 20,
        packed.len() >> 20,
        match again == packed {
            true => "the same bytes",
            false => "other bytes",
        }
    );
}
