#!/usr/bin/env python3
"""The docs gate: are the repo's Markdown pages still clean? Standard library only.

    python3 -I check_docs.py [repo]       report, exit 1 on any failure
    python3 -I check_docs.py --selftest   plant each failure in a scratch repo and see it caught

The kiss-housekeeping skill keeps the master copy (its scripts/ folder). A repo runs its own
copy (tools/check_docs.py) with its CONFIG filled in. Everything but CONFIG stays the same as
the master: the skill's Upkeep (U1) copies the whole master over the project's copy, then puts
the project's CONFIG assignment (the last one) back.

The kind of a page comes from its path, so a script and a person read it the same way:
  history  under a history folder (archive/): not checked
  record   a path part starts with a date (YYYY-MM-DD): kept as written, linked from an index
  log      listed in CONFIG["logs"]: append-only, old entries keep their words
  agent    an agent or tool file (CLAUDE.md, .claude/...): links and names checked, and the size of
           CLAUDE.md, AGENTS.md and GEMINI.md (a warning over CONFIG agent_lines lines or 32 KiB)
  living   everything else: kept true, has a status line, linked from the map
"""
import ast, datetime, fnmatch, hashlib, os, re, subprocess, sys, tempfile, urllib.parse

CONFIG = {
    "map": "docs/README.md",             # routes every reader; links every living page
    "front_door": "README.md",           # links the map
    "history": ["archive/"],
    "logs": ["CHANGELOG.md", "docs/decisions.md"],
    "agent_files": ["CLAUDE.md", "*/CLAUDE.md", "AGENTS.md", "*/AGENTS.md", "GEMINI.md", "*/GEMINI.md",
                    ".claude/*", ".kiss/*", "skills/*"],
    "glossary": "docs/reference/glossary.md",   # its table with an "Old names" column feeds the names check
    "ignore": ["*node_modules/*", "LICENSE-*.md"],
    "stale_days": 120,                   # a living page not reviewed for this long is a warning
    "agent_lines": 200,                  # CLAUDE.md, AGENTS.md or GEMINI.md longer than this is a warning
}

TEST_CONFIG = dict(                       # the selftest's own, in keyword form: no edit of CONFIG can match it
    map="docs/README.md", front_door="README.md", history=["archive/"],
    logs=["CHANGELOG.md", "docs/decisions.md"], agent_files=["CLAUDE.md", "*/CLAUDE.md", ".claude/*"],
    glossary="docs/reference/glossary.md", ignore=[], stale_days=120,
)

# ---- shared reading (inventory.py and move_docs.py import these) ----------------------------

DATED = re.compile(r"^\d{4}-\d{2}-\d{2}")
LINK = re.compile(r"\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)")
FENCE = re.compile(r"^(```|~~~)[^\n]*\n.*?^\1[^\n]*$", re.S | re.M)
SPAN = re.compile(r"`[^`\n]+`")
STATUS = re.compile(r"^> Status: (current|draft|deprecated) · Owner: ([^·\n]+?) · Reviewed: (\d{4}-\d{2}-\d{2})\s*$", re.M)


def tracked(repo, *globs, config=CONFIG):
    """Files git tracks, plus new ones it does not ignore: the tree as the next commit will see it."""
    out = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", *(globs or ("*.md",))], cwd=repo,
                         capture_output=True, text=True, check=True).stdout.splitlines()
    return [p for p in out if os.path.isfile(os.path.join(repo, p))
            and not any(fnmatch.fnmatch(p, g) for g in config["ignore"])]


def config_node(tree):
    """The CONFIG a parsed gate's functions use: its last `CONFIG = ...` assignment before the first
    def (their default arguments bind it there; a later one changes nothing)."""
    first_def = next((n.lineno for n in tree.body if isinstance(n, (ast.FunctionDef, ast.ClassDef))), float("inf"))
    return [n for n in tree.body if isinstance(n, ast.Assign) and n.lineno < first_def
            and any(isinstance(t, ast.Name) and t.id == "CONFIG" for t in n.targets)][-1]


def use_project_config(repo):
    """A project's own gate (tools/check_docs.py) holds its CONFIG: use it here, read as a literal (the
    file is never run). CONFIG is updated in place, because tracked() and kind() bind it as their
    default argument."""
    path = os.path.join(repo, "tools", "check_docs.py")
    if not os.path.isfile(path):
        return
    try:
        tree = ast.parse(open(path, encoding="utf-8").read(), path)
        CONFIG.update(ast.literal_eval(config_node(tree).value))
    except (SyntaxError, IndexError, ValueError, TypeError) as e:
        sys.exit("%s: cannot read its CONFIG as a literal dict (%s)" % (path, type(e).__name__))


def kind(path, config=CONFIG):
    if any(path.startswith(h) for h in config["history"]):
        return "history"
    if any(fnmatch.fnmatch(path, p) for p in config["agent_files"]):
        return "agent"
    if path in config["logs"]:
        return "log"
    if any(DATED.match(part) for part in path.split("/")):
        return "record"
    return "living"


def blank_fences(text):
    return FENCE.sub(lambda m: "\n" * m.group(0).count("\n"), text)


def prose(text):
    """Fenced blocks and code spans blanked: identifiers in code are not prose."""
    return SPAN.sub(lambda m: " " * len(m.group(0)), blank_fences(text))


def links(path, text):
    """[(line, raw target, repo-relative path or None for a URL or an anchor)] of each inline link."""
    out = []
    for n, line in enumerate(blank_fences(text).splitlines(), 1):
        for m in LINK.finditer(line):
            raw = m.group(1)
            if re.match(r"^[a-zA-Z][\w+.-]*:", raw) or raw.startswith("#"):
                out.append((n, raw, None))
                continue
            target = raw.split("#", 1)[0].split("?", 1)[0]
            base = "" if target.startswith("/") else os.path.dirname(path)
            out.append((n, raw, os.path.normpath(os.path.join(base, target.lstrip("/")))))
    return out


def anchors(text):
    """The anchors a page offers: each heading's slug (a repeat gets -1, -2...), and each
    <a name=...> or id=. The slug: the heading's text, lower case, punctuation dropped, a space a hyphen."""
    out, seen = set(), {}
    for line in blank_fences(text).splitlines():
        m = re.match(r"^ {0,3}#{1,6}\s+(.*?)\s*#*\s*$", line)
        if m:
            h = re.sub(r"<[^>]+>", "", re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", m.group(1)))
            s = re.sub(r"[^\w\- ]", "", h.lower()).replace(" ", "-")
            out.add(s if s not in seen else "%s-%d" % (s, seen[s]))
            seen[s] = seen.get(s, 0) + 1
        out.update(re.findall(r"""<a\s+(?:name|id)=["']([^"']+)["']""", line))
    return out


def exists(target, every):
    """A path git has, or a folder that holds one: an empty folder left on disk does not count."""
    return target in every or any(f.startswith(target.rstrip("/") + "/") for f in every)


def old_names(repo, config=CONFIG):
    """[(current name, compiled pattern, as written)] from the glossary table's "Old names" column.
    A term written /like this/ is a regex; any other term matches as a whole word."""
    path = os.path.join(repo, config["glossary"])
    if not os.path.isfile(path):
        return []
    out, cols = [], None
    for line in open(path, encoding="utf-8"):
        row = line.strip()
        cells = ([c.strip().replace("\\|", "|") for c in re.split(r"(?<!\\)\|", row[1:-1] if row.endswith("|") else row[1:])]
                 if row.startswith("|") else None)      # a \| inside a cell is a pipe, not a column
        if not cells:
            cols = None
            continue
        low = [c.lower() for c in cells]
        if "old names" in low:
            cols = (0, low.index("old names"))
            continue
        if cols is None or set(cells[0]) <= set("-: "):
            continue
        name = re.sub(r"[*`]", "", cells[cols[0]]).strip()
        for term in cells[cols[1]].split(","):          # so a regex term holds no comma
            term = term.strip().strip("`")
            if not term or term in ("-", "—"):
                continue
            rx = term[1:-1] if len(term) > 2 and term[0] == term[-1] == "/" else r"(?<![\w-])" + re.escape(term) + r"(?![\w-])"
            out.append((name, re.compile(rx), term))
    return out


# ---- the gate --------------------------------------------------------------------------------

def check(repo, config=CONFIG, today=None):
    """(failures, warnings, counts). Each failure is (check, path, detail)."""
    today = today or datetime.date.today()
    files = tracked(repo, config=config)
    every = set(tracked(repo, "*", config=config))
    kinds = {p: kind(p, config) for p in files}
    text = {p: open(os.path.join(repo, p), encoding="utf-8", errors="replace").read() for p in files}
    fail, warn = [], []
    linked_from = {p: set() for p in files}

    slugs = {}
    for p in files:
        for n, raw, target in links(p, text[p]):
            frag = raw.split("#", 1)[1] if "#" in raw and not re.match(r"^[a-zA-Z][\w+.-]*:", raw) else ""
            dest = p if raw.startswith("#") else target
            if frag and kinds[p] in ("living", "log", "agent") and dest in text:   # a Markdown page we read
                if dest not in slugs:
                    slugs[dest] = anchors(text[dest])
                if urllib.parse.unquote(frag).lower() not in slugs[dest]:
                    fail.append(("anchor", p, "line %d: %s: %s has no heading with that anchor" % (n, raw, dest)))
            if target is None:
                continue
            for t in (target, os.path.join(target, "README.md")):   # a folder link reaches its README
                if t in linked_from:
                    linked_from[t].add(p)
            if kinds[p] != "history" and kinds[p] != "record" and not exists(target, every):
                fail.append(("link", p, "line %d: %s does not exist" % (n, raw)))

    for p, k in kinds.items():
        if k in ("living", "log"):
            m = STATUS.search("\n".join(text[p].splitlines()[:12]))
            if not m:
                fail.append(("status", p, "no status line in the first 12 lines: "
                                          "'> Status: current · Owner: <name> · Reviewed: YYYY-MM-DD'"))
            else:
                age = (today - datetime.date.fromisoformat(m.group(3))).days
                if age > config["stale_days"]:
                    warn.append(("stale", p, "reviewed %s, %d days ago" % (m.group(3), age)))
            if p != config["map"] and config["map"] not in linked_from[p]:
                fail.append(("map", p, "the map (%s) does not link it" % config["map"]))
        if k == "record" and not any(kinds.get(q) in ("living", "log", "agent", "record") for q in linked_from[p]):
            fail.append(("index", p, "no living page, log or record links it: add it to its index"))
    if config["map"] not in kinds:
        fail.append(("map", config["map"], "the map is missing"))
    elif config["front_door"] in kinds and config["front_door"] not in linked_from[config["map"]]:
        fail.append(("map", config["front_door"], "the front door does not link the map"))

    names = old_names(repo, config)
    for p, k in kinds.items():
        if k not in ("living", "agent") or p == config["glossary"]:
            continue
        for n, line in enumerate(prose(text[p]).splitlines(), 1):
            for name, rx, term in names:
                if rx.search(line) and name not in line:
                    fail.append(("name", p, "line %d: '%s' is an old name of %s" % (n, term, name)))

    seen = {}
    for p in files:
        if kinds[p] == "history":
            continue
        h = hashlib.sha1(text[p].encode()).hexdigest()
        if h in seen:
            fail.append(("copy", p, "same bytes as %s" % seen[h]))
        seen.setdefault(h, p)

    bound = config.get("agent_lines", 200)               # an old project copy's CONFIG has no such key
    for p, k in kinds.items():                           # every agent session loads these files whole
        if k == "agent" and os.path.basename(p) in ("CLAUDE.md", "AGENTS.md", "GEMINI.md"):
            n, size = len(text[p].splitlines()), os.path.getsize(os.path.join(repo, p))
            if n > bound or size > 32768:
                warn.append(("size", p, "%d lines, %d bytes: over %d lines or 32768 bytes; move the longest part "
                                        "to its docs home" % (n, size, bound)))

    counts = {k: sum(1 for v in kinds.values() if v == k) for k in ("living", "log", "agent", "record", "history")}
    return fail, warn, counts


def report(repo, config=CONFIG):
    fail, warn, counts = check(repo, config)
    for c, p, d in fail:
        print("FAIL %-6s %s: %s" % (c, p, d))
    for c, p, d in warn:
        print("warn %-6s %s: %s" % (c, p, d))
    total = sum(counts.values())
    print("docs gate: %d pages (%s); %d failures, %d warnings"
          % (total, ", ".join("%d %s" % (v, k) for k, v in counts.items()), len(fail), len(warn)))
    return 1 if fail else 0


def selftest(copy=True):
    """Each check fires on its planted fault and stays quiet on the clean tree; a copy with its
    CONFIG filled in passes the same selftest."""
    def run(files, **cfg):
        with tempfile.TemporaryDirectory() as d:
            for p, body in files.items():
                os.makedirs(os.path.join(d, os.path.dirname(p)), exist_ok=True)
                open(os.path.join(d, p), "w", encoding="utf-8").write(body)
            subprocess.run(["git", "init", "-q"], cwd=d, check=True)
            subprocess.run(["git", "add", "-A"], cwd=d, check=True)
            return check(d, dict(TEST_CONFIG, **cfg), today=datetime.date(2026, 11, 2))

    ok = "> Status: current · Owner: Ana · Reviewed: 2026-11-01\n"
    clean = {
        "README.md": "# R\n" + ok + "[map](docs/README.md)\n",
        "docs/README.md": "# Map\n" + ok + "[front](../README.md) [a](a.md) [g](reference/glossary.md) [log](decisions.md)\n",
        "docs/a.md": "# A\n" + ok + "Quillo, called Fernweb before. See [r](design/2026-10-01-r.md). `fernweb` is an id.\n"
                     "[here](#a) [log](decisions.md#d-the-log) [again](decisions.md#d-the-log-1)\n",
        "docs/decisions.md": "# D\n" + ok + "1. Fernweb was chosen.\n## D: the log\n## D: the `log`\n",
        "docs/design/2026-10-01-r.md": "# R\nFernweb, kept as written. [gone](nowhere.md)\n",
        "docs/reference/glossary.md": "# G\n" + ok + "| Name | Means | Old names |\n|---|---|---|\n| Quillo | the reader app | Fernweb, /\\bV1\\b/ |\n| V2-Next | the new store | /\\bV2\\b(?!-Next\\| framework)/ |\n",
        "archive/old.md": "# Old\n[gone](nowhere.md) Fernweb\n",
        "CLAUDE.md": "# Agent\nUse Quillo.\n",
    }
    fail, warn, counts = run(clean)
    assert not fail and not warn, (fail, warn)
    assert counts == {"living": 4, "log": 1, "agent": 1, "record": 1, "history": 1}, counts
    unwritten = clean["docs/README.md"] + "Who owns what: OWNERS.md (not written yet)\n"   # a missing home, as plain text
    fail, warn, _ = run(dict(clean, **{"docs/README.md": unwritten}))
    assert not fail and not warn, (fail, warn)
    fail, _, _ = run(dict(clean, **{"docs/README.md": clean["docs/README.md"] + "[OWNERS.md](../OWNERS.md) (not written yet)\n"}))
    assert any(c == "link" for c, _, _ in fail), fail                       # never a link to a page that does not exist
    planted = {
        "link": {"docs/a.md": clean["docs/a.md"] + "[x](missing.md)\n"},
        "status": {"docs/a.md": "# A\nno line\n[r](design/2026-10-01-r.md)\n"},
        "map": {"docs/b.md": "# B\n" + ok},
        "index": {"docs/design/2026-10-02-s.md": "# S\n"},
        "index ": {"docs/design/2026-10-04-f/README.md": "# F\n"},
        "name": {"docs/a.md": clean["docs/a.md"] + "The Fernweb plugin.\n"},
        "copy": {"docs/design/2026-10-03-t.md": clean["docs/design/2026-10-01-r.md"]},
        "anchor": {"docs/a.md": clean["docs/a.md"] + "[x](decisions.md#gone)\n"},
    }
    for check_name, change in planted.items():
        fail, _, _ = run(dict(clean, **change))
        assert any(c == check_name.strip() for c, _, _ in fail), (check_name, fail)
    os_dir_fail, _, _ = run(dict(clean, **{"docs/a.md": clean["docs/a.md"] + "[e](gone/)\n", "docs/gone/.keep": ""}))
    assert not any(c == "link" for c, _, _ in os_dir_fail), os_dir_fail     # a folder git tracks a file in
    assert not exists("docs/empty", {"docs/a.md"}) and exists("docs", {"docs/a.md"})   # an empty folder on disk is gone
    fail, _, _ = run(dict(clean, **{"docs/design/2026-10-04-f/README.md": "# F\n",
                                    "docs/a.md": clean["docs/a.md"] + "[f](design/2026-10-04-f/)\n"}))
    assert not fail, fail                                # a link to a folder indexes its README
    _, warn, _ = run(dict(clean, **{"docs/a.md": clean["docs/a.md"].replace("2026-11-01", "2026-01-01")}))
    assert [c for c, _, _ in warn] == ["stale"], warn
    def sizes(files, **cfg):                          # the size warnings only
        return [d for c, _, d in run(dict(clean, **files), **cfg)[1] if c == "size"]
    agents = dict(agent_files=["CLAUDE.md", "AGENTS.md", "GEMINI.md", ".claude/*"])
    fail, warn, _ = run(dict(clean, **{"CLAUDE.md": "x\n" * 201}))     # TEST_CONFIG has no agent_lines: 200
    assert not fail and [c for c, _, _ in warn] == ["size"], (fail, warn)
    assert "201 lines, 402 bytes" in warn[0][2], warn
    assert sizes({"CLAUDE.md": "x\n" * 200}) == []
    assert len(sizes({"AGENTS.md": ("y" * 220 + "\n") * 150}, **agents)) == 1   # 150 lines, 33,150 bytes
    assert sizes({"CLAUDE.md": "x" * 32767 + "\n"}) == [] and len(sizes({"CLAUDE.md": "x" * 32768 + "\n"})) == 1
    assert len(sizes({"GEMINI.md": "z\n" * 201}, **agents)) == 1
    assert sizes({".claude/notes.md": "w\n" * 300}, **agents) == []
    assert sizes({"CLAUDE.md": "x\n" * 240}, agent_lines=250) == [] and len(sizes({"CLAUDE.md": "x\n" * 251}, agent_lines=250)) == 1
    fail, _, _ = run(dict(clean, **{"CLAUDE.md": "# Agent\nThe V1 console.\n"}))
    assert any(c == "name" and p == "CLAUDE.md" for c, p, _ in fail), fail
    fail, _, _ = run(dict(clean, **{"CLAUDE.md": "# Agent\nThe V2 framework, and V2-Next.\n"}))
    assert not fail, fail                                # an escaped pipe in a pattern is alternation
    fail, _, _ = run(dict(clean, **{"CLAUDE.md": "# Agent\nThe V2 console.\n"}))
    assert any(c == "name" for c, _, _ in fail), fail
    fail, _, _ = run(dict(clean, **{"docs/README.md": clean["docs/README.md"].replace("[front](../README.md) ", "")}))
    assert any(c == "map" and p == "README.md" and "does not link it" in d for c, p, d in fail), fail   # the map links the front door
    two = ast.parse("CONFIG = {'logs': ['a.md']}\nCONFIG = {'logs': ['b.md']}\ndef f():\n    pass\nCONFIG = {'logs': ['c.md']}\n")
    assert ast.literal_eval(config_node(two).value) == {"logs": ["b.md"]}   # the one the defaults bind
    with tempfile.TemporaryDirectory() as d:          # a project copy that does not parse: one clear line
        os.makedirs(os.path.join(d, "tools"))
        open(os.path.join(d, "tools", "check_docs.py"), "w").write("CONFIG = {\n")
        try:
            use_project_config(d)
            assert False, "a broken copy was read"
        except SystemExit as e:
            assert "cannot read its CONFIG" in str(e.code), e.code
    if copy:
        with tempfile.TemporaryDirectory() as d:
            src = open(os.path.abspath(__file__), encoding="utf-8").read()
            node = config_node(ast.parse(src))                 # its own CONFIG, wherever and however written
            lines = src.splitlines(keepends=True)
            head, tail = "".join(lines[:node.lineno - 1]), "".join(lines[node.end_lineno:])
            one = ('CONFIG = {"map": "docs/index.md", "front_door": "README.md", "history": ["docs/archive/"], '
                   '"logs": [], "agent_files": [], "glossary": "g.md", "ignore": [], "stale_days": 30}\n')
            copies = {   # a project fills its CONFIG in: by a second assignment, by a line edit, or on one line
                "filled": src.replace("\nTEST_CONFIG = ", "\n" + one + "TEST_CONFIG = ", 1),
                "line edit": re.sub(r'(?m)^    "logs": .*$', '    "logs": [],', src),   # as sed edits every such line
                "one line": head + one + tail,
            }
            for name, text in copies.items():
                if text == src:                                # this copy is already filled that way
                    continue
                open(os.path.join(d, "check_docs.py"), "w", encoding="utf-8").write(text)
                again = [] if name == "one line" else ["--no-copy"]   # a one-line copy runs its own copy step too
                out = subprocess.run([sys.executable, "-I", os.path.join(d, "check_docs.py"), "--selftest", *again],
                                     capture_output=True, text=True)
                assert out.returncode == 0, "a copy (%s) fails its selftest:\n%s" % (name, out.stderr)
    return "check_docs selftest ok: 7 checks fire on their planted fault, quiet on a clean tree"


if __name__ == "__main__":
    if sys.argv[1:2] == ["--selftest"]:
        print(selftest(copy="--no-copy" not in sys.argv))
    elif sys.argv[1:2] and sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    else:
        sys.exit(report(sys.argv[1] if len(sys.argv) > 1 else "."))
