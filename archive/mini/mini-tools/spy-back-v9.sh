#!/bin/sh
# way back from spy-master v10 (r67-e6e927a) to v9 (r66-9dfd3ca, v9c settings)
cd /Volumes/Projects/victris && cp fleet/playbooks/spy-master.v9c.json fleet/playbooks/spy-master.json && data/bin/fleet deploy spy-master r66-9dfd3ca --version v9 --force "rollback from v10: $1"
