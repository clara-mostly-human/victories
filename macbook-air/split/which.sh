#!/bin/zsh
# which.sh COMMIT ..: the author's check against the processor at each commit, one after the other; a line a run in out/which.txt
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8
S=/private/tmp/claude-502/s/540789133633/scratchpad; R=/Users/me/Projects/victris/split
for c in "$@"; do
  A=$S/at-$c; mkdir -p $A; git -C $R/gpu-new/repo archive $c field-marshal/crates/engine field-marshal/crates/gpusearch field-marshal/Cargo.toml field-marshal/Cargo.lock field-marshal/models | tar x -C $A
  cd $A/field-marshal; sed -i '' 's/^members = .*/members = ["crates\/engine", "crates\/gpusearch"]/' Cargo.toml
  for i in 1 2; do echo "$c run $i: $(cargo test --release --offline -p victris-gpusearch --test metal --target-dir $R/target-author-quick -- --nocapture 2>&1 | grep -E '^error|position [0-9]+:|test result' | cut -c1-150 | tr '\n' ' ')" >> $R/out/which.txt; done
done
echo done >> $R/out/which.txt
