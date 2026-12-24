//! Which position has which key, and what else is looked up by key at random: each such look is a
//! wait for memory, so those to come are announced (`soon`).

/// The memory there is about to be read.
#[inline(always)]
pub(crate) fn soon<T>(at: *const T) {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: a hint; it reads nothing
    unsafe {
        std::arch::asm!("prfm pldl1keep, [{0}]", in(reg) at, options(nostack, readonly, preserves_flags));
    }
    #[cfg(not(target_arch = "aarch64"))]
    let _ = at;
}

/// Numbers by key, in one run of memory: the low half of a slot is the number and one, the high
/// half the key's last 32 bits, which also say where it belongs. (Whoever looks compares the
/// whole key.)
pub(super) struct Index {
    slots: Vec<u64>,
    n: usize,
}
impl Default for Index {
    fn default() -> Index {
        Index { slots: vec![0; 1 << 16], n: 0 }
    }
}
impl Index {
    #[inline]
    fn home(&self, key: u128) -> usize {
        key as u32 as usize & (self.slots.len() - 1)
    }
    #[inline]
    pub fn soon(&self, key: u128) {
        soon(&self.slots[self.home(key)]);
    }
    #[inline]
    pub fn get(&self, key: u128, is: impl Fn(u32) -> bool) -> Option<u32> {
        let mut i = self.home(key);
        loop {
            let s = self.slots[i];
            if s == 0 {
                return None;
            }
            if s >> 32 == key as u32 as u64 && is(s as u32 - 1) {
                return Some(s as u32 - 1);
            }
            i = (i + 1) & (self.slots.len() - 1);
        }
    }
    /// (A key that is not there.)
    pub fn insert(&mut self, key: u128, k: u32) {
        if 2 * self.n >= self.slots.len() {
            let was = std::mem::take(&mut self.slots);
            self.slots = vec![0; 2 * was.len()];
            for s in was.into_iter().filter(|s| *s != 0) {
                self.put(s);
            }
        }
        self.n += 1;
        self.put((key as u32 as u64) << 32 | (k as u64 + 1));
    }
    fn put(&mut self, s: u64) {
        let most = self.slots.len() - 1;
        let mut i = (s >> 32) as usize & most;
        while self.slots[i] != 0 {
            i = (i + 1) & most;
        }
        self.slots[i] = s;
    }
    /// Forgets that `k` has this key, if it is there with it.
    pub fn remove(&mut self, key: u128, k: u32) {
        let (most, it) = (self.slots.len() - 1, (key as u32 as u64) << 32 | (k as u64 + 1));
        let mut i = self.home(key);
        while self.slots[i] != it {
            if self.slots[i] == 0 {
                return;
            }
            i = (i + 1) & most;
        }
        self.n -= 1;
        // those after it that belong at or before the gap move up
        let mut j = i;
        loop {
            j = (j + 1) & most;
            let s = self.slots[j];
            if s == 0 {
                break;
            }
            let home = (s >> 32) as usize & most;
            if j.wrapping_sub(home) & most >= j.wrapping_sub(i) & most {
                self.slots[i] = s;
                i = j;
            }
        }
        self.slots[i] = 0;
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn bytes(&self) -> usize {
        8 * self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::Index;
    use std::collections::HashMap;

    #[test]
    fn index_is_a_map() {
        let (mut a, mut b, mut all, mut z) = (Index::default(), HashMap::new(), Vec::new(), 7u64);
        for k in 0..400_000u32 {
            z = z.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(31) ^ k as u64;
            // (few different ends, so that many meet)
            let key = ((z >> 20) as u128) << 64 | (z % 50_021 * 97) as u128;
            match b.get(&key).copied() {
                None => {
                    assert_eq!(a.get(key, |i| b.get(&key) == Some(&i)), None);
                    a.insert(key, k);
                    b.insert(key, k);
                    all.push(key);
                }
                Some(i) => assert_eq!(a.get(key, |q| q == i), Some(i)),
            }
            if k % 3 > 0 {
                let gone = all.swap_remove(z as usize % all.len());
                let i = b.remove(&gone).unwrap();
                // (a number that is not there)
                a.remove(gone, i + 1_000_000);
                a.remove(gone, i);
                assert_eq!(a.get(gone, |q| q == i), None);
            }
            assert_eq!(a.len(), b.len());
        }
        for (key, k) in &b {
            assert_eq!(a.get(*key, |q| q == *k), Some(*k));
        }
    }
}
