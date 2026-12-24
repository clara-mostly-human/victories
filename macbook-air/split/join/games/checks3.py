# python3 -I checks.py PROGRAM BOOKS NAME ARGS...: hiddenworth on the ladder games in the order of lad2r.order, in two halves side by side
# (NAME1.jsonl and NAME2.jsonl, logs NAME1.log and NAME2.log)
import os
import subprocess
import sys

here = "/Users/me/Projects/victris/split/join/games"
program, books, name, *rest = sys.argv[1:]
games = [l.strip() for l in open(here + "/lad2r.order") if l.strip()]
env = dict(os.environ, VICTRIS_STORE_BITS="20")
for i in (0, 1):
    out = f"{here}/{name}{i + 1}.jsonl"
    assert not os.path.exists(out), out
    p = subprocess.Popen([f"{here}/{program}", books, out, *games[i::2], *rest], cwd=here, env=env, stdout=open(f"{here}/{name}{i + 1}.log", "w"), stderr=subprocess.STDOUT, start_new_session=True)
    print(p.pid)
