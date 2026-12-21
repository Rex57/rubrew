---
name: rubrew
description: Gets command-line tools and apps with RuBrew, first on a safe tray. Use when a command is missing, when a task needs a tool that is not installed, or when you compare tools before one stays.
license: Apache-2.0
compatibility: Needs RuBrew and its MCP server, on macOS or Linux.
metadata:
  status: draft, for RuBrew versions that do not exist yet
---

# RuBrew

RuBrew gets Homebrew packages. A new tool starts on the **tray**: a sandbox that empties itself. The user decides what
leaves the tray and stays on the computer.

## Get a tool

1. **Look.** Call `list`. Done when you know whether a tool for this job is already installed or on the tray.
2. **Choose.** Call `find`, and pick at most three candidates by description and size.
3. **Order.** Call `get` with `place: "sandbox"` for each candidate.
4. **Taste.** Call `run` with the real task, on a copy of a real file. Done when the command ends with code 0 and you
   read its output.
5. **Clear.** Each tool on the tray gets one end:
   - The user needs it again: call `keep` with one sentence that says what for. The user sees that sentence.
   - All others: call `throw_away`.

   Done when `list` shows none of your tools on the tray.

## Which place

| Situation | `place` |
|---|---|
| You need a tool for this task, or you compare tools | `sandbox` |
| The user named the tool and asked to install it | `installed` |
| It is a Mac app: it cannot run on the tray | `installed` |

RuBrew shows the user a question for each `installed` and each `keep`. The call waits for the answer.

## On the tray

- The tool sees one folder. Give files with `files` in `run`, and read the results from the same folder.
- "No such file" for a path in the home folder means that the file is not on the tray yet: add it to `files`.
- Internet is off. When the task needs it, call `run` with `network: true`. The user sees a question.
- The tray empties after 24 hours, or after a restart of the computer. Copy results that must last into the project.

## When the user says no

The answer holds for this task. Continue with the tool on the tray, or with what is installed, and tell the user what
you could not do.

## Without MCP

The same steps work in a terminal: `rubrew list`, `find`, `try`, `run`, `keep` and `throw-away`. Add `--json` for
answers that you parse.
