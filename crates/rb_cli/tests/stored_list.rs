//! The stored package list is only a copy: damage to it must not stop RuBrew.

mod support;

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use support::{Computer, Package, Run, TEST_KEY_ID, names_in, package, protected, sign, test_key};

const DAMAGED: &str = "RuBrew's copy of the package list was damaged. RuBrew removed it. \
                       Run the command again.\n";

fn stored(computer: &Computer) -> PathBuf {
    computer.root.join("cache/signed-list.sqlite")
}

/// A computer with hello, and a server that also has two.
async fn with_hello() -> Computer {
    let computer = Computer::new(&[package("hello", "1.0"), package("two", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    computer
}

#[tokio::test]
async fn a_stored_list_that_is_gone_or_cannot_be_opened_is_replaced() {
    for state in ["missing", "text", "half", "start"] {
        println!("{state}");
        let damage = |computer: &Computer| {
            let file = stored(computer);
            let bytes = std::fs::read(&file).unwrap();
            match state {
                "missing" => std::fs::remove_file(&file).unwrap(),
                "text" => std::fs::write(&file, "no database ".repeat(1000)).unwrap(),
                "half" => std::fs::write(&file, &bytes[..bytes.len() / 2]).unwrap(),
                _ => std::fs::write(&file, &bytes[..50]).unwrap(),
            }
            // From a command that stopped in the middle. It belongs to the old file.
            std::fs::write(file.with_extension("sqlite-journal"), "old").unwrap();
        };
        let computer = with_hello().await;

        damage(&computer);
        let list = computer.ok(&["list"]);
        assert_eq!((list.out.as_str(), list.err.as_str()), ("hello 1.0\n", ""));

        damage(&computer);
        let install = computer.ok(&["install", "two"]);
        assert_eq!(install.err, "");
        assert_eq!(computer.program("two").unwrap(), "two 1.0");

        damage(&computer);
        let remove = computer.ok(&["remove", "two"]);
        assert_eq!(remove.err, "");
        assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
        assert_eq!(
            names_in(&computer.root.join("cache")),
            ["blobs", "signed-list.sqlite", "tmp"]
        );
    }
}

#[tokio::test]
async fn a_stored_list_that_is_busy_is_not_deleted() {
    let computer = with_hello().await;
    let before = std::fs::read(stored(&computer)).unwrap();
    let mut other = rusqlite::Connection::open(stored(&computer)).unwrap();
    let hold = other
        .transaction_with_behavior(rusqlite::TransactionBehavior::Exclusive)
        .unwrap();

    let run = computer.rubrew(&["list"]);

    assert_eq!(run.code, Some(1), "{}", run.out);
    assert!(run.err.contains("locked"), "{}", run.err);
    drop(hold);
    assert!(before == std::fs::read(stored(&computer)).unwrap());
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
}

#[tokio::test]
async fn a_folder_in_the_place_of_the_stored_list_is_not_deleted() {
    let computer = with_hello().await;
    let file = stored(&computer);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    std::fs::write(file.join("mine"), "text").unwrap();

    for args in [&["list"][..], &["install", "two"], &["remove", "hello"]] {
        let run = computer.rubrew(args);
        assert_eq!(run.code, Some(1));
        assert_eq!(
            run.err.matches(file.to_str().unwrap()).count(),
            1,
            "{}",
            run.err
        );
    }
    assert_eq!(names_in(&file), ["mine"]);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
}

/// The other command may use the file, so `list` works without it.
#[tokio::test]
async fn a_damaged_list_is_not_deleted_while_another_command_runs() {
    let slow = package("slow", "1.0").delay(Duration::from_secs(20));
    let computer = Computer::new(std::slice::from_ref(&slow)).await;
    let mut install = computer
        .command(&["install", "slow"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    computer.wait_for_download(&slow).await;
    std::fs::write(stored(&computer), "no database ".repeat(1000)).unwrap();

    assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");

    assert!(
        std::fs::read(stored(&computer))
            .unwrap()
            .starts_with(b"no database")
    );
    install.kill().unwrap();
    install.wait().unwrap();
    computer.ok(&["list"]);
    assert!(
        std::fs::read(stored(&computer))
            .unwrap()
            .starts_with(b"SQLite")
    );
}

/// A second command waits for the permit while `change` works on the stored
/// list. Gives what that command said after it waited.
async fn after_a_wait(computer: &Computer, args: &[&str], change: impl Fn(&Computer)) -> Run {
    let lock = std::fs::File::create(computer.root.join("locks/install.lock")).unwrap();
    lock.lock().unwrap();
    let mut second = computer
        .command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut waits = String::new();
    BufReader::with_capacity(1, second.stderr.as_mut().unwrap())
        .read_line(&mut waits)
        .unwrap();
    assert!(waits.starts_with("Another RuBrew command"), "{waits}");
    change(computer);
    drop(lock);
    second.wait_with_output().unwrap().into()
}

#[tokio::test]
async fn a_command_that_waited_uses_the_list_that_is_there_then() {
    let computer = with_hello().await;
    let good = std::fs::read(stored(&computer)).unwrap();
    // What the second command opens has zeros, and is old.
    computer.age_list();
    let mut bytes = std::fs::read(stored(&computer)).unwrap();
    let page = 2 * 4096;
    bytes[page..].fill(0);
    std::fs::write(stored(&computer), bytes).unwrap();

    let run = after_a_wait(&computer, &["install", "two"], |computer| {
        std::fs::remove_file(stored(computer)).unwrap();
        std::fs::write(stored(computer), &good).unwrap();
    })
    .await;

    assert_eq!((run.code, run.err.as_str()), (Some(0), ""));
    assert_eq!(computer.program("two").unwrap(), "two 1.0");
    assert!(good == std::fs::read(stored(&computer)).unwrap());
}

#[tokio::test]
async fn a_list_that_is_damaged_during_a_wait_is_replaced() {
    let computer = with_hello().await;
    computer.age_list();
    let run = after_a_wait(&computer, &["install", "two"], |computer| {
        std::fs::remove_file(stored(computer)).unwrap();
        std::fs::write(stored(computer), "no database ".repeat(1000)).unwrap();
    })
    .await;
    assert_eq!((run.code, run.err.as_str()), (Some(0), ""));

    // Damage that shows only when the list is used.
    computer.age_list();
    let run = after_a_wait(&computer, &["upgrade"], |computer| {
        let mut bytes = std::fs::read(stored(computer)).unwrap();
        bytes[2 * 4096..].fill(0);
        std::fs::remove_file(stored(computer)).unwrap();
        std::fs::write(stored(computer), bytes).unwrap();
    })
    .await;
    assert_eq!((run.code, run.err.as_str()), (Some(1), DAMAGED));
    assert_eq!(computer.ok(&["upgrade"]).err, "");
}

#[tokio::test]
async fn a_list_that_was_damaged_before_a_wait_is_replaced_after_it() {
    let computer = with_hello().await;
    std::fs::write(stored(&computer), "no database ".repeat(1000)).unwrap();
    let run = after_a_wait(&computer, &["install", "two"], |_| {}).await;
    assert_eq!((run.code, run.err.as_str()), (Some(0), ""));
    assert!(
        std::fs::read(stored(&computer))
            .unwrap()
            .starts_with(b"SQLite")
    );
}

/// hello and jq in the middle of a long list.
fn long_list() -> Vec<Package> {
    let filler = |n: i32| package(&format!("filler-{n}"), "1.0").source_only();
    let mut all: Vec<Package> = (0..1500).map(filler).collect();
    all.extend([package("hello", "1.0"), package("jq", "1.0")]);
    all.extend((1500..3000).map(filler));
    all
}

/// Writes zeros over the middle half of the stored list.
fn zero_the_middle(computer: &Computer) {
    let mut bytes = std::fs::read(stored(computer)).unwrap();
    let pages = bytes.len() / 4096;
    bytes[pages / 4 * 4096..pages * 3 / 4 * 4096].fill(0);
    std::fs::write(stored(computer), bytes).unwrap();
}

fn says_damaged_one_time(computer: &Computer, args: &[&str]) {
    let run = computer.rubrew(args);
    assert_eq!(run.err, DAMAGED);
    assert_eq!(run.code, Some(1));
    assert!(!stored(computer).exists());
    assert_eq!(computer.ok(args).err, "");
}

#[tokio::test]
async fn damage_in_the_middle_of_the_stored_list_is_not_a_missing_package() {
    let computer = Computer::new(&[]).await;
    let list = sign(
        &computer.list(&long_list()),
        protected(),
        TEST_KEY_ID,
        &test_key(),
    );
    let packages = [package("hello", "1.0"), package("jq", "1.0")];
    computer.serve_list(&packages, list.to_string()).await;
    computer.ok(&["install", "hello"]);

    zero_the_middle(&computer);
    says_damaged_one_time(&computer, &["install", "jq"]);
    assert_eq!(computer.program("jq").unwrap(), "jq 1.0");

    zero_the_middle(&computer);
    says_damaged_one_time(&computer, &["upgrade"]);

    // The damage shows when a newer list is stored.
    computer.age_list();
    zero_the_middle(&computer);
    says_damaged_one_time(&computer, &["upgrade"]);
}

/// SQLite sees no fault in the text of a long entry.
#[tokio::test]
async fn damage_inside_an_entry_is_found_too() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    let mut list: Value = serde_json::from_str(&computer.list(&packages)).unwrap();
    list[0]["desc"] = "x".repeat(20_000).into();
    let list = sign(&list.to_string(), protected(), TEST_KEY_ID, &test_key());
    computer.serve_list(&packages, list.to_string()).await;
    computer.ok(&["install", "hello"]);
    let mut bytes = std::fs::read(stored(&computer)).unwrap();
    let text = bytes
        .windows(100)
        .position(|part| part == [b'x'; 100])
        .unwrap();
    bytes[text..text + 100].fill(0);
    std::fs::write(stored(&computer), bytes).unwrap();

    says_damaged_one_time(&computer, &["upgrade"]);
}
