#!/bin/zsh
# kit-net.sh: pack/net-cuts.zip from claude/net-release (the engine and the search as committed there, the match program, how to use it)
set -e; cd /Users/me/Projects/victris/split; K=/private/tmp/claude-502/s/540789133633/scratchpad/kit-net-$(date +%H%M%S); mkdir -p $K/net-cuts/src
cp pack/net-cuts/{README.txt,build.sh,run.sh} $K/net-cuts/
git -C gpu-new/repo archive claude/net-release field-marshal/crates/engine field-marshal/crates/gpusearch field-marshal/Cargo.toml field-marshal/Cargo.lock | tar x -C $K/net-cuts/src --strip-components 1
cd $K/net-cuts/src; sed -i '' 's/^members = .*/members = ["crates\/engine", "crates\/gpusearch"]/' Cargo.toml
cd $K; zip -qr net-cuts.zip net-cuts; cp net-cuts.zip /Users/me/Projects/victris/split/pack/; echo $K; ls -la net-cuts.zip | awk '{print $5}'; grep -rlE "/Users/|NAME" net-cuts || echo "no paths of this Mac in it"
