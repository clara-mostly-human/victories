#!/bin/zsh
# metal-then-launch.sh PID: when that has ended, the metal test of 766477e88, then by-launch.sh
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split; b=$S/at-7664/target/release/build/victris-gpusearch/16bd1ea4f7a84fac/out/metal-16bd1ea4f7a84fac
while kill -0 $1 2>/dev/null; do sleep 1; done
{ echo "== metal test of 766477e88 $(date +%T)"; cd $S/at-7664/field-marshal/crates/gpusearch; perl -e 'alarm 280; exec @ARGV' $b --nocapture; echo "exit $?"; date +%T; } > $R/out/frost-metal.txt 2>&1
cd $R; ./by-launch.sh 999999 a
