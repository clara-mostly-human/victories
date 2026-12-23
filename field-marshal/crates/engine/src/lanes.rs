//! Sixteen small whole numbers at a time, on whatever the processor has for it.

/// # Safety
/// The pointers have to be good for sixteen numbers, and the processor has to have what the type is made for.
pub trait Lanes: Copy {
    unsafe fn load(p: *const i16) -> Self;
    unsafe fn store(self, p: *mut i16);
    unsafe fn all(x: i16) -> Self;
    unsafe fn plus(self, o: Self) -> Self;
    unsafe fn least(self, o: Self) -> Self;
    unsafe fn most(self, o: Self) -> Self;
    /// `self` times `p`, 32768 being one, rounded.
    unsafe fn part(self, p: Self) -> Self;
    /// This where `m` has all its bits, `o` where it has none.
    unsafe fn only(self, m: Self, o: Self) -> Self;
    /// The second of the sixteen.
    unsafe fn second(self) -> i16;
}

#[derive(Clone, Copy)]
pub struct Plain([i16; 16]);

impl Lanes for Plain {
    #[inline(always)]
    unsafe fn load(p: *const i16) -> Self {
        Plain(p.cast::<[i16; 16]>().read_unaligned())
    }
    #[inline(always)]
    unsafe fn store(self, p: *mut i16) {
        p.cast::<[i16; 16]>().write_unaligned(self.0)
    }
    #[inline(always)]
    unsafe fn all(x: i16) -> Self {
        Plain([x; 16])
    }
    #[inline(always)]
    unsafe fn plus(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].wrapping_add(o.0[i])))
    }
    #[inline(always)]
    unsafe fn least(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].min(o.0[i])))
    }
    #[inline(always)]
    unsafe fn most(self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i].max(o.0[i])))
    }
    #[inline(always)]
    unsafe fn part(self, p: Self) -> Self {
        Plain(std::array::from_fn(|i| ((self.0[i] as i32 * p.0[i] as i32 + 0x4000) >> 15) as i16))
    }
    #[inline(always)]
    unsafe fn only(self, m: Self, o: Self) -> Self {
        Plain(std::array::from_fn(|i| self.0[i] & m.0[i] | o.0[i] & !m.0[i]))
    }
    #[inline(always)]
    unsafe fn second(self) -> i16 {
        self.0[1]
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use super::Lanes;
    use std::arch::x86_64::*;

    #[derive(Clone, Copy)]
    pub struct Avx2(__m256i);

    impl Lanes for Avx2 {
        #[inline(always)]
        unsafe fn load(p: *const i16) -> Self {
            Avx2(_mm256_loadu_si256(p.cast()))
        }
        #[inline(always)]
        unsafe fn store(self, p: *mut i16) {
            _mm256_storeu_si256(p.cast(), self.0)
        }
        #[inline(always)]
        unsafe fn all(x: i16) -> Self {
            Avx2(_mm256_set1_epi16(x))
        }
        #[inline(always)]
        unsafe fn plus(self, o: Self) -> Self {
            Avx2(_mm256_add_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn least(self, o: Self) -> Self {
            Avx2(_mm256_min_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn most(self, o: Self) -> Self {
            Avx2(_mm256_max_epi16(self.0, o.0))
        }
        #[inline(always)]
        unsafe fn part(self, p: Self) -> Self {
            Avx2(_mm256_mulhrs_epi16(self.0, p.0))
        }
        #[inline(always)]
        unsafe fn only(self, m: Self, o: Self) -> Self {
            Avx2(_mm256_blendv_epi8(o.0, self.0, m.0))
        }
        #[inline(always)]
        unsafe fn second(self) -> i16 {
            _mm256_extract_epi16::<1>(self.0) as i16
        }
    }
}
#[cfg(target_arch = "x86_64")]
pub use avx2::Avx2;

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Lanes;
    use std::arch::aarch64::*;

    #[derive(Clone, Copy)]
    pub struct Neon(int16x8_t, int16x8_t);

    impl Lanes for Neon {
        #[inline(always)]
        unsafe fn load(p: *const i16) -> Self {
            Neon(vld1q_s16(p), vld1q_s16(p.add(8)))
        }
        #[inline(always)]
        unsafe fn store(self, p: *mut i16) {
            vst1q_s16(p, self.0);
            vst1q_s16(p.add(8), self.1)
        }
        #[inline(always)]
        unsafe fn all(x: i16) -> Self {
            Neon(vdupq_n_s16(x), vdupq_n_s16(x))
        }
        #[inline(always)]
        unsafe fn plus(self, o: Self) -> Self {
            Neon(vaddq_s16(self.0, o.0), vaddq_s16(self.1, o.1))
        }
        #[inline(always)]
        unsafe fn least(self, o: Self) -> Self {
            Neon(vminq_s16(self.0, o.0), vminq_s16(self.1, o.1))
        }
        #[inline(always)]
        unsafe fn most(self, o: Self) -> Self {
            Neon(vmaxq_s16(self.0, o.0), vmaxq_s16(self.1, o.1))
        }
        #[inline(always)]
        unsafe fn part(self, p: Self) -> Self {
            Neon(vqrdmulhq_s16(self.0, p.0), vqrdmulhq_s16(self.1, p.1))
        }
        #[inline(always)]
        unsafe fn only(self, m: Self, o: Self) -> Self {
            Neon(vbslq_s16(vreinterpretq_u16_s16(m.0), self.0, o.0), vbslq_s16(vreinterpretq_u16_s16(m.1), self.1, o.1))
        }
        #[inline(always)]
        unsafe fn second(self) -> i16 {
            vgetq_lane_s16::<1>(self.0)
        }
    }
}
#[cfg(target_arch = "aarch64")]
pub use neon::Neon;
