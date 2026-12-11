# makes every #include of the tree resolve on a case-sensitive file system: a link with the
# spelling asked for, to the file found ignoring case (relative to the includer or a root)
import os, re, sys
root = sys.argv[1]
roots = [root] + [os.path.join(root, d) for d in sys.argv[2:]]
def find(base, rel):
    cur = base
    for part in rel.replace("\\", "/").split("/"):
        if part in ("", "."): continue
        if part == "..": cur = os.path.dirname(cur); continue
        if not os.path.isdir(cur): return None
        hit = [e for e in os.listdir(cur) if e.lower() == part.lower()]
        if not hit: return None
        cur = os.path.join(cur, hit[0])
    return cur
made = 0
for d, _, fs in os.walk(root):
    for f in fs:
        if not re.search(r"\.(c|cpp|h|hpp|rc)$", f, re.I): continue
        p = os.path.join(d, f)
        for m in re.finditer(r'#\s*include\s*[<"]([^>"]+)[>"]', open(p, encoding="latin-1").read()):
            rel = m.group(1)
            for base in [d] + roots:
                want = os.path.join(base, rel.replace("\\", "/"))
                if os.path.exists(want): break
                got = find(base, rel)
                if got and os.path.isfile(got):
                    os.makedirs(os.path.dirname(want), exist_ok=True)
                    if not os.path.lexists(want):
                        os.symlink(os.path.relpath(got, os.path.dirname(want)), want); made += 1
                    break
print("links", made)
