// what wave.h needs from Metal, as wave.cpp has it for the processor
inline float4 as_floats(uint4 v) { return as_type<float4>(v); }
inline uint amax(device uint* p, uint v) { return atomic_fetch_max_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline bool acas(device uint* p, uint was, uint v) { return atomic_compare_exchange_weak_explicit((device atomic_uint*)p, &was, v, memory_order_relaxed, memory_order_relaxed); }
inline void faddd(device float* p, float v) { atomic_fetch_add_explicit((device atomic_float*)p, v, memory_order_relaxed); }
#define ONE_LANE if (simd_is_first())
inline uint from_one(uint v) { return simd_broadcast_first(v); }
typedef half GRow;
inline void row_put(device GRow* to, device const float* from) { EACH for (uint i = 0; i < OUT / 4; i++) ((device packed_half4*)to)[i] = packed_half4(half4(float4(((device const packed_float4*)from)[i]))); }
inline float row_score(device const GRow* r) { return r[0]; }
#define ITEM_BITS 12
