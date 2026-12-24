//! Only a package list with a good signature is used.

mod support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use aws_lc_rs::rsa::KeySize;
use aws_lc_rs::signature::RsaKeyPair;
use serde_json::{Value, json};
use support::{Computer, Run, TEST_KEY_ID, names_in, package, protected, sign, test_key};

const NO_LIST: &str = "Homebrew's package list failed the signature check, and there is no \
                       earlier good list. RuBrew installed nothing.\n";
const OLD_LIST: &str = "Homebrew's new package list failed the signature check. RuBrew uses \
                        the last good list, from 1970-01-01 00:16.\n";

/// The signed list with one byte of its text changed.
fn changed(computer: &Computer, packages: &[support::Package]) -> String {
    let payload = computer.list(packages);
    let mut list = sign(&payload, protected(), TEST_KEY_ID, &test_key());
    list["payload"] = payload.replacen("hello", "hellp", 1).into();
    list.to_string()
}

fn refused(computer: &Computer) {
    for args in [["install", "hello"], ["upgrade", "hello"]] {
        let run = computer.rubrew(&args);
        assert_eq!(run.code, Some(1));
        assert_eq!(run.err, NO_LIST);
        assert!(names_in(&computer.root.join("Cellar")).is_empty());
    }
}

#[tokio::test]
async fn a_changed_list_is_refused() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    computer
        .serve_list(&packages, changed(&computer, &packages))
        .await;
    refused(&computer);

    computer.serve(&packages).await;
    computer.ok(&["install", "hello"]);
}

#[tokio::test]
async fn each_kind_of_bad_signature_is_refused() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    let list = computer.list(&packages);
    let key = test_key();
    let good = sign(&list, protected(), TEST_KEY_ID, &key).to_string();
    let other_key = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
    let encoded = json!({ "alg": "PS512", "b64": true });
    let not_said = json!({ "alg": "PS512" });
    let other_algorithm = json!({ "alg": "RS512", "b64": false });

    for (kind, file) in [
        ("only the text", list.clone()),
        (
            "no signature",
            json!({ "payload": list, "signatures": [] }).to_string(),
        ),
        (
            "unknown key id",
            sign(&list, protected(), "homebrew-2", &key).to_string(),
        ),
        (
            "other algorithm",
            sign(&list, other_algorithm, TEST_KEY_ID, &key).to_string(),
        ),
        (
            "encoded text",
            sign(&list, encoded, TEST_KEY_ID, &key).to_string(),
        ),
        (
            "encoded text by default",
            sign(&list, not_said, TEST_KEY_ID, &key).to_string(),
        ),
        ("cut off", good[..good.len() / 2].to_string()),
        (
            "another key",
            sign(&list, protected(), TEST_KEY_ID, &other_key).to_string(),
        ),
        (
            "another key as Homebrew's",
            sign(&list, protected(), "homebrew-1", &other_key).to_string(),
        ),
    ] {
        println!("{kind}");
        computer.serve_list(&packages, file).await;
        refused(&computer);
    }
}

#[tokio::test]
async fn an_entry_with_no_key_id_does_not_count() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    let good = sign(
        &computer.list(&packages),
        protected(),
        TEST_KEY_ID,
        &test_key(),
    );
    let entry = &good["signatures"][0];
    let mut no_header = entry.clone();
    no_header.as_object_mut().unwrap().remove("header");
    let mut no_id = entry.clone();
    no_id["header"] = json!({});
    let mut empty_id = entry.clone();
    empty_id["header"]["kid"] = "".into();
    let list = |signatures: Value| {
        let mut list = good.clone();
        list["signatures"] = signatures;
        list.to_string()
    };

    for other in [&no_header, &no_id, &empty_id] {
        println!("{other}");
        computer.serve_list(&packages, list(json!([other]))).await;
        refused(&computer);
    }
    for other in [&no_header, &no_id, &empty_id] {
        for both in [json!([entry, other]), json!([other, entry])] {
            println!("{both}");
            computer.serve_list(&packages, list(both)).await;
            computer.ok(&["install", "hello"]);
            // Without a stored list, the next one must be good too.
            computer.ok(&["remove", "hello"]);
            std::fs::remove_file(computer.root.join("cache/signed-list.sqlite")).unwrap();
        }
    }
}

#[tokio::test]
async fn a_bad_new_list_leaves_the_last_good_one_in_use() {
    let old = [package("hello", "1.0"), package("other", "1.0")];
    let computer = Computer::new(&old).await;
    computer.ok(&["install", "other"]);
    let new = [package("hello", "2.0"), package("other", "2.0")];

    // The server keeps the old packages, and its new list is bad.
    computer.serve_list(&old, changed(&computer, &new)).await;
    computer.age_list();
    let run = computer.ok(&["install", "hello"]);
    assert_eq!(run.err, OLD_LIST);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    let run = computer.ok(&["upgrade"]);
    assert_eq!(run.err, OLD_LIST, "the bad list is not remembered as good");
    assert_eq!(run.out, "Everything is up to date.\n");

    computer.serve(&new).await;
    let run = computer.ok(&["upgrade"]);
    assert_eq!(run.err, "");
    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
}

#[tokio::test]
async fn a_server_that_fails_leaves_the_last_good_list_in_use() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    computer.server.reset().await;
    let run = computer.rubrew(&["install", "hello"]);
    assert_eq!(run.code, Some(1));
    assert!(
        run.err
            .starts_with("RuBrew cannot get Homebrew's package list: "),
        "{}",
        run.err
    );

    computer.serve(&packages).await;
    computer.ok(&["install", "hello"]);
    computer.server.reset().await;
    computer.age_list();
    let run = computer.ok(&["upgrade"]);
    assert!(
        run.err
            .ends_with("RuBrew uses the last good list, from 1970-01-01 00:16.\n"),
        "{}",
        run.err
    );
}

#[tokio::test]
async fn a_list_stored_without_a_check_is_not_used() {
    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    computer.ok(&["install", "hello"]);
    computer.ok(&["remove", "hello"]);
    let cache = computer.root.join("cache");
    let list = cache.join("signed-list.sqlite");

    // The cache of zerobrew has another name.
    std::fs::rename(&list, cache.join("api-cache.sqlite")).unwrap();
    computer
        .serve_list(&packages, changed(&computer, &packages))
        .await;
    refused(&computer);

    // The same file with no note of the check.
    std::fs::rename(cache.join("api-cache.sqlite"), &list).unwrap();
    rusqlite::Connection::open(&list)
        .unwrap()
        .execute("DELETE FROM index_meta WHERE key = 'signed_by'", [])
        .unwrap();
    refused(&computer);
}

#[tokio::test]
async fn an_interrupt_while_the_list_is_stored_keeps_the_old_one() {
    let hello = package("hello", "1.0");
    let computer = Computer::new(std::slice::from_ref(&hello)).await;
    computer.ok(&["install", "hello"]);
    computer.ok(&["remove", "hello"]);

    let mut many: Vec<_> = (0..20_000)
        .map(|n| package(&format!("filler-{n}"), "1.0").source_only())
        .collect();
    many.push(package("hello", "2.0"));
    let list = sign(&computer.list(&many), protected(), TEST_KEY_ID, &test_key());
    computer.serve_list(&[], list.to_string()).await;
    computer.age_list();
    let mut child = computer
        .command(&["install", "nosuch"])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // This file is there only while the list changes.
    let journal = computer.root.join("cache/signed-list.sqlite-journal");
    while !journal.exists() {
        assert!(child.try_wait().unwrap().is_none(), "stored too fast");
        std::thread::sleep(Duration::from_micros(200));
    }
    Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    child.wait().unwrap();
    assert!(journal.exists(), "the interrupt came too late");

    computer
        .serve_list(std::slice::from_ref(&hello), "no list".into())
        .await;
    let run = computer.ok(&["install", "hello"]);
    assert_eq!(run.err, OLD_LIST);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
}

#[tokio::test]
async fn the_ways_without_a_signature_are_closed() {
    let computer = Computer::new(&[
        package("hello", "1.0"),
        package("app", "1.0").needs("tool"),
        package("tool", "1.0").source_only(),
    ])
    .await;
    const TAP: &str = "RuBrew cannot install owner/repo/tool: it comes from a third-party \
                       source. This version installs only Homebrew's own packages.\n";
    const APP: &str = "RuBrew cannot install cask:firefox: this version installs no Mac apps.\n";
    const NO_BUILD: &str = "RuBrew has no ready-made build of tool for this computer.\n";
    let expect = |run: Run, text: &str| {
        assert_eq!(run.code, Some(1));
        assert_eq!(run.err, text);
    };

    for (name, text) in [
        (
            "nosuch",
            "There is no package named nosuch in Homebrew's list.\n",
        ),
        ("owner/repo/tool", TAP),
        ("cask:firefox", APP),
        ("homebrew/cask/firefox", APP),
        ("tool", NO_BUILD),
        ("app", NO_BUILD),
    ] {
        expect(computer.rubrew(&["install", name]), text);
        assert!(names_in(&computer.root.join("Cellar")).is_empty());
    }
    let requests = computer.requests().await;
    assert_eq!(requests.len(), 1, "only the list");

    // The same for an upgrade of packages that an older program recorded.
    computer.ok(&["install", "homebrew/core/hello"]);
    let database = rusqlite::Connection::open(computer.root.join("db/zb.sqlite3")).unwrap();
    for name in ["owner/repo/tool", "cask:firefox", "tool"] {
        database
            .execute(
                "INSERT INTO installed_kegs VALUES (?1, '0.9', 'old', 0)",
                [name],
            )
            .unwrap();
    }
    expect(computer.rubrew(&["upgrade", "owner/repo/tool"]), TAP);
    expect(computer.rubrew(&["upgrade", "cask:firefox"]), APP);
    expect(computer.rubrew(&["upgrade", "tool"]), NO_BUILD);
    let new = package("hello", "2.0").needs("tool");
    computer
        .serve(&[new, package("tool", "1.0").source_only()])
        .await;
    computer.age_list();
    database
        .execute("DELETE FROM installed_kegs WHERE name = 'tool'", [])
        .unwrap();
    expect(computer.rubrew(&["upgrade", "hello"]), NO_BUILD);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    assert_eq!(computer.requests().await.len(), 1, "only the list");
}

#[tokio::test]
async fn a_normal_build_refuses_the_test_key() {
    // A target folder of its own: this must not replace the program under test.
    let target = Path::new(env!("CARGO_BIN_EXE_rubrew"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("normal-build");
    let build = Command::new(env!("CARGO"))
        .args(["build", "--locked", "--package", "rb_cli", "--target-dir"])
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(build.success());
    let normal = target.join("debug/rubrew");

    let packages = [package("hello", "1.0")];
    let computer = Computer::new(&packages).await;
    // The list that the test build stored is no good for a normal build either.
    computer.ok(&["install", "hello"]);
    computer.ok(&["remove", "hello"]);
    let list = computer.list(&packages);
    for key_id in [TEST_KEY_ID, "homebrew-1"] {
        let file = sign(&list, protected(), key_id, &test_key()).to_string();
        computer.serve_list(&packages, file).await;
        let run: Run = computer
            .command_of(&normal, &["install", "hello"])
            .output()
            .unwrap()
            .into();
        assert_eq!(run.code, Some(1));
        assert_eq!(run.err, NO_LIST);
        assert!(names_in(&computer.root.join("Cellar")).is_empty());
    }

    let key = include_str!("../../../zb_io/src/network/test-key.pem");
    let key = key.lines().nth(1).unwrap().as_bytes();
    let holds_key = |program: &Path| {
        let program = std::fs::read(program).unwrap();
        program.windows(key.len()).any(|part| part == key)
    };
    assert!(holds_key(Path::new(env!("CARGO_BIN_EXE_rubrew"))));
    assert!(!holds_key(&normal));
}
