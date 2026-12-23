// Enough of Metal's words for clang's OpenCL C++ to read the kernels: it knows address spaces, so it finds what C++ cannot.
#pragma OPENCL EXTENSION cl_khr_fp16 : enable
#define __METAL_VERSION__ 400
#define device __global
#define constant __constant
#define thread __private
#define threadgroup __local
#undef kernel
#define kernel
#define packed_float4 float4
#define packed_half4 half4
#define packed_uchar4 uchar4
#define as_uint_ as_uint
template <class T, class U> inline T as_type(U v) { return *(__private T*)&v; }
#define packed_ushort4 ushort4
#define atomic_fetch_add_explicit(p, v, o) fake_add(p, v)
inline uint fake_add(__global atomic_uint* p, uint v) { return 0; }
inline float fake_add(__global atomic_float* p, float v) { return 0; }
#define atomic_exchange_explicit(p, v, o) fake_add(p, v)
#define atomic_fetch_max_explicit(p, v, o) fake_max(p, v)
inline uint fake_max(__global atomic_uint* p, uint v) { return 0; }
#define atomic_compare_exchange_weak_explicit(p, e, v, a, b) fake_cas(p, e, v)
inline bool fake_cas(__global atomic_uint* p, __private uint* e, uint v) { return true; }

#define atomic_fetch_or_explicit(p, v, o) fake_or(p, v)
inline uint fake_or(__local atomic_uint* p, uint v) { return 0; }
#define atomic_store_explicit(p, v, o) fake_store(p, v)
inline void fake_store(__local atomic_uint* p, uint v) {}
inline uint simd_prefix_exclusive_sum(uint v) { return 0; }
inline uint simd_sum(uint v) { return v; }
inline float simd_sum(float v) { return v; }
inline float simd_max(float v) { return v; }
inline uint simd_broadcast_first(uint v) { return v; }
inline uint4 simd_broadcast_first(uint4 v) { return v; }
inline uint simd_min(uint v) { return v; }
#define packed_uint4 uint4
inline uint mulhi(uint a, uint b) { return mul_hi(a, b); }
inline uint simd_or(uint v) { return v; }
inline bool simd_any(bool v) { return v; }
inline bool simd_is_first() { return true; }
template <class T> inline T simd_shuffle(T v, ushort lane) { return v; }
struct mem_flags { enum { mem_threadgroup, mem_device }; };
enum { thread_scope_device };
#define atomic_thread_fence(f, o, s) fake_fence(f, s)
inline void fake_fence(int f, int s) {}
inline void threadgroup_barrier(int f) {}

// (Metal makes vectors of one kind from another by their names)
inline half2 fake_half2(half a, half b) { half2 r; r.x = a; r.y = b; return r; }
#define half2(a, b) fake_half2(a, b)
inline float4 fake_float4(float4 v) { return v; }
inline float4 fake_float4(half4 v) { return convert_float4(v); }
#define float4(v) fake_float4(v)
inline half4 fake_half4(float4 v) { return convert_half4(v); }
inline half4 fake_half4(half4 v) { return v; }
inline float4 fake_float4(float v) { return (float4)(v, v, v, v); }
inline float4 fake_float4(uint4 v) { return convert_float4(v); }
inline uint4 fake_uint4(float4 v) { return convert_uint4(v); }
inline uint4 fake_uint4(uchar4 v) { return convert_uint4(v); }
inline uint4 fake_uint4(uint v) { return (uint4)(v, v, v, v); }
inline uint4 fake_uint4(uint a, uint b, uint c, uint d) { return (uint4)(a, b, c, d); }
#define uint4(...) fake_uint4(__VA_ARGS__)
inline uchar4 fake_uchar4(uint4 v) { return convert_uchar4(v); }
inline uchar4 fake_uchar4(uchar4 v) { return v; }
#define uchar4(v) fake_uchar4(v)
