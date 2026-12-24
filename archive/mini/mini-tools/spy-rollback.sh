#!/bin/sh
# way back from spy-master v9 to v8 (r65-975da1f, two cores, 1024)
cd /Volumes/Projects/victris && cp fleet/playbooks/spy-master.v8.json fleet/playbooks/spy-master.json && data/bin/fleet deploy spy-master r65-975da1f --version v8 --force "rollback from v9: $1"
