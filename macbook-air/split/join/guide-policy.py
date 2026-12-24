import sys
p=sys.argv[1]+'/crates/bot/src/policy.rs'
s=open(p).read()
def once(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a[:100])
    s=s.replace(a,b)
once("""                let from = flown.filter(|k| k.tick + 1 == s.tick).map(|k| k.root);
""","""                // `store_guide`: the exact solver beside it, on that many cores of its own
                let beside = (pb.store_guide > 0).then(|| {
                    let end = started + std::time::Duration::from_millis(deadline);
                    let b = crate::guide::start(e, &s, me, crate::solvedplay::book(pb), net, config(pb.tree_pv_flow_nodes), guide_how(pb, None, started, end));
                    seat.guide = Some(b.guide.clone());
                    b
                });
                let from = flown.filter(|k| k.tick + 1 == s.tick).map(|k| k.root);
""")
once("""                    let Some((turn, q)) = pv_turn(t, pb, &s, &f.root) else { return idle };
                    if let Some(stamp)""","""                    let Some((turn, q)) = pv_turn(t, pb, &s, &standing(&f.root, me, f.settled[me].as_deref())) else { return idle };
                    if let Some(b) = &beside {
                        LAST_GUIDED.with(|l| *l.borrow_mut() = Some(Guided { said: Some(b.said()), lengths: vec![f.lines as u64], reused: f.reused, held: [0; 2], passed: Default::default(), found: Default::default(), recalled: Default::default() }));
                    }
                    if let Some(stamp)""")
once("""note: if f.stamp.is_some() { "pv-gpu-flow" } else { "pv-gpu-flow-late" } };""","""note: if f.stamp.is_none() { "pv-gpu-flow-late" } else if beside.is_some() { "pv-gpu-flow-guided" } else { "pv-gpu-flow" } };""")
once("""                let among = crate::solvedplay::among();
                let how = crate::guide::How { among, threads: pb.store_guide as usize, ticks: pb.store_guide_ticks, further: pb.store_guide_further, margin: pb.store_guide_hp, least: pb.store_guide_lines, line: pb.store_guide_line, ahead: pb.store_guide_ahead, busy: pb.store_guide_busy, shelf, started, end };
                let b = crate::guide::start(e, &s, me, crate::solvedplay::book(pb), net, search.cfg, how);
""","""                let b = crate::guide::start(e, &s, me, crate::solvedplay::book(pb), net, search.cfg, guide_how(pb, shelf, started, end));
""")
once("""            let mut stood = root.clone();
            if let Some(l) = settled {
                stood[me].iter_mut().zip(l).filter(|(_, ok)| !ok).for_each(|(a, _)| a.1 = 0);
            }
            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &stood) else { return idle };
""","""            let Some((mut turn, mut q)) = pv_turn(t, pb, &s, &standing(&root, me, settled.as_deref())) else { return idle };
""")
once("""fn pv_turn(t: &Tracker,""","""/// The root's turns with those of fighter `me` alone that a solver has left standing, where it said anything of them.
fn standing(root: &[Vec<(RawTurn, u32, f32)>; 2], me: usize, settled: Option<&[bool]>) -> [Vec<(RawTurn, u32, f32)>; 2] {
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

/// How the playbook wants the solver beside a search (`store_guide`).
fn guide_how(pb: &Playbook, shelf: Option<&'static crate::searched::Searched>, started: Instant, end: Instant) -> crate::guide::How {
    crate::guide::How { among: crate::solvedplay::among(), threads: pb.store_guide as usize, ticks: pb.store_guide_ticks, further: pb.store_guide_further, margin: pb.store_guide_hp, least: pb.store_guide_lines, line: pb.store_guide_line, ahead: pb.store_guide_ahead, busy: pb.store_guide_busy, shelf, started, end }
}

fn pv_turn(t: &Tracker,""")
open(p,'w').write(s)
