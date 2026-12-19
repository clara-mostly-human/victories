//! cornershots: on a map, how often can a shot reach a tile that cannot be seen?
//!
//! Sight is the segment between two tile centres. A shot is a ray from the shooter's tile
//! centre toward any point, and it hits a fighter whose tile's interior it passes through. So a
//! ray aimed off the target's centre can pass a wall corner that blocks the centre line: the
//! target is out of sight and can still be hit. This counts, for every ordered pair of open
//! tiles by distance, the pairs in sight, and the pairs out of sight that some ray (aim points
//! up to --reach tiles off the shooter, 30 unless given) reaches without crossing a wall, and the
//! pairs no such ray reaches but a shot off one wall does (`MapData::shot_aim_off_wall`).
//!
//!   cornershots [--map columns-21] [--reach 30] [--dump FILE]
//!
//! --dump FILE writes one line a tile (row by row), one letter for every tile of the map as
//! the target: # wall, S in sight (centre line clear, within the sight radius), R out of
//! sight but reached by a ray within the sight radius, B reached only off a wall, . neither.

use victris_engine::geom::{chebyshev, ray_tiles, Ray, RayBuf, SUB};

fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let map: String = arg(&args, "--map", String::from("columns-21"));
    let reach: i32 = arg(&args, "--reach", 30);
    let e = victris_engine::Engine::shipped(&map);
    let m = &e.map;
    let speed = e.rules.attacks.iter().find_map(|a| match a.kind { victris_engine::rules::AttackKind::Projectile { speed, bounces, .. } if bounces > 0 => Some(speed), _ => None }).unwrap_or(0);
    let open: Vec<[i32; 2]> = (0..m.h).flat_map(|y| (0..m.w).map(move |x| [x, y])).filter(|p| !m.is_wall(*p)).collect();
    let span = (m.w.max(m.h)) as i64;
    // by distance: pairs, in sight, out of sight but reached by a ray, of those within the sight radius
    let mut rows = vec![[0u64; 4]; 64];
    let mut buf: Box<RayBuf<192>> = Box::new(RayBuf::new());
    for a in open.iter() {
        // every open tile some ray from `a` reaches before a wall
        let mut hit = vec![false; (m.w * m.h) as usize];
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let ray = Ray::new(*a, [a[0] + dx, a[1] + dy]);
                ray_tiles(&ray, 0, span * SUB, &mut buf);
                for rt in buf.as_slice() {
                    if rt.tile == *a {
                        continue;
                    }
                    if m.is_wall(rt.tile) {
                        break;
                    }
                    hit[(rt.tile[1] * m.w + rt.tile[0]) as usize] = true;
                }
            }
        }
        for b in open.iter().filter(|b| *b != a) {
            let d = chebyshev(*a, *b) as usize;
            let seen = m.has_line_of_sight(*a, *b);
            rows[d][0] += 1;
            rows[d][1] += seen as u64;
            let direct = hit[(b[1] * m.w + b[0]) as usize];
            rows[d][2] += (!seen && direct) as u64;
            rows[d][3] += (!seen && !direct && m.shot_aim_off_wall(*a, *b, speed).is_some()) as u64;
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--dump") {
        let mut text = String::new();
        for y in 0..m.h {
            for x in 0..m.w {
                let a = [x, y];
                for by in 0..m.h {
                    for bx in 0..m.w {
                        let b = [bx, by];
                        let near = chebyshev(a, b) <= e.rules.sight_radius;
                        text.push(if m.is_wall(a) || m.is_wall(b) {
                            '#'
                        } else if a != b && near && m.has_line_of_sight(a, b) {
                            'S'
                        } else if a != b && near && m.shot_aim(a, b).is_some() {
                            'R'
                        } else if a != b && near && m.shot_aim_off_wall(a, b, speed).is_some() {
                            'B'
                        } else {
                            '.'
                        });
                    }
                }
                text.push('\n');
            }
        }
        std::fs::write(&args[i + 1], text).expect("cannot write --dump");
    }
    println!("{map}: {} open tiles, aim points up to {reach} tiles off the shooter", open.len());
    println!("  dist   pairs  centre line clear  blocked but a ray reaches it  only off a wall  (shares of the blocked)");
    for (d, r) in rows.iter().enumerate().filter(|(_, r)| r[0] > 0) {
        let blocked = r[0] - r[1];
        println!("  {d:>4} {:>7} {:>8} ({:>3.0}%) {:>10} ({:>3.0}%) {:>10} ({:>3.0}%)", r[0], r[1], 100.0 * r[1] as f64 / r[0] as f64, r[2], 100.0 * r[2] as f64 / blocked.max(1) as f64, r[3], 100.0 * r[3] as f64 / blocked.max(1) as f64);
    }
}
