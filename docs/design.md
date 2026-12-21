# Design

> Status: draft · Owner: Rex57 · Reviewed: 2026-12-21

How RuBrew looks, moves and speaks. The app is not built yet. What each screen does is in [Product](product.md#the-desktop-app).

## Logo

A tall glass of root beer with foam and a straw: [logo.svg](../assets/logo.svg), and [logo-mono.svg](../assets/logo-mono.svg)
in one colour. No mug, because Homebrew uses one. No round cap with an R, because it would look like the Rust logo.

## Colours

| Name | Value | Use |
|---|---|---|
| Root beer | `#2B1410` | The drink, main buttons, the dark ground of Fizz |
| Vanilla | `#FFEFD2` | Foam, the light ground of Fizz, main buttons in the dark |
| Rust | `#D9622B` | The logo ground |
| Deep rust | `#B3481B` | Something is in progress, a new version, a count |
| Sassafras | `#1F7A4D` | Done, space freed |
| Red | `#B3122B` | Failure or loss, never decoration |

Text on the Fizz ground:

| Text | Light, on `#FFEFD2` | Dark, on `#2B1410` |
|---|---|---|
| Main | `#24130D`, 15.8 to 1 | `#F7EDE4`, 15.0 to 1 |
| Quiet | `#6B4A3A`, 7.0 to 1 | `#D6BBA9`, 9.5 to 1 |
| In progress | `#A63F14`, 5.5 to 1 | `#FF9A63`, 8.3 to 1 |
| Done | `#1B6B43`, 5.7 to 1 | `#7AD6A1`, 9.9 to 1 |
| Failure | `#B3122B`, 6.1 to 1 | `#FF8590`, 7.4 to 1 |

## Two views

The user selects the view in Settings. Both views have the same screens and the same functions.

**Fizz** is the default view.

- Each package is an icon on one flat ground. A package without its own icon gets a tile with two letters and a colour
  that its name decides.
- Lines separate the [groups](product.md#the-desktop-app): Apps, Tools, Fonts and Helpers. The helpers are in one folder.
  A click opens it, and the icons fly out to their places.
- A dock at the bottom holds the screens. It stays sharp and active at all times.
- A click on an icon opens the package: the icon flies to the middle, the other icons turn to frost, and the details
  come up below. A click anywhere, or Escape, sends the icon back.
- A package that is not installed is an empty cup.

**Classic** has a sidebar, lists and a detail pane. The sidebar can close to icons only.

## Motion

| Moment | What moves | Time |
|---|---|---|
| Open or close a package in Fizz | The icon, from its place to the middle and back, with one small bounce | Spring, 420 ms response, damping 0.72 |
| Frost | The sharp icons fade out, and the blurred copies fade in | 180 ms |
| Install or update one package | See "The pour" | Follows the real progress |
| Update all | See "The pour" | Follows the real progress |
| Remove | See "The paper ball" | Follows the real progress, then a fall of 560 ms |
| Selection in a list or the dock | The mark slides to the new place | 280 ms spring, no bounce |
| Details in Classic | They fade in and move 7 px | 180 ms |
| Small sidebar | The width, and the words fade | 280 ms spring, no bounce |
| Space freed | The number counts up once | 600 ms |

### The pour

1. The icon turns grey, or stays an empty cup for a new package.
2. The RuBrew machine comes down from the top edge, and its lever moves.
3. Root beer flows into the icon. The surface has waves and foam, and bubbles rise. The level is the real progress:
   the download is 85%, unpacking goes to 95%, and links go to 100%.
4. The flow stops, the machine goes up, and the colour of the icon comes back with a check mark.

With "Update all" there is no machine. The dot on each icon becomes a turning ring, and all these icons turn grey. The
packages that download now fill up. The others say "Waiting".

### The paper ball

1. The details fade out, and a bin comes up from the bottom edge.
2. The icon is crushed like paper. How far it is crushed is the real progress: deleted files of all files. The text shows
   the numbers.
3. When the last file is gone, the ball falls into the bin. The bin closes and goes down, and the other icons close the
   gap.

### The tray

Fast Food shows its tools on a tray with checked paper. An order fills a cup, as an install does.

- **Keep:** the icon flies to the Installed button in the dock (620 ms).
- **Throw away:** the paper ball.
- **Clear the tray:** a bin comes up in the corner, and the tools hop into it, one after the other (520 ms for each).

### Controls

All controls are flat, and they are the buttons that a package has: "Install", "Try first" and "Remove". No models, no
light and no shadow.

- **On and off:** one button. Dark with "On", or an outline with "Off".
- **Choice:** one button for each value, side by side. The selected one is dark, and the others are an outline.
- One size in Settings: 36 px high, 10 px corners, at least 92 px wide. The right edges are in one line.

The scenes with the machine, the tray and the bin show work that happens now. They are not controls. "Connect your
agents" is the one place where a machine is also the control:

- **Fizz:** the machine of the RuBrew update, one for each agent, with the name of the agent on it. The user pulls the
  handle at the side, or clicks it. The glass fills while RuBrew adds the MCP connection and then the skill, and foam
  means "Connected". Push the handle up, and the glass empties: RuBrew removes both.
- **Classic:** no machine. Settings shows one plain row for each agent, with "Connect" or "Disconnect".

A change of the page or the view closes every open window of the old page. Work that runs goes on.

### Package icons

Homebrew has no icons in its data. RuBrew uses the first one that exists:

1. **An installed Mac app:** the app's own icon, from the app on the disk.
2. **A logo from the list in RuBrew:** one colour, on the RuBrew colour that is nearest to the brand.
3. **The first two letters of the name.**

The logos come with RuBrew. It never loads an icon from a website, because that tells the website what the user looks at.

### Classic lists

- A row has fixed columns: icon, name, size or version, and one quiet word such as "Installed".
- A row has no buttons, except on the Fast Food tray. The details at the right hold the buttons, always in the same place
  under the name.
- The title, the rows and the right edge of each screen start and end on the same lines.

### The mop

It is always in the right corner of the bottom line. It stands still when there is nothing to do, and moves while RuBrew
cleans or checks. After the work, the "freed" label appears next to it.

### RuBrew updates itself

- **The user starts it:** the whole app turns to frost, a glass lands with two small bounces, and the machine fills it.
  Then the foam rises, and "Restart" and "Later" appear.
- **By itself:** no big scene. A small glass fills in place of the mop. When it is full, a small window asks for the
  restart.

### When work is slow

- The work starts at once. An animation never makes it wait.
- The ball moves a little at all times, so a slow remove never looks stuck.
- No news from the engine for 3 seconds: the text says what RuBrew waits for.
- The user can close the view at any time. The work goes on, and the bottom line shows it.

For this, the engine must report bytes during a download, and the number of deleted files during a remove.

### Rules

- A movement can turn around at any moment, from its current place.
- Search results never move.
- With "reduce motion", everything changes at once.
- GPUI has no blur filter. RuBrew prepares one blurred copy of each icon and keeps it. This works because the ground is
  one flat colour, so the ground must stay flat.

## Words

- Main line: "Press. Pour. Enjoy. We wash the glass."
- The story: "Using RuBrew is like getting a root beer from a self-serve machine. You choose your cup, press once, and
  enjoy it. Old versions, downloads and leftovers are our job."
- For developers: "It cleans up after itself."
- We write short and plain. We say only numbers that we measured. We thank Homebrew, zerobrew and nanobrew, and we never
  make fun of them.
