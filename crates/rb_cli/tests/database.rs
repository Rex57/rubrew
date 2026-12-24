//! A lost or damaged package database: RuBrew stops and deletes nothing.

mod support;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rusqlite::{Connection, TransactionBehavior};
use support::{Computer, Package, Run, names_in, package, snapshot};
use zb_core::Error;
use zb_io::{Installer, create_signed_installer};

fn database(computer: &Computer) -> PathBuf {
    computer.root.join("db/zb.sqlite3")
}

/// A computer with hello and two. The server also has three, and newer versions.
async fn with_two_packages() -> Computer {
    let computer = Computer::new(&[package("hello", "1.0"), package("two", "1.0")]).await;
    computer.ok(&["install", "hello", "two"]);
    computer
        .serve(&["hello", "two", "three"].map(|name| package(name, "2.0")))
        .await;
    computer.age_list();
    computer
}

fn is_the_stop(computer: &Computer, run: &Run) {
    let cellar = computer.root.join("Cellar");
    assert_eq!(
        run.err,
        format!(
            "RuBrew stopped: its package database is missing or damaged. It changed nothing and \
             deleted nothing.\nPackages on the disk: 2, in {}\n",
            cellar.display()
        )
    );
    assert_eq!(run.out, "");
    run.ends(1);
}

/// `damage` gets the path of the database. Then each command must stop, and
/// each route of the engine too.
async fn stops(damage: impl Fn(&Path)) {
    let computer = with_two_packages().await;
    let mut engine = open_engine(&computer).unwrap();
    let report = engine.doctor().unwrap();
    damage(&database(&computer));
    let before = snapshot(&computer.root);
    let same = |what: &str| assert!(before == snapshot(&computer.root), "{what} made a change");

    for args in [
        &["list"][..],
        &["install", "three"],
        &["install", "hello"],
        &["upgrade"],
        &["upgrade", "hello"],
        &["remove", "hello"],
    ] {
        is_the_stop(&computer, &computer.rubrew(args));
        same(&args.join(" "));
    }

    // The engine was open before the damage: the check comes after the lock.
    fn lost<T>(result: Result<T, Error>) {
        assert!(matches!(
            result,
            Err(Error::LostDatabase { packages: 2, .. })
        ));
    }
    lost(engine.gc());
    lost(engine.repair_until_healthy(report));
    lost(engine.post_install("hello").await);
    lost(engine.uninstall("hello"));
    lost(engine.upgrade("hello", false, true, None).await);
    lost(engine.install(&["three".into()], true).await);
    lost(engine.install_casks(&["cask:app".into()], true).await);
    lost(open_engine(&computer));
    same("the engine");
    assert!(computer.requests().await.is_empty());

    // The stored list is also damaged: it stays as it is.
    let list = computer.root.join("cache/signed-list.sqlite");
    std::fs::write(list, "no database ".repeat(1000)).unwrap();
    let before = snapshot(&computer.root);
    for args in [
        &["list"][..],
        &["install", "three"],
        &["upgrade"],
        &["remove", "hello"],
    ] {
        is_the_stop(&computer, &computer.rubrew(args));
        assert!(before == snapshot(&computer.root), "{args:?} made a change");
    }
}

fn open_engine(computer: &Computer) -> Result<Installer, Error> {
    let server = format!("{}/api/formula", computer.server.uri());
    create_signed_installer(&computer.root, &computer.root, 4, Some(server), "test")
}

#[tokio::test]
async fn the_file_is_missing() {
    stops(|file| std::fs::remove_file(file).unwrap()).await;
}

#[tokio::test]
async fn the_folder_of_the_file_is_missing() {
    stops(|file| std::fs::remove_dir_all(file.parent().unwrap()).unwrap()).await;
}

#[tokio::test]
async fn the_file_is_empty() {
    stops(|file| std::fs::write(file, "").unwrap()).await;
}

#[tokio::test]
async fn the_file_is_text() {
    stops(|file| std::fs::write(file, "no database ".repeat(1000)).unwrap()).await;
}

#[tokio::test]
async fn the_second_half_is_cut_off() {
    stops(|file| {
        let bytes = std::fs::read(file).unwrap();
        std::fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
    })
    .await;
}

#[tokio::test]
async fn the_second_half_is_zeros() {
    stops(|file| {
        let mut bytes = std::fs::read(file).unwrap();
        let half = bytes.len() / 2;
        bytes[half..].fill(0);
        std::fs::write(file, bytes).unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_folder_is_in_its_place() {
    stops(|file| {
        std::fs::remove_file(file).unwrap();
        std::fs::create_dir(file).unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_link_to_a_file_that_is_gone_is_in_its_place() {
    stops(|file| {
        std::fs::remove_file(file).unwrap();
        symlink(file.with_file_name("gone"), file).unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_fresh_database_is_in_its_place() {
    let other = Computer::new(&[]).await;
    other.ok(&["list"]);
    stops(|file| {
        std::fs::copy(database(&other), file).unwrap();
    })
    .await;
}

#[tokio::test]
async fn a_database_with_no_table_is_in_its_place() {
    stops(|file| {
        std::fs::remove_file(file).unwrap();
        Connection::open(file)
            .unwrap()
            .execute_batch("CREATE TABLE other (name TEXT)")
            .unwrap();
    })
    .await;
}

#[tokio::test]
async fn the_records_are_gone() {
    stops(|file| {
        Connection::open(file)
            .unwrap()
            .execute_batch("DELETE FROM installed_kegs")
            .unwrap();
    })
    .await;
}

#[tokio::test]
async fn the_database_is_lost_while_a_command_waits() {
    let computer = with_two_packages().await;
    let slow = package("slow", "1.0").delay(Duration::from_secs(20));
    computer
        .serve(&[slow.clone(), package("three", "1.0")])
        .await;
    let mut first = computer.start(&["install", "slow"]);
    computer.wait_for_download(&slow).await;
    let second = computer.start(&["install", "three"]);
    std::thread::sleep(Duration::from_millis(700));

    std::fs::remove_file(database(&computer)).unwrap();
    first.kill().unwrap();
    first.wait().unwrap();

    let second: Run = second.wait_with_output().unwrap().into();
    let (waits, stop) = second.err.split_once('\n').unwrap();
    assert!(waits.starts_with("Another RuBrew command"), "{waits}");
    let stop = Run {
        err: stop.into(),
        ..second
    };
    is_the_stop(&computer, &stop);
    assert!(!database(&computer).exists());
    assert_eq!(names_in(&computer.root.join("Cellar")), ["hello", "two"]);
}

// Not damage: the work goes on.

fn hello_works(computer: &Computer) {
    computer.ok(&["list"]);
    computer.ok(&["install", "hello"]);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
    computer.ok(&["remove", "hello"]);
    assert!(names_in(&computer.root.join("Cellar")).is_empty());
}

#[tokio::test]
async fn a_first_install_killed_after_the_download() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.kill_when(&["install", "hello"], || {
        !names_in(&computer.root.join("cache/blobs")).is_empty()
    });
    hello_works(&computer);
}

/// Another package installs after the kill, or the same one does.
#[tokio::test]
async fn a_first_install_killed_after_the_package_folder() {
    let hello = package("hello", "1.0").delay(Duration::from_secs(1));
    let computer = Computer::new(&[hello.clone(), package("two", "1.0")]).await;
    let keg = computer.root.join("Cellar/hello/1.0");
    let kill = || {
        // Holds the install before its record: the folder is there.
        let mut child = computer.start(&["install", "hello"]);
        let notes = "SELECT COUNT(*) FROM unfinished";
        let begin = Instant::now();
        let mut database = loop {
            assert!(begin.elapsed() < Duration::from_secs(20), "no note");
            if let Ok(database) = Connection::open(database(&computer))
                && database.query_row(notes, [], |row| row.get(0)) == Ok(1)
            {
                break database;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        // A reader: the install can write its record, but not commit it.
        let hold = database.transaction().unwrap();
        hold.query_row(notes, [], |row| row.get::<_, i64>(0))
            .unwrap();
        while !keg.exists() {
            assert!(begin.elapsed() < Duration::from_secs(20), "no folder");
            std::thread::sleep(Duration::from_millis(5));
        }
        child.kill().unwrap();
        child.wait().unwrap();
        drop(hold);
        assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");
        assert!(keg.exists());
    };

    kill();
    computer.ok(&["install", "two"]);
    computer.ok(&["remove", "two"]);
    // The copy of the folder stopped in the middle.
    std::fs::remove_dir_all(keg.join("bin")).unwrap();
    hello_works(&computer);
}

#[tokio::test]
async fn a_first_install_killed_after_the_record() {
    let slow = package("slow", "1.0").delay(Duration::from_secs(20));
    let computer = Computer::new(&[package("hello", "1.0"), slow]).await;
    computer.kill_when(&["install", "hello", "slow"], || {
        computer.ok(&["list"]).out == "hello 1.0\n"
    });
    // The worst moment is before the links, and a test cannot stop it there.
    let links = ["bin/hello", "opt/hello"].map(|link| computer.root.join(link));
    for link in &links {
        let _ = std::fs::remove_file(link);
    }
    hello_works(&computer);
}

#[tokio::test]
async fn a_first_install_in_an_empty_folder() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    std::fs::create_dir(&computer.root).unwrap();
    hello_works(&computer);
    // Also after the last package is removed.
    hello_works(&computer);
}

#[tokio::test]
async fn a_last_remove_that_stopped_in_the_middle() {
    let computer = Computer::new(&[package("hello", "1.0"), package("two", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    let bin = computer.root.join("Cellar/hello/1.0/bin");
    let set_mode = |mode| {
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    set_mode(0o555);
    computer.rubrew(&["remove", "hello"]).ends(1);
    set_mode(0o755);
    assert!(bin.join("hello").exists());

    assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");
    computer.ok(&["install", "two"]);
    computer.ok(&["remove", "two"]);
    hello_works(&computer);
}

#[tokio::test]
async fn a_database_from_before_the_check() {
    let packages: [Package; 2] = [package("hello", "1.0"), package("two", "1.0")];
    let computer = Computer::new(&packages).await;
    computer.ok(&["install", "hello"]);
    let old = || {
        Connection::open(database(&computer))
            .unwrap()
            .execute_batch("DROP TABLE unfinished")
            .unwrap();
    };

    old();
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
    old();
    computer.ok(&["install", "two"]);
    old();
    assert_eq!(computer.ok(&["upgrade"]).out, "Everything is up to date.\n");
    old();
    computer.ok(&["remove", "hello"]);
    assert_eq!(computer.ok(&["list"]).out, "two 1.0\n");
}

#[tokio::test]
async fn a_database_that_is_locked_is_not_damaged() {
    let computer = with_two_packages().await;
    let mut other = Connection::open(database(&computer)).unwrap();
    let hold = other
        .transaction_with_behavior(TransactionBehavior::Exclusive)
        .unwrap();
    let list = computer.start(&["list"]);
    let remove = computer.start(&["remove", "two"]);
    std::thread::sleep(Duration::from_secs(1));
    drop(hold);
    for child in [list, remove] {
        let run: Run = child.wait_with_output().unwrap().into();
        run.ends(0);
        assert_eq!(run.err, "");
    }
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");

    // Longer than RuBrew waits: it stops, and says what it is.
    let hold = other
        .transaction_with_behavior(TransactionBehavior::Exclusive)
        .unwrap();
    let run = computer.rubrew(&["list"]);
    drop(hold);
    run.ends(1);
    assert!(run.err.contains("locked"), "{}", run.err);
    assert!(!run.err.contains("damaged"), "{}", run.err);
}

#[tokio::test]
async fn a_database_that_cannot_be_written() {
    let computer = with_two_packages().await;
    let file = database(&computer);
    for (path, locked, open) in [
        (file.as_path(), 0o444, 0o644),
        (file.parent().unwrap(), 0o555, 0o755),
    ] {
        let set_mode = |mode| {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        set_mode(locked);
        for args in [
            &["install", "three"][..],
            &["upgrade"],
            &["upgrade", "hello"],
            &["remove", "hello"],
        ] {
            let run = computer.rubrew(args);
            run.ends(1);
            assert_eq!(
                run.err,
                format!(
                    "RuBrew cannot write its package database: {}. Check who owns the folder.\n",
                    file.canonicalize().unwrap().display()
                )
            );
            assert_eq!(run.out, "");
        }
        assert_eq!(computer.ok(&["list"]).out, "hello 1.0\ntwo 1.0\n");
        set_mode(open);
        assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    }
    computer.ok(&["upgrade"]);
}

/// Kill a command that removes hello when the links are gone and the record is
/// not: the database never ends the removal of the record.
async fn kill_after_the_links(computer: &Computer, args: &[&str]) {
    Connection::open(database(computer))
        .unwrap()
        .execute_batch(
            "CREATE VIEW endless AS WITH RECURSIVE n(i) AS
                 (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n;
             CREATE TRIGGER hold BEFORE DELETE ON installed_kegs
                 BEGIN SELECT COUNT(*) FROM endless; END;",
        )
        .unwrap();
    computer.kill_when(args, || !computer.root.join("bin/hello").is_symlink());
    Connection::open(database(computer))
        .unwrap()
        .execute_batch("DROP TRIGGER hold; DROP VIEW endless")
        .unwrap();
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
}

#[tokio::test]
async fn a_remove_killed_after_the_links() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    kill_after_the_links(&computer, &["remove", "hello"]).await;
    hello_works(&computer);

    computer.ok(&["install", "hello"]);
    kill_after_the_links(&computer, &["remove", "hello"]).await;
    computer.ok(&["remove", "hello"]);
    assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");
    assert!(names_in(&computer.root.join("Cellar")).is_empty());
}

#[tokio::test]
async fn an_upgrade_killed_after_the_links() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    computer.serve(&[package("hello", "2.0")]).await;
    computer.age_list();
    kill_after_the_links(&computer, &["upgrade", "hello"]).await;

    computer.ok(&["install", "hello"]);

    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
    assert_eq!(computer.kegs("hello"), ["2.0"]);
    computer.ok(&["remove", "hello"]);
    assert!(names_in(&computer.root.join("Cellar")).is_empty());
}

#[tokio::test]
async fn an_install_that_met_a_file_of_the_user() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["list"]);
    let own = computer.root.join("bin/hello");
    std::fs::create_dir_all(own.parent().unwrap()).unwrap();
    std::fs::write(&own, "my own file").unwrap();

    for _ in 0..2 {
        computer.rubrew(&["install", "hello"]).ends(1);
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "my own file");
    }

    std::fs::remove_file(&own).unwrap();
    hello_works(&computer);
}

/// The state that a kill between the record and the links leaves.
fn unfinish(computer: &Computer, name: &str, version: &str) {
    Connection::open(database(computer))
        .unwrap()
        .execute("INSERT INTO unfinished VALUES (?1, ?2)", [name, version])
        .unwrap();
    for link in ["bin", "opt"].map(|folder| computer.root.join(folder).join(name)) {
        let _ = std::fs::remove_file(link);
    }
}

fn forget_downloads(computer: &Computer) {
    for folder in ["cache/blobs", "store"] {
        std::fs::remove_dir_all(computer.root.join(folder)).unwrap();
    }
}

#[tokio::test]
async fn a_failed_download_after_an_install_with_no_links() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    unfinish(&computer, "hello", "1.0");
    forget_downloads(&computer);

    computer.serve(&[package("hello", "1.0").broken()]).await;
    computer.rubrew(&["install", "hello"]).ends(1);

    computer.serve(&[package("hello", "1.0")]).await;
    hello_works(&computer);
}

/// A version folder that holds only a part of its package.
fn half_a_copy(computer: &Computer, name: &str, version: &str) -> PathBuf {
    let folder = computer.root.join("Cellar").join(name).join(version);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("README"), "half").unwrap();
    folder
}

#[tokio::test]
async fn half_a_new_version_beside_an_old_record() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    for version in ["1.0", "2.0"] {
        unfinish(&computer, "hello", version);
    }
    half_a_copy(&computer, "hello", "2.0");
    computer.serve(&[package("hello", "2.0")]).await;
    computer.age_list();

    computer.ok(&["install", "hello"]);

    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
    assert_eq!(computer.kegs("hello"), ["2.0"]);
    computer.ok(&["remove", "hello"]);
    assert!(names_in(&computer.root.join("Cellar")).is_empty());
}

#[tokio::test]
async fn half_an_old_version_when_a_new_one_is_out() {
    let computer = Computer::new(&[package("hello", "2.0")]).await;
    computer.ok(&["list"]);
    unfinish(&computer, "hello", "1.0");
    half_a_copy(&computer, "hello", "1.0");

    computer.ok(&["install", "hello"]);

    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
    assert_eq!(computer.kegs("hello"), ["2.0"]);
    computer.ok(&["remove", "hello"]);
    assert!(names_in(&computer.root.join("Cellar")).is_empty());
}

#[tokio::test]
async fn a_package_of_the_same_name_from_another_source() {
    let computer = Computer::new(&[package("jq", "1.0")]).await;
    computer.ok(&["install", "jq"]);
    forget_downloads(&computer);
    computer.serve(&[package("jq", "1.0").broken()]).await;

    // With a note from the first try, the second one still knows the record.
    for _ in 0..2 {
        let mut engine = open_engine(&computer).unwrap();
        let mut plan = engine.plan(&["jq".into()]).await.unwrap();
        plan.items[0].install_name = "owner/tap/jq".into();
        assert!(engine.execute(plan, true).await.is_err());

        assert_eq!(computer.kegs("jq"), ["1.0"]);
        assert_eq!(computer.program("jq").unwrap(), "jq 1.0");
    }
}

/// RuBrew has no note and no record of the folder: it stays.
#[tokio::test]
async fn a_folder_that_rubrew_does_not_know() {
    let computer = Computer::new(&[package("hello", "1.0"), package("two", "1.0")]).await;
    computer.ok(&["install", "two"]);
    let same = half_a_copy(&computer, "hello", "1.0");
    let other = half_a_copy(&computer, "hello", "0.9");
    computer.ok(&["install", "hello"]);
    for folder in [&same, &other] {
        assert!(folder.join("README").exists(), "{}", folder.display());
    }

    computer.serve(&[package("hello", "2.0")]).await;
    computer.age_list();
    computer.ok(&["upgrade", "hello"]);
    assert_eq!(computer.kegs("hello"), ["0.9", "2.0"]);

    // Also after a remove: its note goes with its folder.
    computer.ok(&["remove", "hello"]);
    std::fs::remove_dir_all(computer.root.join("Cellar/hello")).unwrap();
    computer.ok(&["install", "hello"]);
    computer.ok(&["remove", "hello"]);
    let later = half_a_copy(&computer, "hello", "0.9");
    computer.ok(&["install", "hello"]);
    assert!(later.join("README").exists());
}

/// The folder is no part of any change, so no change deletes it.
#[tokio::test]
async fn an_unknown_version_beside_a_failed_install_and_a_remove() {
    let hello = package("hello", "1.0");
    let two = package("two", "1.0");
    let computer = Computer::new(&[hello.clone().broken(), two.clone()]).await;
    computer.ok(&["install", "two"]);
    let unknown = half_a_copy(&computer, "hello", "0.9").join("README");
    for _ in 0..2 {
        computer.rubrew(&["install", "hello"]).ends(1);
        assert!(unknown.exists(), "a failed install deleted it");
    }

    computer.serve(&[hello, two]).await;
    for _ in 0..2 {
        computer.ok(&["install", "hello"]);
        assert!(unknown.exists(), "an install deleted it");
        assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
        computer.ok(&["remove", "hello"]);
        assert_eq!(computer.kegs("hello"), ["0.9"]);
    }
}

/// The same for a folder of the version that the install wants.
#[tokio::test]
async fn an_unknown_folder_of_the_same_version_beside_a_failed_install() {
    let two = package("two", "1.0");
    let computer = Computer::new(&[package("hello", "1.0").broken(), two]).await;
    computer.ok(&["install", "two"]);
    let unknown = half_a_copy(&computer, "hello", "1.0").join("README");
    for _ in 0..2 {
        computer.rubrew(&["install", "hello"]).ends(1);
        assert!(unknown.exists(), "a failed install deleted it");
    }
}

/// With the last record gone, nothing shows that the database is the right one.
#[tokio::test]
async fn an_unknown_version_after_the_last_remove() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    half_a_copy(&computer, "hello", "0.9");
    computer.ok(&["remove", "hello"]);
    for args in [&["list"][..], &["install", "hello"], &["upgrade"]] {
        let run = computer.rubrew(args);
        run.ends(1);
        assert!(
            run.err.contains("Packages on the disk: 1, in"),
            "{}",
            run.err
        );
    }
    assert_eq!(computer.kegs("hello"), ["0.9"]);
}

/// The only package comes and goes: a database with no records is not a lost one.
#[tokio::test]
async fn a_list_and_an_install_while_the_last_package_goes() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["list"]);
    let ended = AtomicBool::new(false);
    let beside = |args: &[&str]| {
        let (mut runs, mut stops) = (0, 0);
        while !ended.load(Ordering::Relaxed) {
            let run = computer.rubrew(args);
            runs += 1;
            if run.err.contains("missing or damaged") {
                stops += 1;
            } else {
                run.ends(0);
            }
        }
        println!("{args:?}: {stops} of {runs}");
        stops
    };
    std::thread::scope(|scope| {
        let list = scope.spawn(|| beside(&["list"]));
        let install = scope.spawn(|| beside(&["install", "hello"]));
        let mut stops = 0;
        for _ in 0..60 {
            for change in ["install", "remove"] {
                let run = computer.rubrew(&[change, "hello"]);
                stops += usize::from(run.code != Some(0));
            }
        }
        ended.store(true, Ordering::Relaxed);
        let all = (list.join().unwrap(), install.join().unwrap(), stops);
        assert_eq!(
            all,
            (0, 0, 0),
            "false stops of list, install and the changes"
        );
    });
}

/// Each command stops at a damaged database, also with no package on the disk.
/// `damage` gets the path of the database.
async fn stops_with_no_packages(damage: impl Fn(&Path)) {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["list"]);
    let file = database(&computer);
    damage(&file);
    let before = snapshot(&computer.root);

    for args in [
        &["list"][..],
        &["install", "hello"],
        &["upgrade"],
        &["remove", "hello"],
    ] {
        let run = computer.rubrew(args);
        assert_eq!(
            run.err,
            format!(
                "RuBrew stopped: its package database is damaged, and no packages are on the \
                 disk. Delete it and run the command again: {}\n",
                file.display()
            )
        );
        run.ends(1);
        assert_eq!(run.out, "");
        assert!(before == snapshot(&computer.root), "{args:?} made a change");
    }

    // What the sentence says works.
    if file.is_dir() {
        std::fs::remove_dir(&file).unwrap();
    } else {
        std::fs::remove_file(&file).unwrap();
    }
    hello_works(&computer);
}

#[tokio::test]
async fn no_packages_and_the_file_is_text() {
    stops_with_no_packages(|file| std::fs::write(file, "no database ".repeat(1000)).unwrap()).await;
}

#[tokio::test]
async fn no_packages_and_the_second_half_is_cut_off() {
    stops_with_no_packages(|file| {
        let bytes = std::fs::read(file).unwrap();
        std::fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
    })
    .await;
}

#[tokio::test]
async fn no_packages_and_a_folder_is_in_its_place() {
    stops_with_no_packages(|file| {
        std::fs::remove_file(file).unwrap();
        std::fs::create_dir(file).unwrap();
    })
    .await;
}

#[tokio::test]
async fn no_packages_and_a_link_into_a_folder_that_is_gone() {
    stops_with_no_packages(|file| {
        std::fs::remove_file(file).unwrap();
        symlink("gone/zb.sqlite3", file).unwrap();
    })
    .await;
}

#[tokio::test]
async fn no_packages_and_no_damage() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    hello_works(&computer);
    std::fs::remove_file(database(&computer)).unwrap();
    hello_works(&computer);
    std::fs::write(database(&computer), "").unwrap();
    hello_works(&computer);

    let mut other = Connection::open(database(&computer)).unwrap();
    let hold = other
        .transaction_with_behavior(TransactionBehavior::Exclusive)
        .unwrap();
    let list = computer.start(&["list"]);
    std::thread::sleep(Duration::from_secs(1));
    drop(hold);
    let run: Run = list.wait_with_output().unwrap().into();
    run.ends(0);
    assert_eq!(run.err, "");
}
