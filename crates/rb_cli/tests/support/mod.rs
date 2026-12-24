//! A fake Homebrew server, and the real `rubrew` program in a folder of its own.
#![allow(dead_code)] // each test file uses a part of it

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// One tag for each system that the tests run on.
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
}

/// A package with one program, which prints its name and version.
pub fn package(name: &str, version: &str) -> Package {
    Package {
        name: name.into(),
        version: version.into(),
        needs: Vec::new(),
        delay: Duration::ZERO,
        broken: false,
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

    fn url_path(&self) -> String {
        format!("/bottles/{}-{}.tar.gz", self.name, self.version)
    }

    fn archive(&self) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let program = format!("#!/bin/sh\necho {} {}\n", self.name, self.version);
        let mut header = tar::Header::new_gnu();
        header.set_size(program.len() as u64);
        header.set_mode(0o755);
        let file = format!("{0}/{1}/bin/{0}", self.name, self.version);
        tar.append_data(&mut header, file, program.as_bytes())
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap()
    }

    fn entry(&self, server: &str) -> Value {
        let build = json!({
            "cellar": ":any_skip_relocation",
            "url": format!("{server}{}", self.url_path()),
            "sha256": sha256(&self.archive()),
        });
        let files: serde_json::Map<String, Value> = TAGS
            .iter()
            .map(|tag| (tag.to_string(), build.clone()))
            .collect();
        json!({
            "name": self.name,
            "versions": { "stable": self.version },
            "dependencies": self.needs,
            "bottle": { "stable": { "files": files } },
        })
    }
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
        self.server.reset().await;
        let list: Vec<Value> = packages
            .iter()
            .map(|package| package.entry(&self.server.uri()))
            .collect();
        Mock::given(path("/api/formula.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(list))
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
        let mut command = Command::new(env!("CARGO_BIN_EXE_rubrew"));
        command
            .args(args)
            .env("HOME", &self.home)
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

    /// Like `rubrew`, and the command must end with 0.
    pub fn ok(&self, args: &[&str]) -> Run {
        let run = self.rubrew(args);
        assert_eq!(run.code, Some(0), "{args:?}: {}{}", run.out, run.err);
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

    /// Make the stored package list older than its normal life.
    pub fn age_list(&self) {
        rusqlite::Connection::open(self.root.join("cache/api-cache.sqlite"))
            .unwrap()
            .execute(
                "UPDATE index_meta SET value = '1000' WHERE key = 'fetched_at'",
                [],
            )
            .unwrap();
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
