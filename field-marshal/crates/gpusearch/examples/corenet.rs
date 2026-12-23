//! How many boards a second one core reads (`corenet`), by how many it takes at a time.
//!   corenet [H1xH2]
use std::time::Instant;
use victris_engine::pvnet::{PvNet, IN};
use victris_gpusearch::corenet::{half, CoreNet};
use victris_gpusearch::OUT;

fn main() {
    let shape = std::env::args().nth(1).unwrap_or("512x256".into());
    let (h1, h2) = shape.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap();
    let mut core = CoreNet::new(&PvNet::blank("arena-21", h1, h2, 7));
    // (about a quarter of a board's inputs are not zero)
    let x: Vec<u16> = (0..512 * IN).map(|i| if i % 4 == 0 { half((i % 97) as f32 / 97.0) } else { 0 }).collect();
    let mut y = vec![0u16; 512 * OUT];
    #[cfg(target_os = "macos")]
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    for n in [16, 32, 64, 128, 256, 512] {
        let (from, mut boards) = (Instant::now(), 0);
        while from.elapsed().as_secs_f64() < 0.5 {
            for at in (0..512).step_by(n) { unsafe { core.read(x[at * IN..].as_ptr(), IN, n, y[at * OUT..].as_mut_ptr(), OUT) }; }
            boards += 512;
        }
        let t = from.elapsed().as_secs_f64();
        println!("{n:>4} at a time: {:>9.0} boards a second, {:.0} microseconds a turn", boards as f64 / t, t * 1e6 * n as f64 / boards as f64);
    }
}
