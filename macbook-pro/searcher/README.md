# Setups inside the search, columns: games against today's bot

What is tested: `play/both.json` = shock-trooper v17's settings and network (columns generation 100) with the 303,274
winning setups inside the search: every position of the tree gets the hp of a setup that is on into its value
(`setup_value` 0.008 an hp, before the tanh), and the setup's own turns get 25% of the turn weights (`setup_share`).
`value.json` and `share.json` have one of the two each. Against `v17.json`, the same bot without them.
On the processor only: the GPU search does not know the setups yet.

    git fetch origin claude/project-thread-lmligq && git worktree add ~/searcher-kit/src 8512be8f7
    cd ~/searcher-kit/src/field-marshal && CARGO_TARGET_DIR=~/searcher-kit/target cargo build --release -p marshal --bin arena
    /mnt/project-files/searcher/run.sh both 4000 5000 160 8      (NAME LINES FIRST GAMES THREADS)

About 27 s a game a core at 800 lines on a cloud core, in proportion to the lines. The folder needs ../setups beside it.
Results: out/NAME-LINES.txt, one line for 16 games. Seeds in use: 1000 to 1999 the cloud (800 lines), 5000 on the M1 Max.
