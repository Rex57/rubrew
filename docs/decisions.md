# Decisions

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

A log, newest entry on top. Old entries keep their words. Open decisions are in the [roadmap](../ROADMAP.md).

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
