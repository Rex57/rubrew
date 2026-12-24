# Product

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-24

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
2. Once a day it does one more check and repairs what it can: [the daily check](#the-daily-check).
3. It never deletes a version that still runs, a pinned package, the user's data, or settings that the user changed.
4. If its own database looks empty or damaged, it deletes nothing.
5. To go back to an old command-line version, it downloads that version again. For a Mac app it keeps the old version for
   7 days.

## The daily check

macOS or Linux starts `rubrew` once a day. It checks, repairs, and stops. No RuBrew program runs all the time.

| Problem | What RuBrew does |
|---|---|
| A link is broken, and its package is good | It makes the link again |
| A link is broken, and its package is gone | It deletes the link |
| Files of a package are missing | It downloads the same version again and checks it |
| A setup step failed | It runs the step again |
| Work stopped in the middle | It finishes the work or takes it back |
| A repair needs a different version | It asks first, unless automatic updates are on |
| The database is damaged | It changes nothing and tells the user |

- The rules of [how it cleans itself](#how-it-cleans-itself) also apply here.
- If another RuBrew command works at that moment, the check does not wait. It tries again the next day.
- With the desktop app it is on from the start, and one switch in Settings turns it off. On a server it is off until the
  user turns it on. RuBrew then checks only after its own commands.

## How the user knows that all is well

There is no doctor command. RuBrew checks after each change, and once a day: every package starts, every link is right, no
leftovers, and the database is healthy.

- **`rubrew status`** shows the last check and each repair in the terminal.
- **A small mop** in the corner of the app shows that RuBrew cleans or checks. A click shows the steps and the last
  check.
- A fault that RuBrew can repair: it repairs it, and says so there.
- A fault that it cannot repair: the package shows it in one sentence, with one button.

## When the window closes

The app shows the work, and the `rubrew` program does it. So the work does not need the window.

| The user | What happens |
|---|---|
| Closes the window, and nothing runs | The app ends. Only the daily check starts later |
| Closes the window during work | RuBrew asks: finish in the background, or stop safely. "Finish" is the default |
| Opens the app again during that work | It shows the work at its real level |
| Kills only the app | The work goes on to its end |
| Kills everything, or the power fails | The next start of RuBrew finishes the work or takes it back. The old version stays until the new one works |

## How RuBrew updates itself

1. The new version downloads in the background, and RuBrew checks its signature.
2. **The command-line program** changes at once: the next command uses the new version.
3. **The app needs a restart.** A running program cannot change its own code. RuBrew asks, and the user can choose
   "Later". The restart takes about a second, and the app opens at the same place.
4. Work that runs now goes on during the restart.

"Update RuBrew by itself" is a setting. It is off at the start. When a package manager such as RuBrew itself or `apt`
installed the app, that package manager updates it.

## Moving from another brew

`rubrew migrate` finds the other brews on the computer and installs the same packages in RuBrew. It reads their folders,
so it works also when their command is broken or gone.

| Other brew | What it records | What RuBrew keeps |
|---|---|---|
| Homebrew | Packages, apps, pins, and which packages the user chose | All of it |
| nanobrew | Packages, apps and pins | The same. A package that no other package needs counts as chosen by the user |
| zerobrew | Packages only | The packages. "Chosen by the user" works as for nanobrew |
| wax, stout | They install into Homebrew's folder | What RuBrew finds in that folder |

1. RuBrew shows what it found, and what it cannot move, with the reason.
2. The user says yes. RuBrew downloads each package again. It never copies program files, because the old folder's name is
   inside them.
3. It checks that each package starts, and puts its own programs first in the terminal.
4. The old brew stays as it is. At the end, RuBrew asks whether to remove the old packages. "Keep" is the default.

- **A stop in the middle is safe:** the next `rubrew migrate` goes on with the packages that are missing.
- **Data of a service,** such as a database, is copied and never moved. RuBrew stops the old service first, and it asks
  before that.
- **Mac apps** stay in `/Applications`. RuBrew takes over their updates, with no new download.
- One folder can have two names: nanobrew can own `/opt/homebrew`. RuBrew counts it once.

The [roadmap](../ROADMAP.md) shows when each part comes: tools first, then services, Mac apps and third-party sources.

## Where things are

Packages, the database and the `rubrew` program are in `/opt/rubrew`. It is a normal folder, not a container: programs in
it run like all other programs on the computer. These things must be outside:

- one line in the shell file, so that the terminal finds the programs
- Mac apps, in `/Applications`
- files for services that start by themselves, and for the daily check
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

Four screens: Installed, Discover, Fast Food and Storage, plus Settings. Installed has a button that shows only the
packages with an update. The user selects one of [two views](design.md#two-views): icons or lists. There is no Doctor screen and no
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

An AI agent can ask RuBrew for a package through MCP, and no person types a command. For each package, the agent
selects a place:

| | Sandbox (Fast Food mode) | Installed |
|---|---|---|
| For | A test, or one task | A tool that stays |
| What the tool can reach | Only its own folder | The same as every other tool |
| Does the user have to say yes? | No | Yes, in the app or the terminal. The user can allow single packages for always |
| When it goes away | By itself | When the user removes it |

The sandbox is the default. RuBrew asks the user itself. It does not depend on the agent program to ask.

The MCP server has few tools, with short answers:

| Tool | What it does |
|---|---|
| `find` | Searches packages: name, size, what it does |
| `get` | Gets a package. `place` is `sandbox` or `installed` |
| `run` | Runs a command in the sandbox and gives back its output. The agent can add files, and ask for internet |
| `keep` | Asks the user to move a tool from the sandbox to the installed tools |
| `throw_away` | Deletes one tool, or everything, from the sandbox |
| `list` | Shows what is installed and what is in the sandbox |

### MCP and a skill

"Connect your agents" in Settings finds the agents on the computer. The user connects each one by itself, and RuBrew
gives it two things:

- **The MCP connection:** the tools in the table above.
- **A skill:** [skills/rubrew/SKILL.md](../skills/rubrew/SKILL.md) (a draft). It teaches the way to work: look first, try in
  the sandbox, keep one, and throw away the rest.

The connection alone works, because each tool describes itself. The skill makes the agent use the sandbox by habit. The
agent reads the full skill only when it needs a tool. To disconnect an agent removes both, and nothing else in its
settings.

## Fast Food mode

Order. Eat. We clean the table. Fast Food is the name of the sandbox in the app. Agents and people can use it: "Try
first" is next to "Install".

- A tool on the tray is in the RuBrew folder, but it is not linked. So other programs do not find it.
- It runs in a sandbox of the system. It can write only in the sandbox folder. It cannot read the user's files. Internet
  is off, and the user can allow it for one tool.
- **Keep** links the tool. There is no second download.
- **Throw away** deletes one tool. **Clear the tray** deletes all of them.
- It cleans itself: a tool goes away after 24 hours, or the next time RuBrew runs after a restart.

Limits: only commands that run through RuBrew are in the sandbox. Mac apps do not work there.

Later: a project folder can have its own list of tools. It uses the same parts, but the tools stay as long as the list
names them.

## What RuBrew does not do

- It does not make packages. Homebrew makes and hosts them.
- It does not change a Homebrew, nanobrew or zerobrew install, unless the user says yes to that in a
  [migration](#moving-from-another-brew).

## Words

| Word | Meaning |
|---|---|
| Package | A tool or a library for the terminal. Homebrew calls it a formula |
| App (cask) | A desktop app for macOS |
| Keg | One installed version of one package, in its own folder |
| Helper | A package that is there only because another package needs it. Homebrew calls it a dependency |
| Leaves | Packages that no other package needs. RuBrew says "chosen by you" |
| Tree | The list of packages that one package needs |
