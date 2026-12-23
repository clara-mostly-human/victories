// What the steps of `forest.h` take from Metal, and a turn as it lies in a tree.
#ifdef __METAL_VERSION__
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline uint aswap(device uint* p, uint v) { return atomic_exchange_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
inline uint4 from_one(uint4 v) { return simd_broadcast_first(v); }
// The network's numbers of a board, OUT halves: [1..68] the kinds of turn, [70] and [71] the two halves of the score, a float.
typedef half GRow;
inline void row_put(device GRow* to, device const float* from) {
    EACH for (uint i = 0; i < OUT / 4 - 1; i++) ((device packed_half4*)to)[i] = packed_half4(half4(float4(((device const packed_float4*)from)[i])));
    to[OUT - 4] = half(from[OUT - 4]);
    ((device uint*)(to + OUT - 2))[0] = as_type<uint>(from[0]);  // (a row begins on a whole word)
}
inline void row_copy(device GRow* to, device const GRow* from) {
    EACH for (uint i = 0; i < OUT / 8; i++) ((device packed_uint4*)to)[i] = ((device const packed_uint4*)from)[i];
}
inline float row_score(device const GRow* r) { return as_type<float>(((device const uint*)(r + OUT - 2))[0]); }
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
