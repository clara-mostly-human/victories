#!/bin/zsh
# The analysis scripts need a few engine internals the simulator does not export (step, createMatch,
# cloneState, observe, stateHash). This writes analysis/sim-x.mjs: the official simulator plus those exports.
cd "$(dirname "$0")"
cp ../sim/arena-sim.mjs sim-x.mjs
printf '\nexport { step as __step, createMatch as __createMatch, cloneState as __cloneState, observe as __observe, stateHash as __stateHash };\n' >> sim-x.mjs
