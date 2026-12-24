p = "/Users/me/.claude/projects/-Users-mike-Projects-victris/memory/victris-teaching-the-nets.md"; s = open(p).read()
a = "its shares are better, its score is not (0.0006 +- 0.0025).\n"; assert s.count(a) == 1
s = s.replace(a, a[:-1] + """ The same pair on pillars (439,689 positions each): 52.0 +- 3.0, no proven gain.
- Held since Dec 22, 9:57 AM, when Mike asked to stop and take stock: three nets taught on these lessons plus the older ones, no games yet: data/s4/col-mix.json, data/s4/pil-mix.json, data/s3/open-mix.json (kit/nets-30.zip). Their matches are listed in out/m/queue2.held.txt; `src/mq2.sh` plays out/m/queue2.txt. Start them only when Mike wants them.
"""); open(p, "w").write(s)
