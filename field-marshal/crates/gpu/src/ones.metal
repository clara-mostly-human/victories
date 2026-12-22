// ---------------------------------------------------------------- what becomes of a last tick

// A small whole number as the bits of an f64.
inline ulong bits_of(int v) {
    if (v == 0) return 0;
    ulong m = (ulong)(uint)iabs_(v);
    int up = 63 - (int)clz(m);
    return (v < 0 ? 1UL << 63 : 0) | (ulong)(1023 + up) << 52 | ((m << (52 - up)) & 0xFFFFFFFFFFFFFUL);
}

inline void table_put(device ulong4* table, uint mask, ulong a, ulong b, ulong v, int lo, int hi) {
    ulong l = (ulong)(uint)lo << 32 | (ulong)(uint)hi;
    table[a & (ulong)mask] = ulong4(a ^ v, b ^ rotl(l, 17) ^ v, v, l);
}

// One of last ticks, with its floors and the tiles each side's answer rests on (`Cache::get`).
inline void last_put(device ulong4* table, uint mask, ulong a, ulong b, ulong v, int lo, int hi, uint2 on) {
    #define SHORT7(f) ((ulong)(uint)(iabs_(f) < 64 ? (f) : -64) & 127)
    ulong l = SHORT7(lo) << 7 | SHORT7(hi) | (ulong)on.x << 14 | (ulong)on.y << 39;
    table[a & (ulong)mask] = ulong4(a ^ v, b ^ rotl(l, 17) ^ v, v, l);
}

kernel void cells_fill(device GCell* outs [[buffer(20)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss)) return;
    uint rep = misses[gid].rep;
    device GCell& o = outs[misses[gid].cell];
    if (misses[gid].o[0] == 0 && (misses[rep].what == M_SURE || misses[rep].what == M_DONE)) {
        // (`play_lines`: the tiles were not known then)
        ulong mine = misses[gid].o[1], all = misses[rep].o[1];
        uint on = tiles_turned((uint)((mine >> 63) != 0 ? all >> 25 : all) & TILES_ALL, (int)(mine >> 60) & 7, true);
        uint was = ((uint)(ushort)o.floor[0] | (uint)(ushort)o.floor[1] << 16) & ~TILES_ALL;
        o.floor[0] = (short)(ushort)(was | on);
        o.floor[1] = (short)(ushort)((was | on) >> 16);
    }
    if (misses[rep].what == M_SURE) {
        o.v = (ulong)(long)misses[rep].val;
        o.what = C_EVEN;
    } else if (misses[rep].what == M_DONE) {
        o.v = misses[rep].side[0];
        o.what = C_HIT;
    } else if (misses[rep].what == M_BACK && (misses[rep].val & 0x6000) != 0) {
        // (asked again: by then most of the others are in the table)
        o.what = C_FULL;
    } else {
        o.v = rep;
    }
}
