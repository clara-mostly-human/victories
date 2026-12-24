#!/bin/zsh
# waves-prep.sh COMMIT: fetches the branch, puts that commit in scratchpad/waves/COMMIT and builds what is there once, so that the owner's script only has to build what is new
S=/private/tmp/claude-502/s/540789133633/scratchpad/waves; R=/Users/me/Projects/victris/split; export PATH=$HOME/.cargo/bin:$PATH; mkdir -p $S
git -C $R/gpu-new/repo fetch -q https://github.com/clara-mostly-human/victories.git claude/project-thread-xg7ap1
c=$(git -C $R/gpu-new/repo rev-parse ${1:-FETCH_HEAD}); d=$S/${c:0:9}; mkdir -p $d; git -C $R/gpu-new/repo archive $c | tar x -C $d
cd $d/field-marshal && nice -n 5 cargo build --release --offline -j 6 -p victris-gpusearch --examples --target-dir $S/target 2>&1 | tail -4; echo "$d ready $(date +%T)"
