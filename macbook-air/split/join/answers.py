# a refused turn that stands only as an answer is searched, not played: python3 -I answers.py FIELD-MARSHAL
import sys
R=sys.argv[1]+'/'
def edit(p, subs):
    s=open(R+p).read()
    for a,b in subs:
        assert s.count(a)==1,(p,s.count(a),a[:90])
        s=s.replace(a,b)
    open(R+p,'w').write(s)
edit('crates/bot/src/guide.rs',[
("""    /// the position on the board as it was solved, tick by tick
    pub settled: Vec<crate::gather::Settled>,
}
""","""    /// the position on the board as it was solved, tick by tick
    pub settled: Vec<crate::gather::Settled>,
    /// our turns that stand only as the answer to a turn of the other, by the last word: the search has to know of them, or that turn
    /// looks better than it is, but they give up more than the margin themselves and are not to be played
    pub only: Vec<RawTurn>,
}
"""),
("""        let left = [0, 1].map(|z| j[z].open.iter().filter(|o| **o).count() + j[z].more.len());
        let mut s = held(&sh.said);
""","""        let left = [0, 1].map(|z| j[z].open.iter().filter(|o| **o).count() + j[z].more.len());
        let mut s = held(&sh.said);
        s.only = j[0].answers.clone();
"""),
("""                let known = j[z].more.iter().position(|m| *m == l[z][i]).map(|k| j[z].more.remove(k)).is_some();
""","""                let known = j[z].more.iter().position(|m| *m == l[z][i]).map(|k| j[z].more.remove(k)).is_some();
                if ok {
                    j[z].answers.retain(|a| *a != l[z][i]);
                }
"""),
# the hidden form
("""        let out: Vec<usize> = (0..ours.len()).filter(|i| !j[0].open[*i]).collect();
""","""        // (one that stands only as an answer to a turn of theirs costs more than the margin too)
        let out: Vec<usize> = (0..ours.len()).filter(|i| !j[0].open[*i] || j[0].answers.contains(&ours[*i])).collect();
"""),
("""        let us = Keep::Open(p.lists[0].iter().map(ok).collect(), j[0].more.iter().filter(|t| ok(t)).copied().collect());
""","""        // (the search on this position has to know of the answers to turns of theirs, played or not)
        let look = |t: &RawTurn| ok(t) || j[0].answers.contains(t);
        let us = Keep::Open(p.lists[0].iter().map(look).collect(), j[0].more.iter().filter(|t| look(t)).copied().collect());
"""),
("""        held(&sh.said).root.push(Stage { ticks: p.depth, worth""","""        held(&sh.said).only = j[0].answers.iter().filter(|t| !ok(t)).copied().collect();
        held(&sh.said).root.push(Stage { ticks: p.depth, worth"""),
])
edit('crates/bot/src/policy.rs',[
("""fn standing(root: &[Vec<(RawTurn, u32, f32)>; 2], me: usize, settled: Option<&[bool]>) -> [Vec<(RawTurn, u32, f32)>; 2] {
    let mut out = root.clone();
    if let Some(l) = settled {
        let mut i = 0;
        out[me].retain(|_| {
            i += 1;
            l[i - 1]
        });
    }
    out
}
""","""/// `only`: those of them that stand for the search alone, as answers to the other's turns (`guide::Said::only`).
fn standing(root: &[Vec<(RawTurn, u32, f32)>; 2], me: usize, settled: Option<&[bool]>, only: &[RawTurn]) -> [Vec<(RawTurn, u32, f32)>; 2] {
    let mut out = root.clone();
    if let Some(l) = settled {
        let mut i = 0;
        out[me].retain(|_| {
            i += 1;
            l[i - 1]
        });
        if out[me].iter().any(|a| a.1 > 0 && !only.contains(&a.0)) {
            out[me].retain(|a| !only.contains(&a.0));
        }
    }
    out
}
"""),
("""                    let Some((turn, q)) = pv_turn(t, pb, &s, &standing(&f.root, me, f.settled[me].as_deref())) else { return idle };
                    if let Some(b) = &beside {
""","""                    let only = beside.as_ref().map(|b| b.said().only).unwrap_or_default();
                    let Some((turn, q)) = pv_turn(t, pb, &s, &standing(&f.root, me, f.settled[me].as_deref(), &only)) else { return idle };
                    if let Some(b) = &beside {
"""),
("""SolverSaid { last, changed: f.turned[me] })));""","""SolverSaid { last, changed: f.turned[me], answer: f.settled[me].is_some() && standing(&f.root, me, f.settled[me].as_deref(), &[])[me].iter().max_by_key(|a| a.1).is_some_and(|a| only.contains(&a.0)) })));"""),
("""            let settled = search.settled(me);
            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &standing(&root, me, settled.as_deref())) else { return idle };
""","""            let settled = search.settled(me);
            let only = beside.as_ref().map(|b| b.said().only).unwrap_or_default();
            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &standing(&root, me, settled.as_deref(), &only)) else { return idle };
"""),
("""            heard_since(&b.guide, me, list, settled);
        }
""","""            heard_since(&b.guide, me, list, settled);
            let only = b.said().only;
            if let Some(l) = settled {
                list.iter().zip(l.iter_mut()).for_each(|(a, ok)| *ok &= !only.contains(&a.0));
            }
        }
"""),
("""SolverSaid { last, changed: most(&pooled) != was })));""","""SolverSaid { last, changed: most(&pooled) != was, answer: false })));"""),
])
