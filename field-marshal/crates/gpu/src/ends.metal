#ifdef WAVE
// ---------------------------------------------------------------- the last ticks of a wave, worked out by `rows.metal`
//
// `ends_count`: how many of a part's new positions are taken this time (of `Rows`, as numbers: 0 how many, 25 the last slot of the table
// that keeps the stands asked for apart; 61 how many are left to the CPU; 62 and 63 from which on, and the most). `ends_load`: each as `rows.metal` wants it.
// `ends_give`: what became of them, as bounds and chances of the position.
#define ENDS_MASK 25
#define ENDS_BACK 61
#define ENDS_FROM 62
#define ENDS_MOST 63
inline uint ends_n(device WvHead& h, device const uint* rows, uint r) {
    const uint all = wv_n(h.l[r].born, h.mmax), from = rows[ENDS_FROM];
    return from >= all ? 0 : min(all - from, rows[ENDS_MOST]);
}
kernel void ends_count(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device uint* rows [[buffer(27)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    const uint n = ends_n(h, rows, r);
    rows[0] = n;
    rows[ENDS_BACK] = 0;
    uint slots = 1024;
    while (slots < 2 * n) slots *= 2;
    rows[ENDS_MASK] = slots - 1;
}
kernel void ends_load(WV_WORLD, device const WvState* states [[buffer(4)]], device GState* to [[buffer(6)]], device GWay* ways [[buffer(7)]], device uint* which [[buffer(8)]],
                      device uint* world_x [[buffer(9)]], device float2* window [[buffer(10)]], device uint* goes [[buffer(11)]], device const WvMiss* misses [[buffer(14)]],
                      device const uint* born [[buffer(15)]], device uint* whys [[buffer(16)]], device const uint* rows [[buffer(27)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= ends_n(h, rows, r)) return;
    device const WvState& s = states[misses[born[rows[ENDS_FROM] + tid]].node];
    WV_CTX(c, W, s.world)
    wv_load(c, s);
    give(to[tid], c.s);
    for (int j = 0; j < c.s.n_proj; j++) {
        GProj p = c.s.p[j];
        GWay w;
        way_of(c, W, p, w);
        ways[tid * GP + j] = w;
    }
    which[tid] = tid;
    world_x[tid] = (uint)s.world | (uint)s.x << 8 | 1u << 9;
    window[tid] = float2(-INFINITY, INFINITY);
    goes[tid] = tid << 3 | s.pic;
    whys[tid] = c.flags;
}
// (one with a word in `whys` is the CPU's: `LastGpu::wave_ends`)
kernel void ends_give(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvState* states [[buffer(4)]], device float2* bounds [[buffer(7)]],
                      device const float2* worth [[buffer(5)]], device const uint* whys [[buffer(6)]], device const uint* rest [[buffer(9)]],
                      device const WvMiss* misses [[buffer(14)]], device const uint* born [[buffer(15)]], device float2* ests [[buffer(18)]], device uint* rows [[buffer(27)]],
                      device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= ends_n(h, rows, r)) return;
    if (whys[tid] != 0) {
        atomic_fetch_add_explicit((device atomic_uint*)rows + ENDS_BACK, 1, memory_order_relaxed);
        return;
    }
    const uint n = misses[born[rows[ENDS_FROM] + tid]].node;
    device const WvState& s = states[n];
    const int now = max((int)s.f[s.x].hp, 0) - max((int)s.f[1 - s.x].hp, 0);
    const float2 v = worth[tid] - (float)now;
    bounds[n] = v;
    ests[n] = float2(0.5f * (v.x + v.y));
    for (int z = 0; z < 2; z++) {
        device Chance* on = fl_side(fields, h, n, z);
        device const uchar* from = (device const uchar*)(rest + (ulong)tid * (2 * FT / 4)) + z * FT;
        // (nothing it does matters: it stays)
        const bool idle = (on[FLAGS] & 1) != 0;
        for (int t = 0; t < FW * FW; t++) on[t] = idle ? (t == FW * FW / 2 ? ONCE : 0) : (Chance)(from[t] * 257);
    }
}
#endif
