//! A network on one processor core, many boards at once (`corenet.c`): what the search's own core does for boards that wait for the
//! Neural Engine while it has nothing else to do.

use crate::{Tables, OUT};
use victris_engine::pvnet::{PvNet, CLASSES, IN};

#[repr(C)]
struct Raw { n_in: i32, h1: i32, h2: i32, out: i32, w: [*const f32; 3], b: [*const f32; 3] }
extern "C" {
    fn gs_core_net(c: *const Raw, x: *const u16, x_row: usize, n: i32, y: *mut u16, y_row: usize, room: *mut f32);
}
pub struct CoreNet {
    net: PvNet,
    /// the last layer, the score and the kinds of turn side by side
    last: Vec<f32>,
    bias: Vec<f32>,
    room: Vec<f32>,
}
impl CoreNet {
    pub fn new(net: &PvNet) -> CoreNet {
        let net = net.widened();
        let (last, bias) = last_layer(&net);
        CoreNet { net, last, bias, room: Vec::new() }
    }
    /// `n` boards: `IN` halves each at `x`, `x_row` from one to the next, and `OUT` each to `y`.
    /// # Safety
    /// The memory is there and nobody writes to it.
    pub unsafe fn read(&mut self, x: *const u16, x_row: usize, n: usize, y: *mut u16, y_row: usize) {
        let (l, h1, h2, w) = (self.net.layout(), self.net.h1, self.net.h2, &self.net.w);
        let need = n * (IN + h1 + h2 + OUT);
        if self.room.len() < need { self.room.resize(need, 0.0); }
        let raw = Raw { n_in: IN as i32, h1: h1 as i32, h2: h2 as i32, out: OUT as i32, w: [w[l.t1..].as_ptr(), w[l.t2..].as_ptr(), self.last.as_ptr()], b: [w[l.b1..].as_ptr(), w[l.b2..].as_ptr(), self.bias.as_ptr()] };
        gs_core_net(&raw, x, x_row, n as i32, y, y_row, self.room.as_mut_ptr());
    }
}
/// A network's last layer with the score and the kinds of turn side by side, `OUT` numbers a row, and its biases.
pub(crate) fn last_layer(net: &PvNet) -> (Vec<f32>, Vec<f32>) {
    let l = net.layout();
    let mut last = vec![0.0f32; net.h2 * OUT];
    for (i, row) in last.chunks_exact_mut(OUT).enumerate() {
        row[0] = net.w[l.vw + i];
        row[1..1 + CLASSES].copy_from_slice(&net.w[l.tp + i * CLASSES..][..CLASSES]);
    }
    let mut bias = vec![net.w[l.vb]];
    bias.extend(&net.w[l.pb..l.pb + CLASSES]);
    bias.resize(OUT, 0.0);
    (last, bias)
}
/// A network's weights as the kernels read them: all of them in one buffer, the biases in another; the score and the kinds of turn
/// side by side.
pub fn layers(net: &PvNet, t: &Tables) -> (Vec<u16>, Vec<f32>) {
    let (l, h1, h2) = (net.layout(), net.h1, net.h2);
    let (last, out) = last_layer(net);
    let bias = [&net.w[l.b1..l.b1 + h1], &net.w[l.b2..l.b2 + h2], &out].concat();
    let halves: Vec<u16> = net.w[l.t1..l.b1].iter().chain(&t.rows(net)).chain(&net.w[l.t2..l.b2]).chain(&last).map(|v| half(*v)).collect();
    (halves, bias)
}

/// f32 to the nearest half float.
pub fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let (sign, a) = ((b >> 16) as u16 & 0x8000, v.abs());
    if a >= 65520.0 {
        return sign | 0x7c00;
    }
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round_ties_even() as u16;
    }
    let e = ((b >> 23) & 255) as i32 - 127;
    let m = (a / (2.0f32).powi(e) * 1024.0).round_ties_even() as i32;
    sign | (((e + 15) << 10) + m - 1024) as u16
}

/// A half float as a float.
pub fn whole(h: u16) -> f32 {
    let (sign, e, m) = (if h >> 15 != 0 { -1.0 } else { 1.0 }, (h >> 10 & 31) as i32, (h & 1023) as f32);
    sign * match e { 0 => m * 2f32.powi(-24), 31 => f32::INFINITY, _ => (1024.0 + m) * 2f32.powi(e - 25) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use victris_engine::pvnet::{Inputs, Pass};

    #[test]
    fn it_reads_boards_as_the_network_does() {
        let net = PvNet::blank("arena-21", 512, 256, 7);
        let mut core = CoreNet::new(&net);
        let (n, x_row, y_row) = (37, IN + 21, OUT + 8);
        let (mut x, mut y) = (vec![half(9.0); n * x_row], vec![half(-7.0); n * y_row]);
        let mut seed = 5u32;
        let mut draw = || { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); seed >> 8 };
        let boards: Vec<Inputs> = (0..n).map(|k| {
            let row = &mut x[k * x_row..][..IN];
            row.fill(0);
            let mut i = Inputs::default();
            let mut at = draw() as usize % 9;
            while at < IN && i.n < i.idx.len() {
                let v = (draw() % 2048) as f32 / 1024.0 - 1.0;
                (i.idx[i.n], i.val[i.n]) = (at as u16, v);
                row[at] = half(v);
                i.n += 1;
                at += 1 + draw() as usize % 9;
            }
            (i.n0, i.n1) = (i.n, i.n);
            i
        }).collect();
        unsafe { core.read(x.as_ptr(), x_row, n, y.as_mut_ptr(), y_row) };
        let mut p = Pass::default();
        for (b, row) in boards.iter().zip(y.chunks(y_row)) {
            net.forward(b, &mut p);
            for (want, got) in std::iter::once(&p.g).chain(&p.logits).zip(row) {
                assert!((want - whole(*got)).abs() < 1e-3 * (1.0 + want.abs()), "{want} and {}", whole(*got));
            }
            assert!(row[OUT..].iter().all(|v| *v == half(-7.0)), "it wrote behind a board's row");
        }
    }
}
