//! The file of a release that tells the installed applications that a new version exists.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const MAC: &str = "clippy.app.tar.gz";
const APPIMAGE: &str = "clippy_1.2.3_amd64.AppImage";
const DEB: &str = "clippy_1.2.3_amd64.deb";

/// Runs the script of the release on the signatures of these files.
fn announce(dir: &Path, files: &[&str]) -> Output {
    for file in files {
        fs::write(dir.join(format!("{file}.sig")), format!("signed {file}")).unwrap();
    }
    Command::new("bash")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../.github/scripts/annoncer-version.sh"
        ))
        .args(["v1.2.3", "someone/clippy"])
        .arg(dir)
        .output()
        .unwrap()
}

fn announcement(dir: &Path) -> Value {
    serde_json::from_slice(&fs::read(dir.join("latest.json")).unwrap()).unwrap()
}

#[test]
fn each_system_receives_its_own_file_and_signature() {
    let dir = tempfile::tempdir().unwrap();
    let output = announce(dir.path(), &[MAC, APPIMAGE, DEB]);
    assert!(output.status.success(), "{output:?}");

    let announcement = announcement(dir.path());
    assert_eq!(announcement["version"], "1.2.3");
    for (platform, file) in [
        ("darwin-aarch64", MAC),
        ("linux-x86_64-appimage", APPIMAGE),
        ("linux-x86_64-deb", DEB),
    ] {
        let entry = &announcement["platforms"][platform];
        assert_eq!(
            entry["url"],
            format!("https://github.com/someone/clippy/releases/download/v1.2.3/{file}")
        );
        assert_eq!(entry["signature"], format!("signed {file}"));
    }
}

/// A single incomplete platform makes the updater refuse the whole file.
#[test]
fn nothing_is_announced_when_a_signature_is_missing_or_empty() {
    for missing in [MAC, APPIMAGE, DEB] {
        let dir = tempfile::tempdir().unwrap();
        let files: Vec<&str> = [MAC, APPIMAGE, DEB]
            .into_iter()
            .filter(|file| *file != missing)
            .collect();
        assert!(!announce(dir.path(), &files).status.success(), "{missing}");
        assert!(!dir.path().join("latest.json").exists(), "{missing}");

        fs::write(dir.path().join(format!("{missing}.sig")), "").unwrap();
        assert!(!announce(dir.path(), &files).status.success(), "{missing}");
        assert!(!dir.path().join("latest.json").exists(), "{missing}");
    }
}

/// Two files for one system would announce one of them at random.
#[test]
fn nothing_is_announced_when_two_versions_are_mixed() {
    let dir = tempfile::tempdir().unwrap();
    let old = "clippy_1.2.2_amd64.deb";
    assert!(
        !announce(dir.path(), &[MAC, APPIMAGE, DEB, old])
            .status
            .success()
    );
    assert!(!dir.path().join("latest.json").exists());
}
