#!/bin/bash
# gap1.sh: the fourth package's build, the columns test of the second package, then the ten games of the new joint search
S=/Users/me/Projects/victris/scratch; . $S/env.sh; cd $S/gsp1/gsp
./run.sh build > build4.print 2>&1; cat build4.print; echo "$(date +%T) built"
cd $S/gsp2/gsp/field-marshal; SAY=1 FOREST_NETS=$S/gsp2/gsp/nets cargo test --release -p victris-forest columns -- --nocapture > $S/gsp1/sent/columns-say-gsp2.log 2>&1; grep searches $S/gsp1/sent/columns-say-gsp2.log | cut -c1-240; echo "$(date +%T) columns of gsp2 done"
cd $S/play/twin1; ./go.sh > go.err 2>&1; echo "$(date +%T) games over"
