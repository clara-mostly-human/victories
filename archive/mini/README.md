# What existed only on the Mac mini

Victris has stopped (December 24, 2026). This folder keeps the code that was never committed or
pushed from the Mac mini that ran the live bots. It is an archive: nothing here is built or tested.

- `worktrees/<name>/`: one folder for each working copy with changes that were not committed.
  `BASE.txt` names the commit it stood on, `changes.patch` holds the changed files (use `git apply`
  on that commit), and `new/` holds files git did not know yet. `worktrees/victris/new/` has the game
  viewer (`playground/`), the analysis scripts and the settings of every live bot version.
  `solver` and `solver3` are differences to the branch `claude/spy-solver-4`.
- `commits/`: commits that were never pushed, as patches.
- `scripts/`: scripts from the data folder: training loops, gates between networks, log analysis.
- `mini-tools/`: the tools used on the mini to watch, count and test the bots: match reports, build and
  swap scripts, speed tests, and `air-link/`, the helper that connected a bot to a second Mac.
- `networks/`: the last networks the live bots used, 512x256, for the three maps
  (open map generation 90, columns 220, pillars 200). They go with the settings in
  `worktrees/victris/new/fleet/playbooks/`, such as `shock-trooper.v24.json`.

Home folder paths, the local network address and names were replaced (`$HOME`, `AIR_ADDRESS`,
"the owner"), so a few patches may need a path put back. Game recordings, logs, training data and
older networks were not kept.
