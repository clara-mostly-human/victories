"""share.py PROFILE NAME=REGEX...: each busy sample counted once, for the first NAME whose regex is anywhere in its stack from the leaf up."""
import re,sys,collections
lines=open(sys.argv[1]).read().split('\n'); want=[(a.split('=',1)[0],re.compile(a.split('=',1)[1])) for a in sys.argv[2:]]
s=next(i for i,l in enumerate(lines) if 'Call graph' in l); e=next(i for i,l in enumerate(lines) if 'Total number in stack' in l)
rows=[]
for l in lines[s+1:e]:
    m=re.match(r'^([ +!:|]*)(\d+) (.*)$',l)
    if m: rows.append((len(m.group(1)),int(m.group(2)),re.sub(r'  \(in .*','',m.group(3))))
idle=re.compile(r'psynch|semwait|park|__ulock|mach_msg|kevent|workq_kernreturn|semaphore')
C=collections.Counter(); stack=[]; O=collections.Counter()
for i,(d,c,f) in enumerate(rows):
    while stack and stack[-1][0]>=d: stack.pop()
    k=i+1; ch=0
    if k<len(rows) and rows[k][0]>d:
        cd=rows[k][0]
        while k<len(rows) and rows[k][0]>d:
            if rows[k][0]==cd: ch+=rows[k][1]
            k+=1
    stack.append((d,c,f)); sl=c-ch
    if sl>0 and not idle.search(f):
        n='the rest'
        for q in reversed(stack):
            n=next((a for a,b in want if b.search(q[2])),None)
            if n: break
        C[n or 'the rest']+=sl
        if not n: O[re.sub(r'.*grow3','',f)[-48:]]+=sl
t=sum(C.values())
print(' | '.join('%s %.1f%%'%(k,100*v/t) for k,v in C.most_common())); print('   rest:',', '.join('%s %.1f'%(k,100*v/t) for k,v in O.most_common(9)))
