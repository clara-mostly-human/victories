#!/bin/zsh
# build-onward.sh BIN: src/onward.rs on a copy of the new search as it stands in gpu-new/repo
cd /Users/me/Projects/victris/split; export PATH=$HOME/.cargo/bin:$PATH; O=out/onward-build.txt
mkdir -p gpu-new/bench; rsync -a --delete --exclude .git --exclude target gpu-new/repo/field-marshal/ gpu-new/bench/field-marshal/; rsync -a gpu-new/repo/*(.) gpu-new/bench/ 2>/dev/null
C=gpu-new/bench/field-marshal/crates/gpusearch
perl -0pi -e 's/(impl<C: Chip> Flow<C> \{\n)/$1    pub fn raw(&self) -> *const c_void { self.f }\n/' $C/src/flow.rs
cp src/onward.rs $C/examples/onward.rs; cd gpu-new/bench/field-marshal
CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=8 cargo build --release --offline -p victris-gpusearch --example onward --target-dir ../../../target-new > ../../../$O 2>&1; R=$?
[ $R = 0 ] && { rm -f ../../../$1; cp ../../../target-new/release/examples/onward ../../../$1; }; grep -E "^(error|warning)" -A9 ../../../$O | head -40; echo rc $R
