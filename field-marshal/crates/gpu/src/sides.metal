// ---------------------------------------------------------------- lists of turns for a last tick
//
// What a side can do in the last tick depends on where the two stand and what is ready
// (`side_key`). A list is made the first time it is asked for, from the first game that asks:
// that game's pairs of bodies are played anyway, and say where every shot would start and where
// it could hit. A body's shots are told apart by whom they hit, and one that hits all another
// hits, and more, stands for it: in the last tick a hit is worth the same with every aim.

constant int SB = 17;   // bodies that can have a shot: no move, 8 steps, 8 dashes
constant int SK = 64;   // shots kept for a body

struct GNeed {
    uint game;    // the game, and whose list it is (bit 31: theirs)
    uint bodies;  // where they start, how many, and how many of them are without the repulsor
    uint nb, bare;
};
struct GHeads {   // what is taken of the lists' room, and how much there is
    atomic_uint bodies, turns, sides;
    uint cap_bodies, cap_turns;
};
struct GSideNew {
    ulong key, a, b;
    atomic_uint taken;
    uint pad;
};

inline ulong side_of(device const GNode* nodes, device const GLine* lines, device const uint* cell_line, device const GMiss& r, uint z) {
    return (ulong)(nodes[lines[cell_line[r.cell]].node].world_x & 127) << 48 | r.side[z];
}

kernel void sides_need(device GNeed* needs [[buffer(8)]],
                       device uint* need_of [[buffer(12)]],
                       device atomic_uint* asked [[buffer(13)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       device const uint* game_miss [[buffer(22)]],
                       device const GSide* sides [[buffer(23)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_ones, memory_order_relaxed)) return;
    uint4 l;
    // (only so many lists are made in a round, and a list is only made with a game that has both
    // of its own: so those two get numbers side by side. With numbers for all the first sides
    // before all the second ones, no game had both, and nothing was ever made)
    uint won = 0;
    for (uint z = 0; z < 2; z++) {
        ulong key = side_of(nodes, lines, cell_line, misses[game_miss[gid]], z);
        if (side_find(sides, n.side_mask, key, l)) continue;
        uint me = (gid << 1 | z) + 1;
        uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 36);
        while (true) {
            device atomic_uint& s = asked[at & n.need_mask];
            uint was = atomic_load_explicit(&s, memory_order_relaxed);
            if (was == 0) {
                if (atomic_compare_exchange_weak_explicit(&s, &was, me, memory_order_relaxed, memory_order_relaxed)) {
                    won |= 1 << z;
                    break;
                }
                if (was == 0) continue;
            }
            if (side_of(nodes, lines, cell_line, misses[game_miss[(was - 1) >> 1]], (was - 1) & 1) == key) break;
            at++;
        }
    }
    if (won == 0) return;
    uint i = atomic_fetch_add_explicit(&n.n_need, (uint)popcount(won), memory_order_relaxed);
    for (uint z = 0; z < 2; z++) {
        if (((won >> z) & 1) == 0) continue;
        need_of[gid << 1 | z] = i;
        if (i < n.cap_need) needs[i].game = gid | z << 31;
        i++;
    }
}

kernel void need_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    uint k = min(atomic_load_explicit(&n.n_need, memory_order_relaxed), n.cap_need);
    groups(n.g_need, k);
    groups(n.g_need_bodies, 32 * k * SB);  // (a group for each)
}

// The bodies there are: those without the repulsor first.
kernel void sides_bodies(constant GRules* worlds [[buffer(0)]],
                         device const uchar* walls [[buffer(1)]],
                         device const uchar* blocked [[buffer(2)]],
                         device const GState* states [[buffer(4)]],
                         device GNeed* needs [[buffer(7)]],
                         device GBody* bodies [[buffer(8)]],
                         device const GNode* nodes [[buffer(16)]],
                         device const GLine* lines [[buffer(18)]],
                         device const uint* cell_line [[buffer(19)]],
                         device const uint* game_miss [[buffer(22)]],
                         device GHeads& heads [[buffer(24)]],
                         device Trip& n [[buffer(26)]],
                         device const GMiss* misses [[buffer(27)]],
                         uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_need, memory_order_relaxed), n.cap_need)) return;
    device GNeed& q = needs[gid];
    uint m = game_miss[q.game & 0x7FFFFFFF];
    uint world_x = nodes[lines[cell_line[misses[m].cell]].node].world_x;
    uint x = (world_x >> 8) & 1, i = (q.game >> 31) != 0 ? 1 - x : x;
    Ctx c;
    c.R = &worlds[world_x & 127];
    c.walls = walls;
    c.blocked = blocked;
    GFighter f = states[m].f[i], o = states[m].f[1 - i];
    GBody l[2 * SB];
    int nb = 0;
    l[nb++] = GBody{0, 0, 0};
    bool idle = f.state == IDLE && f.alive != 0 && o.alive != 0;
    if (idle && f.cd_move <= 0) {
        for (int d = 0; d < 8; d++) {
            if (!step_blocked(c, f.px, f.py, d)) {
                l[nb] = GBody{(uint)(2 + d), (ushort)nb, 0};
                nb++;
            }
        }
    }
    if (idle && f.cd_dash <= 0) {
        for (int d = 0; d < 8; d++) {
            l[nb] = GBody{(uint)(2 + d) << 4, (ushort)nb, 1};
            nb++;
        }
    }
    int bare = nb, far = cheb(f.px, f.py, o.px, o.py);
    for (int k = 0; idle && k < c.R->n_attacks; k++) {
        if (c.R->atk_kind[k] != 2 || f.cd_attack[k] > 0) continue;
        for (int b = 0; b < bare; b++) {
            // (nobody is next to the other after the tick from farther away)
            if (far > 3 + (l[b].dash ? c.R->dash_distance : 0)) continue;
            l[nb++] = GBody{l[b].code | (uint)(2 | k << 3) << 8, (ushort)b, l[b].dash};
        }
        break;
    }
    uint at = atomic_fetch_add_explicit(&heads.bodies, (uint)nb, memory_order_relaxed);
    q.bodies = at;
    q.nb = (uint)nb;
    q.bare = (uint)bare;
    if (at + (uint)nb > heads.cap_bodies) {
        q.nb = 0;
        return;
    }
    for (int k = 0; k < nb; k++) bodies[at + k] = l[k];
}

// One body's shots, by whom they hit. `aims` starts with where its lists are and how long:
// the plainest aim of each line a shot can take in the tick, from one tile; all the tiles;
// and for a move in each of the 8 directions, one aim for all that give the same lines from
// every tile the move can be stopped on.
kernel void sides_shots(constant GRules* worlds [[buffer(0)]],
                        device const uchar* walls [[buffer(1)]],
                        device const uchar* blocked [[buffer(2)]],
                        device const GState* states [[buffer(4)]],
                        device const GSweep* sweeps [[buffer(5)]],
                        device const GGame* games [[buffer(7)]],
                        device const GBody* bodies [[buffer(8)]],
                        device const GEnd* ends [[buffer(11)]],
                        device const GBounds* bounds [[buffer(14)]],
                        device const GNeed* needs [[buffer(12)]],
                        device uint* found [[buffer(13)]],
                        device GTurn* shots [[buffer(15)]],
                        device const short2* aims [[buffer(17)]],
                        device Trip& n [[buffer(26)]],
                        uint gid [[threadgroup_position_in_grid]],
                        uint lane [[thread_index_in_threadgroup]]) {
    // (a group of 32 for each body: a few of them have hundreds of aims to look at, and one
    // thread that did that alone would keep all the others waiting)
    threadgroup char4 at[64];
    threadgroup char2 moved[64];
    threadgroup uchar who[64];
    const int MAP = 6;
    threadgroup uint2 map[(2 * MAP + 1) * (2 * MAP + 1)];
    threadgroup uint2 hit[SK];
    threadgroup short2 aim[SK];
    if (gid >= min(atomic_load_explicit(&n.n_need, memory_order_relaxed), n.cap_need) * SB) return;
    if (lane == 0) found[gid] = 0;
    device const GNeed& w = needs[gid / SB];
    uint own = gid % SB, g = w.game & 0x7FFFFFFF, z = w.game >> 31;
    if (own >= w.bare || atomic_load_explicit(&bounds[g].flags, memory_order_relaxed) != 0) return;
    device const GGame& q = games[g];
    constant GRules& R = worlds[q.world_x & 127];
    uint x = (q.world_x >> 8) & 1, i = z == 0 ? x : 1 - x;
    device const GFighter& f = states[q.state].f[i];
    int gun = R.gun;
    if (gun < 0 || f.cd_attack[gun] > 0 || f.state != IDLE || f.alive == 0 || states[q.state].f[1 - i].alive == 0) return;
    int off = R.sweep_off[gun], reach = imax_(R.atk_speed[gun], 1) + 1, wide = 2 * reach + 1;
    device const GBody* mine = bodies + q.bodies[z];
    device const GBody* other = bodies + q.bodies[1 - z];
    // The bodies of the other it could reach: where each pair ends, and where ours went before
    // any push. Most of them leave us where we went: those go on a map, tile by tile, and a
    // shot's line is walked once for all of them; the first `far` in the lists are the rest.
    int k = 0, far = 0;
    bool one = true;
    char2 stand = char2(0), went = char2(0);
    if (lane == 0) {
        if (reach <= MAP) {
            for (int i = 0; i < wide * wide; i++) map[i] = uint2(0);
        }
        for (uint o = 0; o < q.nb[1 - z]; o++) {
            if (other[o].dash) continue;
            device const GEnd& end = ends[pair_at(q, z, own, o)];
            char4 p = z == 0 ? char4(end.at[0], end.at[1], end.at[2], end.at[3]) : char4(end.at[2], end.at[3], end.at[0], end.at[1]);
            if (cheb(p.x, p.y, p.z, p.w) > reach) continue;
            device const GEnd& bare = ends[pair_at(q, z, own, other[o].bare)];
            char2 m = char2(bare.at[2 * z], bare.at[2 * z + 1]);
            if (k++ == 0) {
                stand = p.xy;
                went = m;
            }
            one = one && all(m == went);
            if (reach <= MAP && all(p.xy == stand) && all(m == went)) {
                map[(p.w - stand.y + reach) * wide + p.z - stand.x + reach][o >> 5] |= 1u << (o & 31);
            } else {
                at[far] = p;
                moved[far] = m;
                who[far++] = (uchar)o;
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    k = simd_broadcast_first(k);
    if (k == 0) return;
    far = simd_broadcast_first(far);
    one = simd_broadcast_first((uint)one) != 0;
    stand = simd_broadcast_first(stand);
    went = simd_broadcast_first(went);
    // where the move ends with nobody in its way: aims are tiles around it
    int cx = went.x, cy = went.y;
    short2 list = aims[0];
    if (!one) {
        Ctx c;
        c.R = &R;
        c.walls = walls;
        c.blocked = blocked;
        cx = f.px;
        cy = f.py;
        uint code = mine[own].code;
        int d = (int)(code >> 4 & 15) - 2, go = R.dash_distance;
        if (d < 0) {
            d = (int)(code & 15) - 2;
            go = d < 0 ? 0 : 1;
        }
        for (; go > 0 && !step_blocked(c, cx, cy, d); go--) {
            cx += DXS[d];
            cy += DYS[d];
        }
        // (stopped on its way, or somewhere else altogether)
        bool on_way = d >= 0;
        for (int o = -1; o < far && on_way; o++) {
            char2 m = o < 0 ? went : moved[o];
            int bx = cx - m.x, by = cy - m.y, off = imax_(iabs_(bx), iabs_(by));
            on_way = off <= R.dash_distance && bx == off * DXS[d] && by == off * DYS[d];
        }
        list = on_way ? aims[2 + d] : aims[1];
    }
    // 32 aims at a time: whom each hits, and then those are left that no other stands for (the
    // first of those that hit the same)
    int n_kept = 0;
    for (int from = 0; from < list.y; from += 32) {
        int a = from + (int)lane;
        uint2 mask = uint2(0);
        short2 to = short2(0);
        if (a < list.y) {
            to = short2((short)cx, (short)cy) + aims[list.x + a];
            int mx = to.x - went.x, my = to.y - went.y;
            if (far < k && (mx != 0 || my != 0)) {
                device const GSweep& s = sweeps[off + (my + SWD) * SWS + mx + SWD];
                // (each of them is hit by the first tile that is its own, and stops nothing else)
                for (int t = 0; t < s.n; t++) {
                    int dx = s.tx[t], dy = s.ty[t], px = stand.x + dx, py = stand.y + dy;
                    if (px < 0 || py < 0 || px >= R.w || py >= R.h || walls[R.walls_off + py * R.w + px] != 0) break;
                    if (iabs_(dx) <= reach && iabs_(dy) <= reach) mask |= map[(dy + reach) * wide + dx + reach];
                }
            }
            for (int o = 0; o < far; o++) {
                int dx = to.x - moved[o].x, dy = to.y - moved[o].y;
                if (dx == 0 && dy == 0) continue;
                char4 p = at[o];
                device const GSweep& s = sweeps[off + (dy + SWD) * SWS + dx + SWD];
                for (int t = 0; t < s.n; t++) {
                    int px = p.x + (int)s.tx[t], py = p.y + (int)s.ty[t];
                    if (px < 0 || py < 0 || px >= R.w || py >= R.h || walls[R.walls_off + py * R.w + px] != 0) break;
                    if (px == p.z && py == p.w) {
                        mask[who[o] >> 5] |= 1u << (who[o] & 31);
                        break;
                    }
                }
            }
        }
        bool in = mask.x != 0 || mask.y != 0;
        for (int h = 0; h < n_kept; h++) in = in && any((mask & ~hit[h]) != uint2(0));
        if (!simd_any(in)) continue;
        uint2 of = in ? mask : uint2(0);
        bool stays = in;
        for (ushort r = 1; r < 32; r++) {
            ushort j = ((ushort)lane + r) & 31;
            uint2 m = simd_shuffle(of, j);
            if (all((mask & ~m) == uint2(0)) && (any(m != mask) || j < lane)) stays = false;
        }
        int left = 0;
        for (int h = 0; h < n_kept; h++) {
            uint2 m = hit[h];
            if (simd_any(stays && all((m & ~mask) == uint2(0)))) continue;
            short2 was = aim[h];
            simdgroup_barrier(mem_flags::mem_threadgroup);
            if (lane == 0) {
                hit[left] = m;
                aim[left] = was;
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
            left++;
        }
        int slot = left + (int)simd_prefix_exclusive_sum((uint)stays);
        n_kept = left + (int)simd_sum((uint)stays);
        if (n_kept > SK) {
            if (lane == 0) found[gid] = 0xFFFFFFFF;
            return;
        }
        if (stays) {
            hit[slot] = mask;
            aim[slot] = to;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    for (int h = (int)lane; h < n_kept; h += 32) shots[gid * SK + h] = GTurn{(ushort)own, (short)gun, aim[h].x, aim[h].y};
    if (lane == 0) found[gid] = (uint)n_kept;
}

// The list goes to its place, and into the table.
kernel void sides_put(device const GBounds* bounds [[buffer(14)]],
                      device const GNeed* needs [[buffer(12)]],
                      device const uint* found [[buffer(13)]],
                      device const GTurn* shots [[buffer(15)]],
                      device GTurn* turns [[buffer(9)]],
                      device const GNode* nodes [[buffer(16)]],
                      device const GLine* lines [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device const uint* game_miss [[buffer(22)]],
                      device GSideNew* sides [[buffer(23)]],
                      device GHeads& heads [[buffer(24)]],
                      device Trip& n [[buffer(26)]],
                      device const GMiss* misses [[buffer(27)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_need, memory_order_relaxed), n.cap_need)) return;
    device const GNeed& w = needs[gid];
    uint g = w.game & 0x7FFFFFFF;
    if (w.nb == 0 || atomic_load_explicit(&bounds[g].flags, memory_order_relaxed) != 0) return;
    // (more shots than there is room for: a list of none says so)
    uint nt = w.nb;
    bool much = false;
    for (int b = 0; b < SB; b++) {
        uint k = found[gid * SB + b];
        much = much || k == 0xFFFFFFFF;
        nt += k;
    }
    if (much) nt = 0;
    uint at = atomic_fetch_add_explicit(&heads.turns, nt, memory_order_relaxed);
    if (at + nt > heads.cap_turns) return;
    uint to = at;
    for (uint b = 0; !much && b < w.nb; b++) turns[to++] = GTurn{(ushort)b, -1, 0, 0};
    for (int b = 0; !much && b < SB; b++) {
        uint k = found[gid * SB + b];
        for (uint h = 0; h < k; h++) turns[to++] = shots[(gid * SB + b) * SK + h];
    }
    ulong key = side_of(nodes, lines, cell_line, misses[game_miss[g]], w.game >> 31);
    ulong a = (ulong)w.bodies | (ulong)w.nb << 32, b = (ulong)at | (ulong)nt << 32;
    uint slot = (uint)((key * 0x9E3779B97F4A7C15UL) >> 40);
    atomic_fetch_add_explicit(&heads.sides, 1, memory_order_relaxed);
    for (int k = 0; k < 64; k++, slot++) {
        device GSideNew& s = sides[slot & n.side_mask];
        // (a weak one may fail for nothing)
        uint was = 0;
        bool mine = false;
        while (!mine && was == 0) mine = atomic_compare_exchange_weak_explicit(&s.taken, &was, 1, memory_order_relaxed, memory_order_relaxed);
        if (!mine) continue;
        s.key = key ^ a ^ rotl(b, 29);
        s.a = a;
        s.b = b;
        return;
    }
}
