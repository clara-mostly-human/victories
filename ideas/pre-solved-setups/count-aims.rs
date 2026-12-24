use std::collections::HashSet;
use victris_engine::{Engine, geom::P, rules::AttackKind};
use victris_engine::geom::{Ray,ShotBuf,shot_tiles,SUB};
fn main(){
  let e=Engine::shipped("columns-21");
  let a=e.rules.attacks.iter().find(|a| matches!(a.kind,AttackKind::Projectile{..})).unwrap();
  let AttackKind::Projectile{speed,bounces,..}=a.kind else{unreachable!()};
  println!("speed {speed} bounces {bounces} cooldown {} damage {}",a.cooldown,a.damage);
  let start:P=[9,7];
  let dirs=[[0,-1],[1,-1],[1,0],[1,1],[0,1],[-1,1],[-1,0],[-1,-1]];
  let names=["N","NE","E","SE","S","SW","W","NW"];
  let mut froms=vec![("stay".to_string(),start)];
  for (i,d) in dirs.iter().enumerate(){ for (w,n) in [("step",1),("dash",3)]{ let mut p=start; if e.map.step_blocked(p,victris(d)){continue;} for _ in 0..n{ if e.map.step_blocked(p,victris(d)){break;} p=[p[0]+d[0],p[1]+d[1]]; } froms.push((format!("{w} {}",names[i]),p)); } }
  // the tiles crossed tick by tick until a wall or the edge: the path
  let ends=|m:usize| move |v:&Vec<Vec<P>>| v[..v.len().min(m)].to_vec();
  let path=|from:P,to:P|->Vec<Vec<P>>{ let (mut o,mut d)=(from,[to[0]-from[0],to[1]-from[1]]); let mut left=bounces; let mut b=ShotBuf::new(); let mut v=vec![]; let mut k=0i64;
    'fly: while v.len()<60 { let ray=Ray::new(o,[o[0]+d[0],o[1]+d[1]]); let q=k*speed as i64*SUB; let r=victris_engine::geom::sub_to_tile(victris_engine::geom::ray_point(&ray,q)); let mut last=[r[0] as i32,r[1] as i32];
      shot_tiles(&ray,q,q+speed as i64*SUB,&mut b); let mut t=vec![];
      for x in b.as_slice(){ if e.map.is_wall(x.tile){ let (wx,wy)=(x.tile[0]-last[0],x.tile[1]-last[1]); v.push(std::mem::take(&mut t));
          if left>0 && wx.abs()+wy.abs()==1 { o=last; if wx!=0{d[0]=-d[0];} if wy!=0{d[1]=-d[1];} k=0; left-=1; continue 'fly; } return v; }
        t.push(x.tile); last=x.tile; }
      v.push(t); k+=1; } v};
  // where the other can stand when a shot of tick k passes: its own steps and dash
  let mut now:HashSet<(P,i32,i32)>=HashSet::from([([8,9],0,0)]); let mut on:Vec<HashSet<P>>=vec![];
  for _ in 0..24 { let mut next=HashSet::new(); let mut hit=HashSet::new();
    for (p,m,d) in &now { let (m1,d1)=((m-1).max(0),(d-1).max(0));
      hit.insert(*p); next.insert((*p,m1,d1));
      for q in 0..8u8 { if *m==0 && !e.map.step_blocked(*p,q){ let v=victris_engine::geom::DIR_VEC[q as usize]; let t=[p[0]+v[0],p[1]+v[1]]; hit.insert(t); next.insert((t,1,d1)); }
        if *d==0 { let mut t=*p; for _ in 0..3 { if e.map.step_blocked(t,q){break;} let v=victris_engine::geom::DIR_VEC[q as usize]; t=[t[0]+v[0],t[1]+v[1]]; } next.insert((t,m1,11)); } } }
    on.push(hit); now=next; }
  println!("tiles the other can be on by tick {:?}",on.iter().map(|h|h.len()).collect::<Vec<_>>());
  let mut rows=vec![];
  for (n,f) in &froms{ let mut all=HashSet::new(); let mut map=HashSet::new();
    for y in -124..=124{for x in -124..=124{ if [x,y]!=[0,0]{ let t=[f[0]+x,f[1]+y]; let p=path(*f,t); if t[0]>=0&&t[1]>=0&&t[0]<21&&t[1]<21{map.insert(p.clone());} all.insert(p);} }}
    let hits=|p:&Vec<Vec<P>>,m:usize| p.iter().take(m).enumerate().any(|(k,t)| t.iter().any(|t| on[k].contains(t)));
    let c=[1usize,2,3,4,6,14].map(|m| all.iter().filter(|p| hits(p,m)).count());
    let cm=[1usize,2,3,4,6,14].map(|m| map.iter().filter(|p| hits(p,m)).count());
    // merged: paths that touch the same places of the other in the same ticks
    let g:HashSet<Vec<(usize,P)>>=all.iter().map(|p| p.iter().take(14).enumerate().flat_map(|(k,t)| t.iter().filter(|t| on[k].contains(*t)).map(move |t|(k,*t)).collect::<Vec<_>>()).collect::<Vec<_>>()).filter(|v:&Vec<(usize,P)>| !v.is_empty()).collect();
    println!("{n}: paths {} touch it within 1,2,3,4,6,14 ticks {c:?}; aims on the map {} touch {cm:?}; told apart by what they can touch {}",all.len(),map.len(),g.len()); rows.push((all.len(),c,g.len(),map.len(),cm)); }
  let q=|mut v:Vec<usize>|{v.sort(); (v[0],v[v.len()/2],v[v.len()-1])};
  println!("paths {:?}",q(rows.iter().map(|r|r.0).collect()));
  for i in 0..6 { println!("touch {:?}, on-map {:?}",q(rows.iter().map(|r|r.1[i]).collect()),q(rows.iter().map(|r|r.4[i]).collect())); }
  println!("told apart {:?}",q(rows.iter().map(|r|r.2).collect()));
}
fn victris(d:&[i32;2])->u8{ victris_engine::geom::DIR_VEC.iter().position(|v| v[0]==d[0]&&v[1]==d[1]).unwrap() as u8 }
