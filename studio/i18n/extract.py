"""Lists the texts of HOLO Studio and of the recompiled game menus that the catalogs translate.

Usage:
    python studio/i18n/extract.py            # prints a summary
    python studio/i18n/extract.py --check    # fails when a catalog misses a key, keeps an old one or breaks a field
    python studio/i18n/extract.py --keys studio|game   # prints the keys as JSON

Portuguese is the source text. The keys come from:
  * L.T, L.F, L.N and L.Filter calls, Count(n, "singular", "plural") pairs and AddFact labels in studio/**.cs;
  * the visible attributes of studio/**.xaml (the Studio translates them before parsing);
  * the Explorer menu labels (ExplorerLabels.Verbs);
  * MenuText.T, MenuText.F and MenuText.Filter calls and GbaOption/GbaPalette texts in the game menu sources.
Studio texts go to studio/i18n/<tag>.json; game menu texts to src/reverse/gba/menu-i18n/<tag>.json, which the engine
writes into each recompiled game and the Studio also reads (docs/i18n.md).
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
STUDIO = ROOT / "studio"
GAME_SOURCES = [STUDIO / "GbaMenu.cs"] + sorted((ROOT / "src" / "reverse" / "gba").glob("gba_*.cs"))
LANGUAGES = ["en", "zh-Hans", "hi", "es", "ar", "fr", "bn"]
CATALOGS = {"studio": STUDIO / "i18n", "game": ROOT / "src" / "reverse" / "gba" / "menu-i18n"}
EXTRA = {"game": ["Jogo de {0}"]}
SKIP = {"Smoke.cs", "GbaMenu.cs"}


def literal_at(text, i):
    """Reads the C# string literal that starts at text[i] ('"' or '@"'); returns (value, end)."""
    if text[i] == "@":
        j, out = i + 2, []
        while True:
            if text[j] == '"':
                if j + 1 < len(text) and text[j + 1] == '"':
                    out.append('"')
                    j += 2
                    continue
                return "".join(out), j + 1
            out.append(text[j])
            j += 1
    j, out = i + 1, []
    while text[j] != '"':
        if text[j] == "\\":
            code = text[j + 1]
            if code == "u":
                out.append(chr(int(text[j + 2:j + 6], 16)))
                j += 6
                continue
            out.append({"n": "\n", "r": "\r", "t": "\t", "0": "\0"}.get(code, code))
            j += 2
            continue
        out.append(text[j])
        j += 1
    return "".join(out), j + 1


def arguments(text, i):
    """Splits the call whose arguments start at text[i] into top-level arguments.

    Each argument is a list of literal groups: adjacent literals joined only by '+' form one text; a literal
    compared with == or != is skipped, as are literals inside nested calls.
    """
    args, groups, depth = [], [], 0
    joinable = False
    previous = ""
    while i < len(text):
        c = text[i]
        if c == "/" and text[i + 1] == "/":
            i = text.index("\n", i)
            continue
        if c == '"' or (c == "@" and text[i + 1] == '"'):
            value, end = literal_at(text, i)
            compared = re.search(r"[!=]=\s*$", text[max(0, i - 6):i]) is not None
            if depth == 0 and not compared:
                if joinable and groups:
                    groups[-1] += value
                else:
                    groups.append(value)
                joinable = False
            i = end
            previous = '"'
            continue
        if c == "'":
            i = text.index("'", i + 2 if text[i + 1] == "\\" else i + 1) + 1
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                args.append(groups)
                return args, i + 1
            depth -= 1
        elif c == "," and depth == 0:
            args.append(groups)
            groups, joinable = [], False
            i += 1
            continue
        if c == "+" and previous == '"' and depth == 0:
            joinable = True
        elif not c.isspace() and c != "+":
            joinable = False
            previous = c
        if c.isspace():
            pass
        i += 1
    raise ValueError("unclosed call")


def filter_parts(groups):
    return [part for g in groups for part in g.split("|")[0::2]]


def from_code(text, calls):
    keys = []
    for name, rule in calls.items():
        for match in re.finditer(r"(?<![\w.])" + re.escape(name) + r"\(", text):
            args, _ = arguments(text, match.end())
            keys.extend(rule(args))
    return keys


STUDIO_CALLS = {
    "L.T": lambda a: a[0],
    "L.F": lambda a: a[0],
    "L.N": lambda a: [g for arg in a[1:3] for g in arg],
    "L.Filter": lambda a: filter_parts(a[0]),
    "Count": lambda a: ["{0} " + g for arg in a[1:3] for g in arg] if len(a) == 3 else [],
    "Format.Count": lambda a: ["{0} " + g for arg in a[1:3] for g in arg] if len(a) == 3 else [],
    "AddFact": lambda a: a[0][:1],
}
GAME_CALLS = {
    "MenuText.T": lambda a: a[0],
    "MenuText.F": lambda a: a[0],
    "MenuText.Filter": lambda a: filter_parts(a[0]),
    "new GbaOption": lambda a: a[1] if len(a) > 1 else [],
    "new GbaPalette": lambda a: a[1] if len(a) > 1 else [],
}

XAML = re.compile(r'\b(?:Text|Content|Header|Title|ToolTip|AutomationProperties\.Name|AutomationProperties\.HelpText)="([^"{][^"]*)"')


def unescape(value):
    return re.sub(r"&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos);", lambda m: {
        "amp": "&", "lt": "<", "gt": ">", "quot": '"', "apos": "'"}.get(m.group(1)) or chr(
        int(m.group(1)[2:], 16) if m.group(1).startswith("#x") else int(m.group(1)[1:])), value)


def meaningful(key):
    return re.search(r"[A-Za-zÀ-ÿ]{2,}", key) is not None and not re.fullmatch(r"[\d\s×:.%·]+(FPS)?", key)


def studio_keys():
    keys = []
    for path in sorted(STUDIO.rglob("*.cs")):
        if path.name in SKIP or "explorer-command" in path.parts:
            continue
        text = path.read_text(encoding="utf-8")
        keys += from_code(text, STUDIO_CALLS)
        if path.name == "Language.cs":
            block = text[text.index("Verbs = new"):text.index("};", text.index("Verbs = new"))]
            keys += [m.group(1) for m in re.finditer(r'\{ "\w+", "([^"]+)" \}', block)]
    for path in sorted(STUDIO.rglob("*.xaml")):
        keys += [unescape(m.group(1)) for m in XAML.finditer(path.read_text(encoding="utf-8"))]
    return sorted({k for k in keys if meaningful(k)})


def game_keys():
    keys = list(EXTRA["game"])
    for path in GAME_SOURCES:
        keys += from_code(path.read_text(encoding="utf-8"), GAME_CALLS)
    return sorted({k for k in keys if meaningful(k) and not k.endswith(" FPS")})


def fields(text):
    return sorted(re.findall(r"\{\d+\}|%s", text))


def check():
    problems = []
    for kind, keys in (("studio", studio_keys()), ("game", game_keys())):
        for tag in LANGUAGES:
            path = CATALOGS[kind] / (tag + ".json")
            if not path.exists():
                problems.append(f"{path}: missing")
                continue
            catalog = json.loads(path.read_text(encoding="utf-8"))
            messages = catalog.get("messages", {})
            if catalog.get("_meta", {}).get("review") not in ("pending", "reviewed"):
                problems.append(f"{path}: _meta.review must be pending or reviewed")
            for key in keys:
                if key not in messages:
                    problems.append(f"{path}: missing {key!r}")
                elif not messages[key].strip():
                    problems.append(f"{path}: empty {key!r}")
                elif fields(key) != fields(messages[key]):
                    problems.append(f"{path}: fields differ in {key!r}")
            for key in messages:
                if key not in keys:
                    problems.append(f"{path}: unused {key!r}")
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    if "--check" in sys.argv:
        sys.exit(check())
    if "--keys" in sys.argv:
        kind = sys.argv[sys.argv.index("--keys") + 1]
        print(json.dumps(studio_keys() if kind == "studio" else game_keys(), ensure_ascii=False, indent=1))
        sys.exit(0)
    print(len(studio_keys()), "Studio texts;", len(game_keys()), "game menu texts")
