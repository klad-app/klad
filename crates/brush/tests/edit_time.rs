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
        "replay in order: {:.0} ms for {} marks",
        start.elapsed().as_secs_f64() * 1000.0,
        marks.len()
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
            markedit::apply(&mut current, &mut change, cel, bundle.doc.mark_ids(cel)).unwrap();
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
    markedit::apply(&mut moved, &mut change, &cel, bundle.doc.mark_ids(&cel)).unwrap();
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
        markedit::apply(&mut next, &mut change, &cel, bundle.doc.mark_ids(&cel)).unwrap();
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
    [("after a full redraw", false), ("opened from the cache", true)]
        .iter()
        .for_each(|(how, cached)| {
            edits.iter().for_each(|(label, next)| {
                let mut replay = match cached {
                    true => CelReplay::from_cache(w, h, fresh.keys().to_vec(), fresh.footprints().to_vec())
                        .with_marks(marks.clone())
                        .unwrap(),
                    false => CelReplay::replay(w, h, marks.clone(), &brushes).unwrap().0,
                };
                let mut raster = raster.clone();
                let start = Instant::now();
                let there = replay.update(&mut raster, next.clone(), &brushes).unwrap();
                let took = start.elapsed().as_secs_f64() * 1000.0;
                let start = Instant::now();
                let back = replay.update(&mut raster, marks.clone(), &brushes).unwrap();
                let undo = start.elapsed().as_secs_f64() * 1000.0;
                println!(
                    "{how}: {label}: {took:.0} ms ({} replayed, full {}), back: {undo:.0} ms ({} replayed, full {})",
                    there.replayed, there.full, back.replayed, back.full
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
        markedit::apply(&mut next, &mut change, &cel, bundle.doc.mark_ids(&cel)).unwrap();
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
