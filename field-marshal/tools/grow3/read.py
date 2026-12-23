import json,sys
for l in open(sys.argv[1]):
    j=json.loads(l)
    print(f"{j['g'][:10]} t{j['t']} dist {j['dist']} hp {j['hp']}")
    full={r['d']:r for r in (j.get('full') or [])}
    for r in j['rows']:
        if r.get('stopped'): print(f"   d{r['d']} STOPPED after {r['secs']:.1f}s nodes {r['nodes']} steps {r['steps']}"); continue
        f=full.get(r['d']); chk='' if not f else (f" | full {f.get('worth')} in {f.get('secs',0):.2f}s nodes {f.get('nodes')}" if not f.get('stopped') else ' | full STOPPED')
        print(f"   d{r['d']} worth {r['worth']:8.3f} {r['secs']:7.2f}s nodes {r['nodes']:7d} hits {r['hits']:8d} kids {r['kids']:8d} steps {r['steps']/1e6:7.2f}M rows {r['rows']:.0f}>{r['rows_merged']:.1f}>{r['rows_used']:.1f} cols {r['cols']:.0f}>{r['cols_merged']:.1f}>{r['cols_used']:.1f} back {r['put_back']} mix {len(r['ours'] or [])}/{len(r['theirs'] or [])} real {r['real_share']}{chk}")
