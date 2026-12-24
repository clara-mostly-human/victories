p = "/Users/me/.claude/projects/-Users-mike-Projects-victris/memory/victris-teaching-the-nets.md"; s = open(p).read()
a = "**Never teach the score from solver answers.**"; assert s.count(a) == 1
new = """**Lessons must have the live game's shots (found Dec 22, 9 AM).** Until then no lesson had a shot at an opponent out of sight (columns, pillars) or aimed ahead of a moving one (all maps). Of two columns nets equal in all else (565,777 positions each) the one with such lessons won 57.4 +- 2.9 (1,000 games, 400 lines, shots on); its shares are better, its score is not (0.0006 +- 0.0025).
- `bin/match13`: LIVE=1 = columns and pillars, LEAD=1 = open map, both for `lessons` and `match`. Lay out LIVE=1 lessons with `CORNER=2 netbench spread` (turns_full), everything older and the open map without. `src/mq2.sh` (out/m/queue2.txt) sets the right one by map; the old `src/mq.sh` leaves the led shots out on the open map.
- `src/pair.sh` teaches and grades such a pair. Few positions (400,000 to 570,000) alone make the score worse than the start's; mixing the older lessons in keeps it (open map: 0.5931 against 0.5948).

**512x256 is what counts for live**: a 1024x512 net searches 20 to 40% fewer lines there. Half of the target from a wide net (`FROM=NET KD=0.5` in src/mlx_tune2.py) gives a 512x256 net no gain in the grades (2.3057 with, 2.3065 without). What did win: one 512x256 net taught on with all 2.6 to 3.1 million corrected positions: columns 63.3 +- 2.8 over steps-plain, pillars 58.2 +- 2.7 over new-plain (1,000 games, 400 lines; depth still to be checked).

**Grades mislead across teachers:** lessons partly repeat their teacher's habits, so a net close to the teacher looks better on that teacher's lessons. Compare nets on lessons of several teachers, and let games decide. Making the shares flatter (src/flat.py) brought nothing at 20,000 lines.

"""
s = s.replace(a, new + a); open(p, "w").write(s)
