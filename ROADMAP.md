# Roadmap

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

What comes next. Each milestone must pass its test before the next one starts.

## Now

**Milestone 1: the safe core.** It starts when the owner says yes.

## Done

**Milestone 0: is zerobrew a good base? Yes.** Build zerobrew, use the folder `/opt/rubrew`, and install jq, git, openssl,
python and php. Each program must run. If this fails, the plan changes.

- Done (2026-12-21, macOS 27, Apple silicon): zerobrew 5209478 builds without changes. 610 of its tests pass, 0 fail,
  and 11 are off by default.
- Done (2026-12-21, same Mac): jq, git, openssl, python and php install into `/opt/rubrew` and run. No installed file
  points to `/opt/homebrew`.
- Done (2026-12-21, Ubuntu 24.04, arm64): the same five packages install and run. One setup step of php failed, because
  of a fault in zerobrew that our folder name brings out. A fix with a test is ready, and php then installs with no error.
- Moved to milestone 1: the compare tests, which need a real `brew`.

## Milestones

| # | Milestone | State |
|---|---|---|
| 0 | Proof of the base | Done |
| 1 | Safe core: one lock, signature check, macOS 27, stop on unknown package formats, no deletion with a damaged database | Next |
| 2 | Command line for people and programs, with JSON | Not started |
| 3 | Safe upgrade, pin, rollback, [self-cleaning](docs/product.md#how-it-cleans-itself) | Not started |
| 4 | First command-line release for macOS and Linux | Not started |
| 5 | First desktop app | Not started |
| 6 | Desktop release with the `rubrew` command inside | Not started |
| 7 | Mac apps (casks) | Not started |
| 8 | Services | Not started |
| 9 | Import from Homebrew and nanobrew | Not started |
| 10 | [Agents](docs/product.md#for-agents): the MCP server | Not started |
| 11 | [Fast Food mode](docs/product.md#fast-food-mode): the sandbox | Not started |

## Open decisions

- Milestones 10 and 11 directly after milestone 4, or after the desktop app. They need no desktop app.
- The first system for the desktop app.
- Intel Macs: in version 1, later, or never.
