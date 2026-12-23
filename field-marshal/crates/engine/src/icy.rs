//! What a ready frost adds on someone whose dash is gone: a formula of small trees, fitted to turns solved 7 ticks deep with the frost and without (the setups
//! thread's MAP-frost-fit.json).

use serde_json::Value;

use super::NO_DASH;
use crate::geom::{chebyshev, P};
use crate::movemap::{MoveMap, Wait};

/// The ticks a dash made in this very tick still takes.
const DASHED: i32 = 11;

struct Node {
    /// the number it asks for; none: `value` is the answer
    of: Option<usize>,
    most: f32,
    next: [usize; 2],
    value: f32,
}

pub struct Icy {
    base: f32,
    trees: Vec<Vec<Node>>,
    /// by tile: how many tiles without a wall there are in the 3x3 and the 5x5 around it
    free: Vec<[f32; 2]>,
}

/// The ticks each is still without its step and its weapons (gun, push, frost).
#[derive(Clone, Copy)]
pub struct Waiting {
    pub feet: Wait,
    pub arms: [u8; 3],
}

impl Icy {
    pub fn read(m: &MoveMap, b: &[u8]) -> Result<Icy, String> {
        let v: Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        let number = |v: &Value| v.as_f64().ok_or("frost: a number is missing");
        let rate = number(&v["rate"])?;
        let mut trees = Vec::new();
        for t in v["trees"].as_array().ok_or("frost: no trees")? {
            let mut tree = Vec::new();
            for n in t.as_array().ok_or("frost: a tree without nodes")? {
                let of = number(&n[0])?;
                tree.push(Node { of: (of >= 0.0).then_some(of as usize), most: number(&n[1])? as f32, next: [number(&n[2])? as usize, number(&n[3])? as usize], value: (rate * number(&n[4])?) as f32 });
            }
            trees.push(tree);
        }
        let floor: Vec<P> = m.tiles.iter().map(|t| m.tile(*t)).collect();
        let around = |p: &P, far: i32| floor.iter().filter(|q| chebyshev(**q, *p) <= far).count() as f32;
        let icy = Icy { base: number(&v["base"])? as f32, trees, free: floor.iter().map(|p| [around(p, 1), around(p, 2)]).collect() };
        for e in v["examples"].as_array().into_iter().flatten() {
            let x: Vec<f32> = e["x"].as_array().into_iter().flatten().filter_map(|x| x.as_f64().map(|x| x as f32)).collect();
            if (icy.of(&x) - number(&e["adds"])? as f32).abs() > 0.02 {
                return Err("frost: an example comes out wrong".into());
            }
        }
        Ok(icy)
    }

    fn of(&self, x: &[f32]) -> f32 {
        let leaf = |t: &Vec<Node>| {
            let mut n = &t[0];
            while let Some(of) = n.of {
                n = &t[n.next[(x[of] > n.most) as usize]];
            }
            n.value
        };
        self.base + self.trees.iter().map(leaf).sum::<f32>()
    }

    /// What the frost of the one at `a` adds on the one at `b` (their places on the map, `apart` along x and y); 0 if that one can leave.
    pub fn adds(&self, a: Waiting, b: Waiting, at: usize, apart: [i32; 2]) -> f32 {
        if b.feet.dash.max(b.feet.held) < NO_DASH as i32 && b.feet.held <= 1 {
            return 0.0;
        }
        // (it dashed this very tick)
        let just = b.feet.held == 1 && b.feet.dash >= DASHED;
        let [far, near] = [apart[0].abs().max(apart[1].abs()), apart[0].abs().min(apart[1].abs())];
        let whole = [just as i32, (b.feet.held > 0 && !just) as i32, b.feet.held, far, near].map(|x| x as f32);
        let [f3, f5] = self.free[at];
        let x = [whole[0], whole[1], whole[2], whole[3], whole[4], f3, f5, a.feet.step as f32, a.feet.dash as f32, a.arms[0] as f32, a.arms[1] as f32, b.feet.step as f32, b.feet.dash as f32, b.arms[0] as f32, b.arms[1] as f32, b.arms[2] as f32];
        self.of(&x).max(0.0)
    }
}
