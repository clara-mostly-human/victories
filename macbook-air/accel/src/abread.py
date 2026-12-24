# abread.py ERR...: seconds of a run without the compiling, GPU seconds, rounds, last ticks, and the last ticks' share
import sys,re,json
for p in sys.argv[1:]:
    t=open(p,errors='replace').read(); m=re.search(r'^\{"mill".*$',t,re.M)
    if not m: print(p,'no result',t.strip().splitlines()[-1][:80]); continue
    j=json.loads(m.group(0))['mill']; q=lambda k:j.get(k,0)
    print(f"{p.split('/')[-1]:28} wall {q('wall'):7.2f} s, compiling {q('start_ms')/1000:5.2f}, rest {q('wall')-q('start_ms')/1000:7.2f}; GPU {q('lines_ms')/1000:7.2f} s, trips {q('duo_trips')}, rounds {q('rounds')}, last ticks {q('ones')}, cells {q('cells')}")
