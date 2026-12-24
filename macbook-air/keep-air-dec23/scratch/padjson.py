import re,json,sys
S,OUT,MAP,W,T=sys.argv[1:6]
t=open(f'{S}/pads-{MAP}.txt').read()
add={}
for m in re.finditer(r'(one|both) in +(\d+) ticks: on the real places what we get +(-?[\d.]+) on average.*?\n +what they get +(-?[\d.]+) on average',t):
    add[f'{m.group(1)}-{m.group(2)}']=[float(m.group(3)),float(m.group(4))]
real={}
for m in re.finditer(r'(\d+) real games (\d+) ticks before: we took ([\d.]+), they ([\d.]+); for nobody ([\d.]+) and ([\d.]+), with the power-ups ([\d.]+) and ([\d.]+); the difference goes along with the game\'s: for nobody (\S+), (\S+) \(\+-(\S+)\), with them (\S+), (\S+) \(\+-(\S+)\)',t):
    g=m.groups(); real[g[1]]={'games':int(g[0]),'really':[float(g[2]),float(g[3])],'nobody':[float(g[4]),float(g[5])],'with':[float(g[6]),float(g[7])],'along':{'nobody':g[8:11],'with':g[11:14]}}
homes={'columns':(111,213,410),'pillars':(None,None,424),'arena':(121,231,441)}[MAP]
mm=re.search(r'; (\d+) homes with both mirrors, (\d+) with one',t); H,H1=int(mm.group(1)),int(mm.group(2))
out={'map':MAP+'-21','what':f'what the two power-up pads (10,8) and (10,12) add to {MAP}-5e-nobody, hp: G, then L, one byte each, signed, 1/5 hp (both there: at most 25.4)',
 'files':{'both-0':'both lie there now','both-K':'both come in K ticks (K = 1: at the end of this tick)','one-0':'the one on (10,8) lies there, the other is gone','one-K':'the one on (10,8) comes in K ticks, the other is gone'},
 'reads':'-0.add.gz is the table itself; -K.diff.gz is table K less table K-1, byte by byte, modulo 256: add them up from 0 to K. Parts: join, then unzip. Sums of the whole tables in the .sha256 file.',
 'order':f'both: as the .still files: [our home of {H}][our wait * 22 + their wait][their tile of {homes[2]}], both mirrors. one: the same with homes only for the left-right mirror: {H1} homes, the tiles with x <= 10 in the order of the tiles; if x > 10 mirror both fighters left-right. For the pad on (10,12) first mirror both fighters top-bottom (y to 20 - y).',
 'use':{'nobody has power, pads come in K':'nobody + both-K','one was taken, the other lies there, the taker has t ticks left':'powered table for t + one-0 (the taker is ours or theirs)','a pad comes back in K':'+ one-K, for each pad for itself','standing on a pad when it comes, stepping on it, dashing over it':'taken: powered table for 50 ticks at the place where the move ends, + one-0 of the other pad if that lies there; a dash comes before a step'},
 'mean':add,'against real games':real,'share':0.35}
json.dump(out,open(OUT,'w'),indent=1); print(len(add),len(real),H,H1)
