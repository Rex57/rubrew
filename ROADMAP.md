# Roadmap

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

What comes next. Each milestone must pass its test before the next one starts.

## Now

**Milestone 0: is zerobrew a good base?** Build zerobrew, use the folder `/opt/rubrew`, and install jq, git, openssl,
python and php. Each program must run. If this fails, the plan changes.

- Done (2026-12-21, macOS 27, Apple silicon): zerobrew 5209478 builds without changes. 610 of its tests pass, 0 fail,
  and 11 are off by default.
- Left: the five packages on macOS, then the same test on Ubuntu 24.04.

## Milestones

| # | Milestone | State |
|---|---|---|
| 0 | Proof of the base | In work |
| 1 | Safe core: one lock, signature check, macOS 27, stop on unknown package formats | Not started |
| 2 | Command line for people and programs, with JSON | Not started |
| 3 | Safe upgrade, pin, rollback | Not started |
| 4 | First command-line release for macOS and Linux | Not started |
| 5 | First desktop app | Not started |
| 6 | Desktop release with the `rubrew` command inside | Not started |
| 7 | Mac apps (casks) | Not started |
| 8 | Services | Not started |
| 9 | Import from Homebrew and nanobrew | Not started |

## Open decisions

- The licence.
- The first system for the desktop app.
- Windows and Intel Macs: in version 1, later, or never.
