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

**Fizz** is the first view that a new user sees. "Fizz" is a working name.

- Each package is an icon on one flat ground. A package without its own icon gets a tile with two letters and a colour
  that its name decides.
- Lines separate the [groups](product.md#the-desktop-app): Apps, Tools, Fonts and Helpers. The helpers are in one folder.
  A click opens it, and the icons fly out to their places.
- A dock at the bottom holds the screens. It stays sharp and active at all times.
- A click on an icon opens the package: the icon flies to the middle, the other icons turn to frost, and the details
  come up below. A click anywhere, or Escape, sends the icon back.
- A package that is not installed is an empty cup. During an install the cup fills with its colour, with foam on top.
  The level is the real progress.

**Classic** has a sidebar, lists and a detail pane. The sidebar can close to icons only.

## Motion

| Moment | What moves | Time |
|---|---|---|
| Open or close a package in Fizz | The icon, from its place to the middle and back, with one small bounce | Spring, 420 ms response, damping 0.72 |
| Frost | The sharp icons fade out, and the blurred copies fade in | 180 ms |
| Install | The level in the cup, or the bar in Classic | Follows the real progress |
| Remove | The icon shrinks away, then the others close the gap | 150 ms, then a 280 ms spring |
| Selection in a list or the dock | The mark slides to the new place | 280 ms spring, no bounce |
| Details in Classic | They fade in and move 7 px | 180 ms |
| Small sidebar | The width, and the words fade | 280 ms spring, no bounce |
| Space freed | The number counts up once | 600 ms |

Rules:

- A movement can turn around at any moment, from its current place.
- Search results never move.
- With "reduce motion", everything changes at once.
- GPUI has no blur filter. RuBrew prepares one blurred copy of each icon and keeps it. This works because the ground is
  one flat colour, so the ground must stay flat.

## Words

- Main line: "It cleans up after itself."
- The story: "Press. Pour. Enjoy. We wash the glass." RuBrew is like self-serve root beer. You choose your cup, press
  once, and enjoy it. Old versions, downloads and leftovers are our job.
- We write short and plain. We say only numbers that we measured. We thank Homebrew, zerobrew and nanobrew, and we never
  make fun of them.
