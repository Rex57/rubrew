//! Install, list, upgrade and remove, as a user sees them.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use support::{Computer, names_in, package};
use wiremock::MockServer;

#[tokio::test]
async fn install_makes_the_program_work_and_list_shows_it() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");

    computer.ok(&["install", "hello"]);

    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    assert_eq!(computer.ok(&["list"]).out, "hello 1.0\n");
    assert!(names_in(&computer.home).is_empty(), "no shell file");

    let again = computer.ok(&["install", "hello"]);
    assert_eq!(again.out, "hello 1.0 is already installed.\n");
}

#[tokio::test]
async fn install_brings_what_the_package_needs() {
    let computer =
        Computer::new(&[package("app", "2.0").needs("lib"), package("lib", "1.1")]).await;

    computer.ok(&["install", "app"]);

    assert_eq!(computer.ok(&["list"]).out, "app 2.0\nlib 1.1\n");
    assert_eq!(computer.program("lib").unwrap(), "lib 1.1");
}

#[tokio::test]
async fn remove_takes_the_program_its_links_and_its_record() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    for word in ["remove", "uninstall"] {
        computer.ok(&["install", "hello"]);

        computer.ok(&[word, "hello"]);

        assert!(names_in(&computer.root.join("bin")).is_empty());
        assert!(names_in(&computer.root.join("opt")).is_empty());
        assert!(names_in(&computer.root.join("Cellar")).is_empty());
        assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");

        let again = computer.rubrew(&[word, "hello"]);
        assert_eq!(again.code, Some(1));
        assert_eq!(again.err, "hello is not installed.\n");
    }
}

#[tokio::test]
async fn upgrade_replaces_the_old_version() {
    let computer = Computer::new(&[package("hello", "1.0"), package("other", "1.0")]).await;
    computer.ok(&["install", "hello", "other"]);
    let nothing = computer.ok(&["upgrade"]);
    assert_eq!(nothing.out, "Everything is up to date.\n");

    computer
        .serve(&[package("hello", "2.0"), package("other", "2.0")])
        .await;
    computer.age_list();

    let one = computer.ok(&["upgrade", "hello"]);
    assert!(
        one.out.contains("Upgraded hello from 1.0 to 2.0."),
        "{}",
        one.out
    );
    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
    assert_eq!(computer.kegs("hello"), ["2.0"]);
    assert_eq!(computer.ok(&["list"]).out, "hello 2.0\nother 1.0\n");

    computer.ok(&["upgrade"]);
    assert_eq!(computer.program("other").unwrap(), "other 2.0");
    assert_eq!(computer.kegs("other"), ["2.0"]);

    let missing = computer.rubrew(&["upgrade", "nosuch"]);
    assert_eq!(missing.code, Some(1));
    assert_eq!(missing.err, "nosuch is not installed.\n");
}

#[tokio::test]
async fn upgrade_of_all_leaves_a_package_with_no_ready_made_build() {
    const NO_TOOL: &str = "RuBrew has no ready-made build of tool for this computer.";
    let old = ["app", "other", "tool"].map(|name| package(name, "1.0"));
    // For tool itself, and for app, which now needs it.
    for left in ["tool", "app"] {
        let computer = Computer::new(&old).await;
        computer.ok(&["install", left, "other"]);
        let app = package("app", "2.0").needs("tool");
        let tool = package("tool", "2.0").source_only();
        computer.serve(&[app, package("other", "2.0"), tool]).await;
        computer.age_list();

        let named = computer.rubrew(&["upgrade", left]);
        assert_eq!(named.code, Some(1));
        assert_eq!(named.err, format!("{NO_TOOL}\n"));

        let all = computer.ok(&["upgrade"]);
        assert_eq!(
            all.err,
            format!("{NO_TOOL} RuBrew leaves {left} as it is.\n")
        );
        assert_eq!(computer.program(left).unwrap(), format!("{left} 1.0"));
        assert_eq!(computer.program("other").unwrap(), "other 2.0");

        let again = computer.ok(&["upgrade"]);
        assert_eq!(again.out, "", "not everything is up to date");
    }
}

#[tokio::test]
async fn homebrews_own_source_is_known_in_any_case() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "Homebrew/core/hello"]);
    computer.ok(&["upgrade", "HOMEBREW/Core/hello"]);
    computer.ok(&["remove", "Homebrew/Core/hello"]);

    let app = computer.rubrew(&["install", "Homebrew/Cask/Firefox"]);
    assert_eq!(
        app.err,
        "RuBrew cannot install cask:Firefox: this version installs no Mac apps.\n"
    );
}

#[tokio::test]
async fn an_unknown_name_is_refused() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;

    let run = computer.rubrew(&["install", "nosuch"]);

    assert_eq!(run.code, Some(1));
    assert_eq!(
        run.err,
        "There is no package named nosuch in Homebrew's list.\n"
    );
}

#[tokio::test]
async fn settings_of_zerobrew_have_no_effect() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    let other_server = MockServer::start().await;
    let other = tempfile::tempdir().unwrap();

    for args in [&["install", "hello"][..], &["upgrade"]] {
        let output = computer
            .command(args)
            .env("ZEROBREW_ROOT", other.path())
            .env("ZEROBREW_PREFIX", other.path())
            .env("ZEROBREW_API_URL", other_server.uri())
            .env("ZEROBREW_API_AUTO_UPDATE_SECS", "0")
            .output()
            .unwrap();
        assert!(output.status.success());
    }

    let requests = computer.requests().await;
    assert_eq!(requests.len(), 2, "one list, one package");
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
    assert!(names_in(other.path()).is_empty());
    assert!(other_server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_folder_that_cannot_be_made_shows_the_sudo_command() {
    let mut computer = Computer::new(&[]).await;
    let locked = computer.home.join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    computer.root = locked.join("rubrew");

    let run = computer.rubrew(&["install", "hello"]);

    assert_eq!(run.code, Some(1));
    let folder = computer.root.display();
    let command = format!("\n  sudo mkdir -p '{folder}' && sudo chown \"$USER\" '{folder}'\n");
    assert!(run.err.contains(&command), "{}", run.err);
    assert_eq!(names_in(&computer.home), ["locked"], "no shell file");
}

#[tokio::test]
async fn an_interrupt_during_a_download_leaves_nothing_behind() {
    let slow = package("hello", "1.0").delay(Duration::from_secs(60));
    let computer = Computer::new(std::slice::from_ref(&slow)).await;
    let mut child = computer
        .command(&["install", "hello"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    computer.wait_for_download(&slow).await;

    Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(!child.wait().unwrap().success());

    assert!(names_in(&computer.root.join("bin")).is_empty());
    assert_eq!(computer.ok(&["list"]).out, "No packages are installed.\n");
    computer.serve(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");
}

#[tokio::test]
async fn a_failed_download_keeps_the_other_package() {
    let computer = Computer::new(&[package("one", "1.0"), package("two", "1.0").broken()]).await;

    let run = computer.rubrew(&["install", "one", "two"]);

    assert_eq!(run.code, Some(1));
    assert!(
        run.err.starts_with("RuBrew could not install two: "),
        "{}",
        run.err
    );
    assert_eq!(computer.program("one").unwrap(), "one 1.0");
    assert_eq!(computer.ok(&["list"]).out, "one 1.0\n");
    assert!(computer.kegs("two").is_empty());
}

#[tokio::test]
async fn each_request_names_rubrew() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;

    computer.ok(&["install", "hello"]);

    let requests = computer.requests().await;
    assert_eq!(requests.len(), 2, "the list and the package");
    for request in requests {
        let agent = request.headers.get("user-agent").unwrap();
        assert_eq!(agent, concat!("rubrew/", env!("CARGO_PKG_VERSION")));
    }
}

#[tokio::test]
async fn no_text_names_the_engine() {
    let mut computer =
        Computer::new(&[package("hello", "1.0"), package("two", "1.0").broken()]).await;
    let mut text = String::new();
    for args in [
        &["--help"][..],
        &["install", "--help"],
        &["list", "--help"],
        &["upgrade", "--help"],
        &["remove", "--help"],
        &["--version"],
        &["list"],
        &["install", "hello"],
        &["install", "hello"],
        &["install", "nosuch"],
        &["install", "two"],
        &["upgrade"],
        &["remove", "hello"],
        &["remove", "hello"],
    ] {
        let run = computer.rubrew(args);
        text += &(run.out + &run.err);
    }
    computer.root = "/dev/null/rubrew".into();
    text += &computer.rubrew(&["list"]).err;

    let text = text.to_lowercase();
    assert!(text.contains("no package named nosuch"), "{text}");
    for word in ["zerobrew", "zb"] {
        assert!(!text.contains(word), "{text}");
    }
}
