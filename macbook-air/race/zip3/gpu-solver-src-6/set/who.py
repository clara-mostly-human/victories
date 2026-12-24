# who.py NAME: how many of a run's positions the CPU solvers beside the GPU did, and when the last ones ended
import json, sys
r = [json.loads(l) for l in open(f'runs/{sys.argv[1]}.jsonl')]
c = [j for j in r if j.get('cpu') and not any(q.get('stopped') for q in j['rows'])]
print(f"{sys.argv[1]}: CPU solvers did {len(c)} of {len(r)}, the last at {max([j['at'] for j in c], default=0)} s; the GPU's last at {max([j['at'] for j in r if not j.get('cpu')], default=0)} s")
