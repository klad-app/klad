use crate::updates::Release;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const SAME_PUBLISHER: &str = "$new = Get-AuthenticodeSignature -LiteralPath $env:KLAD_UPDATE; $mine = Get-AuthenticodeSignature -LiteralPath $env:KLAD_SELF; if ($new.Status -eq 'Valid' -and $mine.Status -eq 'Valid' -and $new.SignerCertificate.Subject -eq $mine.SignerCertificate.Subject) { exit 0 }; Write-Output \"$($new.Status), $($mine.Status)\"; exit 1";

pub const SETUP_ARGS: [&str; 6] = [
    "/SILENT",
    "/SUPPRESSMSGBOXES",
    "/NORESTART",
    "/CLOSEAPPLICATIONS",
    "/FORCECLOSEAPPLICATIONS",
    "/relaunch=1",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Fetching(String),
    Ready(String, PathBuf),
    Failed(String),
}

#[derive(Clone, Copy)]
pub struct Tools {
    pub download: fn(&str, &Path) -> Result<(), String>,
    pub trusted: fn(&Path) -> Result<(), String>,
    pub run: fn(&Path) -> Result<(), String>,
}

#[derive(Clone, Default)]
pub struct Install(Arc<Mutex<Stage>>);

pub fn shared() -> &'static Install {
    static SHARED: OnceLock<Install> = OnceLock::new();
    SHARED.get_or_init(Install::default)
}

pub fn offered(release: &Release) -> Option<&'static Install> {
    (cfg!(windows) && release.installer.is_some()).then(shared)
}

pub fn file_name(version: &str) -> String {
    let safe: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    format!("klad-{safe}-setup.exe")
}

fn download(from: &str, to: &Path) -> Result<(), String> {
    if !from.starts_with("http") {
        return std::fs::copy(from, to)
            .map(|_| ())
            .map_err(|e| format!("reading {from}: {e}"));
    }
    let out = std::process::Command::new("curl")
        .args(["-sSL", "--fail", "--max-time", "1800", "-o"])
        .arg(to)
        .arg(from)
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    match out.status.success() {
        true => Ok(()),
        false => Err("the download did not finish (no network?)".to_string()),
    }
}

fn trusted(file: &Path) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("klad installs its own updates on Windows only".to_string());
    }
    let me = std::env::current_exe().map_err(|e| format!("klad could not find itself: {e}"))?;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", SAME_PUBLISHER])
        .env("KLAD_UPDATE", file)
        .env("KLAD_SELF", me)
        .output()
        .map_err(|e| format!("the signature could not be checked: {e}"))?;
    match out.status.success() {
        true => Ok(()),
        false => Err(format!(
            "the download is not signed by the publisher of this klad ({}), so klad did not run it",
            String::from_utf8_lossy(&out.stdout).trim()
        )),
    }
}

fn run(setup: &Path) -> Result<(), String> {
    std::process::Command::new(setup)
        .args(SETUP_ARGS)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("the installer did not start: {e}"))
}

impl Tools {
    pub fn real() -> Self {
        Self { download, trusted, run }
    }
}

impl Install {
    #[cfg(test)]
    pub fn at(stage: Stage) -> Self {
        Self(Arc::new(Mutex::new(stage)))
    }

    pub fn stage(&self) -> Stage {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, stage: Stage) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = stage;
    }

    pub fn fetch(&self, release: &Release, folder: &Path, tools: Tools) -> Stage {
        let Some(from) = release.installer.as_deref() else {
            return Stage::Failed("this version has no installer to download".to_string());
        };
        let to = folder.join(file_name(&release.version));
        let got = std::fs::create_dir_all(folder)
            .map_err(|e| format!("{}: {e}", folder.display()))
            .and_then(|_| (tools.download)(from, &to))
            .and_then(|_| (tools.trusted)(&to));
        match got {
            Ok(()) => Stage::Ready(release.version.clone(), to),
            Err(why) => {
                let _ = std::fs::remove_file(&to);
                Stage::Failed(why)
            }
        }
    }

    pub fn start(&self, release: &Release, tools: Tools, wake: impl Fn() + Send + 'static) {
        if matches!(self.stage(), Stage::Fetching(_)) {
            return;
        }
        self.set(Stage::Fetching(release.version.clone()));
        let (install, release) = (self.clone(), release.clone());
        let folder = std::env::temp_dir().join("klad-update");
        let spawned = std::thread::Builder::new()
            .name("klad update download".into())
            .spawn(move || {
                install.set(install.fetch(&release, &folder, tools));
                wake();
            });
        if let Err(e) = spawned {
            self.set(Stage::Failed(format!("the download could not start: {e}")));
        }
    }

    pub fn run(&self, tools: Tools) -> bool {
        let Stage::Ready(_, setup) = self.stage() else {
            return false;
        };
        match (tools.run)(&setup) {
            Ok(()) => true,
            Err(why) => {
                self.set(Stage::Failed(why));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(installer: Option<&str>) -> Release {
        Release {
            version: "9.0.0".into(),
            url: "https://klad.studio/docs/changelog".into(),
            notes: "- Paint over".into(),
            installer: installer.map(str::to_string),
        }
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("klad-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn yes(_: &Path) -> Result<(), String> {
        Ok(())
    }

    fn no(_: &Path) -> Result<(), String> {
        Err("not signed by the publisher of this klad".to_string())
    }

    fn tools(trusted: fn(&Path) -> Result<(), String>) -> Tools {
        Tools {
            download,
            trusted,
            run: yes,
        }
    }

    #[test]
    fn an_update_is_downloaded_checked_and_kept_only_when_its_publisher_is_this_klads() {
        let dir = folder("fetch");
        let source = dir.join("served.exe");
        std::fs::write(&source, b"setup").unwrap();
        let offered = release(Some(&source.display().to_string()));
        let install = Install::default();
        let kept = dir.join("kept");
        let ready = install.fetch(&offered, &kept, tools(yes));
        let file = kept.join("klad-9.0.0-setup.exe");
        assert_eq!(ready, Stage::Ready("9.0.0".into(), file.clone()));
        assert_eq!(std::fs::read(&file).unwrap(), b"setup");
        let refused = install.fetch(&offered, &kept, tools(no));
        assert_eq!(
            refused,
            Stage::Failed("not signed by the publisher of this klad".into())
        );
        assert!(!file.exists(), "a download klad does not trust is deleted");
        let missing = release(Some(&dir.join("gone.exe").display().to_string()));
        assert!(matches!(install.fetch(&missing, &kept, tools(yes)), Stage::Failed(_)));
        assert!(matches!(
            install.fetch(&release(None), &kept, tools(yes)),
            Stage::Failed(_)
        ));
        if !cfg!(windows) {
            assert!(trusted(&source).is_err(), "only Windows checks a publisher");
            assert!(super::offered(&offered).is_none());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_installer_runs_only_once_a_checked_download_is_ready() {
        let install = Install::default();
        let tools = tools(yes);
        assert!(!install.run(tools), "nothing is downloaded yet");
        install.set(Stage::Ready("9.0.0".into(), PathBuf::from("klad-9.0.0-setup.exe")));
        assert!(install.run(tools), "klad may close: the installer is running");
        let broken = Tools { run: no, ..tools };
        assert!(!install.run(broken));
        assert!(
            matches!(install.stage(), Stage::Failed(_)),
            "klad stays open and says why"
        );
        assert!(SETUP_ARGS.contains(&"/relaunch=1") && SETUP_ARGS.contains(&"/NORESTART"));
    }

    #[test]
    fn a_version_from_the_feed_names_a_plain_file() {
        assert_eq!(file_name("1.0.4"), "klad-1.0.4-setup.exe");
        assert_eq!(file_name("../../1.0.4\\x y"), "klad-....1.0.4xy-setup.exe");
    }
}
