use std::path::PathBuf;

pub use klad_trial::places::{config, home};

pub fn drawings() -> PathBuf {
    home().map_or_else(|| PathBuf::from("Drawings"), |h| h.join("Drawings"))
}

pub fn tilde(path: &std::path::Path) -> String {
    match home().and_then(|h| path.strip_prefix(&h).ok().map(|rest| rest.to_path_buf())) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

pub fn open_outside(target: &str) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let (program, before): (&str, &[&str]) = match () {
        () if cfg!(target_os = "macos") => ("open", &[]),
        () if cfg!(target_os = "windows") => ("rundll32", &["url.dll,FileProtocolHandler"]),
        () => ("xdg-open", &[]),
    };
    let mut child = klad_core::process::command(program)
        .args(before)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_follow_the_platform() {
        let config = config().unwrap();
        let home = home().unwrap();
        match cfg!(target_os = "macos") {
            true => assert_eq!(config, home.join("Library/Application Support")),
            false if cfg!(target_os = "windows") => {
                assert!(config.ends_with("Roaming") || std::env::var_os("APPDATA").is_some())
            }
            false => assert!(config.ends_with(".config") || std::env::var_os("XDG_CONFIG_HOME").is_some()),
        }
        assert_eq!(drawings(), home.join("Drawings"));
    }
}
