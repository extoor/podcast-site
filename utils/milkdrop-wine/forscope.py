# MSVC 6's for-scope: `for (int i = 0; …)` left i declared after the loop. For each
# "'i' was not declared" the compiler reports, the nearest `for (int i` above it loses its
# declaration and gets `int i;` just before it; again until none is left.
import re, subprocess, sys
cxx, flags, files = sys.argv[1], sys.argv[2].split(), sys.argv[3:]
for f in files:
    for rounds in range(200):
        r = subprocess.run([cxx, *flags, f, "-o", "/dev/null"], capture_output=True, text=True, env={**__import__("os").environ, "LC_ALL": "C"})
        errs = re.findall(r"^" + re.escape(f) + r":(\d+):\d+: error: '(\w+)' was not declared in this scope", r.stderr, re.M)
        if not errs: break
        lines = open(f, encoding="latin-1").read().split("\n")
        line, var = int(errs[0][0]), errs[0][1]
        pat = re.compile(r"for\s*\(\s*((?:unsigned\s+|signed\s+|const\s+)?[A-Za-z_]\w*)\s+(" + var + r")(?=\s*=)")
        for k in range(line - 1, -1, -1):
            m = pat.search(lines[k])
            if m:
                lines[k] = lines[k][:m.start()] + f"{m.group(1)} {var}; for ({var}" + lines[k][m.end():]
                break
        else:
            sys.exit(f"{f}:{line}: no for ({var} above")
        open(f, "w", encoding="latin-1").write("\n".join(lines))
    print(f, rounds)
