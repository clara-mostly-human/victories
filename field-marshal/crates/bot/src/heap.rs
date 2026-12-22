//! Memory for a solver that asks for small lists all the time: a third of its time went into the
//! system's malloc. Each thread keeps the blocks it gave back, by size, and hands them out again;
//! new ones are cut off large pieces. Nothing goes back to the system but blocks over 64 KB.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Sizes over this go to the system.
const MOST: usize = 1 << 16;
/// How much is taken from the system at a time.
const PIECE: usize = 1 << 21;
/// Four sizes from each power of two to the next, from 16 bytes on.
const SIZES: usize = 44;

/// With `false` it is the system's memory as ever.
pub struct Heap(pub bool);

struct Own {
    /// for every size the last block given back; a free block holds the address of the next
    free: [Cell<*mut u8>; SIZES],
    /// what is left of the piece in use
    at: Cell<*mut u8>,
    left: Cell<usize>,
}

thread_local! {
    // (no destructor, so it can be used at any time in a thread's life)
    static OWN: Own = const { Own { free: [const { Cell::new(std::ptr::null_mut()) }; SIZES], at: Cell::new(std::ptr::null_mut()), left: Cell::new(0) } };
}

/// Which size a block of `n` bytes gets, and that size: the least of 16, 32, 48, 64, 80, 96, 112,
/// 128, 160, 192, 224, 256, 320, ... that holds it.
#[inline]
fn size(n: usize) -> (usize, usize) {
    if n <= 64 {
        let k = n.max(1).div_ceil(16);
        return (k - 1, k * 16);
    }
    // 2^p < n <= 2^(p + 1), in steps of 2^(p - 2)
    let p = (n - 1).ilog2() as usize;
    let k = (n - 1 - (1 << p)) >> (p - 2);
    (4 + (p - 6) * 4 + k, (1 << p) + ((k + 1) << (p - 2)))
}

#[inline]
fn ours(l: Layout) -> bool {
    l.size() <= MOST && l.align() <= 16
}

#[cold]
fn cut(own: &Own, n: usize) -> *mut u8 {
    if own.left.get() < n {
        // (the rest of the last piece is lost: at most 64 KB of 2 MB)
        let p = big(Layout::from_size_align(PIECE, PIECE).unwrap(), false);
        if p.is_null() {
            return p;
        }
        own.at.set(p);
        own.left.set(PIECE);
    }
    let p = own.at.get();
    // SAFETY: `n` bytes are left
    own.at.set(unsafe { p.add(n) });
    own.left.set(own.left.get() - n);
    p
}

/// From the system, on large pages where there are any: the tables are read all over.
fn big(l: Layout, zeroed: bool) -> *mut u8 {
    // SAFETY: the layout is not empty
    unsafe {
        #[cfg(target_os = "linux")]
        if l.size() >= PIECE {
            extern "C" {
                fn madvise(at: *mut u8, n: usize, what: i32) -> i32;
            }
            let p = if zeroed { System.alloc_zeroed(l) } else { System.alloc(l) };
            if !p.is_null() {
                // (whole pages inside the block; 14: large pages, please)
                let from = (p as usize).next_multiple_of(4096);
                let to = (p as usize + l.size()) & !4095;
                madvise(from as *mut u8, to - from, 14);
            }
            return p;
        }
        if zeroed { System.alloc_zeroed(l) } else { System.alloc(l) }
    }
}

// SAFETY: a block is either the system's (by its layout, see `ours`) or one of the sizes above,
// 16 bytes aligned, and in one list or in use, never both
unsafe impl GlobalAlloc for Heap {
    #[inline]
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if !self.0 {
            return System.alloc(l);
        }
        if !ours(l) {
            return big(l, false);
        }
        let (k, n) = size(l.size());
        OWN.with(|own| {
            let p = own.free[k].get();
            if p.is_null() {
                return cut(own, n);
            }
            own.free[k].set(*(p as *mut *mut u8));
            p
        })
    }

    #[inline]
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if !self.0 || !ours(l) {
            return System.dealloc(p, l);
        }
        OWN.with(|own| {
            let f = &own.free[size(l.size()).0];
            *(p as *mut *mut u8) = f.get();
            f.set(p);
        })
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if !self.0 {
            return System.alloc_zeroed(l);
        }
        if !ours(l) {
            return big(l, true);
        }
        let p = self.alloc(l);
        if !p.is_null() {
            p.write_bytes(0, l.size());
        }
        p
    }

    #[inline]
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if !self.0 {
            return System.realloc(p, l, n);
        }
        let new = Layout::from_size_align_unchecked(n, l.align());
        match (ours(l), ours(new)) {
            (false, false) => System.realloc(p, l, n),
            (true, true) if size(l.size()).0 == size(n).0 => p,
            _ => {
                let q = self.alloc(new);
                if !q.is_null() {
                    q.copy_from_nonoverlapping(p, l.size().min(n));
                    self.dealloc(p, l);
                }
                q
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_fits() {
        let mut last = (0, 0);
        for n in 1..=MOST {
            let (k, m) = size(n);
            assert!(m >= n && m % 16 == 0 && k < SIZES && (k, m) >= last && k <= last.0 + 1, "{n} {k} {m}");
            assert_eq!(size(m), (k, m));
            last = (k, m);
        }
        assert_eq!(last, (SIZES - 1, MOST));
    }

    #[test]
    fn blocks_do_not_overlap() {
        // (blocks of many sizes, some given back on another thread)
        let h = Heap(true);
        let mut have: Vec<(usize, Layout, u8)> = Vec::new();
        let mut x = 7u64;
        for i in 0..200_000u32 {
            x = x.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23) ^ i as u64;
            if have.len() > 500 || (x & 3 == 0 && !have.is_empty()) {
                let (p, l, b) = have.swap_remove((x >> 20) as usize % have.len());
                let p = p as *mut u8;
                unsafe {
                    assert!((0..l.size()).all(|k| *p.add(k) == b));
                    if x & 4 == 0 {
                        let n = 1 + (x >> 33) as usize % 90_000;
                        let q = h.realloc(p, l, n);
                        assert!((0..n.min(l.size())).all(|k| *q.add(k) == b));
                        h.dealloc(q, Layout::from_size_align(n, 8).unwrap());
                    } else if i % 97 == 0 {
                        let a = p as usize;
                        std::thread::spawn(move || Heap(true).dealloc(a as *mut u8, l)).join().unwrap();
                    } else {
                        h.dealloc(p, l);
                    }
                }
            } else {
                let l = Layout::from_size_align(1 + (x >> 40) as usize % if x & 8 == 0 { 300 } else { 70_000 }, 8).unwrap();
                let p = unsafe { if x & 16 == 0 { h.alloc_zeroed(l) } else { h.alloc(l) } };
                if x & 16 == 0 {
                    assert!((0..l.size()).all(|k| unsafe { *p.add(k) } == 0));
                }
                unsafe { p.write_bytes(i as u8, l.size()) };
                have.push((p as usize, l, i as u8));
            }
        }
    }
}
