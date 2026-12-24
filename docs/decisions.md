# Decisions

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-24

A log, newest entry on top. Old entries keep their words. Open decisions are in the [roadmap](../ROADMAP.md).

## D19. The engine is a copy of zerobrew, with an untouched copy on its own branch (2026-12-24)

The branch `zerobrew` holds the exact files of zerobrew 5209478, and no change of ours goes there. A newer zerobrew is one
new commit on that branch, and then a normal merge. Files that we left out (website, results, release scripts, workflows)
come back as merge conflicts when zerobrew changes them: delete them again. `install.sh` stays, because two of
zerobrew's tests run it.
**Why:** we can take later fixes of zerobrew, and each change of ours is easy to see.

## D18. Services come before the desktop app, and eight missing functions are in the roadmap (2026-12-24)

New in the [roadmap](../ROADMAP.md): Brewfile, shell setup with completions, reinstall, a choice of the active version,
`rubrew status`, update and remove of RuBrew itself, and third-party sources. Services moved from place 8 to place 5.
**Why:** `services` is 3% of all Homebrew runs (30 days to 2026-12-22), and 14 of the 200 tools that people install most
can run as a service. Servers need them, and servers have no desktop app.
**Not in version 1:** `vulns`, `version-install`, and the name `brew` for scripts.

## D17. Migration from every other brew, in parts (2026-12-24)

`rubrew migrate` reads Homebrew, nanobrew and zerobrew. The rules are in
[Product](product.md#moving-from-another-brew). The tools move with the first release. Services, Mac apps and third-party
sources move when RuBrew can handle them.
**Why with the first release:** almost every new user comes from another brew.
**Why RuBrew reads the folders:** zerobrew's own `migrate` needs a working `brew` command, and it moves no apps.

## D16. A daily check and repair, started by the system (2026-12-24)

This changes the earlier rule "no background service". The rules are in [Product](product.md#the-daily-check).
**Why:** without it, RuBrew finds a broken package only when the user starts RuBrew.
**Why not a program that always runs:** it uses memory all day, and one check a day is enough.

## D15. Logos come with RuBrew, from a list checked by hand (2026-12-21)

The source is Simple Icons (3,478 logos in version 16.41.0). About 44 of the 100 tools that people install most from
Homebrew have a logo there. The order of the sources is in [Design](design.md#package-icons).
**Why by hand:** a name alone gives wrong logos. "delta" in that set is the airline, not the tool.
**Rules:** the logos belong to their owners, and some have their own licence. RuBrew names the sources on a credits page,
uses no logo that forbids commercial use, and removes a logo when its owner asks.

## D14. No Updates screen (2026-12-21)

Installed has a button that shows only the packages with an update, and "Update all" is next to it.
**Why:** a second screen with the same packages gives nothing new.

## D13. Closing the window does not stop the work (2026-12-21)

The `rubrew` program does the work, and the app only shows it. The rules are in
[Product](product.md#when-the-window-closes). A small mop shows cleaning and checks.
**Why:** a user must never fear that a closed window breaks an install, and must always see what runs.

## D12. An agent gets the MCP connection and a skill; the app restarts for its own update (2026-12-21)

**Why both for the agent:** the connection gives the tools, and the skill gives the habit to try first and clean up.
**Why a restart:** a compiled app cannot change its own running code. Zed, which also uses GPUI, works in the same way:
it loads the update in the background and then asks for a restart.

## D11. Fast Food mode: try a tool in a sandbox (2026-12-21)

An agent selects the sandbox or a normal install for each package. The sandbox is called Fast Food in the app: order,
eat, and RuBrew cleans up. A tool list for each project comes later.
**Why:** an agent can test tools with no risk for the user's files and no leftovers. Other tools already have a list for
each project, but we found none with "try, then keep or throw away" in an app.

## D10. AI agents can use RuBrew (2026-12-21)

RuBrew has an MCP server, so an agent can get a package without a typed command. RuBrew asks the user before a package
stays on the computer.
**Why:** agents need tools all the time. Homebrew has an MCP server too, so RuBrew must give more than a copy of its
commands: safe trials, and one place where the user sees and decides.

## D9. The icon view is "Fizz", and it is the default (2026-12-21)

The main line is "Press. Pour. Enjoy. We wash the glass." An update looks like a root beer that fills the icon, and a
remove looks like a paper ball that falls into a bin. The details are in [Design](design.md#motion).
**Why:** the name, the text and the motion tell the same story, and each motion shows real progress.

## D8. Two views: icons first, Classic second (2026-12-21)

The app opens with an icon view, like the home screen of a phone. The list view stays as "Classic".
**Why:** other package apps all look the same. The icon view must feel fresh, and people who like lists keep them.

## D7. Logo, colours and main line (2026-12-21)

The logo is the root beer float. The colours come from the glass: root beer, vanilla and rust. The details are in
[Design](design.md).
**Why:** one picture says the name, and it does not look like Homebrew's mug or the Rust logo.

## D6. RuBrew cleans itself (2026-12-21)

The user never needs a cleanup or repair command. The rules are in [Product](product.md#how-it-cleans-itself).
**Why:** old versions and downloads that stay on the disk are the owner's main problem with other tools.

## D5. The licence is Apache-2.0 (2026-12-21)

RuBrew uses Apache-2.0. Code that comes from another project keeps its own licence notice. No code comes from AGPL or
GPL projects.
**Why:** it lets everybody use the code, and it fits the licences of zerobrew (MIT or Apache-2.0), nanobrew and GPUI
(both Apache-2.0).

## D4. The name is RuBrew (2026-12-21)

The project is RuBrew, the command is `rubrew`, and the folder is `/opt/rubrew`. Older entries use the first
working name, RustBrew.
**Why:** other projects already use "RustBrew". The new name was free on GitHub, crates.io and Homebrew on this day, and
the folder fits the limit of 13 characters on Apple silicon.

## D3. Start with one test (2026-12-21)

The first step is milestone 0 only: zerobrew with the folder `/opt/rustbrew` and five packages.
**Why:** it is small, and it tests the largest assumption. If it fails, little work is lost.

## D2. One command-line program, two downloads (2026-12-21)

The server download holds only the command-line program. The desktop download holds the GPUI app and the same
command-line program.
**Why:** a server must not download desktop code, and a desktop user can still use the terminal.

## D1. A new repository (2026-12-21)

RustBrew has its own repository, apart from Nanobrew UI.
**Why:** it is a different product with its own engine. Nanobrew UI controls `nb`.
