//! One change at a time: what two commands at the same time do.

mod support;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use support::{Computer, Package, Run, TEST_KEY_ID, names_in, package, protected, sign, test_key};
use zb_io::{Installer, create_signed_installer};

const WAITS: &str =
    "Another RuBrew command is running. RuBrew waits for it. Press Ctrl-C to stop waiting.\n";

/// Long enough to start a second command while the first one downloads.
const SLOW: Duration = Duration::from_secs(3);
/// For a command that the test stops itself. A fault ends the test after this time.
const NEVER: Duration = Duration::from_secs(20);

fn start(computer: &Computer, args: &[&str]) -> Child {
    piped(&mut computer.command(args))
}

fn piped(command: &mut Command) -> Child {
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Start an install, and come back when it is in the middle of its work.
async fn start_install(computer: &Computer, package: &Package) -> Child {
    let child = start(computer, &["install", &package.name]);
    computer.wait_for_download(package).await;
    child
}

/// The command must say within one second that it waits.
fn says_it_waits(child: &mut Child) {
    let start = Instant::now();
    let mut line = Vec::new();
    // With no buffer, so that the later text stays for `end`.
    BufReader::with_capacity(1, child.stderr.as_mut().unwrap())
        .read_until(b'\n', &mut line)
        .unwrap();
    assert_eq!(String::from_utf8(line).unwrap(), WAITS);
    assert!(start.elapsed() < Duration::from_secs(1));
}

fn end(child: Child) -> Run {
    child.wait_with_output().unwrap().into()
}

fn end_well(child: Child) -> Run {
    let run = end(child);
    assert_eq!(run.code, Some(0), "{}{}", run.out, run.err);
    run
}

fn kill_hard(mut child: Child) {
    child.kill().unwrap();
    child.wait().unwrap();
}

/// The list, the folders and the links show the same packages: `expected`.
fn agree(computer: &Computer, expected: &[(&str, &str)]) {
    let list: String = expected.iter().map(|(n, v)| format!("{n} {v}\n")).collect();
    let list = if list.is_empty() {
        "No packages are installed.\n".into()
    } else {
        list
    };
    assert_eq!(computer.ok(&["list"]).out, list);
    let names: Vec<&str> = expected.iter().map(|(name, _)| *name).collect();
    for folder in ["Cellar", "bin", "opt"] {
        assert_eq!(names_in(&computer.root.join(folder)), names, "{folder}");
    }
    for (name, version) in expected {
        assert_eq!(computer.kegs(name), [*version]);
        assert_eq!(computer.program(name).unwrap(), format!("{name} {version}"));
    }
}

/// Each file, folder and link in `folder`, with what is in it.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let content = if path.is_symlink() {
            let target = std::fs::read_link(&path).unwrap();
            target.into_os_string().into_encoded_bytes()
        } else if path.is_dir() {
            all.append(&mut snapshot(&path));
            Vec::new()
        } else {
            std::fs::read(&path).unwrap()
        };
        all.insert(path, content);
    }
    all
}

#[tokio::test]
async fn the_second_command_says_that_it_waits_and_then_works() {
    let slow = package("slow", "1.0").delay(SLOW);
    let computer = Computer::new(&[slow.clone(), package("hello", "1.0")]).await;
    let first = start_install(&computer, &slow).await;

    let mut second = start(&computer, &["install", "hello"]);
    says_it_waits(&mut second);

    end_well(first);
    assert_eq!(end_well(second).err, "", "it says so one time");
    agree(&computer, &[("hello", "1.0"), ("slow", "1.0")]);
}

#[tokio::test]
async fn list_answers_while_an_install_runs() {
    let slow = package("slow", "1.0").delay(NEVER);
    let computer = Computer::new(&[slow.clone(), package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    let first = start_install(&computer, &slow).await;

    let list = computer.ok(&["list"]);

    assert_eq!(list.out, "hello 1.0\n");
    assert_eq!(list.err, "");
    kill_hard(first);
}

#[tokio::test]
async fn install_then_remove_of_the_same_package() {
    let hello = package("hello", "1.0").delay(SLOW);
    let computer = Computer::new(std::slice::from_ref(&hello)).await;
    let install = start_install(&computer, &hello).await;

    let mut remove = start(&computer, &["remove", "hello"]);
    says_it_waits(&mut remove);

    end_well(install);
    assert_eq!(end_well(remove).out, "Removed hello.\n");
    agree(&computer, &[]);
}

#[tokio::test]
async fn remove_then_install_of_the_same_package() {
    let computer = Computer::new(&[package("first", "1.0"), package("hello", "1.0")]).await;
    computer.ok(&["install", "first", "hello"]);
    // A full pipe stops the remove at its first message: hello is still there.
    let (mut reader, mut writer) = std::io::pipe().unwrap();
    let stdout = writer.try_clone().unwrap();
    std::thread::spawn(move || writer.write_all(&[b' '; 1 << 20]).unwrap());
    let mut remove = computer
        .command(&["remove", "first", "hello"])
        .stdout(stdout)
        .spawn()
        .unwrap();
    let begin = Instant::now();
    while computer.program("first").is_some() {
        assert!(begin.elapsed() < Duration::from_secs(20), "no remove");
        std::thread::sleep(Duration::from_millis(10));
    }

    let mut install = start(&computer, &["install", "hello"]);
    says_it_waits(&mut install);
    assert_eq!(computer.program("hello").unwrap(), "hello 1.0");

    std::io::copy(&mut reader, &mut std::io::sink()).unwrap();
    assert!(remove.wait().unwrap().success());
    assert!(end_well(install).out.contains("Installed hello"));
    agree(&computer, &[("hello", "1.0")]);
}

#[tokio::test]
async fn install_then_upgrade() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    let app = package("app", "1.0").delay(SLOW);
    computer
        .serve(&[package("hello", "2.0"), app.clone()])
        .await;
    computer.age_list();
    let install = start_install(&computer, &app).await;

    let mut upgrade = start(&computer, &["upgrade"]);
    says_it_waits(&mut upgrade);

    end_well(install);
    assert!(
        end_well(upgrade)
            .out
            .contains("Upgraded hello from 1.0 to 2.0.")
    );
    agree(&computer, &[("app", "1.0"), ("hello", "2.0")]);
}

#[tokio::test]
async fn upgrade_then_install() {
    let computer = Computer::new(&[package("hello", "1.0")]).await;
    computer.ok(&["install", "hello"]);
    let new = package("hello", "2.0").delay(SLOW);
    computer.serve(&[new.clone(), package("app", "1.0")]).await;
    computer.age_list();
    let upgrade = start(&computer, &["upgrade", "hello"]);
    computer.wait_for_download(&new).await;

    let mut install = start(&computer, &["install", "app", "hello"]);
    says_it_waits(&mut install);

    end_well(upgrade);
    let install = end_well(install).out;
    assert!(
        install.contains("hello 2.0 is already installed."),
        "{install}"
    );
    agree(&computer, &[("app", "1.0"), ("hello", "2.0")]);
}

#[tokio::test]
async fn two_installs_of_one_package_install_it_once() {
    for _ in 0..5 {
        let hello = package("hello", "1.0").delay(Duration::from_millis(300));
        let computer = Computer::new(&[hello]).await;

        // Also the first use of the folder, by both.
        let both = [(); 2].map(|()| start(&computer, &["install", "hello"]));

        let both = both.map(|child| end_well(child).out);
        let installs = both.iter().filter(|out| out.contains("Installed hello"));
        assert_eq!(installs.count(), 1, "{both:?}");
        assert!(both.contains(&"hello 1.0 is already installed.\n".to_string()));
        assert_eq!(computer.requests().await.len(), 2, "one list, one package");
        agree(&computer, &[("hello", "1.0")]);
    }
}

#[tokio::test]
async fn ctrl_c_ends_the_wait() {
    let slow = package("slow", "1.0").delay(NEVER);
    let computer = Computer::new(&[slow.clone(), package("hello", "1.0")]).await;
    let first = start_install(&computer, &slow).await;
    let before = snapshot(&computer.root);
    // As in a terminal: Ctrl-C goes to the shell and to the command, and the
    // shell gives the exit code.
    let rubrew = computer.command(&["install", "hello"]);
    let mut shell = Command::new("sh");
    shell
        .args(["-c", "trap : INT; \"$0\" install hello; exit $?"])
        .arg(rubrew.get_program())
        .envs(rubrew.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .process_group(0);
    let mut second = piped(&mut shell);
    says_it_waits(&mut second);

    let ctrl_c = Instant::now();
    Command::new("kill")
        .args(["-INT", "--", &format!("-{}", second.id())])
        .status()
        .unwrap();
    let second = end(second);

    assert!(ctrl_c.elapsed() < Duration::from_secs(1));
    assert_eq!(second.code, Some(130));
    assert_eq!(second.out + &second.err, "");
    assert!(before == snapshot(&computer.root), "something changed");
    kill_hard(first);
}

#[tokio::test]
async fn a_killed_command_does_not_block_the_next_one() {
    let slow = package("slow", "1.0").delay(NEVER);
    let computer = Computer::new(&[slow.clone(), package("hello", "1.0")]).await;
    let first = start_install(&computer, &slow).await;
    let mut second = start(&computer, &["install", "hello"]);
    says_it_waits(&mut second);

    kill_hard(first);

    end_well(second);
    agree(&computer, &[("hello", "1.0")]);
}

// The routes of the engine, each with the permit in another process.

fn engine(computer: &Computer) -> Installer {
    let server = format!("{}/api/formula", computer.server.uri());
    create_signed_installer(&computer.root, &computer.root, 4, Some(server), "test").unwrap()
}

/// Runs `route` while another process has the permit. The route must change
/// nothing and must not end until that process does. Gives what it returned.
async fn waits<T: Send + 'static>(
    computer: &Computer,
    packages: &[Package],
    route: impl AsyncFnOnce(&mut Installer) -> T + Send + 'static,
) -> T {
    let slow = package("slow", "1.0").delay(NEVER);
    let served = [packages, std::slice::from_ref(&slow)].concat();
    let mut list: Value = serde_json::from_str(&computer.list(&served)).unwrap();
    for entry in list.as_array_mut().unwrap() {
        entry["post_install_steps"] =
            json!([{ "type": "mkdir_p", "path": { "base": "var", "path": "setup-ran" } }]);
    }
    let list = sign(&list.to_string(), protected(), TEST_KEY_ID, &test_key());
    computer.serve_list(&served, list.to_string()).await;
    computer.age_list();

    let mut installer = engine(computer);
    let holder = start_install(computer, &slow).await;
    let before = snapshot(&computer.root);
    let (done, result) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        done.send(runtime.block_on(route(&mut installer))).unwrap();
    });
    assert!(
        result.recv_timeout(Duration::from_millis(700)).is_err(),
        "the route did not wait"
    );
    assert!(
        before == snapshot(&computer.root),
        "the route made a change"
    );

    kill_hard(holder);
    let result = result.recv_timeout(Duration::from_secs(20)).unwrap();
    thread.join().unwrap();
    result
}

/// A computer with hello 1.0.
async fn with_hello() -> (Computer, Package) {
    let hello = package("hello", "1.0");
    let computer = Computer::new(std::slice::from_ref(&hello)).await;
    computer.ok(&["install", "hello"]);
    (computer, hello)
}

#[tokio::test]
async fn the_install_route_waits() {
    let (computer, hello) = with_hello().await;
    let two = [hello, package("two", "1.0")];
    waits(&computer, &two, async |i| {
        i.install(&["two".into()], true).await
    })
    .await
    .unwrap();
    assert_eq!(computer.program("two").unwrap(), "two 1.0");
}

#[tokio::test]
async fn the_execute_route_waits() {
    let (computer, hello) = with_hello().await;
    let two = [hello, package("two", "1.0")];
    waits(&computer, &two, async |i| {
        let plan = i.plan(&["two".into()]).await.unwrap();
        i.execute(plan, true).await
    })
    .await
    .unwrap();
    assert_eq!(computer.program("two").unwrap(), "two 1.0");
}

#[tokio::test]
async fn the_mac_app_route_waits() {
    let (computer, hello) = with_hello().await;
    let result = waits(&computer, &[hello], async |i| {
        i.install_casks(&["cask:app".into()], true).await
    })
    .await;
    // It is off in rubrew. Without the wait it would say so at once.
    assert!(matches!(
        result,
        Err(zb_core::Error::UnsupportedCask { .. })
    ));
}

#[tokio::test]
async fn the_upgrade_route_waits_and_does_not_block_itself() {
    let (computer, _) = with_hello().await;
    let new = [package("hello", "2.0")];
    waits(&computer, &new, async |i| {
        i.upgrade("hello", false, true, None).await
    })
    .await
    .unwrap();
    assert_eq!(computer.program("hello").unwrap(), "hello 2.0");
    assert_eq!(computer.kegs("hello"), ["2.0"]);
}

#[tokio::test]
async fn the_uninstall_route_waits() {
    let (computer, hello) = with_hello().await;
    waits(&computer, &[hello], async |i| i.uninstall("hello"))
        .await
        .unwrap();
    agree(&computer, &[]);
}

#[tokio::test]
async fn the_cleanup_route_waits() {
    let (computer, hello) = with_hello().await;
    computer.ok(&["remove", "hello"]);
    let removed = waits(&computer, &[hello], async |i| i.gc()).await.unwrap();
    assert_eq!(removed.len(), 1);
}

#[tokio::test]
async fn the_repair_route_waits() {
    let (computer, hello) = with_hello().await;
    let orphan = computer.root.join("Cellar/orphan/1.0");
    std::fs::create_dir_all(&orphan).unwrap();
    let report = engine(&computer).doctor().unwrap();
    waits(&computer, &[hello], async |i| {
        i.repair_until_healthy(report)
    })
    .await
    .unwrap();
    assert!(!orphan.exists());
    agree(&computer, &[("hello", "1.0")]);
}

#[tokio::test]
async fn the_setup_route_waits() {
    let (computer, hello) = with_hello().await;
    waits(&computer, &[hello], async |i| i.post_install("hello").await)
        .await
        .unwrap();
    assert!(computer.root.join("var/setup-ran").is_dir());
}

/// Repair must not work with what was true before the wait.
#[tokio::test]
async fn repair_keeps_a_package_that_came_back_during_the_wait() {
    let (computer, _) = with_hello().await;
    for folder in ["Cellar/hello", "store", "cache/blobs"] {
        std::fs::remove_dir_all(computer.root.join(folder)).unwrap();
    }
    let hello = package("hello", "1.0").delay(SLOW);
    computer.serve(std::slice::from_ref(&hello)).await;
    let mut installer = engine(&computer);
    let report = installer.doctor().unwrap();
    assert_eq!(report.missing_cellar_kegs.len(), 1);
    let install = start_install(&computer, &hello).await;

    installer.repair_until_healthy(report).unwrap();

    end_well(install);
    agree(&computer, &[("hello", "1.0")]);
}
