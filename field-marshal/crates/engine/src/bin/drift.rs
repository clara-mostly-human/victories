//! drift NETS LIST OUT: every tick of real games as one line a side, for grading only: the position (true), each network's value of it for that side, and what the
//! tick brought. LIST: "FILE SEATS NAME" a line, SEATS 0, 1 or 2 (both). The live bot's own value is joined to it by drift.py.
//! hurt / dealt: hp lost by this side / by the other in the tick: gun in sight, gun out of sight, frost, push, slam, zone, collision; got / ogot: health, power pads taken
use std::io::Write;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let nets: Vec<PvNet> = a[0].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let kinds = ["gun", "far", "frost", "push", "slam", "zone", "crash"];
    writeln!(out, "game me tick last z name oname x y ox oy hp ohp sight pow opow dash odash fr ofr gun ogun ppad pfill pd opd hfull hd ohd ice out oout {} {} hgot pgot ohgot opgot dashed odashed fg ff fz fp og of oz op {}",
        kinds.map(|k| format!("h_{k}")).join(" "), kinds.map(|k| format!("d_{k}")).join(" "), (0..nets.len()).map(|i| format!("n{i}")).collect::<Vec<_>>().join(" ")).unwrap();
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let Ok(r) = parse_replay(&std::fs::read_to_string(w[0]).unwrap()) else { continue };
        let Some(end) = &r.result else { continue };
        let z = match end.winner { Some(1) => 1, Some(2) => -1, _ => 0 };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut k = [Since::new(0), Since::new(1)];
        let mut ev = Vec::new();
        let id = std::path::Path::new(w[0]).file_name().unwrap().to_string_lossy().split('_').next().unwrap().trim_start_matches('g').to_string();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            for x in 0..2 { k[x].look(&e.rules, &e.map, s.tick, p[x], Some(p[1 - x])); }
            let b = s;
            ev.clear();
            e.step_events(&mut s, &t.turns, &mut ev);
            let sight = can_see(&e.rules, &e.map, p[0], p[1]);
            // what each side lost in this tick, and took
            let (mut lost, mut got, mut dashed) = ([[0i32; 7]; 2], [[0i32; 2]; 2], [0; 2]);
            // attacks sent: gun in sight, gun out of sight, frost, push
            let mut sent = [[0i32; 4]; 2];
            for v in &ev { match v {
                Event::Hit { target, attack, damage, .. } => lost[*target as usize - 1][match attack { 0 => 2, 2 => 3, _ => 1 - sight as usize }] += damage,
                Event::WallSlam { target, damage, .. } => lost[*target as usize - 1][4] += damage,
                Event::ZoneDamage { fighter, damage } => lost[*fighter as usize - 1][5] += damage,
                Event::Collision { fighters, damage, .. } => for f in fighters { if *f > 0 { lost[*f as usize - 1][6] += damage; } },
                Event::Pickup { fighter, kind, .. } => got[*fighter as usize - 1][(*kind == PadKind::Power) as usize] += 1,
                Event::Attack { fighter, attack, .. } => sent[*fighter as usize - 1][match attack { 0 => 2, 2 => 3, _ => 1 - sight as usize }] += 1,
                Event::Dash { fighter, .. } => dashed[*fighter as usize - 1] = 1,
                _ => {}
            } }
            let near = |p: [i32; 2], kind: PadKind, full: bool| e.map.pads.iter().enumerate().filter(|(i, d)| d.kind == kind && (!full || b.pads[*i].available)).map(|(_, d)| chebyshev(d.pos, p)).min().unwrap_or(99);
            let fill = e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == PadKind::Power).map(|(i, _)| if b.pads[i].available { 0 } else { b.pads[i].respawn_tick - b.tick }).min().unwrap_or(999);
            let full = |kind: PadKind| e.map.pads.iter().enumerate().filter(|(i, d)| d.kind == kind && b.pads[*i].available).count();
            for x in 0..2 {
                if w[1] != "2" && w[1] != x.to_string() { continue; }
                let y = 1 - x;
                let (f, o) = (&b.fighters[x], &b.fighters[y]);
                let sign = if x == 0 { 1 } else { -1 };
                // the other's frost over this side's tile
                let ice = b.areas().iter().filter(|q| q.owner as usize == y && chebyshev(q.pos, f.pos) <= 1).count();
                let mut c = b;
                c.since = k[x];
                let q = |g: &victris_engine::state::Fighter| chebyshev(g.pos, e.map.center) - b.zone_radius;
                let j = |v: &[i32]| v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
                write!(out, "{id} {x} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {fill} {} {} {} {} {} {ice} {} {} {} {} {} {} {} {} {} {}", b.tick, r.ticks.len(), z * sign, r.bots[x].replace(' ', "_"), r.bots[y].replace(' ', "_"),
                    f.pos[0], f.pos[1], o.pos[0], o.pos[1], f.hp, o.hp, sight as u8, f.power_until.saturating_sub(b.tick).max(0), o.power_until.saturating_sub(b.tick).max(0), f.cd_dash, o.cd_dash, f.cd_attack[0], o.cd_attack[0], f.cd_attack[1], o.cd_attack[1],
                    full(PadKind::Power), near(f.pos, PadKind::Power, false), near(o.pos, PadKind::Power, false), full(PadKind::Health), near(f.pos, PadKind::Health, true), near(o.pos, PadKind::Health, true),
                    q(f), q(o), j(&lost[x]), j(&lost[y]), j(&got[x]), j(&got[y]), dashed[x], dashed[y], j(&sent[x]), j(&sent[y])).unwrap();
                for n in &nets { write!(out, " {:.4}", n.eval(e, &c).v0 * sign as f32).unwrap(); }
                writeln!(out).unwrap();
            }
        }
    }
}
