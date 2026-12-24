#!/bin/zsh
# kit-match.sh: pack/match-gpu.zip from claude/match (the engine and the search as committed there, the match program, how to use it)
set -e; cd /Users/me/Projects/victris/split; K=/private/tmp/claude-502/s/540789133633/scratchpad/kit-match-$(date +%H%M%S); mkdir -p $K/match-gpu/src
cp pack/match-gpu/{README.txt,build.sh,matchsum.py} $K/match-gpu/
git -C gpu-new/repo archive claude/match field-marshal/crates/engine field-marshal/crates/gpusearch field-marshal/Cargo.toml field-marshal/Cargo.lock | tar x -C $K/match-gpu/src --strip-components 1
cd $K/match-gpu/src; sed -i '' 's/^members = .*/members = ["crates\/engine", "crates\/gpusearch"]/' Cargo.toml
cd $K; zip -qr match-gpu.zip match-gpu; cp match-gpu.zip /Users/me/Projects/victris/split/pack/; echo $K; ls -la match-gpu.zip | awk '{print $5}'; grep -rlE "/Users/|NAME" match-gpu || echo "no paths of this Mac in it"
