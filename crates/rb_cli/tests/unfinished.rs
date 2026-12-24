//! A change that stopped half-way: RuBrew does not forget it.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use serde_json::json;
use support::{Computer, Package, Run, names_in, package, wait_until};

const CURRENT: &str = "Everything is up to date.\n";

fn not_complete(name: &str) -> String {
    format!(
        "{name} is not complete: a change to it stopped half-way. To finish it, run: \
         rubrew install {name}. To remove it, run: rubrew remove {name}.\n"
    )
}

/// Each form of `upgrade` says that hello is not complete.
fn upgrade_says_it(computer: &Computer) {
    for args in [&["upgrade"][..], &["upgrade", "hello"]] {
        let run = computer.rubrew(args);
        run.ends(1);
        assert_eq!(run.err, not_complete("hello"));
        assert_eq!(run.out, "");
    }
}

/// Hello is there, and nothing else has to be done.
fn is_complete(computer: &Computer, version: &str) {
    assert_eq!(
        computer.program("hello").unwrap(),
        format!("hello {version}")
    );
    assert_eq!(computer.kegs("hello"), [version]);
    let upgrade = computer.ok(&["upgrade"]);
    assert_eq!((upgrade.out.as_str(), upgrade.err.as_str()), (CURRENT, ""));
    let again = computer.ok(&["install", "hello"]).out;
    assert_eq!(again, format!("hello {version} is already installed.\n"));
}

fn nothing_is_left(computer: &Computer) {
    for folder in ["Cellar", "bin", "opt"] {
        assert!(names_in(&computer.root.join(folder)).is_empty(), "{folder}");
    }
    assert_eq!(computer.ok(&["upgrade"]).out, CURRENT);
    let again = computer.rubrew(&["remove", "hello"]);
    again.ends(1);
    assert_eq!(again.err, "hello is not installed.\n");
}

/// The signal comes while the first setup step runs.
async fn a_setup_stopped_by(signal: &str) {
    let computer = Computer::new(&[package("hello", "1.0").setup()]).await;
    computer.ok(&["list"]);
    let [hold, runs, result] =
        ["hold", "setup-runs", "setup-result"].map(|file| computer.root.join(file));
    std::fs::write(&hold, "").unwrap();
    let mut install = computer.start(&["install", "hello"]);
    wait_until(|| runs.exists());
    Command::new("kill")
        .args([signal, &install.id().to_string()])
        .status()
        .unwrap();
    assert!(!install.wait().unwrap().success());
    wait_until(|| !runs.exists());
    std::fs::remove_file(&hold).unwrap();

    upgrade_says_it(&computer);
    assert!(!result.exists());

    computer.ok(&["install", "hello"]);
    assert!(result.exists(), "the setup did not run again");
    is_complete(&computer, "1.0");
}

/// The signal comes in the middle of the download of hello.
#[tokio::test]
async fn a_download_that_was_stopped() {
    for signal in ["-INT", "-KILL"] {
        let slow = package("hello", "1.0").delay(Duration::from_secs(20));
        // It is complete before the stop, also when it was installed just now.
        let lib = package("lib", "1.0");
        for needs_lib in [false, true] {
            let hello = if needs_lib {
                slow.clone().needs("lib")
            } else {
                slow.clone()
            };
            let computer = Computer::new(&[hello.clone(), lib.clone()]).await;
            let mut install = computer.start(&["install", "hello"]);
            computer.wait_for_download(&hello).await;
            if needs_lib {
                wait_until(|| computer.unfinished() == 0 && computer.program("lib").is_some());
            }
            Command::new("kill")
                .args([signal, &install.id().to_string()])
                .status()
                .unwrap();
            assert!(!install.wait().unwrap().success());

            let upgrade = computer.ok(&["upgrade"]);
            assert_eq!((upgrade.out.as_str(), upgrade.err.as_str()), (CURRENT, ""));
            assert_eq!(computer.unfinished(), 0);
            let there = if needs_lib { &["lib"][..] } else { &[] };
            assert_eq!(names_in(&computer.root.join("Cellar")), there);

            computer
                .serve(&[package("hello", "1.0"), lib.clone()])
                .await;
            computer.ok(&["install", "hello"]);
            is_complete(&computer, "1.0");
        }
    }
}

#[tokio::test]
async fn a_setup_that_was_killed() {
    a_setup_stopped_by("-KILL").await;
}

#[tokio::test]
async fn a_setup_that_ctrl_c_stopped() {
    a_setup_stopped_by("-INT").await;
}

#[tokio::test]
async fn a_setup_that_fails() {
    let computer = Computer::new(&[package("hello", "1.0").setup()]).await;
    computer.ok(&["list"]);
    let fail = computer.root.join("fail");
    std::fs::write(&fail, "").unwrap();
    for _ in 0..2 {
        let run = computer.rubrew(&["install", "hello"]);
        run.ends(1);
        let problem = "The package is installed, but its setup did not finish: ";
        assert!(run.err.starts_with(problem), "{}", run.err);
        upgrade_says_it(&computer);
    }

    std::fs::remove_file(&fail).unwrap();
    computer.ok(&["install", "hello"]);
    assert!(computer.root.join("setup-result").exists());
    is_complete(&computer, "1.0");
}

/// Hello 1.0 is installed, and an upgrade to 2.0 is killed when the old version
/// is gone: `change` holds it, and then hello has the folders `kegs`.
async fn a_killed_upgrade(change: &str, kegs: &[&str]) -> Computer {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    computer.serve(&[package("hello", "2.0")]).await;
    computer.age_list();
    computer.hold_database(change);
    computer.kill_when(&["upgrade"], || computer.kegs("hello") == kegs);
    computer.release_database();
    upgrade_says_it(&computer);
    computer
}

#[tokio::test]
async fn an_upgrade_killed_after_the_old_version_is_gone() {
    for (change, kegs) in [
        ("INSERT ON installed_kegs", &["2.0"][..]),
        ("INSERT ON unfinished WHEN NEW.version = '2.0'", &[]),
    ] {
        let computer = a_killed_upgrade(change, kegs).await;
        computer.ok(&["install", "hello"]);
        is_complete(&computer, "2.0");

        let computer = a_killed_upgrade(change, kegs).await;
        assert_eq!(computer.ok(&["remove", "hello"]).out, "Removed hello.\n");
        nothing_is_left(&computer);
    }
}

/// Hello 1.0 is installed, and the list has it as hi 2.0 now.
async fn with_a_new_name() -> Computer {
    with_a_new_name_by("oldnames").await
}

/// `key` is where the entry of hi has the name hello.
async fn with_a_new_name_by(key: &str) -> Computer {
    let computer = Computer::new(&[package("hello", "1.0"), package("hi", "2.0")]).await;
    computer.ok(&["install", "hello"]);
    let hi = package("hi", "2.0").listed(key, json!(["hello"]));
    computer.serve(&[hi]).await;
    computer.age_list();
    computer
}

fn only_hi_is_there(computer: &Computer) {
    assert_eq!(computer.ok(&["list"]).out, "hi 2.0\n");
    assert_eq!(names_in(&computer.root.join("Cellar")), ["hi"]);
    assert_eq!(computer.program("hi").unwrap(), "hi 2.0");
    let upgrade = computer.ok(&["upgrade"]);
    assert_eq!((upgrade.out.as_str(), upgrade.err.as_str()), (CURRENT, ""));
    assert_eq!(computer.unfinished(), 0);
}

#[tokio::test]
async fn an_upgrade_to_a_new_name() {
    an_upgrade_to_hi("oldnames").await;
}

#[tokio::test]
async fn an_upgrade_to_a_package_with_the_name_as_an_alias() {
    an_upgrade_to_hi("aliases").await;
}

async fn an_upgrade_to_hi(key: &str) {
    let computer = with_a_new_name_by(key).await;
    let upgrade = computer.ok(&["upgrade"]);
    let text = "Upgraded hello from 1.0 to 2.0.";
    assert!(upgrade.out.contains(text), "{}", upgrade.out);
    assert_eq!(upgrade.err, "");
    only_hi_is_there(&computer);
}

#[tokio::test]
async fn a_killed_upgrade_to_a_new_name() {
    // Before the note of hi, before its record, and before the note of hello goes.
    for change in [
        "INSERT ON unfinished WHEN NEW.name = 'hi'",
        "INSERT ON installed_kegs",
        "DELETE ON unfinished",
    ] {
        let computer = with_a_new_name().await;
        computer.hold_database(change);
        computer.kill_when(&["upgrade"], || {
            let hi = computer.kegs("hi").len() == 1 && computer.root.join("bin/hi").exists();
            computer.kegs("hello").is_empty() && (change != "DELETE ON unfinished" || hi)
        });
        computer.release_database();
        let upgrade = computer.rubrew(&["upgrade"]);
        upgrade.ends(1);
        assert!(upgrade.err.contains(&not_complete("hello")), "{change}");

        computer.ok(&["install", "hello"]);
        only_hi_is_there(&computer);
    }
}

/// The new name is complete, and a remove of the old one stopped.
#[tokio::test]
async fn an_unfinished_old_name_beside_the_complete_new_one() {
    let computer = with_a_new_name().await;
    computer.ok(&["install", "hi"]);
    computer.hold_database("DELETE ON unfinished");
    computer.kill_when(&["remove", "hello"], || computer.kegs("hello").is_empty());
    computer.release_database();
    let upgrade = computer.rubrew(&["upgrade"]);
    upgrade.ends(1);
    assert_eq!(upgrade.err, not_complete("hello"));

    computer.ok(&["install", "hello"]);
    only_hi_is_there(&computer);
}

/// A record of the old name, and its folder, stay.
#[tokio::test]
async fn an_installed_old_name_beside_the_new_one() {
    for key in ["oldnames", "aliases"] {
        let computer = with_a_new_name_by(key).await;
        computer.ok(&["install", "hi"]);
        assert_eq!(computer.ok(&["list"]).out, "hello 1.0\nhi 2.0\n");
        assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    }
}

/// The upgraded package is complete, and a new one that it needs is not.
#[tokio::test]
async fn an_upgrade_that_brings_a_package_that_fails() {
    for new in ["hello", "hi"] {
        let computer = with_a_new_name().await;
        let mut package_2 = package(new, "2.0").needs("dep");
        if new == "hi" {
            package_2 = package_2.listed("oldnames", json!(["hello"]));
        }
        computer.serve(&[package_2, package("dep", "1.0")]).await;
        std::fs::write(computer.root.join("bin/dep"), "my own file").unwrap();

        let upgrade = computer.rubrew(&["upgrade"]);
        upgrade.ends(1);
        let text = "Upgraded hello from 1.0 to 2.0.\n";
        assert!(upgrade.out.contains(text), "{}", upgrade.out);
        let (reason, rest) = upgrade.err.split_once('\n').unwrap();
        assert!(
            reason.starts_with("RuBrew did not finish dep: "),
            "{reason}"
        );
        assert_eq!(rest, not_complete("dep"));
        assert_eq!(computer.program(new).unwrap(), format!("{new} 2.0"));
    }

    // The package itself fails: no line.
    let computer = with_a_new_name().await;
    std::fs::write(computer.root.join("bin/hi"), "my own file").unwrap();
    let upgrade = computer.rubrew(&["upgrade"]);
    upgrade.ends(1);
    assert!(!upgrade.out.contains("Upgraded"), "{}", upgrade.out);
}

/// Hello 1.0 is installed, and an upgrade to `new` took it away. A file of the
/// user, which the test gives back, is in the place of a folder of `new`.
async fn an_upgrade_that_met_a_file(new: Package) -> (Computer, PathBuf) {
    let two = package("two", "1.0");
    let computer = Computer::new(&[package("hello", "1.0"), two.clone()]).await;
    computer.ok(&["install", "hello", "two"]);
    let own = computer.root.join("etc/hello");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "my own file").unwrap();
    let name = new.name.clone();
    let new = new.file(".bottle/etc/hello/hello.conf", "new");
    computer.serve(&[new, two]).await;
    computer.age_list();

    let upgrade = computer.rubrew(&["upgrade"]);
    upgrade.ends(1);
    let (reason, rest) = upgrade.err.split_once('\n').unwrap();
    let problem = format!("RuBrew could not install {name}: ");
    assert!(reason.starts_with(&problem), "{reason}");
    assert_eq!(rest, not_complete("hello"));
    assert_eq!(computer.ok(&["list"]).out, "two 1.0\n");
    assert_eq!(names_in(&computer.root.join("Cellar")), ["two"]);
    upgrade_says_it(&computer);
    (computer, own)
}

#[tokio::test]
async fn an_upgrade_that_fails_after_the_old_version_is_gone() {
    // The last one is a new build of the same version.
    for version in ["2.0", "1.0"] {
        let (computer, own) = an_upgrade_that_met_a_file(package("hello", version)).await;
        computer.rubrew(&["install", "hello"]).ends(1);
        upgrade_says_it(&computer);
        std::fs::remove_file(&own).unwrap();
        computer.ok(&["install", "hello"]);
        is_complete(&computer, version);
        assert_eq!(computer.unfinished(), 0);

        let (computer, _) = an_upgrade_that_met_a_file(package("hello", version)).await;
        assert_eq!(computer.ok(&["remove", "hello"]).out, "Removed hello.\n");
        assert_eq!(computer.unfinished(), 0);
        assert_eq!(computer.ok(&["upgrade"]).out, CURRENT);
    }
}

#[tokio::test]
async fn an_upgrade_to_a_new_name_that_fails() {
    for key in ["oldnames", "aliases"] {
        let hi = package("hi", "2.0").listed(key, json!(["hello"]));
        let (computer, own) = an_upgrade_that_met_a_file(hi).await;
        std::fs::remove_file(&own).unwrap();
        computer.ok(&["install", "hello"]);
        assert_eq!(computer.ok(&["list"]).out, "hi 2.0\ntwo 1.0\n");
        assert_eq!(computer.ok(&["upgrade"]).out, CURRENT);
        assert_eq!(computer.unfinished(), 0);
    }
}

#[tokio::test]
async fn a_first_install_that_fails() {
    let hello = package("hello", "1.0").file(".bottle/etc/hello/hello.conf", "new");
    let computer = Computer::new(&[hello]).await;
    computer.ok(&["list"]);
    std::fs::create_dir_all(computer.root.join("etc")).unwrap();
    std::fs::write(computer.root.join("etc/hello"), "my own file").unwrap();
    let install = computer.rubrew(&["install", "hello"]);
    install.ends(1);
    let problem = "RuBrew could not install hello: ";
    assert!(install.err.starts_with(problem), "{}", install.err);
    assert_eq!(computer.unfinished(), 0);
    nothing_is_left(&computer);
}

/// `change` meets a file of the user in the place of a link.
fn meets_a_file(computer: &Computer, change: &str, version: &str) {
    let own = computer.root.join("bin/hello");
    let _ = std::fs::remove_file(&own);
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "my own file").unwrap();
    computer.rubrew(&[change, "hello"]).ends(1);

    upgrade_says_it(computer);
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "my own file");
    std::fs::remove_file(&own).unwrap();
    upgrade_says_it(computer);

    computer.ok(&["install", "hello"]);
    is_complete(computer, version);
}

#[tokio::test]
async fn an_install_and_an_upgrade_that_met_a_file_of_the_user() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["list"]);
    meets_a_file(&computer, "install", "1.0");

    computer.serve(&[package("hello", "2.0")]).await;
    computer.age_list();
    meets_a_file(&computer, "upgrade", "2.0");
}

#[tokio::test]
async fn a_remove_that_stopped_after_its_record_is_gone() {
    let removes_the_rest = |computer: &Computer| {
        upgrade_says_it(computer);
        let run: Run = computer.ok(&["remove", "hello"]);
        assert_eq!(
            (run.out.as_str(), run.err.as_str()),
            ("Removed hello.\n", "")
        );
        nothing_is_left(computer);
    };
    let computer = Computer::new(&[package("hello", "1.0")]).await;

    // The folder is still there.
    computer.ok(&["install", "hello"]);
    let bin = computer.root.join("Cellar/hello/1.0/bin");
    let set_mode = |mode| {
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set_mode(0o555);
    computer.rubrew(&["remove", "hello"]).ends(1);
    set_mode(0o755);
    assert_eq!(computer.kegs("hello"), ["1.0"]);
    removes_the_rest(&computer);

    // The folder is gone too, and the note is not.
    computer.ok(&["install", "hello"]);
    computer.hold_database("DELETE ON unfinished");
    let folder = computer.root.join("Cellar/hello");
    computer.kill_when(&["remove", "hello"], || !folder.exists());
    computer.release_database();
    removes_the_rest(&computer);
}

/// Only a folder that a note names goes with a second remove.
#[tokio::test]
async fn a_remove_of_a_folder_that_rubrew_does_not_know() {
    let computer = Computer::new(&[package("two", "1.0")]).await;
    computer.ok(&["install", "two"]);
    let unknown = computer.root.join("Cellar/hello/1.0");
    std::fs::create_dir_all(&unknown).unwrap();
    let run = computer.rubrew(&["remove", "hello"]);
    run.ends(1);
    assert_eq!(run.err, "hello is not installed.\n");
    assert!(unknown.exists());
}

#[tokio::test]
async fn nothing_stopped() {
    let packages = [package("hello", "1.0").setup(), package("two", "1.0")];
    let computer = Computer::new(&packages).await;
    computer.ok(&["install", "hello", "two"]);
    is_complete(&computer, "1.0");
    for name in ["hello", "two"] {
        assert_eq!(computer.ok(&["upgrade", name]).out, CURRENT);
    }
}

#[tokio::test]
async fn another_package_has_a_new_version() {
    let computer = Computer::new(&[package("hello", "1.0").setup(), package("two", "1.0")]).await;
    computer.ok(&["install", "two"]);
    std::fs::write(computer.root.join("fail"), "").unwrap();
    computer.rubrew(&["install", "hello"]).ends(1);
    computer
        .serve(&[package("hello", "1.0").setup(), package("two", "2.0")])
        .await;
    computer.age_list();

    let run = computer.rubrew(&["upgrade"]);
    run.ends(1);
    assert_eq!(run.err, not_complete("hello"));
    assert!(
        run.out.contains("Upgraded two from 1.0 to 2.0."),
        "{}",
        run.out
    );
    assert_eq!(computer.program("two").unwrap(), "two 2.0");

    // A new version of hello finishes it.
    std::fs::remove_file(computer.root.join("fail")).unwrap();
    computer
        .serve(&[package("hello", "2.0").setup(), package("two", "2.0")])
        .await;
    computer.age_list();
    let run = computer.ok(&["upgrade"]);
    assert_eq!(run.err, "");
    is_complete(&computer, "2.0");
}
