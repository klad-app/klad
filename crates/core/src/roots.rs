use anyhow::{Result, bail};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub const ROOTS: &str = "KLAD_ROOTS";

pub fn given() -> Option<Vec<PathBuf>> {
    std::env::var_os(ROOTS).map(|list| parse(&list))
}

pub fn parse(list: &OsStr) -> Vec<PathBuf> {
    std::env::split_paths(list)
        .filter(|r| !r.as_os_str().is_empty())
        .filter_map(|r| r.canonicalize().ok())
        .collect()
}

pub fn check(path: &Path) -> Result<()> {
    match given() {
        Some(roots) => check_in(&roots, path),
        None => Ok(()),
    }
}

pub fn check_in(roots: &[PathBuf], path: &Path) -> Result<()> {
    if path.as_os_str() == "-" || inside(roots, path) {
        return Ok(());
    }
    bail!(
        "{} is outside the folders the agent app may use ({}). The person can add its folder in klad: File > Connect an agent app.",
        path.display(),
        listed(roots)
    )
}

pub fn inside(roots: &[PathBuf], path: &Path) -> bool {
    settled(path).is_some_and(|p| roots.iter().any(|r| p.starts_with(r)))
}

pub fn refuse(what: &str) -> Result<()> {
    match given() {
        Some(_) => bail!("{what} is not open to an agent app: the person can do it in klad's editor"),
        None => Ok(()),
    }
}

fn listed(roots: &[PathBuf]) -> String {
    match roots.is_empty() {
        true => "none".into(),
        false => roots
            .iter()
            .map(|r| r.display().to_string())
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn settled(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut rest: Vec<&OsStr> = Vec::new();
    let mut known = absolute.as_path();
    while known.symlink_metadata().is_err() {
        rest.push(known.file_name()?);
        known = known.parent()?;
    }
    let base = known.canonicalize().ok()?;
    Some(rest.iter().rev().fold(base, |p, part| p.join(part)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("klad-roots-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root/art")).unwrap();
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        dir
    }

    #[test]
    fn paths_in_a_root_pass_and_paths_out_of_every_root_are_refused() {
        let dir = scratch("paths");
        let roots = parse(dir.join("root").as_os_str());
        let ok = |p: PathBuf| check_in(&roots, &p).is_ok();
        assert!(ok(dir.join("root/art")));
        assert!(ok(dir.join("root/art/cat.klad")), "a file that is not there yet");
        assert!(ok(dir.join("root/new/folder/x.png")), "folders not made yet");
        assert!(
            ok(dir.join("root/art/../x.png")),
            "an existing folder's parent inside the root"
        );
        assert!(ok(PathBuf::from("-")), "stdin and stdout");
        assert!(!ok(dir.join("outside/x.png")));
        assert!(!ok(dir.join("root/../outside/x.png")));
        assert!(
            !ok(dir.join("root/new/../../outside/x.png")),
            "up out of a folder not made yet"
        );
        assert!(
            !ok(dir.join("root2/x.png")),
            "a sibling whose name starts like the root"
        );
        let refused = check_in(&roots, &dir.join("outside/x.png")).unwrap_err().to_string();
        assert!(
            refused.contains("outside the folders") && refused.contains("Connect an agent app"),
            "{refused}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn links_inside_a_root_that_lead_out_of_it_are_refused() {
        let dir = scratch("links");
        let roots = parse(dir.join("root").as_os_str());
        std::os::unix::fs::symlink(dir.join("outside"), dir.join("root/door")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside/gone.png"), dir.join("root/dangling.png")).unwrap();
        assert!(!inside(&roots, &dir.join("root/door/x.png")));
        assert!(
            !inside(&roots, &dir.join("root/dangling.png")),
            "a link to a file not made yet"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_usable_root_refuses_everything() {
        let dir = scratch("none");
        let gone = parse(dir.join("not-there").as_os_str());
        assert!(gone.is_empty());
        assert!(!inside(&gone, &dir.join("root/x.png")));
        assert!(!inside(&parse(OsStr::new("")), &dir.join("root/x.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
