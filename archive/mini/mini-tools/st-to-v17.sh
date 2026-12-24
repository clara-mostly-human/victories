#!/bin/sh
# shock-trooper to v17 (r77-249e0e4, pillars generation 90 + columns generation 100). Way back: shock-trooper.v16.json with r74-74027c2
set -e
cd /Volumes/Projects/victris
grep -q 249e0e4a7 data/releases/r77-249e0e4/release.json; grep -q isolation-c100-p90 fleet/playbooks/blind-c100-p90.json
cd data/scout-nets/isolation-c100-p90
echo "22cb9b26d814f2b96f497e1a629bf0b9224684c7a31b2b588a301e2a01052a4c  pillars-21.json" | shasum -a 256 -c
echo "412e6ec969034c71eac765ae023313056daf1d11d534b5a470827288013d1679  columns-21.json" | shasum -a 256 -c
cd /Volumes/Projects/victris
sed 's/READY BUT NOT LIVE, for shock-trooper (v17) or quarter-master:/shock-trooper v17, live since 2026-12-23 ~03:20Z:/' fleet/playbooks/blind-c100-p90.json > fleet/playbooks/shock-trooper.v17.json
python3 -I -m json.tool fleet/playbooks/shock-trooper.v17.json > /dev/null
cp fleet/playbooks/shock-trooper.v17.json fleet/playbooks/shock-trooper.json.tmp && mv fleet/playbooks/shock-trooper.json.tmp fleet/playbooks/shock-trooper.json
data/bin/fleet deploy shock-trooper r77-249e0e4 --version v17 --force "pillars network of the blind self-play, generation 90; won 41-9 against the live one at live size"
