// ---------------------------------------------------------------- lists of turns two ticks from the end
//
// `every_turn` (grow3.rs) for games of two ticks: when `trio_birth` begins a game whose lists are
// not there, they are made here, in the same round, and are the same to the last code. A shot is
// told apart by the tiles it crosses where the other can be in that tick, from every tile the
// shooter can be on when it fires; one that crosses all another does, and more, stands for it,
// but where a later hit can be the better one. (Where there is no room here, the CPU makes the
// list.)

constant int TB = 17;                // bodies that can have a shot: no move, 8 steps, 8 dashes
constant uint TWO_JOBS = 1024;       // lists made in a round
constant uint TWO_SHOTS = 384;       // shots of a body
constant uint TWO_ASKED = 8192;      // places to look a key up in, in a round
constant int WAY = 16;               // a shot's way: the squares of 4 by 4 tiles it crosses, 64 bits
                                     // (0..4), how many tiles (4), and those
constant int TILES = 5;
constant int ROW = 40;               // words of a shot's row of hits
constant int ROWS = 5120;            // words of all rows kept for a body
constant int LINES = 384;            // lines of fire a map can have
constant int KEPT = 512;             // rows kept

struct GTwo {                        // of a world: where its tables are (counted in ushorts)
    uint wide, of, lines, fans;      // (wide = 0: there are none)
    uint list[18][2];                // aims to look at, where and how many: for a move that ends
                                     // on one tile, for any, and one it can be stopped on by
                                     // direction: a dash, a step
    uint pad[24];
};
struct GJob {
    ulong key;
    uint node, seat;
};
struct GListed {                     // `GList3`, as it is written
    ulong key, a, b;
    atomic_uint taken;
    uint pad;
};
struct GMade {
    ulong key;
    uint at, n, nb, node, seat, pad;
};

inline bool in_time(thread const Ctx& c, int seat) {
    return c.s.f[seat].state == IDLE && c.s.f[seat].alive && c.s.f[1 - seat].alive;
}
// The repulsor's number, or -1.
inline int burst_of(thread const Ctx& c) {
    for (int a = 0; a < c.R->n_attacks; a++) if (c.R->atk_kind[a] == K_BURST) return a;
    return -1;
}
inline uint move_code(int b) { return b == 0 ? 0u : b <= 8 ? (uint)(1 + b) : (uint)(b - 7) << 4; }
inline bool can_move(thread const Ctx& c, int seat, int b) {
    thread const GFighter& f = c.s.f[seat];
    if (b == 0) return true;
    if (b <= 8) return f.cd_move <= 0 && !step_blocked(c, f.px, f.py, b - 1);
    return f.cd_dash <= 0;
}

kernel void twos_want(device GTHead& th [[buffer(20)]], device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_ready, atomic_load_explicit(&th.n_want, memory_order_relaxed));
    atomic_store_explicit(&th.n_jobs, 0, memory_order_relaxed);
}

// Each list that is missing once.
kernel void twos_need(device const GNeed3* wants [[buffer(7)]],
                      device const GTwo* twos [[buffer(8)]],
                      device GJob* jobs [[buffer(12)]],
                      device atomic_uint* asked [[buffer(14)]],
                      device const GNode* nodes [[buffer(16)]],
                      device GTHead& th [[buffer(20)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&th.n_want, memory_order_relaxed)) return;
    device const GNeed3& w = wants[gid];
    uint world_x = nodes[w.node].world_x, x = (world_x >> 8) & 1;
    if (twos[world_x & 127].wide == 0) return;
    for (uint s = 0; s < 2; s++) {
        if (((w.missing >> s) & 1) == 0) continue;
        uint seat = s == 0 ? x : 1 - x;
        ulong key = w.key[s];
        uint me = (th.turn & 0xFFFF) << 16 | ((gid << 1 | s) + 1);
        uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 40);
        for (int k = 0; k < 256; at++) {
            device atomic_uint& a = asked[at & (TWO_ASKED - 1)];
            uint was = atomic_load_explicit(&a, memory_order_relaxed);
            if (was >> 16 != me >> 16 || (was & 0xFFFF) == 0) {
                if (!atomic_compare_exchange_weak_explicit(&a, &was, me, memory_order_relaxed, memory_order_relaxed)) {
                    at--;
                    k++;
                    continue;
                }
                uint j = claim3(th.n_jobs, TWO_JOBS);
                if (j < TWO_JOBS) {
                    jobs[j].key = key;
                    jobs[j].node = w.node;
                    jobs[j].seat = seat;
                }
                break;
            }
            uint o = (was & 0xFFFF) - 1;
            if (wants[o >> 1].key[o & 1] == key) break;
            k++;
        }
    }
}

kernel void twos_groups(device GTHead& th [[buffer(20)]], device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    uint k = min(atomic_load_explicit(&th.n_jobs, memory_order_relaxed), TWO_JOBS);
    groups(n.g_need, k);
    groups(n.g_need_bodies, 32 * k * TB);  // (a group for each)
}

// The shots of one move.
kernel void twos_shots(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const uchar* blocked [[buffer(2)]],
                       device const uchar* los [[buffer(3)]],
                       device const GSweep* sweeps [[buffer(5)]],
                       device const GTwo* twos [[buffer(8)]],
                       device const GJob* jobs [[buffer(12)]],
                       device uint* shots [[buffer(13)]],
                       device const GNode* nodes [[buffer(16)]],
                       device GTHead& th [[buffer(20)]],
                       device const GState* states [[buffer(28)]],
                       device const GFlight* flights [[buffer(29)]],
                       uint gid [[threadgroup_position_in_grid]],
                       uint lane_ [[thread_index_in_threadgroup]]) {
    threadgroup atomic_uint A[32], B[32], N[32];
    threadgroup uint S[32], D[32];
    threadgroup ushort pre_a[32], pre_b[32];
    threadgroup uchar2 end_at[2 * TB];
    threadgroup uchar2 ends[TB + 1];
    threadgroup uchar4 from_at[2 * TB + 2];
    threadgroup uint cur[32 * ROW];
    threadgroup uint kept[ROWS];
    threadgroup uint2 meta[KEPT];
    threadgroup ushort queue[64];
    threadgroup uint may_hit[(TB + 1) * (LINES / 32)];
    const int lane = (int)lane_, own = (int)(gid % (uint)TB);
    const uint job = gid / (uint)TB;
    if (job >= min(atomic_load_explicit(&th.n_jobs, memory_order_relaxed), TWO_JOBS)) return;
    device const GJob& q = jobs[job];
    // (`shots`: how many each body has, then the shots)
    device uint& found = shots[gid];
    device uint* put = shots + TWO_JOBS * (uint)TB + gid * TWO_SHOTS;
    if (lane == 0) found = 0;
    const int seat = (int)q.seat;
    const bool best = ((q.key >> 20) & 1) != 0;   // (`sooner_is_better`, as `list_key` has it)
    const uint world = nodes[q.node].world_x & 127;
    CTX(c)
    c.R = &worlds[world];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights;
    load(c, states[q.node], true);
    const int gun = c.R->gun;
    if (gun < 0 || !in_time(c, seat) || c.s.f[seat].cd_attack[gun] > 0 || !can_move(c, seat, own)) return;
    const int burst = burst_of(c), far = c.R->dash_distance;
    const int2 start = int2(c.s.f[seat].px, c.s.f[seat].py), you = int2(c.s.f[1 - seat].px, c.s.f[1 - seat].py);
    // where the move ends with the other out of the way
    int2 from = start;
    const int dir = own == 0 ? -1 : (own - 1) & 7;
    if (own > 0) {
        for (int k = own <= 8 ? 1 : far; k > 0 && !(own > 8 && step_blocked(c, from.x, from.y, dir)); k--) from += int2(DXS[dir], DYS[dir]);
    }
    // the other's timers
    int step_in, dash_in, mine_in = 2;
    {
        thread const GFighter& o = c.s.f[1 - seat];
        int held = o.state == IDLE ? 0 : imax_(o.state_end - c.s.tick + 1, 1);
        step_in = iclamp(imax_(o.cd_move, held), 0, 2);
        dash_in = iclamp(imax_(o.cd_dash, held), 0, 2);
        if (burst >= 0) mine_in = imax_(iclamp(c.s.f[seat].cd_attack[burst], 0, 2), 1);
    }
    // Where the move ends, and where the shot then leaves from (that tile, or where the other's
    // repulsor puts the shooter): it is played against every move of the other.
    bool bad = false, pushes = false;
    {
        const bool idle = c.s.f[1 - seat].state == IDLE;
        // (it reaches nobody from farther away)
        pushes = burst >= 0 && idle && c.s.f[1 - seat].cd_attack[burst] <= 0 && cheb(start.x, start.y, you.x, you.y) <= 3 + 2 * far;
        for (int l = lane; l < (pushes ? 2 * TB : TB); l += 32) {
            int o = l % TB;
            load(c, states[q.node], true);
            c.n_ways = 0;
            c.s.n_areas = 0;
            uint u[2], other = idle && can_move(c, 1 - seat, o) ? move_code(o) : 0;
            if (l >= TB && pushes) other |= (uint)(2 | burst << 3) << 8;
            u[seat] = move_code(own);
            u[1 - seat] = other;
            Turn t0 = decode(c, u[0]);
            Turn t1 = decode(c, u[1]);
            if (c.flags == 0) step(c, t0, t1, 0);
            bad = bad || c.flags != 0;
            end_at[l] = uchar2(c.s.f[seat].px, c.s.f[seat].py);
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    int n_ends = 1, n_from = 1;
    bool on_way = true;
    if (lane == 0) {
        ends[0] = uchar2(from.x, from.y);
        from_at[0] = uchar4(from.x, from.y, 0, 0);
        for (int o = 0; o < TB; o++) {
            uchar2 p = end_at[o];
            int e = 0;
            while (e < n_ends && any(ends[e] != p)) e++;
            if (e == n_ends) {
                ends[n_ends++] = p;
                int bx = from.x - p.x, by = from.y - p.y, off = imax_(iabs_(bx), iabs_(by));
                on_way = on_way && dir >= 0 && off <= far && bx == off * DXS[dir] && by == off * DYS[dir];
            }
            for (int b = 0; b < (pushes ? 2 : 1); b++) {
                uchar4 v = uchar4(end_at[o + b * TB], (uchar)e, 0);
                int k = 0;
                while (k < n_from && any(from_at[k] != v)) k++;
                if (k == n_from) from_at[n_from++] = v;
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    n_ends = simd_broadcast_first(n_ends);
    n_from = simd_broadcast_first(n_from);
    on_way = simd_broadcast_first((uint)on_way) != 0;
    // The tiles the other can be on when a shot meets it: in the first tick `A`, in the second
    // `B` (`treads` in grow3.rs). `N`: where it can be after two ticks, before a push.
    atomic_store_explicit(&A[lane], 0, memory_order_relaxed);
    atomic_store_explicit(&B[lane], 0, memory_order_relaxed);
    atomic_store_explicit(&N[lane], 0, memory_order_relaxed);
    S[lane] = 0;
    D[lane] = 0;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    #define SET(M, p) atomic_fetch_or_explicit(&M[(p).y], 1u << (p).x, memory_order_relaxed)
    if (lane == 0) {
        SET(A, you);
        SET(N, you);
        if (step_in <= 1) S[you.y] |= 1u << you.x;
        if (dash_in <= 1) D[you.y] |= 1u << you.x;
        for (int d = 0; d < 8; d++) {
            const int2 v = int2(DXS[d], DYS[d]);
            if (step_in <= 0 && !step_blocked(c, you.x, you.y, d)) {
                int2 t = you + v;
                SET(A, t);
                SET(N, t);
                if (c.R->move_cooldown <= 1) S[t.y] |= 1u << t.x;
                if (dash_in <= 1) D[t.y] |= 1u << t.x;
            }
            if (dash_in <= 0) {
                const bool steps = imax_(step_in - 1, c.R->dash_recovery) <= 0;
                int2 p = you;
                for (int k = 0; k < far && !step_blocked(c, p.x, p.y, d); k++) {
                    int2 t = p + v;
                    // (it stops early only at a wall or at the shooter)
                    int2 w = t - start;
                    int off = imax_(iabs_(w.x), iabs_(w.y)), go = imax_(iabs_(from.x - start.x), iabs_(from.y - start.y));
                    if (off == 0 || (dir >= 0 && off <= go && w.x == off * DXS[dir] && w.y == off * DYS[dir])) {
                        SET(N, p);
                        if (steps) S[p.y] |= 1u << p.x;
                    }
                    p = t;
                }
                SET(N, p);
                if (steps) S[p.y] |= 1u << p.x;
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    atomic_store_explicit(&B[lane], atomic_load_explicit(&N[lane], memory_order_relaxed), memory_order_relaxed);
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (uint l = S[lane]; l != 0; l &= l - 1) {
        int2 p = int2((int)ctz(l), lane);
        for (int d = 0; d < 8; d++) {
            if (step_blocked(c, p.x, p.y, d)) continue;
            int2 t = p + int2(DXS[d], DYS[d]);
            SET(B, t);
            SET(N, t);
        }
    }
    if (mine_in <= 1) {
        for (uint l = D[lane]; l != 0; l &= l - 1) {
            for (int d = 0; d < 8; d++) {
                int2 p = int2((int)ctz(l), lane);
                for (int k = 0; k < far && !step_blocked(c, p.x, p.y, d); k++) {
                    p += int2(DXS[d], DYS[d]);
                    SET(N, p);
                }
            }
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        const int push = c.R->atk_push[burst];
        for (uint l = atomic_load_explicit(&N[lane], memory_order_relaxed); l != 0; l &= l - 1) {
            for (int d = 0; d < 8; d++) {
                int2 p = int2((int)ctz(l), lane);
                for (int k = 0; k < push && !step_blocked(c, p.x, p.y, d); k++) {
                    p += int2(DXS[d], DYS[d]);
                    SET(B, p);
                }
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    const uint in_a = popcount(atomic_load_explicit(&A[lane], memory_order_relaxed)), in_b = popcount(atomic_load_explicit(&B[lane], memory_order_relaxed));
    const uint many_a = simd_sum(in_a);
    pre_a[lane] = (ushort)simd_prefix_exclusive_sum(in_a);
    pre_b[lane] = (ushort)(many_a + simd_prefix_exclusive_sum(in_b));
    const int each = (int)(many_a + simd_sum(in_b) + 31) / 32, words = each * n_from + 1, room = imin_(KEPT, ROWS / words);
    if (simd_any(bad) || words > ROW) {
        if (lane == 0) found = 0xFFFFFFFF;
        return;
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    device const GTwo& T = twos[world];
    device const ushort* data = (device const ushort*)twos;
    const uint which = n_ends == 1 ? 0 : on_way ? (own > 8 ? 2 : 10) + (uint)dir : 1;
    device const char2* aims = (device const char2*)(data + T.list[which][0]);
    const int many = (int)T.list[which][1], wide = (int)T.wide;
    threadgroup uint* row = cur + lane * ROW;
    // (most aims are nowhere near: the squares the other can be in tell which)
    uint2 near = 0;
    {
        const uint on = atomic_load_explicit(&A[lane], memory_order_relaxed) | atomic_load_explicit(&B[lane], memory_order_relaxed);
        uint squares = 0;
        for (int k = 0; k < 8; k++) squares |= ((on >> 4 * k) & 15) != 0 ? 1u << k : 0;
        near[lane >> 4] = squares << 8 * ((lane >> 2) & 3);
        near = simd_or(near);
    }
    const int lines = (int)T.lines, some_lines = (lines + 31) / 32;
    if (lines > LINES) {
        if (lane == 0) found = 0xFFFFFFFF;
        return;
    }
    for (int w = lane; w < n_ends * some_lines; w += 32) may_hit[w] = 0;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (int z = 0; z < n_from; z++) {
        const uchar4 o = from_at[z];
        device const ushort* fan = data + T.fans + (uint)(o.y * c.R->w + o.x) * T.lines * (uint)WAY;
        for (int k = 0; k < some_lines; k++) {
            const int line = k * 32 + lane;
            const bool may = line < lines && any((*(device const uint2*)(fan + line * WAY) & near) != 0);
            const uint word = simd_or(may ? 1u << lane : 0);
            if (lane == 0) may_hit[(int)o.z * some_lines + k] |= word;
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    int n_kept = 0, first = 0, wait = 0;
    while (true) {
        for (; wait < 32 && first < many; first += 32) {
            const int a = first + lane;
            bool may = false;
            if (a < many) {
                const int2 aim = int2(aims[a]);
                for (int z = 0; z < n_ends; z++) {
                    const int2 off = aim + from - int2(ends[z]);
                    const uint line = data[T.of + (uint)((off.y + wide) * (2 * wide + 1) + off.x + wide)];
                    may = may || (line != 0xFFFF && ((may_hit[z * some_lines + (int)(line >> 5)] >> (line & 31)) & 1) != 0);
                }
            }
            const int slot = wait + (int)simd_prefix_exclusive_sum((uint)may);
            if (may) queue[slot] = (ushort)a;
            wait += (int)simd_sum((uint)may);
        }
        if (wait == 0) break;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        const int a = lane < wait ? (int)queue[lane] : many;
        const ushort later_ = queue[lane + 32];
        simdgroup_barrier(mem_flags::mem_threadgroup);
        queue[lane] = later_;
        wait = imax_(wait - 32, 0);
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (int w = 0; w < words; w++) row[w] = 0;
        bool in = a < many;
        if (in) {
            const int2 aim = int2(aims[a]);
            for (int z = 0; z < n_from; z++) {
                const uchar4 o = from_at[z];
                const int2 off = aim + from - int2(ends[o.z]);
                const uint line = data[T.of + (uint)((off.y + wide) * (2 * wide + 1) + off.x + wide)];
                if (line == 0xFFFF) {
                    row[words - 1] |= 1u << o.z;
                    continue;
                }
                device const ushort* way = data + T.fans + ((uint)(o.y * c.R->w + o.x) * T.lines + line) * (uint)WAY;
                const uint4 w0 = *(device const uint4*)way, w1 = *(device const uint4*)(way + 8);
                if (all((w0.xy & near) == 0)) continue;
                const int tiles = (int)(w0.z & 0xFFFF);
                if (tiles > WAY - TILES) {
                    bad = true;
                    break;
                }
                for (int t = 0; t < tiles; t++) {
                    const int j = TILES + t;
                    const uint v = ((j < 8 ? w0[j >> 1] : w1[(j >> 1) & 3]) >> 16 * (j & 1)) & 0xFFFF, y = (v >> 5) & 31, bit = 1u << (v & 31);
                    const bool later = (v >> 10) != 0;
                    const uint on = atomic_load_explicit(later ? &B[y] : &A[y], memory_order_relaxed);
                    if ((on & bit) == 0) continue;
                    const uint i = (uint)(later ? pre_b[y] : pre_a[y]) + popcount(on & (bit - 1));
                    row[z * each + (int)(i >> 5)] |= 1u << (i & 31);
                }
            }
        }
        uint some = 0, sum = 0;
        for (int w = 0; w < words; w++) {
            if (w + 1 < words) some |= row[w];
            sum += popcount(row[w]);
        }
        in = in && some != 0;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        // whom one that is kept stands for
        for (int h = 0; h < n_kept && simd_any(in); h++) {
            if (!in || meta[h].y < sum || (!best && meta[h].y != sum)) continue;
            threadgroup const uint* k = kept + h * words;
            uint more = 0;
            for (int w = 0; w < words && more == 0; w++) more |= row[w] & ~k[w];
            in = more != 0;
        }
        if (!simd_any(in)) continue;
        bool stays = in;
        for (ushort r = 1; r < 32; r++) {
            const ushort j = (ushort)((lane + r) & 31);
            const uint theirs = simd_shuffle(in ? sum : 0, j);
            if (!stays || theirs < sum || (!best && theirs != sum)) continue;
            threadgroup const uint* k = cur + (int)j * ROW;
            uint more = 0;
            for (int w = 0; w < words && more == 0; w++) more |= row[w] & ~k[w];
            // (of those that hit the same the first)
            if (more == 0 && (theirs > sum || (int)j < lane)) stays = false;
        }
        int left = 0;
        for (int h = 0; h < n_kept; h++) {
            bool under = best && stays && meta[h].y < sum;
            if (under) {
                threadgroup const uint* k = kept + h * words;
                uint more = 0;
                for (int w = 0; w < words && more == 0; w++) more |= k[w] & ~row[w];
                under = more == 0;
            }
            if (simd_any(under)) continue;
            if (left != h) {
                for (int w = lane; w < words; w += 32) kept[left * words + w] = kept[h * words + w];
                if (lane == 0) meta[left] = meta[h];
                simdgroup_barrier(mem_flags::mem_threadgroup);
            }
            left++;
        }
        const int slot = left + (int)simd_prefix_exclusive_sum((uint)stays);
        n_kept = left + (int)simd_sum((uint)stays);
        if (n_kept > room) {
            if (lane == 0) found = 0xFFFFFFFF;
            return;
        }
        if (stays) {
            for (int w = 0; w < words; w++) kept[slot * words + w] = row[w];
            meta[slot] = uint2((uint)a, sum);
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    if (simd_any(bad) || n_kept > (int)TWO_SHOTS) {
        if (lane == 0) found = 0xFFFFFFFF;
        return;
    }
    // those that hit most first (or as they came)
    for (int h = lane; h < n_kept; h += 32) {
        const uint2 m = meta[h];
        uint at = 0;
        for (int k = 0; k < n_kept && best; k++) at += meta[k].y > m.y || (meta[k].y == m.y && meta[k].x < m.x) ? 1 : 0;
        const int2 t = from + int2(aims[m.x]);
        put[best ? at : (uint)h] = move_code(own) | (4u | (uint)gun << 3 | (uint)(t.x + 64) << 6 | (uint)(t.y + 64) << 14) << 8;
    }
    if (lane == 0) found = (uint)n_kept;
}

// The list goes to its place, and into the table.
kernel void twos_put(constant GRules* worlds [[buffer(0)]],
                     device const uchar* walls [[buffer(1)]],
                     device const uchar* blocked [[buffer(2)]],
                     device GOut3& out [[buffer(9)]],
                     device const GJob* jobs [[buffer(12)]],
                     device const uint* shots [[buffer(13)]],
                     device GListed* lists [[buffer(15)]],
                     device const GNode* nodes [[buffer(16)]],
                     device uint* codes [[buffer(17)]],
                     device GTHead& th [[buffer(20)]],
                     device GMade* made [[buffer(27)]],
                     device const GState* states [[buffer(28)]],
                     uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&th.n_jobs, memory_order_relaxed), TWO_JOBS)) return;
    device const GJob& q = jobs[gid];
    const int seat = (int)q.seat;
    CTX(c)
    c.R = &worlds[nodes[q.node].world_x & 127];
    c.walls = walls;
    c.blocked = blocked;
    load(c, states[q.node], true);
    // the moves in their order: the step onto the other's tile comes last
    const int2 p = int2(c.s.f[seat].px, c.s.f[seat].py), o = int2(c.s.f[1 - seat].px, c.s.f[1 - seat].py);
    const bool idle = in_time(c, seat);
    const int burst = burst_of(c), d = cheb(p.x, p.y, o.x, o.y);
    const bool ready = burst >= 0 && c.s.f[seat].cd_attack[burst] <= 0;
    uint l[2 * TB + 2];
    int from[2 * TB + 2], nb = 0, last = -1;
    uint n = 0;
    for (int b = 0; b <= TB && (idle || b == 0); b++) {
        int k = b;
        if (b == TB) {
            k = last;
            if (k < 0) break;
        } else {
            if (!can_move(c, seat, b)) continue;
            if (b >= 1 && b <= 8 && p.x + DXS[b - 1] == o.x && p.y + DYS[b - 1] == o.y) {
                last = b;
                continue;
            }
        }
        const uint has = shots[gid * (uint)TB + (uint)k];
        if (has == 0xFFFFFFFF) {
            atomic_fetch_add_explicit(&out.no_list, 1, memory_order_relaxed);
            return;
        }
        from[nb] = k;
        l[nb++] = move_code(k);
        n += 1 + has;
        // (nobody is next to the other after the tick from farther away)
        if (idle && ready && (d <= 3 || (k > 8 && d <= 3 + c.R->dash_distance))) {
            from[nb] = -1;
            l[nb++] = move_code(k) | (uint)(2 | burst << 3) << 8;
            n++;
        }
    }
    const uint room = 2 * n + (uint)nb;
    uint at = atomic_fetch_add_explicit(&out.codes, room, memory_order_relaxed);
    if (at + room > out.codes_end) return;
    device uint* to = codes + at;
    uint i = 0;
    for (int b = 0; b < nb; b++) {
        to[i] = l[b];
        to[n + i++] = (uint)b;
        to[2 * n + (uint)b] = l[b];
        if (from[b] < 0) continue;
        const uint g = gid * (uint)TB + (uint)from[b], has = shots[g];
        for (uint h = 0; h < has; h++) {
            to[i] = shots[TWO_JOBS * (uint)TB + g * TWO_SHOTS + h];
            to[n + i++] = (uint)b;
        }
    }
    const ulong a = (ulong)at | (ulong)n << 32, b = (ulong)(uint)nb;
    uint slot = (uint)((q.key * 0x9E3779B97F4A7C15UL) >> 40);
    for (int k = 0; k < 32; k++, slot++) {
        device GListed& s = lists[slot & th.lists_mask];
        // (a weak one may fail for nothing)
        uint was = 0;
        bool mine = false;
        if ((s.key | s.a | s.b) == 0) {
            while (!mine && was == 0) mine = atomic_compare_exchange_weak_explicit(&s.taken, &was, 1, memory_order_relaxed, memory_order_relaxed);
        } else if ((s.key ^ s.a ^ rotl(s.b, 29)) == q.key) {
            break;
        }
        if (!mine) continue;
        s.key = q.key ^ a ^ rotl(b, 29);
        s.a = a;
        s.b = b;
        break;
    }
    device GMade& m = made[atomic_fetch_add_explicit(&out.n_made, 1, memory_order_relaxed)];
    m.key = q.key;
    m.at = at;
    m.n = n;
    m.nb = (uint)nb;
    m.node = q.node;
    m.seat = q.seat;
    m.pad = 0;
}

// The games that waited begin; those that still have no list are for the CPU.
kernel void twos_begin(device GDuo* duos [[buffer(4)]],
                       device const GNeed3* wants [[buffer(7)]],
                       device GOut3& out [[buffer(9)]],
                       device GHead& head [[buffer(11)]],
                       device GNeed3* needs [[buffer(13)]],
                       device const GList3* lists [[buffer(15)]],
                       device GNode* nodes [[buffer(16)]],
                       device const uint* codes [[buffer(17)]],
                       device GTHead& th [[buffer(20)]],
                       device GQueue& next [[buffer(25)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&th.n_want, memory_order_relaxed)) return;
    device const GNeed3& w = wants[gid];
    device GNode& g = nodes[w.node];
    bool all = true;
    for (uint s = 0; s < 2; s++) {
        uint3 a = uint3(0, 0, 0);
        const bool there = ((w.missing >> s) & 1) == 0;
        if (!there && !list_find(lists, th.lists_mask, w.key[s], a)) {
            all = false;
            continue;
        }
        if (!there) {
            g.codes[s] = a.x;
            g.n[s] = a.y;
            g.nb[s] = a.z;
        }
        all = all && g.n[s] <= (uint)DP * PAGE;
    }
    if (all) return begin_duo(w.node, duos[w.node], g, codes, next, uint2(head.best[0], head.best[1]));
    device GNeed3& to = needs[atomic_fetch_add_explicit(&out.n_need, 1, memory_order_relaxed)];
    to.node = w.node;
    to.missing = w.missing;
    to.key[0] = w.key[0];
    to.key[1] = w.key[1];
}
