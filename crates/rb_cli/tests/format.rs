//! A package format that RuBrew does not know: it refuses the package.

mod support;

use std::os::unix::fs::PermissionsExt;

use support::{Computer, Package, names_in, package};

const PADDED: &str = "/opt/homebrew/.brew-padded-arm64-0000/Cellar/bad/1.0/lib";

fn refusal(name: &str) -> String {
    format!(
        "RuBrew cannot install {name}: it has a package format that this version does not know.\n"
    )
}

fn padded(name: &str, version: &str) -> Package {
    package(name, version).file("share/config", format!("libdir={PADDED}\n"))
}

async fn downloads(computer: &Computer, package: &Package) -> usize {
    let requests = computer.requests().await;
    requests
        .iter()
        .filter(|request| request.url.path() == package.url_path())
        .count()
}

/// `bad` is refused and leaves nothing, and the next commands work.
async fn is_refused(bad: Package, expected_downloads: usize) {
    let computer = Computer::new(&[bad.clone(), package("good", "1.0")]).await;
    // Twice: the first refusal must not open a way for the second one.
    for _ in 0..2 {
        let run = computer.rubrew(&["install", "bad"]);
        assert_eq!(run.err, refusal("bad"));
        run.ends(1);
        for folder in ["Cellar", "bin", "opt", "store"] {
            assert!(names_in(&computer.root.join(folder)).is_empty(), "{folder}");
        }
        assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");
    }
    assert_eq!(downloads(&computer, &bad).await, expected_downloads);

    computer.ok(&["install", "good"]);
    assert_eq!(computer.program("good").unwrap(), "good 1.0");
    assert_eq!(computer.ok(&["list"]).out, "good 1.0\n");
    computer.ok(&["remove", "good"]);
}

#[tokio::test]
async fn the_text_in_a_text_file() {
    is_refused(padded("bad", "1.0"), 1).await;
}

#[tokio::test]
async fn the_text_in_a_program_file() {
    let mut program = b"\xcf\xfa\xed\xfe\0\0\0\0".to_vec();
    program.extend(PADDED.as_bytes());
    program.extend(b"\0\xff\xfe");
    is_refused(package("bad", "1.0").file("bin/tool", program), 1).await;
}

#[tokio::test]
async fn a_file_that_nobody_can_read() {
    // The second one is a program: the relocation looks at it in another way.
    for path in ["share/secret", "bin/tool"] {
        is_refused(package("bad", "1.0").file_with_mode(path, PADDED, 0), 1).await;

        let good = package("good", "1.0").file_with_mode(path, "text", 0);
        let computer = Computer::new(&[good]).await;
        computer.ok(&["install", "good"]);
        assert_eq!(computer.program("good").unwrap(), "good 1.0");
        let file = computer.root.join("Cellar/good/1.0").join(path);
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0);
    }
}

#[tokio::test]
async fn the_text_in_the_target_of_a_link() {
    is_refused(package("bad", "1.0").link("lib/current", PADDED), 1).await;
}

#[tokio::test]
async fn an_unknown_placement_is_refused_before_the_download() {
    for placement in [":padded", "", "/opt/homebrew/.brew-padded-arm64", "Cellar"] {
        is_refused(package("bad", "1.0").cellar(placement), 0).await;
    }
}

#[tokio::test]
async fn each_known_placement_installs() {
    // The prefix of a test is too long for a full path on a Mac.
    let full = cfg!(target_os = "linux").then_some("/home/linuxbrew/.linuxbrew/Cellar");
    for placement in [":any", ":any_skip_relocation"].into_iter().chain(full) {
        let computer = Computer::new(&[package("hello", "1.0").cellar(placement)]).await;
        computer.ok(&["install", "hello"]);
        assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    }
}

#[tokio::test]
async fn a_package_that_needs_a_refused_one_is_not_installed() {
    for bad in [
        padded("bad", "1.0"),
        package("bad", "1.0").cellar(":padded"),
    ] {
        // app needs bad through middle. The names put them first and last.
        let computer = Computer::new(&[
            package("app", "1.0").needs("middle"),
            package("middle", "1.0").needs("bad"),
            bad,
            package("good", "1.0").needs("lib"),
            package("lib", "1.0"),
        ])
        .await;

        let run = computer.rubrew(&["install", "app", "good"]);

        let others = "RuBrew also did not install middle, app.\n";
        assert_eq!(run.err, refusal("bad") + others);
        run.ends(1);
        assert_eq!(computer.ok(&["list"]).out, "good 1.0\nlib 1.0\n");
        assert_eq!(names_in(&computer.root.join("Cellar")), ["good", "lib"]);
        assert_eq!(names_in(&computer.root.join("bin")), ["good", "lib"]);
        assert_eq!(computer.program("good").unwrap(), "good 1.0");
    }
}

#[tokio::test]
async fn each_package_that_fails_has_its_own_reason() {
    let computer = Computer::new(&[
        padded("bad1", "1.0"),
        package("bad2", "1.0").cellar(":padded"),
        padded("bad3", "1.0"),
        package("app", "1.0").needs("gone"),
        package("gone", "1.0").broken(),
        package("good", "1.0"),
    ])
    .await;

    let two = computer.rubrew(&["install", "bad1", "bad3", "good"]);
    two.ends(1);
    assert_eq!(two.err, refusal("bad1") + &refusal("bad3"));
    assert_eq!(computer.program("good").unwrap(), "good 1.0");
    computer.ok(&["remove", "good"]);

    let all = computer.rubrew(&["install", "good", "app", "bad3", "bad2", "bad1"]);
    all.ends(1);
    let mut lines: Vec<&str> = all.err.lines().collect();
    assert_eq!(lines.pop(), Some("RuBrew also did not install app."));
    lines.sort();
    assert_eq!(lines.len(), 4, "{}", all.err);
    for (line, name) in lines.iter().zip(["bad1", "bad2", "bad3"]) {
        assert_eq!(*line, refusal(name).trim_end());
    }
    let gone = "RuBrew could not install gone: ";
    assert!(lines[3].starts_with(gone), "{}", all.err);
    assert_eq!(computer.ok(&["list"]).out, "good 1.0\n");
}

/// One package fails, and the setup of another one does.
#[tokio::test]
async fn a_failed_setup_beside_a_refused_package() {
    let computer = Computer::new(&[padded("bad", "1.0"), package("hello", "1.0").setup()]).await;
    computer.ok(&["list"]);
    std::fs::write(computer.root.join("fail"), "").unwrap();
    let run = computer.rubrew(&["install", "bad", "hello"]);
    run.ends(1);
    let setup = "The package is installed, but its setup did not finish: ";
    assert!(run.err.contains(setup), "{}", run.err);
    assert!(run.err.contains(&refusal("bad")), "{}", run.err);
}

#[tokio::test]
async fn a_refused_new_version_leaves_the_old_one() {
    let new_app = || package("app", "2.0").needs("bad");
    for new in [
        vec![padded("app", "2.0")],
        vec![package("app", "2.0").cellar(":padded")],
        // The new version needs a refused package.
        vec![new_app(), padded("bad", "1.0")],
        vec![new_app(), package("bad", "1.0").cellar(":padded")],
    ] {
        let refused = refusal(&new.last().unwrap().name);
        let computer = Computer::new(&[package("app", "1.0"), package("good", "1.0")]).await;
        computer.ok(&["install", "app", "good"]);
        let mut packages = new;
        packages.push(package("good", "2.0"));
        computer.serve(&packages).await;
        computer.age_list();

        let named = computer.rubrew(&["upgrade", "app"]);
        assert_eq!(named.err, refused);
        named.ends(1);
        assert_eq!(computer.program("app").unwrap(), "app 1.0");

        // As for a package with no ready-made build: it does not fail each upgrade.
        let all = computer.ok(&["upgrade"]);
        assert_eq!(
            all.err,
            format!("{} RuBrew leaves app as it is.\n", refused.trim_end())
        );
        assert_eq!(computer.program("app").unwrap(), "app 1.0");
        assert_eq!(computer.kegs("app"), ["1.0"]);
        assert_eq!(computer.ok(&["list"]).out, "app 1.0\ngood 2.0\n");
        assert!(computer.kegs("bad").is_empty());
    }
}
