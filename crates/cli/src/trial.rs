use crate::Command;
use anyhow::Result;
use klad_trial::{By, DAYS, Edit, Trial};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

struct Running {
    trial: Arc<Trial>,
    edit: Edit,
}

static RUNNING: OnceLock<Running> = OnceLock::new();

pub fn begin(command: &Command) -> Result<()> {
    let Does::Change(drawing) = does(command) else {
        return Ok(());
    };
    if let Some(trial) = Trial::here() {
        let edit = trial.begin(drawing.map(PathBuf::as_path))?;
        let _ = RUNNING.set(Running { trial, edit });
    }
    Ok(())
}

pub fn landed() {
    if let Some(running) = RUNNING.get() {
        running.trial.finish(&running.edit, By::here());
    }
}

pub fn exported(format: &'static str) {
    if let Some(trial) = Trial::here() {
        trial.exported(format);
    }
}

pub fn show(json: bool) {
    let edition = klad_trial::edition();
    let Some(status) = Trial::here().map(|t| t.status()) else {
        match json {
            true => println!("{}", serde_json::json!({ "edition": edition })),
            false => println!("this is the full klad: it has no trial"),
        }
        return;
    };
    if json {
        let value = serde_json::json!({
            "edition": edition,
            "days": DAYS,
            "used": status.used,
            "left": status.left(),
            "ended": status.ended,
            "url": klad_trial::page(status.used),
        });
        println!("{value}");
        return;
    }
    println!("{}", status.words());
    println!("days used: {} of {DAYS}, {} left", status.used, status.left());
    match status.ended {
        true => println!("viewing and exporting still work; to keep drawing, get klad"),
        false => println!("a day counts only when something is drawn or changed on it"),
    }
    println!("{}", klad_trial::page(status.used));
}

#[derive(Debug, PartialEq)]
enum Does<'a> {
    Read,
    Change(Option<&'a PathBuf>),
}

fn when(changes: bool, bundle: &PathBuf) -> Does<'_> {
    match changes {
        true => Does::Change(Some(bundle)),
        false => Does::Read,
    }
}

fn does(command: &Command) -> Does<'_> {
    match command {
        Command::Import { into, .. } => Does::Change(into.as_ref()),
        Command::Pixelize { bundle, .. }
        | Command::New { bundle, .. }
        | Command::Frame { bundle, .. }
        | Command::Part { bundle, .. }
        | Command::Duplicate { bundle, .. }
        | Command::Cel { bundle, .. }
        | Command::Copy { bundle, .. }
        | Command::Retime { bundle, .. }
        | Command::Inbetween { bundle, .. }
        | Command::Add { bundle, .. }
        | Command::Set { bundle, .. }
        | Command::Recolour { bundle, .. }
        | Command::Detach { bundle, .. }
        | Command::Merge { bundle, .. }
        | Command::Ungroup { bundle, .. }
        | Command::Style { bundle, .. }
        | Command::Combine { bundle, .. }
        | Command::Order { bundle, .. }
        | Command::Align { bundle, .. }
        | Command::Rm { bundle, .. }
        | Command::Transform { bundle, .. }
        | Command::Mv { bundle, .. }
        | Command::Apply { bundle, .. }
        | Command::Stroke { bundle, .. }
        | Command::Fill { bundle, .. }
        | Command::Pixel { bundle, .. }
        | Command::Ink { bundle, .. }
        | Command::Light { bundle, .. }
        | Command::Hatch { bundle, .. }
        | Command::Paint { bundle, .. }
        | Command::Scatter { bundle, .. }
        | Command::Foliage { bundle, .. }
        | Command::Bone { bundle, .. }
        | Command::Ik { bundle, .. }
        | Command::Attach { bundle, .. }
        | Command::Solo { bundle, .. }
        | Command::Pose { bundle, .. }
        | Command::Key { bundle, .. }
        | Command::Paintover { bundle, .. }
        | Command::Grass { bundle, .. }
        | Command::Refill { bundle, .. }
        | Command::Reshape { bundle, .. }
        | Command::Undo { bundle, .. }
        | Command::Redo { bundle, .. }
        | Command::Demo { bundle, .. }
        | Command::Stress { bundle, .. }
        | Command::Scribble { bundle, .. } => Does::Change(Some(bundle)),
        Command::Canvas {
            bundle,
            wrap,
            tile,
            size,
            crop,
            trim,
            resize,
            turn,
            flip,
            paper,
            ..
        } => when(
            [wrap, tile, size, crop, turn, flip, paper].iter().any(|v| v.is_some()) || *trim || resize.is_some(),
            bundle,
        ),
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
            ..
        } => when(
            [every, offset, iso, colour, show, snap].iter().any(|v| v.is_some())
                || sub.is_some()
                || opacity.is_some()
                || *off,
            bundle,
        ),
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
            ..
        } => when(
            [x, y, rm_x, rm_y].iter().any(|v| !v.is_empty())
                || [perspective, ruler, ellipse].iter().any(|v| !v.is_empty())
                || [hidden, locked, follow].iter().any(|v| v.is_some())
                || !rm_guide.is_empty()
                || *clear
                || *clear_drawing_guides,
            bundle,
        ),
        Command::Font { bundle, font } => when(font.is_some(), bundle),
        Command::Atmosphere { bundle, props, off, .. } => when(!props.is_empty() || *off, bundle),
        Command::Maps {
            bundle, props, on, off, ..
        } => when(!props.is_empty() || *on || *off, bundle),
        Command::Surface {
            bundle,
            args,
            directions,
            off,
            ..
        } => when(
            args.iter().any(|a| a.contains('=')) || directions.is_some() || *off,
            bundle,
        ),
        Command::Lights {
            bundle,
            add,
            change,
            rm,
            clear,
            ..
        } => when(add.is_some() || change.is_some() || rm.is_some() || *clear, bundle),
        Command::Timeline {
            bundle,
            fps,
            frames,
            origin,
            ..
        } => when(fps.is_some() || frames.is_some() || origin.is_some(), bundle),
        Command::Clip {
            bundle, add, set, rm, ..
        } => when([add, set, rm].iter().any(|v| v.is_some()), bundle),
        Command::Lasso {
            bundle,
            offset,
            rotate,
            scale,
            sx,
            sy,
            flip,
            rm,
            ..
        } => when(
            *rm || offset.is_some() || flip.is_some() || [rotate, scale, sx, sy].iter().any(|v| v.is_some()),
            bundle,
        ),
        Command::Path {
            bundle,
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
            ..
        } => when(
            [move_to, nudge, handle].iter().any(|v| v.is_some())
                || [insert, rm, corner, smooth].iter().any(|v| v.is_some())
                || add.is_some()
                || simplify.is_some()
                || *convert,
            bundle,
        ),
        Command::Weights { bundle, at, .. } => when(at.is_none(), bundle),
        Command::Palette {
            bundle,
            add,
            rm,
            recolour,
            variant,
            new_variant,
            rm_variant,
            rename_variant,
            load,
            ramp,
            ..
        } => when(
            [
                add,
                rm,
                recolour,
                variant,
                new_variant,
                rm_variant,
                rename_variant,
                load,
                ramp,
            ]
            .iter()
            .any(|v| v.is_some()),
            bundle,
        ),
        Command::Brushes {
            bundle: Some(bundle),
            set,
            picture,
            ..
        } => when(set.is_some() || picture.is_some(), bundle),
        Command::Effect {
            bundle,
            rest,
            rm,
            clear,
            ..
        } => when(!rest.is_empty() || rm.is_some() || *clear, bundle),
        Command::Brushes { bundle: None, .. }
        | Command::Frames { .. }
        | Command::Arcs { .. }
        | Command::Fonts { .. }
        | Command::Ls { .. }
        | Command::Show { .. }
        | Command::Render { .. }
        | Command::Prepare { .. }
        | Command::Bones { .. }
        | Command::Keys { .. }
        | Command::Compare { .. }
        | Command::Gaps { .. }
        | Command::Pixels { .. }
        | Command::Check { .. }
        | Command::Palettes { .. }
        | Command::Export { .. }
        | Command::SaveAs { .. }
        | Command::Rename { .. }
        | Command::Log { .. }
        | Command::Selection { .. }
        | Command::Notes { .. }
        | Command::Diff { .. }
        | Command::Info { .. }
        | Command::Repair { .. }
        | Command::Strokes { .. }
        | Command::Preview { .. }
        | Command::Hash { .. }
        | Command::Watch { .. }
        | Command::Licences
        | Command::Install { .. }
        | Command::Skill { .. }
        | Command::Samples { .. }
        | Command::Reference
        | Command::Bench { .. }
        | Command::Mcp { .. }
        | Command::Trial { .. } => Does::Read,
        #[cfg(feature = "editor")]
        Command::Report { .. } | Command::Updates | Command::Open { .. } => Does::Read,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::Parser;

    fn changes(line: &str) -> bool {
        let words: Vec<String> = std::iter::once("klad".to_string())
            .chain(line.split_whitespace().map(str::to_string))
            .collect();
        let read = move || {
            let cli = Cli::try_parse_from(&words).unwrap_or_else(|e| panic!("{words:?}: {e}"));
            does(&cli.command) != Does::Read
        };
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(read)
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn looking_and_exporting_never_count() {
        [
            "ls a.klad",
            "show a.klad n1",
            "render a.klad",
            "export a.klad -o a.png",
            "log a.klad",
            "notes a.klad",
            "notes a.klad --done 1",
            "strokes a.klad l1",
            "canvas a.klad",
            "grid a.klad",
            "guides a.klad",
            "timeline a.klad",
            "clip a.klad",
            "palette a.klad",
            "effect a.klad l1",
            "maps a.klad",
            "surface a.klad",
            "surface a.klad l1",
            "lights a.klad",
            "atmosphere a.klad",
            "font a.klad",
            "path a.klad n1",
            "lasso a.klad l1 --polygon 0,0",
            "weights a.klad l1 --bone arm --at 3,4",
            "brushes",
            "brushes a.klad",
            "save-as a.klad b.klad",
            "rename a.klad b.klad",
            "repair a.klad",
            "samples --copy lantern",
            "trial",
            "trial --json",
        ]
        .iter()
        .for_each(|line| assert!(!changes(line), "{line} only reads"));
    }

    #[test]
    fn what_makes_or_changes_a_drawing_counts() {
        [
            "new a.klad",
            "import a.png",
            "apply a.klad",
            "stroke a.klad l1 --path M0",
            "undo a.klad",
            "redo a.klad",
            "canvas a.klad --trim",
            "canvas a.klad --paper none",
            "grid a.klad --show on",
            "guides a.klad --x 4",
            "timeline a.klad --fps 12",
            "clip a.klad --rm walk",
            "palette a.klad --add #ff0000",
            "effect a.klad l1 --clear",
            "maps a.klad --on",
            "surface a.klad l1 bevel=4",
            "lights a.klad --clear",
            "atmosphere a.klad density=0.4",
            "font a.klad Inter",
            "path a.klad n1 --rm 3",
            "lasso a.klad l1 --polygon 0,0 --rm",
            "weights a.klad l1 --auto",
            "brushes a.klad --set mine mine.json",
        ]
        .iter()
        .for_each(|line| assert!(changes(line), "{line} changes a drawing"));
    }
}
