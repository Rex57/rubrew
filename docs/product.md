# Product

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

What RuBrew is for, what it promises, and what it does not do. Nothing here is released yet. The order of the work is in
the [roadmap](../ROADMAP.md).

## In one sentence

RuBrew installs Homebrew packages on macOS and Linux, and it removes old versions and downloads by itself.

## The problem

Package managers for Homebrew packages keep old versions, downloads and extra copies. The user must remember commands
such as `cleanup` and `doctor`. The disk fills up when the user forgets them.

## Who it is for

- People who install tools and apps on a Mac or a Linux computer, and do not want to maintain the package manager.
- People who run servers and want one small command-line program.

## What we promise

| Promise | What it means |
|---|---|
| **Clean** | One package, one copy. The download goes away after the install. The old version goes away when the new one works |
| **Easy** | A normal user never needs a cleanup or repair command |
| **Small** | The folder holds the packages, one package list, and the user's own data |
| **Fast** | We say a number only after we measure it |
| **Secure** | Each download has a checksum check. Before the first release, RuBrew also checks Homebrew's signature on the package list |

## How it cleans itself

1. After each install, upgrade or remove, RuBrew deletes what that change left behind.
2. At most once a day it does one more check, after a command or when the app is idle. There is no background service.
3. It never deletes a version that still runs, a pinned package, the user's data, or settings that the user changed.
4. If its own database looks empty or damaged, it deletes nothing.
5. To go back to an old command-line version, it downloads that version again. For a Mac app it keeps the old version for
   7 days.

## Where things are

Packages, the database and the `rubrew` program are in `/opt/rubrew`. It is a normal folder, not a container: programs in
it run like all other programs on the computer. These things must be outside:

- one line in the shell file, so that the terminal finds the programs
- Mac apps, in `/Applications`
- files for services that start by themselves
- settings of the desktop app

One remove command will delete all of them. It asks about the apps first and shows what stays.

## Systems

| System | Command line | Desktop app |
|---|---|---|
| macOS on Apple silicon | Yes | Yes |
| Linux, x86_64 and arm64 | Yes | Yes |
| Windows | Only inside WSL 2 | No |
| macOS on Intel | Not decided | Not decided |

Mac apps (casks) work only on macOS.

## The desktop app

Four screens: Installed, Updates, Discover and Storage, plus Settings. The user selects one of [two views](design.md#two-views): icons or lists. There is no Doctor screen and no
Cleanup screen, because RuBrew does that work. "Needs" and "Used by" on each package replace the tree and leaves commands.

Installed packages are in groups. Homebrew's data has no categories, so the groups use only facts that RuBrew knows:

| Group | What is in it |
|---|---|
| Apps | Mac apps (casks) that the user installed |
| Tools | Terminal packages that the user installed |
| Fonts | Fonts that the user installed |
| Helpers | Packages that came because another package needs them. They stay in one closed folder |

RuBrew removes a helper when no package needs it. If the user installs a helper by name, it moves to Tools and stays.
For this, RuBrew records for each package whether the user asked for it.

The app is written in Rust with GPUI and gpui-kit. It starts the `rubrew` program and shows its result.

## For agents

An AI agent can ask RuBrew for a package through MCP, and no person types a command. RuBrew gives the agent clear
answers: what is installed, what a package does, how large it is, and what went wrong.

| The agent can | The user must say yes |
|---|---|
| Search, and read about packages | No |
| Try a tool in a playground | No |
| Keep a tool on the computer | Yes, in the app or the terminal. The user can allow single packages for always |
| Remove a tool that the user chose | Yes |

RuBrew asks the user itself. It does not depend on the agent program to ask.

## Playgrounds (proposal)

A playground is a place to try tools before they stay.

- **For a test:** the agent gets a tool in a playground and runs it there. A tool in a playground can write only in the
  playground folder, and it cannot read the user's files. Then the user or the agent keeps it or throws it away.
- **For a project:** a folder lists the tools that it needs. Work in that folder sees only these tools, and the tools of
  the system itself.
- **It cleans itself:** a test playground goes away after 24 hours, or the next time RuBrew runs after a restart. One
  button in the app removes all of them.

Limits: only commands that run through RuBrew are protected. Mac apps do not work in a playground.

## What RuBrew does not do

- It does not make packages. Homebrew makes and hosts them.
- It does not change a Homebrew, nanobrew or zerobrew install.

## Words

| Word | Meaning |
|---|---|
| Package | A tool or a library for the terminal. Homebrew calls it a formula |
| App (cask) | A desktop app for macOS |
| Keg | One installed version of one package, in its own folder |
| Helper | A package that is there only because another package needs it. Homebrew calls it a dependency |
| Leaves | Packages that no other package needs. RuBrew says "chosen by you" |
| Tree | The list of packages that one package needs |
