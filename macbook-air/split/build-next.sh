#!/bin/zsh
# build-next.sh: speed and core of e9e3c2814 with the core's cycles counted
export PATH=$HOME/.cargo/bin:$PATH; S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split
cd $S/at-e9e3/field-marshal && cargo build --release --offline -p victris-gpusearch --example core --example speed --target-dir $S/core-variants/target 2>&1 | grep -E "^(error|warning)|Finished" -A8
cp $S/core-variants/target/release/examples/core $R/bin-core-next; cp $S/core-variants/target/release/examples/speed $R/bin-speed-next; date
