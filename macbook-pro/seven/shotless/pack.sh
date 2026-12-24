#!/bin/bash
# all answers so far in one file for the shared folder
cd /Users/me/Projects/victris/scratch/seven/shotless; cat fast/answers.jsonl slow/answers.jsonl 2>/dev/null > m1max-shotless-answers.jsonl
python3 -I - <<'P'
import json, collections
n = collections.Counter(); f = 0; t = []
for l in open('m1max-shotless-answers.jsonl'):
    v = json.loads(l); n[max([r['d'] for r in v.get('rows') or [] if 'd' in r] or [0])] += 1
print(sum(n.values()), 'answers; by depth', dict(n))
P
ls -la m1max-shotless-answers.jsonl fast slow | awk '{print $5, $9}'
