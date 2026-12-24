#!/bin/sh
# pick-games.sh REPO [LINES] [AT_ONCE]: does the move read as a table of the pairs already played win games? (thread "Move the whole live search onto the GPU")
# Whole games on the GPU with the scouts' networks, both sides equal lines a move (200,000), 4 matches at once (AT_ONCE), about 1.5 GB each. Starts no bot, uses no token.
# REPO: a checkout of claude/project-thread-xg7ap1 at the commit named with the request.
# Writes pick-*.txt in the folder it is started from, a line a game as it ends, SCORE at a match's end. Copy what is there into gpu-search/compare/mac/ of the
# shared folder every 10 minutes or so: half a match counts too. It can be stopped at any time.
set -u
REPO=$(cd "$1" && pwd)/field-marshal; HERE=$(cd "$(dirname "$0")" && pwd); L=${2:-200000}; AT=${3:-4}
(cd "$REPO" && cargo build --release -p victris-gpusearch --example compare) || exit 1
BIN=$REPO/${CARGO_TARGET_DIR:-target}/release/examples/compare
NETS=$PWD/nets-c220-p200; mkdir -p "$NETS" && cp "$HERE"/iso/*.json "$NETS/" || exit 1
for first in 0 20 40; do
  for way in y50 y1 u25v500; do
    for m in columns-21 pillars-21; do echo "$m $way $first"; done
  done
done | xargs -P "$AT" -L 1 sh -c '"'"$BIN"'" play "'"$NETS"'" $0 $2 20 g'"$L"'n128$1 g'"$L"'n128 > pick-$0-$1-$2.txt 2> pick-$0-$1-$2.err'
grep -h ^SCORE pick-*.txt
