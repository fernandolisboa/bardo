"""Counts the sizes the interface crate writes by hand, outside the editor.

    python tools/count_sizes.py [<commit>]

Reads `crates/ui/src` at the commit (default: HEAD) through git, leaving
out `editor.rs` and `editor/`. The counts are of what the source says, by
pattern; for the other sizes in literal px it also gives the count with
tests and `px(0.)` left out.
"""

import re
import subprocess
import sys
from collections import Counter

commit = sys.argv[1] if len(sys.argv) > 1 else "HEAD"
ROOT = "crates/ui/src"
SPACING = r"(?:p|px|py|pt|pb|pl|pr|m|mx|my|mt|mb|ml|mr|gap|gap_x|gap_y)"
SCALE = {"1", "2", "3", "4", "5", "6", "8"}


def git(*args):
    return subprocess.run(
        ["git", *args], check=True, capture_output=True, text=True
    ).stdout


top = git("rev-parse", "--show-toplevel").strip()
files = [
    path
    for path in git("-C", top, "ls-tree", "-r", "--name-only", commit, ROOT).split()
    if path.endswith(".rs")
    and path != f"{ROOT}/editor.rs"
    and not path.startswith(f"{ROOT}/editor/")
]
source = {path: git("-C", top, "show", f"{commit}:{path}") for path in files}
text = "\n".join(source.values())
# A file's tests are its test module, which every file here keeps last.
shipped = "\n".join(re.split(r"#\[cfg\(test\)\]\s*mod ", body, maxsplit=1)[0] for body in source.values())


def count(pattern, where=text):
    return Counter(re.findall(pattern, where))


text_sizes = count(r"\.text_(xs|sm|base|lg|xl|2xl|3xl)\(\)")
helpers = count(rf"\.{SPACING}_(\d+(?:p\d+)?)\(\)")
on_scale = sum(n for step, n in helpers.items() if step in SCALE)
off_scale = sum(n for step, n in helpers.items() if step not in SCALE)
literal_spacing = sum(count(rf"\.{SPACING}\(px\(").values())
literal = text.count("px(")
controls = {name: text.count(f"{name}::new(") for name in ("Button", "Input", "Select")}
classes = text.count(".small()") + text.count(".xsmall()")
by_method = count(r"\.(\w+)\(px\(")

print(f"commit {git('-C', top, 'rev-parse', '--short', commit).strip()}, {len(files)} files")
print(f"text sizes: {sum(text_sizes.values())} {dict(text_sizes.most_common())}")
print(
    f"paddings, gaps and margins: {on_scale + off_scale + literal_spacing} "
    f"(rem helpers on the scale {on_scale}, off it {off_scale}, literal px {literal_spacing})"
)
print(f"  helpers by step: {dict(helpers.most_common())}")
sizes = shipped.count("px(") - shipped.count("px(0.)") - sum(
    count(rf"\.{SPACING}\(px\((?!0\.\))", shipped).values()
)
print(
    f"other `px(`: {literal - literal_spacing} of {literal}; "
    f"{sizes} of them outside tests and not px(0.)"
)
print(f"  by method: {dict(by_method.most_common(12))}")
print(f"stock controls: {sum(controls.values())} {controls}, size classes named: {classes}")
