#ifdef WAVE
// ---------------------------------------------------------------- the last ticks of a wave, worked out by `rows.metal`
//
// Last ticks are numbered as they are met, from the end of the room for positions on, so each pass takes the next so many of them.
// `ends_count`: how many. `ends_load`: each as `rows.metal` wants it. `ends_give`: what became of them, as bounds and chances of the
// position; one that could not be worked out goes on a list for the CPU, with why.
// (words of `Rows`, as numbers: 0 how many, 25 the last slot of the table that keeps the stands asked for apart. Those after it are only for here:
// 50 last ticks, 51 games and 52 stands so far, 53 and 54 of a list of some to be done again, whether this pass takes them and how many there
// are, 56 to 58 groups, 59 how many are left to the CPU, 60 the next one, 61 the first one of this pass, 63 the most in a pass)
#define ENDS_MASK 25
#define ENDS_ALL 50
#define ENDS_GAMES 51
#define ENDS_STANDS 52
#define ENDS_LIST 53
#define ENDS_AGAIN 54
#define ENDS_GROUPS 56
#define ENDS_BACK 59
#define ENDS_NEXT 60
#define ENDS_FROM 61
#define ENDS_MOST 63
constant uint ENDS_CPU = 65536;     // room for those
kernel void ends_count(device WvHead& h [[buffer(26)]], device uint* rows [[buffer(27)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    rows[ENDS_GAMES] += rows[5];
    rows[ENDS_STANDS] += rows[23];
    rows[5] = rows[23] = 0;
    const uint all = min(atomic_load_explicit(&h.lasts, memory_order_relaxed), h.nmax - h.nmid), from = rows[ENDS_NEXT];
    const bool again = rows[ENDS_AGAIN] != 0;
    const uint n = min(again ? rows[ENDS_AGAIN] : all - min(from, all), rows[ENDS_MOST]);
    rows[0] = n;
    rows[ENDS_LIST] = again ? 1 : 0;
    rows[ENDS_AGAIN] = 0;
    rows[ENDS_FROM] = from;
    if (!again) {
        rows[ENDS_NEXT] = from + n;
        rows[ENDS_ALL] += n;
    }
    uint slots = 1024;
    while (slots < 2 * n) slots *= 2;
    rows[ENDS_MASK] = slots - 1;
    rows[ENDS_GROUPS] = (n + 31) / 32;
    rows[ENDS_GROUPS + 1] = rows[ENDS_GROUPS + 2] = 1;
}
inline uint ends_node(device const WvHead& h, device const uint* rows, device const uint* list, uint tid) {
    return rows[ENDS_LIST] != 0 ? list[tid] : h.nmax - 1 - (rows[ENDS_FROM] + tid);
}
kernel void ends_load(WV_WORLD, device const WvState* states [[buffer(4)]], device GState* to [[buffer(6)]], device GWay* ways [[buffer(7)]], device uint* which [[buffer(8)]],
                      device uint* world_x [[buffer(9)]], device float2* window [[buffer(10)]], device uint* goes [[buffer(11)]], device const uint* list [[buffer(12)]],
                      device const uint* rows [[buffer(27)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= rows[0]) return;
    device const WvState& s = states[ends_node(h, rows, list, tid)];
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
}
kernel void ends_give(device WvHead& h [[buffer(26)]], device const WvState* states [[buffer(4)]], device float2* bounds [[buffer(7)]],
                      device const float2* worth [[buffer(5)]], device const uint* whys [[buffer(6)]], device const uint* rest [[buffer(9)]], device uint2* back [[buffer(11)]],
                      device const uint* list [[buffer(12)]], device float2* ests [[buffer(18)]], device uint* rows [[buffer(27)]],
                      device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= rows[0]) return;
    const uint n = ends_node(h, rows, list, tid);
    if (whys[tid] != 0) {
        const uint i = atomic_fetch_add_explicit((device atomic_uint*)rows + ENDS_BACK, 1, memory_order_relaxed);
        if (i < ENDS_CPU) back[i] = uint2(n, whys[tid]);
        else atomic_fetch_or_explicit(&h.full, 2048, memory_order_relaxed);
        return;
    }
    device const WvState& s = states[n];
    const int now = max((int)s.f[s.x].hp, 0) - max((int)s.f[1 - s.x].hp, 0);
    const float2 v = worth[tid] - (float)now;
    bounds[n] = v;
    ests[n] = float2(0.5f * (v.x + v.y));
    for (int z = 0; z < 2; z++) {
        device uchar* on = fl_last(fields, h, n, z);
        device const uchar* from = (device const uchar*)(rest + (ulong)tid * (2 * FT / 4)) + z * FT;
        // (nothing it does matters: it stays)
        const bool idle = (on[LFLAGS] & 1) != 0;
        int far = 0;
        for (int t = 0; t < FW * FW; t++) {
            const int2 v = int2(t % FW - FW / 2, t / FW - FW / 2), off = abs(v);
            const int is = idle ? (all(v == 0) ? 170 : 0) : from[t];
            if (max(off.x, off.y) <= LW / 2) on[(v.y + LW / 2) * LW + v.x + LW / 2] = is;
            else if (is != 0) atomic_fetch_or_explicit(&h.full, 16384, memory_order_relaxed);    // (it is said that this cannot be)
            if (is != 0) far = max(far, max(off.x, off.y));
        }
        on[LFAR] = far;
    }
}
#endif
