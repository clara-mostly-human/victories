//! ownpicture MAP FILES.own...: how right is a side's picture of an opponent it can't see? Against what the other side knew of itself in the same tick:
//! the believed hp (the likeliest guess) and the tile, over all turns out of sight.
use std::collections::HashMap;
use victris_engine::ownlog::{Game, UNSEEN};

fn main() {
    let a: Vec<String> = std::env::args().skip(2).collect();
    let (mut n, mut all, mut low, mut high, mut off, mut on, mut near, mut games, mut hurt, mut hurt_low) = (0u32, 0u32, 0u32, 0u32, 0f64, 0u32, 0u32, 0u32, 0u32, 0u32);
    // pads: turns x pads; believed there though the other knows it took it; believed taken though the other took none; its return off, by how much
    let mut pads = [[0f64; 5]; 2];
    let e = victris_engine::Engine::shipped(&std::env::args().nth(1).unwrap());
    // each gun: believed ready though reloading, by how much; believed reloading though ready; both right to a tick
    let mut guns = [[0f64; 4]; 5];
    for g in a.iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        games += 1;
        let own: HashMap<(i32, u8), _> = g.recs.iter().map(|r| ((r.tick, r.me), r.s.fighters[r.me as usize])).collect();
        let whole: HashMap<(i32, u8), _> = g.recs.iter().map(|r| ((r.tick, r.me), r.s.pads)).collect();
        for r in &g.recs {
            all += 1;
            if let Some(o) = whole.get(&(r.tick, 1 - r.me)) {
                for (i, d) in e.map.pads.iter().enumerate() {
                    let q = &mut pads[(d.kind == victris_engine::map::PadKind::Power) as usize];
                    let (a, b) = (r.s.pads[i], o[i]);
                    q[0] += 1.0;
                    // (each side knows best what it took itself: where they differ, a pad taken is the truth but for a guess that took it)
                    if a.available && !b.available { q[1] += 1.0; }
                    if !a.available && b.available { q[2] += 1.0; }
                    if !a.available && !b.available && (a.respawn_tick - b.respawn_tick).abs() >= 2 { q[3] += 1.0; q[4] += (a.respawn_tick - b.respawn_tick).abs() as f64; }
                }
            }
            if r.kind != UNSEEN { continue; }
            let Some(t) = own.get(&(r.tick, 1 - r.me)) else { continue };
            let b = r.s.fighters[1 - r.me as usize];
            let d = t.hp - b.hp;
            n += 1;
            low += (d >= 5) as u32;
            high += (d <= -5) as u32;
            off += d.abs() as f64;
            let f = |c: &victris_engine::state::Fighter| [c.cd_attack[0] as i32, c.cd_attack[1] as i32, c.cd_attack[2] as i32, c.cd_dash as i32, (c.power_until - r.tick).max(0)];
            for (g, (t, b)) in guns.iter_mut().zip(f(t).iter().zip(f(&b))) {
                g[0] += (*t > 0) as u8 as f64;
                g[1] += (*t > b + 1) as u8 as f64;
                g[2] += (*t > b + 1) as u8 as f64 * (t - b) as f64;
                g[3] += (b > t + 1) as u8 as f64;
            }
            let far = (t.pos[0] - b.pos[0]).abs().max((t.pos[1] - b.pos[1]).abs());
            on += (far == 0) as u32;
            near += (far <= 2) as u32;
            if b.hp <= 98 || t.hp <= 98 { hurt += 1; hurt_low += (d >= 5) as u32; }
        }
    }
    let _ = &guns;
    for (w, q) in ["health", "power"].iter().zip(pads) {
        println!("   {w} pads, all turns: {:.1}% believed there though taken, {:.1}% believed taken though there, {:.1}% its return off by 2 ticks or more (by {:.1})", 100.0 * q[1] / q[0], 100.0 * q[2] / q[0], 100.0 * q[3] / q[0], q[4] / q[3].max(1.0));
    }
    let p = |k: u32, of: u32| 100.0 * k as f64 / of.max(1) as f64;
    println!("{games} games, {n} turns out of sight ({:.0}% of all): the other's hp believed 5 or more too low in {:.1}%, too high in {:.1}%, off by {:.1} on average; of the {hurt} with 30 or more missing too low in {:.1}%; its tile right in {:.1}%, within 2 in {:.1}%",
        p(n, all), p(low, n), p(high, n), off / n.max(1) as f64, p(hurt_low, hurt), p(on, n), p(near, n));
    for (w, g) in ["shot", "frost", "push", "dash", "power-up"].iter().zip(guns) {
        println!("   {w}: running in {:.1}% of these turns; believed shorter in {:.1}% (by {:.1} ticks), longer in {:.1}%", 100.0 * g[0] / n as f64, 100.0 * g[1] / n as f64, g[2] / g[1].max(1.0), 100.0 * g[3] / n as f64);
    }
}
