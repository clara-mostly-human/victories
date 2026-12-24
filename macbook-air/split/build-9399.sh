#!/bin/zsh
# build-9399.sh: speed and core of 9399109 with the core's cycles counted, under names of their own, on the slow cores
export PATH=$HOME/.cargo/bin:$PATH; S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split
cd $S/at-9399/field-marshal && taskpolicy -b cargo build --release --offline -p victris-gpusearch --example core --example speed --target-dir $S/core-variants/target 2>&1 | grep -E "^(error|warning)|Finished" -A8
cp $S/core-variants/target/release/examples/core $R/bin-core-9399; cp $S/core-variants/target/release/examples/speed $R/bin-speed-9399; date
