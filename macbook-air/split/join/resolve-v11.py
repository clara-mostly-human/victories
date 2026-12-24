# the same for v11's release (4d29c1064): python3 -I resolve-v11.py REPO
import re,sys
src=open('/Users/me/Projects/victris/split/join/resolve.py').read().split("solve('Cargo.toml'")[0]
exec(src)
gap=lambda end:(lambda o,t:o+[end+'}\n','\n']+t)
rgap=lambda o,t:t+['}\n','\n']+o
p0=lambda o,t:[l.replace('&mut self.pass,','&mut self.pass[0],').replace('&mut self.x,','&mut self.x[0],') for l in o]
def custom(o,t):
    t=''.join(t)
    b=t.index("            let lengths: Vec<u64>"); c=t.index("            if let Some(i) = pv_wander("); a=t.index("            let Some((mut turn, _, mut q)) = root[me]")
    return [t[:a],"""            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &standing(&root, me, settled.as_deref())) else { return idle };
""",t[b:c]]
def guesses(o,t):
    s=''.join(o); a='even_root: pb.wide_root(), ..PvConfig::default() };'
    assert s.count(a)==1
    return [s.replace(a,'even_root: pb.wide_root(), lead_at: if pb.tree_pv_unseen_lead { pb.tree_pv_lead } else { 0 }, ..PvConfig::default() };')]
solve('Cargo.toml',[lambda o,t:['members = ["crates/engine", "crates/conformance", "crates/bot", "crates/fleet", "crates/gpunet", "crates/gpusearch", "crates/gpu"]\n']])
solve('crates/bot/src/lib.rs',[both])
solve('crates/engine/src/pvsearch.rs',[both,nodes,sight,rgap,ours,lead,p0,p0,gap('    '),ours])
solve('crates/engine/src/pvnet.rs',[ours,ours,ours])
solve('crates/bot/src/policy.rs',[gap(''),custom,ours,gap('')])
