<img src="assets/logo.svg" width="96" alt="RuBrew logo: a glass of root beer">

# RuBrew

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-24

**Press. Pour. Enjoy. We wash the glass.**

Using RuBrew is like getting a root beer from a self-serve machine. You choose your cup, press once, and enjoy it. Old
versions, downloads and leftovers are our job.

RuBrew is a package manager for macOS and Linux that installs Homebrew packages. It is written in Rust.

> **Nothing to install yet.** RuBrew is at the start: this repository holds the plan, the engine and a first `rubrew`
> command, and no release exists.
> The [roadmap](ROADMAP.md) shows the current step.

## The plan

- **`rubrew`, the command-line program.** It installs, upgrades and removes Homebrew packages in its own folder,
  `/opt/rubrew`. It does not need Homebrew. It can move your packages from Homebrew,
  nanobrew or zerobrew, and it changes the old install only when you say yes.
- **RuBrew for the desktop.** An app built with [GPUI](https://github.com/zed-industries/gpui), for people who like a window more than a terminal.

There will be two downloads:

| Download | For | Contains |
|---|---|---|
| RuBrew CLI | Servers, and people who use only the terminal | The `rubrew` command. No desktop code |
| RuBrew | Desktop computers | The app and the `rubrew` command |

## The name

"Ru" comes from Rust, and "RuBrew" sounds like "root beer".

## Thanks

RuBrew stands on the work of others:

- [Homebrew](https://brew.sh) makes and hosts the packages.
- [zerobrew](https://github.com/zerobrewhq/zerobrew) 0.4.2 (commit 5209478) is the base of the install engine: the folders
  `zb_core`, `zb_io` and `zb_cli`. Its licence is MIT or Apache-2.0, and parts of it come from Homebrew (BSD 2-Clause).
- [nanobrew](https://github.com/justrach/nanobrew) is a guide for app upgrades, rollback and services.

RuBrew is not made by these projects, and it has no link with them.

## Licence

[Apache-2.0](LICENSE). The code from other projects keeps its own licences: see the [notice](NOTICE).

## More

All pages are on the [docs map](docs/README.md).
