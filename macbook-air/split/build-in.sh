#!/bin/zsh
# build-in.sh FOLDER BIN: the `speed` example of gpu-new/FOLDER, with full link-time optimisation as the bot has; BIN changes only when the build is good
set -u; B=$2; cd /Users/me/Projects/victris/split/gpu-new/$1/field-marshal || exit 1; export PATH=$HOME/.cargo/bin:$PATH
T=/Users/me/Projects/victris/split/target-$1; L=/Users/me/Projects/victris/split/out/$B.log
[ $1 = prof ] && export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=packed
[ "${3:-speed}" = core ] && export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 && T=$T-quick
cargo build --release --offline -p victris-gpusearch --example ${3:-speed} --target-dir $T > $L 2>&1; R=$?
grep -E "^(error|warning)|Finished" -A8 $L | head -40
[ $R = 0 ] || { echo FAILED; exit 1; }
cp $T/release/examples/${3:-speed} /Users/me/Projects/victris/split/$B.new && mv -f /Users/me/Projects/victris/split/$B.new /Users/me/Projects/victris/split/$B
[ $1 = prof ] && ditto $T/release/examples/${3:-speed}.dSYM /Users/me/Projects/victris/split/$B.dSYM
echo BUILT
