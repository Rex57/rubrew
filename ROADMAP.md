# Roadmap

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

What comes next. Each milestone must pass its test before the next one starts.

## Now

**Milestone 0: is zerobrew a good base?** Build zerobrew, use the folder `/opt/rubrew`, and install jq, git, openssl,
python and php. Each program must run. If this fails, the plan changes.

- Done (2026-12-21, macOS 27, Apple silicon): zerobrew 5209478 builds without changes. 610 of its tests pass, 0 fail,
  and 11 are off by default.
- Done (2026-12-21, same Mac): jq, git, openssl, python and php install into `/opt/rubrew` and run. No installed file
  points to `/opt/homebrew`.
- Left: the same test on Ubuntu 24.04, and the compare tests, which need a real `brew`.

## Milestones

| # | Milestone | State |
|---|---|---|
| 0 | Proof of the base | In work |
| 1 | Safe core: one lock, signature check, macOS 27, stop on unknown package formats, no deletion with a damaged database | Not started |
| 2 | Command line for people and programs, with JSON | Not started |
| 3 | Safe upgrade, pin, rollback, [self-cleaning](docs/product.md#how-it-cleans-itself) | Not started |
| 4 | First command-line release for macOS and Linux | Not started |
| 5 | First desktop app | Not started |
| 6 | Desktop release with the `rubrew` command inside | Not started |
| 7 | Mac apps (casks) | Not started |
| 8 | Services | Not started |
| 9 | Import from Homebrew and nanobrew | Not started |
| 10 | [Agents](docs/product.md#for-agents): the MCP server | Not started |
| 11 | [Playgrounds](docs/product.md#playgrounds-proposal) | Proposal |

## Open decisions

- Playgrounds: yes or no. If yes, milestones 10 and 11 can come directly after milestone 4, because they need no
  desktop app.
- The first system for the desktop app.
- Intel Macs: in version 1, later, or never.
