// What the steps of `forest.h` take from Metal, and a turn as it lies in a tree.

// The network's numbers of a board as they are kept, ROW bytes: the score, a float, and ten bits for each of the 68 kinds of turn: 316 times the square root of how far it
// lies below the likeliest, at most 1023 (a share of less than a thirty-thousandth of the largest is kept as that). Shares are made of the kinds' distances from each other
// alone, so this keeps them as well as half floats would, and the trees take a sixth less memory. First the upper eight bits of all kinds, then for every way of moving, four
// kinds each, a byte with their lower two.
typedef uchar GRow;
#define ROW 92
#define BELOW 316.0f
#define WAYS (KINDS / 4)

#ifdef __METAL_VERSION__
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline uint aswap(device uint* p, uint v) { return atomic_exchange_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
inline uint4 from_one(uint4 v) { return simd_broadcast_first(v); }
// (to two places at once: where all find it, and into the tree)
inline void row_put(device GRow* a, device GRow* b, device const float* from) {
    device const packed_float4* z = (device const packed_float4*)(from + 1);
    float4 most = float4(-1e30f);
    EACH for (uint i = 0; i < WAYS; i++) most = max(most, float4(z[i]));
    float top = max(max(most.x, most.y), max(most.z, most.w));
    device uint* to = (device uint*)a;
    device uint* too = (device uint*)b;
    to[0] = too[0] = as_type<uint>(from[0]);
    uint low[(WAYS + 3) / 4];
    EACH for (uint i = 0; i < (WAYS + 3) / 4; i++) low[i] = 0;
    EACH for (uint i = 0; i < WAYS; i++) {
        uint4 v = uint4(min(sqrt(float4(top) - float4(z[i])) * BELOW + 0.5f, float4(1023.0f)));
        to[1 + i] = too[1 + i] = (v.x >> 2) | (v.y >> 2) << 8 | (v.z >> 2) << 16 | (v.w >> 2) << 24;
        low[i / 4] |= ((v.x & 3) | (v.y & 3) << 2 | (v.z & 3) << 4 | (v.w & 3) << 6) << (8 * (i & 3));
    }
    EACH for (uint i = 0; i < (WAYS + 3) / 4; i++) to[1 + WAYS + i] = too[1 + WAYS + i] = low[i];
}
inline void row_copy(device GRow* to, device const GRow* from) {
    EACH for (uint i = 0; i < ROW / 4; i++) ((device uint*)to)[i] = ((device const uint*)from)[i];
}
// the four kinds of turn of a way of moving
inline float4 row_way(device const GRow* r, uint way) {
    uint low = (r + 4 + KINDS)[way];
    float4 b = float4(uint4(uchar4(((device const packed_uchar4*)(r + 4))[way])) << 2u | (uint4(low, low >> 2, low >> 4, low >> 6) & 3u)) * (1.0f / BELOW);
    return -b * b;
}
inline float row_score(device const GRow* r) { return ((device const float*)r)[0]; }
#endif

#define NONE 0xffffffffu

struct GAct {
    uint code;
    float prior;
    uint n;
    float w;  // from this fighter's side
};

inline uint mix(uint h) {
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    return h ^ (h >> 16);
}
inline uint key_of(uint node, uint pair) { return mix(node * 0x9e3779b9u ^ mix(pair)); }
inline float outcome_of(uint result) { return result == 1 ? 1.0f : (result == 2 ? -1.0f : 0.0f); }
inline void new_act(device GAct& a, uint code, float prior) {
    a.code = code;
    a.prior = prior;
    a.n = 0;
    a.w = 0.0f;
}
