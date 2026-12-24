//! A fake Homebrew server, and the real `rubrew` program in a folder of its own.
#![allow(dead_code)] // each test file uses a part of it

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{RSA_PSS_SHA512, RsaKeyPair};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// The builds of a normal package: one for each system that the tests run on.
const TAGS: &[&str] = &[
    "arm64_tahoe",
    "arm64_sequoia",
    "arm64_sonoma",
    "sonoma",
    "x86_64_linux",
    "arm64_linux",
];

#[derive(Clone)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub needs: Vec<String>,
    /// How long the server waits before it sends the package.
    pub delay: Duration,
    /// The server answers the download with an error.
    pub broken: bool,
    /// The list has only its source, no ready-made package.
    pub source_only: bool,
    /// The systems that it has a build for.
    pub builds: Vec<String>,
    /// The placement value in the list.
    pub cellar: String,
    /// More files in the package: a path, what is in it, and its mode.
    pub files: Vec<(String, Vec<u8>, u32)>,
    /// Links in the package: a path and its target.
    pub links: Vec<(String, String)>,
    /// More keys of its entry in the list.
    pub listed: Vec<(String, Value)>,
}

/// A package with one program, which prints its name and version.
pub fn package(name: &str, version: &str) -> Package {
    Package {
        name: name.into(),
        version: version.into(),
        needs: Vec::new(),
        delay: Duration::ZERO,
        broken: false,
        source_only: false,
        builds: TAGS.iter().map(|tag| tag.to_string()).collect(),
        cellar: ":any_skip_relocation".into(),
        files: Vec::new(),
        links: Vec::new(),
        listed: Vec::new(),
    }
}

impl Package {
    pub fn needs(mut self, name: &str) -> Self {
        self.needs.push(name.into());
        self
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn broken(mut self) -> Self {
        self.broken = true;
        self
    }

    pub fn source_only(mut self) -> Self {
        self.source_only = true;
        self
    }

    pub fn builds(mut self, tags: &[&str]) -> Self {
        self.builds = tags.iter().map(|tag| tag.to_string()).collect();
        self
    }

    pub fn cellar(mut self, placement: &str) -> Self {
        self.cellar = placement.into();
        self
    }

    pub fn file(self, path: &str, content: impl Into<Vec<u8>>) -> Self {
        self.file_with_mode(path, content, 0o755)
    }

    pub fn file_with_mode(mut self, path: &str, content: impl Into<Vec<u8>>, mode: u32) -> Self {
        self.files.push((path.into(), content.into(), mode));
        self
    }

    pub fn link(mut self, path: &str, target: &str) -> Self {
        self.links.push((path.into(), target.into()));
        self
    }

    pub fn listed(mut self, key: &str, value: Value) -> Self {
        self.listed.push((key.into(), value));
        self
    }

    /// With a setup step, which makes the file `setup-result` in the folder of
    /// RuBrew. It waits while a file `hold` is there, and fails when `fail` is.
    /// The file `setup-runs` is there while it runs.
    pub fn setup(self) -> Self {
        const SETUP: &str = "#!/bin/sh
            cd \"$1\" && touch setup-runs || exit 1
            trap 'rm setup-runs' EXIT
            while [ -e hold ]; do kill -0 $PPID 2>/dev/null || exit 1; sleep 0.05; done
            [ ! -e fail ] && touch setup-result";
        self.file("libexec/setup", SETUP).listed(
            "post_install_steps",
            json!([{
                "type": "run",
                "command": { "base": "prefix", "path": "libexec/setup" },
                "args": ["{{HOMEBREW_PREFIX}}"],
            }]),
        )
    }

    pub fn url_path(&self) -> String {
        format!("/bottles/{}-{}.tar.gz", self.name, self.version)
    }

    fn archive(&self) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let program = format!("#!/bin/sh\necho {} {}\n", self.name, self.version);
        let program = (format!("bin/{}", self.name), program.into_bytes(), 0o755);
        for (path, content, mode) in [&program].into_iter().chain(&self.files) {
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(*mode);
            let path = format!("{}/{}/{path}", self.name, self.version);
            tar.append_data(&mut header, path, content.as_slice())
                .unwrap();
        }
        for (path, target) in &self.links {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            let path = format!("{}/{}/{path}", self.name, self.version);
            tar.append_link(&mut header, path, target).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn entry(&self, server: &str) -> Value {
        if self.source_only {
            return json!({
                "name": self.name,
                "versions": { "stable": self.version },
                "dependencies": self.needs,
                "bottle": {},
                "urls": { "stable": {
                    "url": format!("{server}/source.tar.gz"),
                    "checksum": sha256(b"source"),
                }},
                "ruby_source_path": "Formula/x.rb",
            });
        }
        let digest = sha256(&self.archive());
        let files: serde_json::Map<String, Value> = self
            .builds
            .iter()
            .map(|tag| {
                let build = json!({
                    "cellar": self.cellar,
                    // The same file for each system. The tag shows which one was chosen.
                    "url": format!("{server}{}?{tag}", self.url_path()),
                    "sha256": digest,
                });
                (tag.clone(), build)
            })
            .collect();
        let mut entry = json!({
            "name": self.name,
            "versions": { "stable": self.version },
            "dependencies": self.needs,
            "bottle": { "stable": { "files": files } },
        });
        for (key, value) in &self.listed {
            entry[key] = value.clone();
        }
        entry
    }
}

/// The key that a test build of rubrew also trusts, and its id.
pub fn test_key() -> RsaKeyPair {
    RsaKeyPair::from_pkcs8(include_bytes!("test-key.der")).unwrap()
}
pub const TEST_KEY_ID: &str = "rubrew-test";

/// A signed list as Homebrew writes it: PS512 over the text as it is.
pub fn sign(payload: &str, protected: Value, key_id: &str, key: &RsaKeyPair) -> Value {
    let protected = BASE64_URL_SAFE_NO_PAD.encode(protected.to_string());
    let mut signature = vec![0; key.public_modulus_len()];
    key.sign(
        &RSA_PSS_SHA512,
        &SystemRandom::new(),
        format!("{protected}.{payload}").as_bytes(),
        &mut signature,
    )
    .unwrap();
    json!({
        "payload": payload,
        "signatures": [{
            "protected": protected,
            "header": { "kid": key_id },
            "signature": BASE64_URL_SAFE_NO_PAD.encode(signature),
        }],
    })
}

/// The first part of each good signature.
pub fn protected() -> Value {
    json!({ "alg": "PS512", "b64": false, "crit": ["b64"] })
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub struct Computer {
    pub server: MockServer,
    /// The folder of RuBrew. It does not exist at the start.
    pub root: PathBuf,
    pub home: PathBuf,
    dir: TempDir,
}

pub struct Run {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Computer {
    /// A computer with nothing installed, and a server that offers `packages`.
    pub async fn new(packages: &[Package]) -> Self {
        let dir = TempDir::new().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir(&home).unwrap();
        let computer = Self {
            server: MockServer::start().await,
            root: dir.path().join("rubrew"),
            home,
            dir,
        };
        computer.serve(packages).await;
        computer
    }

    /// Replace what the server offers, and forget the requests until now.
    pub async fn serve(&self, packages: &[Package]) {
        let list = sign(&self.list(packages), protected(), TEST_KEY_ID, &test_key());
        self.serve_list(packages, list.to_string()).await;
    }

    /// The text of the package list, not signed.
    pub fn list(&self, packages: &[Package]) -> String {
        let server = self.server.uri();
        let list: Vec<Value> = packages.iter().map(|p| p.entry(&server)).collect();
        json!(list).to_string()
    }

    /// Like `serve`, with `file` in the place of the signed list.
    pub async fn serve_list(&self, packages: &[Package], file: String) {
        self.server.reset().await;
        Mock::given(path("/api/formula.jws.json"))
            .respond_with(ResponseTemplate::new(200).set_body_string(file))
            .mount(&self.server)
            .await;
        for package in packages {
            let answer = if package.broken {
                ResponseTemplate::new(404)
            } else {
                ResponseTemplate::new(200)
                    .set_body_bytes(package.archive())
                    .set_delay(package.delay)
            };
            Mock::given(path(package.url_path()))
                .respond_with(answer)
                .mount(&self.server)
                .await;
        }
    }

    /// A `rubrew` command, ready to start.
    pub fn command(&self, args: &[&str]) -> Command {
        self.command_of(Path::new(env!("CARGO_BIN_EXE_rubrew")), args)
    }

    /// The same with another build of `rubrew`.
    pub fn command_of(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .env("HOME", &self.home)
            .env("TZ", "UTC")
            .env("RUBREW_ROOT", &self.root)
            .env(
                "RUBREW_API_URL",
                format!("{}/api/formula", self.server.uri()),
            );
        command
    }

    pub fn rubrew(&self, args: &[&str]) -> Run {
        self.command(args).output().unwrap().into()
    }

    /// Start a command, and go on while it runs.
    pub fn start(&self, args: &[&str]) -> Child {
        self.command(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Start a command, and kill it hard when `ready`.
    pub fn kill_when(&self, args: &[&str], ready: impl Fn() -> bool) {
        let mut child = self.start(args);
        wait_until(ready);
        child.kill().unwrap();
        child.wait().unwrap();
    }

    pub fn database(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.root.join("db/zb.sqlite3")).unwrap()
    }

    /// The number of notes about a change that did not end.
    pub fn unfinished(&self) -> i64 {
        self.database()
            .query_row("SELECT COUNT(*) FROM unfinished", [], |row| row.get(0))
            .unwrap()
    }

    /// The database never ends a command that makes this `change` to a table.
    pub fn hold_database(&self, change: &str) {
        self.database()
            .execute_batch(&format!(
                "CREATE VIEW endless AS WITH RECURSIVE n(i) AS
                     (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n;
                 CREATE TRIGGER hold BEFORE {change}
                     BEGIN SELECT COUNT(*) FROM endless; END;"
            ))
            .unwrap();
    }

    pub fn release_database(&self) {
        self.database()
            .execute_batch("DROP TRIGGER hold; DROP VIEW endless")
            .unwrap();
    }

    /// Like `rubrew`, and the command must end with 0.
    #[track_caller]
    pub fn ok(&self, args: &[&str]) -> Run {
        let run = self.rubrew(args);
        run.ends(0);
        run
    }

    /// What an installed program prints, or `None` when it is not there.
    pub fn program(&self, name: &str) -> Option<String> {
        let output = Command::new(self.root.join("bin").join(name))
            .output()
            .ok()?;
        Some(String::from_utf8(output.stdout).unwrap().trim().into())
    }

    /// The versions of a package on the disk.
    pub fn kegs(&self, name: &str) -> Vec<String> {
        names_in(&self.root.join("Cellar").join(name))
    }

    pub async fn requests(&self) -> Vec<Request> {
        self.server.received_requests().await.unwrap()
    }

    /// Wait until the server got a request for `package`.
    pub async fn wait_for_download(&self, package: &Package) {
        let start = Instant::now();
        while !self
            .requests()
            .await
            .iter()
            .any(|r| r.url.path() == package.url_path())
        {
            assert!(start.elapsed() < Duration::from_secs(20), "no download");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Make the stored package list older than its normal life: it is then from
    /// 1970-01-01 00:16.
    pub fn age_list(&self) {
        rusqlite::Connection::open(self.root.join("cache/signed-list.sqlite"))
            .unwrap()
            .execute(
                "UPDATE index_meta SET value = '1000' WHERE key = 'fetched_at'",
                [],
            )
            .unwrap();
    }
}

impl Run {
    /// The command must have ended with `code`. If not, the test shows all that it said.
    #[track_caller]
    pub fn ends(&self, code: i32) {
        let Self { out, err, .. } = self;
        assert_eq!(self.code, Some(code), "\noutput: {out}\nerrors: {err}");
    }
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        Self {
            code: output.status.code(),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

/// A fault ends the test after some time.
#[track_caller]
pub fn wait_until(ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(20), "not ready");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The limit for an answer that must come at once. The slowest one took 0.7 s,
/// beside a build that used the whole computer.
pub const FAST: Duration = Duration::from_secs(3);

/// Wait until the command says that it waits for another one. What it says
/// after that stays for the caller.
#[track_caller]
pub fn says_it_waits(child: &mut Child) {
    let start = Instant::now();
    let mut line = String::new();
    // With no buffer, so that the later text stays.
    BufReader::with_capacity(1, child.stderr.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(
        line,
        "Another RuBrew command is running. RuBrew waits for it. Press Ctrl-C to stop waiting.\n"
    );
    assert!(start.elapsed() < FAST);
}

/// The names in a folder, sorted. A missing folder is empty.
pub fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Each file, folder and link in `folder`, with what is in it.
pub fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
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
