// What `wave.h` takes from the machine it runs on, as Metal has it.
// `was` becomes what is there: a plain load may go on giving an old copy.
inline bool acas(device uint* p, thread uint& was, uint v) { return atomic_compare_exchange_weak_explicit((device atomic_uint*)p, &was, v, memory_order_relaxed, memory_order_relaxed); }
inline uint aload(device uint* p) { return atomic_load_explicit((device atomic_uint*)p, memory_order_relaxed); }
inline void astore(device uint* p, uint v) { atomic_store_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
// what was written before it is there for whoever reads, after a fence of their own, something written after it
#define FENCE atomic_thread_fence(mem_flags::mem_device, memory_order_seq_cst, thread_scope_device)
inline uint amax(device uint* p, uint v) { return atomic_fetch_max_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
inline float4 as_floats(uint4 v) { return as_type<float4>(v); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
// The network's numbers of a board, OUT halves: [1..68] the kinds of turn, [70] and [71] the two halves of the score, a float.
typedef half GRow;
inline void row_put(device GRow* to, device const float* from) {
    EACH for (uint i = 0; i < OUT / 4 - 1; i++) ((device packed_half4*)to)[i] = packed_half4(half4(float4(((device const packed_float4*)from)[i])));
    to[OUT - 4] = half(from[OUT - 4]);
    ((device uint*)(to + OUT - 2))[0] = as_type<uint>(from[0]);  // (a row begins on a whole word)
}
// the same from the Neural Engine's half floats
inline void row_wide(device GRow* to, device const half* from) {
    EACH for (uint i = 0; i < OUT / 4 - 1; i++) ((device packed_half4*)to)[i] = ((device const packed_half4*)from)[i];
    to[OUT - 4] = from[OUT - 4];
    ((device uint*)(to + OUT - 2))[0] = as_type<uint>(float(from[0]));
}
inline float row_score(device const GRow* r) { return as_type<float>(((device const uint*)(r + OUT - 2))[0]); }
