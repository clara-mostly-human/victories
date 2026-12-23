// One SIMD group's work written once: as Metal every value `vf`, `vu`, `vb` is a thread's own number, as C++ it is all 32 of
// them. What all threads do together (`simd_sum` and the like) has Metal's names. Ways that part are not written with `if` but
// with `select`, or with `LANES(who) { .. }`, which runs for the threads of `who`, with `AT(v)` for a thread's own number.
#ifdef __METAL_VERSION__
typedef float vf;
typedef uint vu;
typedef bool vb;
#define LANES(who) if (who)
#define AT(v) (v)
inline vu lane_numbers(uint m) { return m; }
inline float to_f(uint v) { return (float)v; }
inline bool lanes_any(bool v) { return simd_any(v); }
inline float min_of(float a, float most) { return clamp(a, 0.0f, most); }
inline float share_out(vf v, uint lane) { return simd_shuffle(v, (ushort)lane); }
inline uint share_out(vu v, uint lane) { return simd_shuffle(v, (ushort)lane); }
inline uint lanes_of(vb v, uint m) { return simd_or(v ? 1u << m : 0u); }
#define LANE_BITS(v) lanes_of(v, m)
#else
#define GROUP 32
struct vb { bool x[GROUP]; };
struct vf {
    float x[GROUP];
    vf() {}
    vf(float v) { for (uint i = 0; i < GROUP; i++) x[i] = v; }
};
struct vu {
    uint x[GROUP];
    vu() {}
    vu(uint v) { for (uint i = 0; i < GROUP; i++) x[i] = v; }
    explicit vu(const vf& v) { for (uint i = 0; i < GROUP; i++) x[i] = (uint)v.x[i]; }
};
static inline vf to_f(const vu& v) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = (float)v.x[i]; return r; }
#define LANE_OP(T, R, op) \
    static inline R operator op(const T& a, const T& b) { R r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] op b.x[i]; return r; }
LANE_OP(vf, vf, +) LANE_OP(vf, vf, -) LANE_OP(vf, vf, *) LANE_OP(vf, vf, /) LANE_OP(vf, vb, <) LANE_OP(vf, vb, >) LANE_OP(vf, vb, <=) LANE_OP(vf, vb, >=) LANE_OP(vf, vb, ==)
LANE_OP(vu, vu, +) LANE_OP(vu, vu, -) LANE_OP(vu, vb, <) LANE_OP(vu, vb, >) LANE_OP(vu, vb, >=) LANE_OP(vu, vb, ==) LANE_OP(vu, vb, !=)
LANE_OP(vb, vb, &&) LANE_OP(vb, vb, ||)
static inline vb operator!(const vb& a) { vb r; for (uint i = 0; i < GROUP; i++) r.x[i] = !a.x[i]; return r; }
static inline vf select(const vf& a, const vf& b, const vb& c) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = c.x[i] ? b.x[i] : a.x[i]; return r; }
static inline vu select(const vu& a, const vu& b, const vb& c) { vu r; for (uint i = 0; i < GROUP; i++) r.x[i] = c.x[i] ? b.x[i] : a.x[i]; return r; }
static inline vf floor(const vf& a) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = floorf(a.x[i]); return r; }
static inline vf clamp(const vf& a, float lo, float hi) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] < lo ? lo : (a.x[i] > hi ? hi : a.x[i]); return r; }
// from none to `most`
static inline vf min_of(const vf& a, const vf& most) { vf r; for (uint i = 0; i < GROUP; i++) r.x[i] = a.x[i] > 0.0f ? (a.x[i] > most.x[i] ? most.x[i] : a.x[i]) : 0.0f; return r; }
static inline float simd_max(const vf& a) { float r = a.x[0]; for (uint i = 1; i < GROUP; i++) r = a.x[i] > r ? a.x[i] : r; return r; }
static inline uint simd_min(const vu& a) { uint r = a.x[0]; for (uint i = 1; i < GROUP; i++) r = a.x[i] < r ? a.x[i] : r; return r; }
static inline uint simd_sum(const vu& a) { uint r = 0; for (uint i = 0; i < GROUP; i++) r += a.x[i]; return r; }
static inline vu simd_prefix_exclusive_sum(const vu& a) { vu r; uint s = 0; for (uint i = 0; i < GROUP; i++) { r.x[i] = s; s += a.x[i]; } return r; }
static inline uint LANE_BITS(const vb& a) { uint r = 0; for (uint i = 0; i < GROUP; i++) r |= a.x[i] ? 1u << i : 0u; return r; }
static inline bool lanes_any(const vb& a) { return LANE_BITS(a) != 0; }
#define LANES(who) for (uint L_ = 0; L_ < GROUP; L_++) if ((who).x[L_])
#define AT(v) (v).x[L_]
static inline vu lane_numbers(uint) { vu r; for (uint i = 0; i < GROUP; i++) r.x[i] = i; return r; }
static inline float share_out(const vf& v, uint lane) { return v.x[lane]; }
static inline uint share_out(const vu& v, uint lane) { return v.x[lane]; }
#endif
