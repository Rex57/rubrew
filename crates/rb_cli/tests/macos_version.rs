//! Which build a Mac gets, for each version of macOS.
#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

mod support;

use std::os::unix::fs::PermissionsExt;

use support::{Computer, Run, package};

/// Installs a package that has only `builds` on a Mac with this `macos`, and
/// gives the build that RuBrew downloaded.
async fn install_on(macos: &str, builds: &[&str]) -> (Run, Option<String>) {
    let computer = Computer::new(&[package("hello", "1.0").builds(builds)]).await;
    let stand_in = computer.home.join("sw_vers");
    std::fs::write(&stand_in, format!("#!/bin/sh\necho {macos}\n")).unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!("{}:/usr/bin:/bin", computer.home.display());
    let run: Run = computer
        .command(&["install", "hello"])
        .env("PATH", path)
        .output()
        .unwrap()
        .into();
    assert_eq!(computer.program("hello").is_some(), run.code == Some(0));

    let requests = computer.requests().await;
    let build = requests.iter().find_map(|r| r.url.query());
    (run, build.map(Into::into))
}

#[tokio::test]
async fn each_macos_gets_its_own_build_or_the_newest_older_one() {
    let all = ["arm64_golden_gate", "arm64_tahoe", "arm64_sequoia"];
    for (macos, builds, expected) in [
        ("27.0", &all[..], "arm64_golden_gate"),
        ("26.3.1", &all, "arm64_tahoe"),
        ("15.7", &all, "arm64_sequoia"),
        ("27.0", &all[1..], "arm64_tahoe"),
        // Newer than each macOS that RuBrew knows.
        ("28.0", &all[..2], "arm64_golden_gate"),
    ] {
        let (run, build) = install_on(macos, builds).await;
        assert_eq!(build.as_deref(), Some(expected), "{macos}: {}", run.err);
        assert_eq!(run.code, Some(0), "{macos}: {}", run.err);
    }
}

#[tokio::test]
async fn an_older_macos_refuses_a_build_for_a_newer_one() {
    // 12 is older than each macOS that RuBrew knows.
    for (macos, build) in [("26.3.1", "arm64_golden_gate"), ("12.7", "arm64_ventura")] {
        let (run, downloaded) = install_on(macos, &[build]).await;
        assert_eq!(downloaded, None, "{macos}");
        assert_eq!(run.code, Some(1), "{macos}");
        assert_eq!(
            run.err,
            "RuBrew has no ready-made build of hello for this computer.\n"
        );
    }
}
