p = "/Users/me/.claude/projects/-Users-mike-Projects-victris/memory/victris-teaching-the-nets.md"
s = open(p).read()
old = "- 1024x512 learns no more than 512x256 from 650,000 positions (2.3661 against 2.3643). It costs only 2% of the live lines on columns, so try again with more lessons.\n"
assert s.count(old) == 1
s = s.replace(old, "")
mark = "**Never teach the score from solver answers.**"
assert s.count(mark) == 1
new = """**1024x512 pays, made from a pair (Dec 22, 7 to 8 AM).** Teach two 512x256 nets with different pasts, join them side by side with `src/merge.py OUT A B` (it says exactly their average), teach that on at 0.0004 to 0.0005. Against the best 512x256 net, 352 lines against 400 (the wide net costs 10 to 14% of the lines on the mini), 1,000 games: columns 55.0 +- 2.9, pillars 59.0 +- 2.8. One 1024x512 net taught from nothing did not get there. A 512x256 net is about full at 1.2 million positions. match12 and the engine load at most 1024 units a layer.
- More positions still help the wide net, and more batches on the same ones do not (control, columns: 2.3258 before, 2.3251 with nothing new, 2.3218 with 525,766 new ones). Always run that control before crediting new lessons.
- Lessons that start in positions the live search misjudged grade the same as ordinary ones (2.3217), even on unseen lessons of their own kind; games between the two still to come.
- 12,800-line lessons brought no clear win on the open map (52.2 +- 2.9); that map lacked positions, so its machines went back to 3,200 lines.
- 400-line wins may not hold at depth: columns-new-plain won 54.0% at 400 lines, but in the cloud at 20,000 it was not ahead of steps-plain. Check columns at 3,200 lines and more.
- Tools: `src/mq.sh` plays matches from out/m/queue.txt one after another (only ONE copy may run), `src/pack.py` cuts numbers to 6 digits before sending, `src/laygames.sh` + `src/score.py` measure how well the score foretells whole unseen games.

"""
s = s.replace(mark, new + mark)
s = s.replace("checked at", "checked at")
open(p, "w").write(s)
