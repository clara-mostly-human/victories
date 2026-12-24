#!/bin/sh
# v11-columns.sh new-plain|steps-plain: put that columns net in v11's folder (big-gpu-v11b) and show what each place holds.
C=/Volumes/Projects/victris/data/scout-nets/v11-columns; D=/Volumes/Projects/victris/data/scout-nets/big-gpu-v11b
[ -f "$C/$1.json" ] || { echo "no $C/$1.json"; exit 1; }
cp "$C/$1.json" "$D/columns-21.json.tmp" && mv "$D/columns-21.json.tmp" "$D/columns-21.json" && shasum -a 256 $D/*.json | cut -c1-12,65-
