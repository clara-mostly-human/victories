//! Eight small whole numbers at a time, on whatever the processor has for it.

/// # Safety
/// The pointers have to be good for eight numbers, and the processor has to have what the type is made for.
pub trait Eight: Copy {
    unsafe fn load(p: *const i16) -> Self;
    unsafe fn store(self, p: *mut i16);
    unsafe fn all(x: i16) -> Self;
    unsafe fn plus(self, o: Self) -> Self;
    unsafe fn less(self, o: Self) -> Self;
    unsafe fn most(self, o: Self) -> Self;
    unsafe fn and(self, o: Self) -> Self;
    /// `self` times `p`, 32768 being one, rounded.
    unsafe fn part(self, p: Self) -> Self;
    /// The bytes of `self` in the order `to` names them; 0 where it says 255.
    unsafe fn turned(self, to: Self) -> Self;
    /// Of the eight bytes at `p` those `to` names, two for each number, times the two parts in `by`, added up.
    unsafe fn mixed(p: *const u8, to: Self, by: Self) -> Self;
    /// The least of the eight, none of them below 0.
    unsafe fn low(self) -> i16;
}

#[derive(Clone, Copy)]
pub struct Plain([i16; 8]);

fn bytes(x: [i16; 8]) -> [u8; 16] {
    std::array::from_fn(|i| x[i / 2].to_le_bytes()[i % 2])
}

impl Eight for Plain {
    #[inline(always)]
    unsafe fn load(p: *const i16) -> Self {
        Plain(p.cast::<[i16; 8]>().read_unaligned())
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut i16) {
        p.cast::<[i16; 8]>().write_unaligned(self.0)
    }
    #[inline(always)]
    unsafe fn all(x: i16) -> Self {
        Plain([x; 8])
    }
    #[inline(always)]
    unsafe fn plus(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].wrapping_add(o.0[i])))
    }
    #[inline(always)]
    unsafe fn less(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].wrapping_sub(o.0[i])))
    }
    #[inline(always)]
    unsafe fn most(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].max(o.0[i])))
    }
    #[inline(always)]
    unsafe fn and(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i] & o.0[i]))
    }
    #[inline(always)]
    unsafe fn part(self, p: Self) -> Self {
        Plain(std::array::from_fn(|i| ((self.0[i] as i32 * p.0[i] as i32 + 0x4000) >> 15) as i16))
    }
    #[inline(always)]
    unsafe fn turned(self, to: Self) -> Self {
        let (x, to) = (bytes(self.0), bytes(to.0));
        let at = |i: usize| if to[i] < 16 { x[to[i] as usize] } else { 0 };
        Plain(std::array::from_fn(|i| i16::from_le_bytes([at(2 * i), at(2 * i + 1)])))
    }
    #[inline(always)]
    unsafe fn mixed(p: *const u8, to: Self, by: Self) -> Self {
        let (x, to, by) = (p.cast::<[u8; 8]>().read(), bytes(to.0), bytes(by.0));
        let at = |i: usize| if to[i] < 8 { x[to[i] as usize] as i16 * by[i] as i16 } else { 0 };
        Plain(std::array::from_fn(|i| at(2 * i) + at(2 * i + 1)))
    }
    #[inline(always)]
    unsafe fn low(self) -> i16 {
        self.0.into_iter().min().unwrap()
    }
}

#[cfg(target_arch = "x86_64")]
mod avx {
    use super::Eight;
    use std::arch::x86_64::*;

    /// (with what comes with AVX2, for its three-address forms)
    #[derive(Clone, Copy)]
    pub struct Avx(__m128i);

    impl Eight for Avx {
        #[inline(always)]
        unsafe fn load(p: *const i16) -> Self {
            Avx(_mm_loadu_si128(p.cast()))
        }
        #[inline(always)]
        unsafe fn store(self, p: *mut i16) {
            _mm_storeu_si128(p.cast(), self.0)
        }
        #[inline(always)]
        unsafe fn all(x: i16) -> Self {
            Avx(_mm_set1_epi16(x))
        }
        #[inline(always)]
        unsafe fn plus(self, o: Self) -> Self {
            Avx(_mm_add_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn less(self, o: Self) -> Self {
            Avx(_mm_sub_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn most(self, o: Self) -> Self {
            Avx(_mm_max_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn and(self, o: Self) -> Self {
            Avx(_mm_and_si128(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn part(self, p: Self) -> Self {
            Avx(_mm_mulhrs_epi16(self.0, p.0))
        }
        #[inline(always)]
        unsafe fn turned(self, to: Self) -> Self {
            Avx(_mm_shuffle_epi8(self.0, to.0))
        }
        #[inline(always)]
        unsafe fn mixed(p: *const u8, to: Self, by: Self) -> Self {
            Avx(_mm_maddubs_epi16(_mm_shuffle_epi8(_mm_loadl_epi64(p.cast()), to.0), by.0))
        }
        #[inline(always)]
        unsafe fn low(self) -> i16 {
            _mm_extract_epi16::<0>(_mm_minpos_epu16(self.0)) as i16
        }
    }
}
#[cfg(target_arch = "x86_64")]
pub use avx::Avx;

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Eight;
    use std::arch::aarch64::*;

    #[derive(Clone, Copy)]
    pub struct Neon(int16x8_t);

    impl Eight for Neon {
        #[inline(always)]
        unsafe fn load(p: *const i16) -> Self {
            Neon(vld1q_s16(p))
        }
        #[inline(always)]
        unsafe fn store(self, p: *mut i16) {
            vst1q_s16(p, self.0)
        }
        #[inline(always)]
        unsafe fn all(x: i16) -> Self {
            Neon(vdupq_n_s16(x))
        }
        #[inline(always)]
        unsafe fn plus(self, o: Self) -> Self {
            Neon(vaddq_s16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn less(self, o: Self) -> Self {
            Neon(vsubq_s16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn most(self, o: Self) -> Self {
            Neon(vmaxq_s16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn and(self, o: Self) -> Self {
            Neon(vandq_s16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn part(self, p: Self) -> Self {
            Neon(vqrdmulhq_s16(self.0, p.0))
        }
        #[inline(always)]
        unsafe fn turned(self, to: Self) -> Self {
            Neon(vreinterpretq_s16_u8(vqtbl1q_u8(vreinterpretq_u8_s16(self.0), vreinterpretq_u8_s16(to.0))))
        }
        #[inline(always)]
        unsafe fn mixed(p: *const u8, to: Self, by: Self) -> Self {
            let x = vqtbl1q_u8(vcombine_u8(vld1_u8(p), vdup_n_u8(0)), vreinterpretq_u8_s16(to.0));
            let by = vreinterpretq_u8_s16(by.0);
            Neon(vreinterpretq_s16_u16(vpaddq_u16(vmull_u8(vget_low_u8(x), vget_low_u8(by)), vmull_high_u8(x, by))))
        }
        #[inline(always)]
        unsafe fn low(self) -> i16 {
            vminvq_s16(self.0)
        }
    }
}
#[cfg(target_arch = "aarch64")]
pub use neon::Neon;
