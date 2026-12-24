# compact.py OUT.jsonl > OUT.tsv: one line a position: game, tick, distance, what our and the
# other's real move give up (hp over 3 ticks), in sight, worth, and the real and best moves
import json,sys
def mv(t):
    m=('dash '+str(t['dash'])) if t.get('dash') else ('step '+str(t['move'])) if t.get('move') else 'stay'
    a=t.get('attack')
    return m+('' if not a else ' '+a['name']+(' %d,%d'%tuple(a['target']) if a.get('target') else ''))
for l in open(sys.argv[1]):
    try: q=json.loads(l)
    except ValueError: break
    g=[x for x in q['rows'] if 'grade' in x]; b=[x for x in q['rows'] if x.get('d')==3 and 'worth' in x and 'grade' not in x]
    if not g or not b or g[0]['us'] is None or g[0]['them'] is None:
        print(q['g'],q['real_turn']['tick'],q['dist'],'cut',sep='\t'); continue
    g,b=g[0],b[0]
    top=lambda m: mv(max(m,key=lambda k:k[1])[0]) if m else '?'
    print(q['g'],q['real_turn']['tick'],q['dist'],round(g['us'],4),round(g['them'],4),int(g['sight']),round(b['worth'],4),mv(q['real_turn']),top(b['ours']),mv(g['their_turn']),top(b['theirs']),sep='\t')
