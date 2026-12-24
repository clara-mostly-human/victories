#!/bin/zsh
setopt NO_BG_NICE
# vars.sh VERSION..: builds the core benchmark with var/VERSION.h as flow.h, one program each: bin-core-VERSION; then puts the newest version back
cd /Users/me/Projects/victris/split; F=gpu-new/repo/field-marshal/crates/gpusearch/src/flow.h; cp $F var/now.h
for v in $@; do cp var/$v.h $F; if [ $v = 0 ]; then sed -i '' 's/flow_new(\*f, NONE, 0, NULL);/flow_new(*f, NONE, 0);/' ${F:h}/cpu.cpp; fi; ./build-in.sh repo bin-core-$v core 2>&1 | grep -v Finished; if [ $v = 0 ]; then sed -i '' 's/flow_new(\*f, NONE, 0);/flow_new(*f, NONE, 0, NULL);/' ${F:h}/cpu.cpp; fi; done; cp var/now.h $F
