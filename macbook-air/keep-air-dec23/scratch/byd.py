import sys,collections,math
# real games from tick 60: hp dealt less taken in the next ticks by distance, our dash, their push cold; within a game
R=collections.defaultdict(lambda:[0,0.0,0.0,0.0])
for l in open(sys.argv[1]):
    v=l.split(',')
    if int(v[1])<60 or v[14]!='0' or float(v[12])<30 or float(v[13])<30: continue
    d=min(int(v[3]),9); mine=int(v[4])//2; his=int(v[5])//2
    if his: continue
    k=0 if mine==0 else 1 if mine<3 else 2
    band=1 if d<=2 else 3 if d<=4 else 5 if d<=6 else 7
    for who in (int(v[2]),2):
        r=R[(who,k,band)]; r[0]+=1; r[1]+=float(v[15])-float(v[17]); r[2]+=float(v[16])-float(v[18]); 
for who in (0,1,2):
    print(('others (songbird the other)','songbird','all')[who])
    for k in (0,1,2):
        print('  our dash',('ready','back in 1-6','7+')[k],'theirs ready:',' | '.join(f'{b}: n {R[(who,k,b)][0]} takes {R[(who,k,b)][1]/max(1,R[(who,k,b)][0]):.1f} deals {R[(who,k,b)][2]/max(1,R[(who,k,b)][0]):.1f} net {(R[(who,k,b)][2]-R[(who,k,b)][1])/max(1,R[(who,k,b)][0]):+.1f}' for b in (1,3,5,7)))
