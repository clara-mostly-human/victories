// Everything the pairs of bodies depend on, but for what lies over them. (Tiles are under 128, so
// the top bit of each number for one is free.)
inline ulong stand_key(constant GRules* worlds, device const GState* states, device const GMiss* misses, device const GNode* nodes, device const GLine* lines, device const uint* cell_line, uint m) {
    device const GMiss& r = misses[m];
    uint world_x = nodes[lines[cell_line[r.cell]].node].world_x, x = (world_x >> 8) & 1;
    constant GRules& R = worlds[world_x & 127];
    device const GState& s = states[m];
    ulong k = r.side[0] | (ulong)(world_x & 127) << 48;
    if (s.f[x].power_until != NO_BUFF) k |= 1UL << 47;
    if (s.f[1 - x].power_until != NO_BUFF) k |= 1UL << 39;
    if (R.pickups_on) {
        int far = 1;
        for (int a = 0; a < R.n_attacks; a++) far = imax_(far, 1 + R.atk_push[a]);
        far = imax_(far, R.dash_distance);
        for (int p = 0; p < R.n_pads; p++) {
            if (s.pad_avail[p] == 0) continue;
            int px = R.pad_x[p], py = R.pad_y[p];
            if (imin_(cheb(px, py, s.f[0].px, s.f[0].py), cheb(px, py, s.f[1].px, s.f[1].py)) <= far) k |= 1UL << (55 + p);
        }
    }
    return k;
}
inline uint stand_slot(ulong key) { return (uint)((key * 0x9E3779B97F4A7C15UL) >> 40); }
inline bool stand_find(device const GStand* stands, uint mask, ulong key, thread GStand& o) {
    uint at = stand_slot(key);
    for (int k = 0; k < 64; k++, at++) {
        GStand s = stands[at & mask];
        if ((s.a | s.w) == 0) return false;
        if ((s.w ^ s.a ^ rotl(s.b, 29) ^ rotl(s.c, 13)) == key) {
            o = s;
            return true;
        }
    }
    return false;
}

// Which stands are not there yet, each once, and which lists of turns those need.
kernel void ones_need(constant GRules* worlds [[buffer(0)]],
                      device const GState* states [[buffer(4)]],
                      device GNeed* needs [[buffer(8)]],
                      device ulong* keys [[buffer(9)]],
                      device GStandGame* made [[buffer(10)]],
                      device const GStand* stands [[buffer(11)]],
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
    ulong key = stand_key(worlds, states, misses, nodes, lines, cell_line, game_miss[gid]);
    keys[gid] = key;
    GStand was_there;
    if (stand_find(stands, STAND_MASK, key, was_there)) return;
    for (uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 36);; at++) {
        device atomic_uint& s = asked[at & n.need_mask];
        uint was = atomic_load_explicit(&s, memory_order_relaxed);
        while (was == 0) {
            if (atomic_compare_exchange_weak_explicit(&s, &was, gid + 1 | STAND, memory_order_relaxed, memory_order_relaxed)) break;
        }
        if (was == 0) break;
        if ((was & STAND) != 0 && stand_key(worlds, states, misses, nodes, lines, cell_line, game_miss[(was & ~STAND) - 1]) == key) return;
    }
    // (only so many are made in a round; the games of the others are asked for again)
    uint me = atomic_fetch_add_explicit(&n.n_stands, 1, memory_order_relaxed);
    if (me >= CAP_STANDS) return;
    made[me].game = gid;
    for (uint z = 0; z < 2; z++) {
        uint4 l;
        ulong side = side_of(nodes, lines, cell_line, misses[game_miss[gid]], z);
        if (side_find(sides, n.side_mask, side, l)) continue;
        for (uint at = (uint)((side * 0x9E3779B97F4A7C15UL) >> 36);; at++) {
            device atomic_uint& s = asked[at & n.need_mask];
            uint was = atomic_load_explicit(&s, memory_order_relaxed);
            while (was == 0) {
                if (atomic_compare_exchange_weak_explicit(&s, &was, (gid << 1 | z) + 1, memory_order_relaxed, memory_order_relaxed)) break;
            }
            if (was == 0) {
                // (there is room for two for every stand)
                uint i = atomic_fetch_add_explicit(&n.n_need, 1, memory_order_relaxed);
                need_of[gid << 1 | z] = i;
                needs[i].game = gid | z << 31;
                needs[i].stand = me;
                break;
            }
            if ((was & STAND) == 0 && side_of(nodes, lines, cell_line, misses[game_miss[(was - 1) >> 1]], (was - 1) & 1) == side) break;
        }
    }
}

kernel void need_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    uint k = min(atomic_load_explicit(&n.n_need, memory_order_relaxed), n.cap_need);
    groups(n.g_need, k);
    groups(n.g_need_bodies, 32 * k * SB);  // (a group for each)
    groups(n.g_stands, min(atomic_load_explicit(&n.n_stands, memory_order_relaxed), CAP_STANDS));
}

// Room for a stand's pairs of bodies, and all of them on the lists of what is to be played.
kernel void stands_make(device GStandGame* made [[buffer(10)]],
                        device const uint* need_of [[buffer(11)]],
                        device const GNeed* needs [[buffer(12)]],
                        device uint* pair_stand [[buffer(14)]],
                        device const uint* asked [[buffer(15)]],
                        device uint* body_stand [[buffer(17)]],
                        device const GNode* nodes [[buffer(16)]],
                        device const GLine* lines [[buffer(18)]],
                        device const uint* cell_line [[buffer(19)]],
                        device const uint* game_miss [[buffer(22)]],
                        device const GSide* sides [[buffer(23)]],
                        device GHeads& heads [[buffer(24)]],
                        device Trip& n [[buffer(26)]],
                        device const GMiss* misses [[buffer(27)]],
                        uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_stands, memory_order_relaxed), CAP_STANDS)) return;
    device GStandGame& q = made[gid];
    q.nb[0] = 0;
    uint nb[2];
    for (uint z = 0; z < 2; z++) {
        ulong key = side_of(nodes, lines, cell_line, misses[game_miss[q.game]], z);
        uint4 l = uint4(0);
        if (!side_find(sides, n.side_mask, key, l)) {
            // (being made in this trip)
            for (uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 36);; at++) {
                uint was = asked[at & n.need_mask];
                if (was == 0) return;
                if ((was & STAND) != 0 || side_of(nodes, lines, cell_line, misses[game_miss[(was - 1) >> 1]], (was - 1) & 1) != key) continue;
                uint i = need_of[was - 1];
                l = uint4(needs[i].bodies, needs[i].nb, 0, 0);
                break;
            }
        }
        if (l.y == 0) return;
        q.bodies[z] = l.x;
        nb[z] = l.y;
    }
    uint ne = nb[0] * nb[1], na = nb[0] + nb[1];
    uint e = atomic_fetch_add_explicit(&n.n_ends, ne, memory_order_relaxed), a = atomic_fetch_add_explicit(&n.n_any, na, memory_order_relaxed);
    bool room = e + ne <= n.cap_ends && a + na <= n.cap_any;
    if (room) {
        uint to = atomic_fetch_add_explicit(&heads.ends, ne, memory_order_relaxed);
        room = to + ne <= heads.cap_ends;
        q.ends = to;
    }
    q.pairs = e;
    q.any = a;
    q.nb[1] = nb[1];
    q.nb[0] = room ? nb[0] : 0;
    for (uint i = e; i < e + ne && i < n.cap_ends; i++) pair_stand[i] = room ? gid : 0xFFFFFFFF;
    for (uint i = a; i < a + na && i < n.cap_any; i++) body_stand[i] = !room ? 0xFFFFFFFF : gid | (i - a < nb[0] ? 0 : 0x80000000);
}

kernel void ends_groups(device uint* pair_stand [[buffer(14)]],
                        device uint* body_stand [[buffer(17)]],
                        device Trip& n [[buffer(26)]],
                        uint gid [[thread_position_in_grid]]) {
    uint e = min(atomic_load_explicit(&n.n_ends, memory_order_relaxed), n.cap_ends);
    groups(n.g_ends, e);
    // (there is room for one group more)
    for (uint i = e; (i & 31) != 0; i++) pair_stand[i] = 0xFFFFFFFF;
    uint a = min(atomic_load_explicit(&n.n_any, memory_order_relaxed), n.cap_any);
    groups(n.g_any, a);
    for (uint i = a; (i & 31) != 0; i++) body_stand[i] = 0xFFFFFFFF;
}

kernel void hard_groups(device Trip& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_hard, atomic_load_explicit(&n.n_hard, memory_order_relaxed));
}

// The position with nothing over it.
inline void load_stand(thread Ctx& c, constant GRules* worlds, device const uchar* walls, device const uchar* blocked, device const GState& in, uint world) {
    load_game(c, worlds, walls, blocked, nullptr, nullptr, nullptr, in, world, 0);
    c.n_ways = 0;
    c.s.n_areas = 0;
    c.s.zone_radius = 100000;
    for (int i = 0; i < 2; i++) {
        c.s.f[i].hp = c.R->max_hp;
        // (a game where somebody still is goes to the CPU: `lay_over`)
        c.s.f[i].invulnerable = 0;
    }
    for (int k = 0; k < 8; k++) c.took[k] = 0;
}

inline uint where_to(int dx, int dy, thread bool& bad) {
    bad = bad || iabs_(dx) > 15 || iabs_(dy) > 15;
    return (uint)((dx + 16) & 31) << 12 | (uint)((dy + 16) & 31) << 17;
}

// Each body as if the other was not there.
kernel void stand_alone(constant GRules* worlds [[buffer(0)]],
                        device const uchar* walls [[buffer(1)]],
                        device const uchar* blocked [[buffer(2)]],
                        device const GState* states [[buffer(4)]],
                        device const GBody* bodies [[buffer(8)]],
                        device const GStandGame* made [[buffer(10)]],
                        device GAlone* alone [[buffer(13)]],
                        device const GNode* nodes [[buffer(16)]],
                        device const uint* body_stand [[buffer(17)]],
                        device const GLine* lines [[buffer(18)]],
                        device const uint* cell_line [[buffer(19)]],
                        device const uint* game_miss [[buffer(22)]],
                        device const GMiss* misses [[buffer(27)]],
                        uint gid [[thread_position_in_grid]]) {
    uint g = body_stand[gid];
    if (g == 0xFFFFFFFF) return;
    uint z = g >> 31;
    device const GStandGame& q = made[g & 0x7FFFFFFF];
    uint m = game_miss[q.game], world_x = nodes[lines[cell_line[misses[m].cell]].node].world_x, x = (world_x >> 8) & 1, i = z == 0 ? x : 1 - x;
    device const GBody& b = bodies[q.bodies[z] + gid - q.any - (z == 0 ? 0 : q.nb[0])];
    device const GState& in = states[m];
    CTX(c)
    load_stand(c, worlds, walls, blocked, in, world_x & 127);
    // (the repulsor moves only the other)
    uint t[2];
    t[i] = b.code & 255;
    t[1 - i] = 0;
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    c.s.f[1 - i].px = -100;
    c.s.f[1 - i].py = -100;
    if (c.flags == 0) step(c, t0, t1, 0);
    GAlone o;
    thread const GFighter& f = c.s.f[i];
    o.hp = (short)c.took[i];
    o.x = (char)f.px;
    o.y = (char)f.py;
    o.powered = in.f[i].power_until != NO_BUFF || c.took[6 + i] != 0;
    o.dash = (uchar)b.dash;
    o.burst = b.code > 255;
    bool hard = c.flags != 0 || c.hp_lost[i] != 0 || c.took[i] > 3;
    for (int k = 0; k < 2; k++) hard = hard || in.f[k].alive == 0;
    o.pads = 0;
    for (int k = 0; k < NPADS; k++) {
        if (in.pad_avail[k] != 0 && c.s.pad_avail[k] == 0) o.pads |= (uchar)(1u << k);
    }
    int px = in.f[i].px, py = in.f[i].py, dx = f.px - px, dy = f.py - py, n = imax_(iabs_(dx), iabs_(dy));
    o.hard = hard || n > 15 || !(dx == 0 || iabs_(dx) == n) || !(dy == 0 || iabs_(dy) == n);
    o.sx = (char)px;
    o.sy = (char)py;
    o.dx = (char)(dx > 0 ? 1 : dx < 0 ? -1 : 0);
    o.dy = (char)(dy > 0 ? 1 : dy < 0 ? -1 : 0);
    o.n = (uchar)n;
    alone[gid] = o;
}

inline uint alone_as(GAlone a) {
    bool bad = false;
    uint e = (uint)a.hp << 8 | (a.powered ? E_POWER : 0) | (a.dash ? E_DASH : 0) | where_to(a.x - a.sx, a.y - a.sy, bad);
    return bad ? e | E_BAD : e;
}

// Every pair: put together from the two, or on the list of those to play.
kernel void stand_pairs(device const GStandGame* made [[buffer(10)]],
                        device uint2* ends [[buffer(11)]],
                        device const GAlone* alone [[buffer(13)]],
                        device const uint* pair_stand [[buffer(14)]],
                        device uint* hard [[buffer(15)]],
                        device Trip& n [[buffer(26)]],
                        uint gid [[thread_position_in_grid]]) {
    uint g = pair_stand[gid];
    if (g == 0xFFFFFFFF) return;
    device const GStandGame& q = made[g];
    uint at = gid - q.pairs;
    GAlone a = alone[q.any + at / q.nb[1]], b = alone[q.any + q.nb[0] + at % q.nb[1]];
    bool touch = cheb(a.x, a.y, b.x, b.y) == 1 && ((a.burst && !b.dash) || (b.burst && !a.dash));
    if (a.hard || b.hard || touch || (a.pads & b.pads) != 0 || meet(a, b)) {
        hard[atomic_fetch_add_explicit(&n.n_hard, 1, memory_order_relaxed)] = gid;
        return;
    }
    ends[q.ends + at] = uint2(alone_as(a), alone_as(b));
}

kernel void stand_bodies(constant GRules* worlds [[buffer(0)]],
                         device const uchar* walls [[buffer(1)]],
                         device const uchar* blocked [[buffer(2)]],
                         device const GState* states [[buffer(4)]],
                         device const GBody* bodies [[buffer(8)]],
                         device const GStandGame* made [[buffer(10)]],
                         device uint2* ends [[buffer(11)]],
                         device const uint* pair_stand [[buffer(14)]],
                         device const uint* hard [[buffer(15)]],
                         device const GNode* nodes [[buffer(16)]],
                         device const GLine* lines [[buffer(18)]],
                         device const uint* cell_line [[buffer(19)]],
                         device const uint* game_miss [[buffer(22)]],
                         device Trip& n [[buffer(26)]],
                         device const GMiss* misses [[buffer(27)]],
                         uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_hard, memory_order_relaxed)) return;
    device const GStandGame& q = made[pair_stand[hard[gid]]];
    uint m = game_miss[q.game], world_x = nodes[lines[cell_line[misses[m].cell]].node].world_x, x = (world_x >> 8) & 1;
    uint at = hard[gid] - q.pairs, a = at / q.nb[1], b = at % q.nb[1];
    device const GBody& ours = bodies[q.bodies[0] + a];
    device const GBody& theirs = bodies[q.bodies[1] + b];
    uint t[2];
    t[x] = ours.code;
    t[1 - x] = theirs.code;
    CTX(c)
    device const GState& in = states[m];
    load_stand(c, worlds, walls, blocked, in, world_x & 127);
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    if (c.flags == 0) step(c, t0, t1, 0);
    uint2 o;
    for (uint z = 0; z < 2; z++) {
        uint i = z == 0 ? x : 1 - x;
        bool dash = (z == 0 ? ours.dash : theirs.dash) != 0;
        int lost = c.hp_lost[i], packs = c.took[i], late = c.took[2 + i], power = c.took[6 + i], before = c.took[4 + i];
        int dx = c.s.f[i].px - in.f[i].px, dy = c.s.f[i].py - in.f[i].py;
        bool bad = c.flags != 0 || in.f[i].alive == 0 || lost > 255 || lost >= c.R->max_hp || packs > 3 || late > 1 || before > 63;
        bad = bad || (!dash && imax_(iabs_(dx), iabs_(dy)) > 7);
        uint e = (uint)(lost & 255) | (uint)(packs & 3) << 8 | where_to(dx, dy, bad) | (uint)(before & 63) << 22;
        // (one pushed onto power has it from the next tick on)
        if (in.f[i].power_until != NO_BUFF || power != 0) e |= E_POWER;
        if (late != 0) e |= E_LATE;
        if (dash) e |= E_DASH;
        if (bad) e |= E_BAD;
        if (z == 0) o.x = e; else o.y = e;
    }
    ends[q.ends + at] = o;
}

// A stand goes into the table when both of its lists are there.
kernel void stands_put(device const GStandGame* made [[buffer(10)]],
                       device GStandNew* stands [[buffer(11)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const ulong* keys [[buffer(17)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       device const uint* game_miss [[buffer(22)]],
                       device const GSide* sides [[buffer(23)]],
                       device GHeads& heads [[buffer(24)]],
                       device Trip& n [[buffer(26)]],
                       device const GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= min(atomic_load_explicit(&n.n_stands, memory_order_relaxed), CAP_STANDS)) return;
    device const GStandGame& q = made[gid];
    if (q.nb[0] == 0) return;
    uint4 l[2];
    for (uint z = 0; z < 2; z++) {
        if (!side_find(sides, n.side_mask, side_of(nodes, lines, cell_line, misses[game_miss[q.game]], z), l[z])) return;
    }
    // (a list of none: more shots than there is room for)
    ulong key = keys[q.game], b = (ulong)l[0].x | (ulong)l[0].z << 24 | (ulong)l[1].w << 48, c = (ulong)l[1].x | (ulong)l[1].z << 24;
    uint nn = q.nb[0] | q.nb[1] << 8 | l[0].w << 16;
    ulong a = (ulong)(q.ends + 1) | (ulong)nn << 32;
    uint slot = stand_slot(key);
    atomic_fetch_add_explicit(&heads.stands, 1, memory_order_relaxed);
    for (int k = 0; k < 64; k++, slot++) {
        device GStandNew& s = stands[slot & STAND_MASK];
        // (a weak one may fail for nothing)
        uint was = 0;
        bool mine = false;
        while (!mine && was == 0) mine = atomic_compare_exchange_weak_explicit(&s.ends, &was, q.ends + 1, memory_order_relaxed, memory_order_relaxed);
        if (!mine) continue;
        s.w = key ^ a ^ rotl(b, 29) ^ rotl(c, 13);
        s.n = nn;
        s.b = b;
        s.c = c;
        return;
    }
}

// ---------------------------------------------------------------- a game on its stand

constant int AIR = 7, AIRS = 2 * AIR + 1;  // tiles around where a fighter stands that it can be on, but for a dash
// What lies over a stand in one game. (Side 0 is who asks.)
struct Over {
    device const uint2* ends;
    uint nb[2];
    int hp[2], zone[2];         // hp before the tick, and what being outside costs
    int2 from[2];               // from the middle of the map
    int radius, pack, most;
    int hurt[2], more[2];       // a shot, and all that can come in the solve: with no power, with it
    int win;
    bool air[2];
};

// The hp of side `z` after the tick, but for this tick's shots. `odd`: something the CPU has to play.
inline int lies(thread const Over& o, threadgroup const uchar2* map, uint e, uint other, int z, thread bool& odd) {
    int h = o.hp[z], lost = (int)(e & 255), packs = (int)(e >> 8) & 3;
    if (packs != 0) h = imin_(o.most, h + packs * o.pack);
    odd = odd || (e & E_BAD) != 0;
    if ((e & E_LATE) != 0) {
        int before = (int)(e >> 22) & 63;
        h = h > before ? imin_(o.most, h - before + o.pack) : 0;
        lost -= before;
    }
    h -= lost;
    int2 to = went_to(e);
    if (o.air[z] && (e & E_DASH) == 0) {
        uchar2 v = map[(z * AIRS + clamp(to.y, -AIR, AIR) + AIR) * AIRS + clamp(to.x, -AIR, AIR) + AIR];
        h -= (other & E_POWER) != 0 ? v.y : v.x;
    }
    int2 at = abs(o.from[z] + to);
    if (max(at.x, at.y) > o.radius) h -= o.zone[z];
    return imax_(h, 0);
}

// Gets a game ready: 0, or why it cannot be played here. (All lanes; the map is written.)
inline uint lay_over(thread Over& o, threadgroup uchar2* map, constant GRules& R, device const uchar* walls, device const uchar* los, device const GState& s, device const GWay* ways, uint x, uint lane) {
    o.pack = R.health_amount;
    o.most = R.max_hp;
    o.radius = s.zone_radius;
    o.win = R.kill;
    for (int p = 0; p < 2; p++) {
        o.hurt[p] = R.gun >= 0 ? shot_damage(R, R.gun, p == 1) : 0;
        o.more[p] = R.hits * o.hurt[p];
    }
    uint why = s.res_set != 0 ? F_INPUT : 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        o.hp[z] = f.hp;
        o.from[z] = int2(f.px - R.cx, f.py - R.cy);
        o.zone[z] = R.z_dbase + R.z_dstep * idiv_e(f.ticks_outside, R.z_dstep_ticks);
        o.air[z] = false;
        if (f.alive == 0 || f.hp <= 0 || f.invulnerable != 0) why |= F_INPUT;
    }
    int nw = imin_(imax_(s.n_proj, 0), GP), na = imin_(imax_(s.n_areas, 0), GA);
    for (int j = 0; j < nw; j++) {
        if (ways[j].n < 0) why |= F_RAY;
        if (ways[j].n > 0) o.air[ways[j].owner == (int)x ? 1 : 0] = true;
    }
    for (int j = 0; j < na; j++) {
        if (s.a[j].explodes == s.tick) o.air[s.a[j].owner == (int)x ? 1 : 0] = true;
    }
    if (why != 0 || !(o.air[0] || o.air[1])) return why;
    for (int i = (int)lane; i < 2 * AIRS * AIRS; i += 32) map[i] = uchar2(0);
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (int j = 0; j < nw; j++) {
        device const GWay& w = ways[j];
        int z = w.owner == (int)x ? 1 : 0, d = hit_damage(w.damage, R.armor), p = R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d;
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        if ((int)lane < w.n && lane < 14) {
            int px = w.on[2 * lane], py = w.on[2 * lane + 1], dx = px - f.px + AIR, dy = py - f.py + AIR;
            // (a shot that comes by the same tile twice is stopped by who stands there the first time)
            bool again = false;
            for (uint k = 0; k < lane; k++) again = again || (w.on[2 * k] == px && w.on[2 * k + 1] == py);
            if (!again && dx >= 0 && dy >= 0 && dx < AIRS && dy < AIRS) {
                threadgroup uchar2& v = map[(z * AIRS + dy) * AIRS + dx];
                v = uchar2(min(int2(v) + int2(d, p), 255));
            }
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    for (int j = 0; j < na; j++) {
        if (s.a[j].explodes != s.tick) continue;
        GArea b = s.a[j];
        int z = b.owner == (int)x ? 1 : 0, d = hit_damage(b.damage, R.armor), p = R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d;
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        if (b.radius > LOSR) return F_SIGHT;
        for (int i = (int)lane; i < AIRS * AIRS; i += 32) {
            int px = f.px + i % AIRS - AIR, py = f.py + i / AIRS - AIR;
            if (cheb(b.px, b.py, px, py) > b.radius || px < 0 || py < 0 || px >= R.w || py >= R.h || walls[R.walls_off + py * R.w + px] != 0) continue;
            if ((b.px != px || b.py != py) && los[R.los_off + (b.py * R.w + b.px) * LOSS * LOSS + (py - b.py + LOSR) * LOSS + (px - b.px + LOSR)] == 0) continue;
            threadgroup uchar2& v = map[z * AIRS * AIRS + i];
            v = uchar2(min(int2(v) + int2(d, p), 255));
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    return 0;
}

constant int BN = 2 * SB;  // bodies a side
constant uint NONE32 = 0xFFFFFFFF;
// What every pair of bodies comes to in a game: the hp of both after the tick without this tick's shots
// (8 bits each: ours, theirs), who shoots with power (16 they, 17 we), and whether some shot of the
// other's body hits ours (18) and the other way round (19).
inline void lay_all(thread const Over& o, threadgroup const uchar2* map, threadgroup uint* val, device const GBody* ours, device const GBody* theirs, uint lane, thread bool& odd) {
    for (uint c = lane; c < o.nb[0] * o.nb[1]; c += 32) {
        uint a = c / o.nb[1], b = c % o.nb[1];
        uint2 e = o.ends[c];
        uint v = (uint)lies(o, map, e.x, e.y, 0, odd) | (uint)lies(o, map, e.y, e.x, 1, odd) << 8;
        if ((e.y & E_POWER) != 0) v |= 1u << 16;
        if ((e.x & E_POWER) != 0) v |= 1u << 17;
        if (a < 32 && ((theirs[b].any >> a) & 1) != 0) v |= 1u << 18;
        if (b < 32 && ((ours[a].any >> b) & 1) != 0) v |= 1u << 19;
        val[c] = v;
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
}
// the hp of side `z` in a pair of bodies, and what a shot of the other takes there
inline int hp_in(uint p, uint z) { return (int)((p >> (8 * z)) & 255); }
inline int hurt_in(thread const Over& o, uint p, uint z) { return o.hurt[(p >> (16 + z)) & 1]; }

// What a side can be sure of, with which turn, and which of its bodies have a turn as good.
struct Sure {
    int best;
    uint at;
    uint2 with;
};
constant int FAR_OFF = 1 << 20;
inline Sure sure_of(thread const Over& o, threadgroup const uint* val, uint z, device const GTurn* turns, uint nt, uint lane) {
    uint n = o.nb[1 - z];
    Sure s{-FAR_OFF, 0, uint2(0)};
    for (uint t = lane; t - lane < nt; t += 32) {
        int v = -FAR_OFF;
        uint body = 0;
        if (t < nt) {
            GTurn u = turns[t];
            uint mask = u.shot < 0 ? 0 : mask_of(u);
            body = u.body;
            uint at = z == 0 ? body * n : body, by = z == 0 ? 1 : o.nb[1];
            v = FAR_OFF;
            // (every lane the same number of times)
            for (uint i = 0; i < n; i++, at += by) {
                uint p = val[at];
                uint hit = i < 32 ? (mask >> i) & 1 : 0;
                int me = hp_in(p, z) - (((p >> (18 + z)) & 1) != 0 ? hurt_in(o, p, z) : 0);
                int you = hp_in(p, 1 - z) - (hit != 0 ? hurt_in(o, p, 1 - z) : 0);
                v = imin_(v, worth_of(me, o.win) - worth_of(you, o.win));
            }
        }
        int most = simd_max(v);
        if (most < s.best) continue;
        bool mine = v == most;
        if (most > s.best) s = Sure{most, simd_min(mine ? t : NONE32), uint2(0)};
        s.with |= simd_or(!mine ? uint2(0) : body < 32 ? uint2(1u << body, 0) : uint2(0, 1u << (body - 32)));
    }
    return s;
}

// The tiles side `z` is on with the one of its best bodies that needs the fewest: where it is so bad for the
// other that hits more do not make up for it, the tile does not matter.
inline uint rests_on(thread const Over& o, threadgroup const uint* val, uint z, Sure s, uint lane) {
    uint n = o.nb[1 - z], best = TILES_ALL;
    for (int go = 0; go < 8 && any(s.with != 0); go++) {
        uint a = s.with.x != 0 ? ctz(s.with.x) : 32 + ctz(s.with.y);
        if (a < 32) s.with.x &= s.with.x - 1; else s.with.y &= s.with.y - 1;
        uint on = 0;
        for (uint i = lane; i < n; i += 32) {
            uint at = z == 0 ? a * n + i : i * o.nb[1] + a, p = val[at];
            uint2 e = o.ends[at];
            uint me = z == 0 ? e.x : e.y, you = z == 0 ? e.y : e.x;
            if ((me & E_DASH) != 0) continue;
            int more = o.more[(you & E_POWER) != 0 ? 1 : 0];
            if (worth_of(hp_in(p, 1 - z), o.win) - worth_of(hp_in(p, z) - more, o.win) <= -s.best) continue;
            int2 to = went_to(me);
            on |= tiles_put(to.x, to.y);
        }
        on = simd_or(on);
        if (popcount(on) < popcount(best)) best = on;
        if (best == 0) break;
    }
    return best;
}

// A game that is not sure, for the kernels after this one.
struct GMixed {
    uint game, at[2];
    short lo, hi;
};

kernel void ones_play(constant GRules* worlds [[buffer(0)]],
                      device const uchar* walls [[buffer(1)]],
                      device const uchar* los [[buffer(3)]],
                      device const GState* states [[buffer(4)]],
                      device const GWay* ways [[buffer(6)]],
                      device const GBody* bodies [[buffer(8)]],
                      device const GTurn* turns [[buffer(9)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GStand* stands [[buffer(11)]],
                      device GMixed* mixed [[buffer(12)]],
                      device const GNode* nodes [[buffer(16)]],
                      device const ulong* keys [[buffer(17)]],
                      device const GLine* lines [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device const uint* lim [[buffer(15)]],
                      device const uint* game_miss [[buffer(22)]],
                      device ulong4* last_table [[buffer(25)]],
                      device Trip& n [[buffer(26)]],
                      device GMiss* misses [[buffer(27)]],
                      device atomic_uint* dbg [[buffer(2)]],
                      uint width [[threads_per_simdgroup]], uint sgs [[simdgroups_per_threadgroup]], uint tpt [[threads_per_threadgroup]],
                      uint gid [[threadgroup_position_in_grid]],
                      uint lane [[thread_index_in_threadgroup]]) {
    threadgroup uchar2 map[2 * AIRS * AIRS];
    threadgroup uint val[BN * BN];
    uint m = game_miss[gid];
    device GMiss& r = misses[m];
    GStand p;
    if (!stand_find(stands, STAND_MASK, keys[gid], p)) {
        // (more new ones than are made in a round, or no room: asked again)
        if (lane == 0) {
            r.what = M_BACK;
            r.val = (short)(F_NO_ROOM >> 7);
        }
        return;
    }
    uint world_x = nodes[lines[cell_line[r.cell]].node].world_x, x = (world_x >> 8) & 1;
    constant GRules& R = worlds[world_x & 127];
    Over o;
    o.ends = ends + ((uint)p.a - 1);
    o.nb[0] = (uint)(p.a >> 32) & 255;
    o.nb[1] = (uint)(p.a >> 40) & 255;
    uint nt[2] = {(uint)(p.a >> 48), (uint)(p.b >> 48)};
    uint why = nt[0] == 0 || nt[1] == 0 ? F_MANY : 0;
    if (why == 0) why = lay_over(o, map, R, walls, los, states[m], ways + (ulong)m * GP, x, lane);
    if (R.max_hp > 255) why |= F_INPUT;
    Sure s[2];
    if (why == 0) {
        bool odd = false;
        lay_all(o, map, val, bodies + (p.b & 0xFFFFFF), bodies + (p.c & 0xFFFFFF), lane, odd);
        for (uint c = 0; c < o.nb[0] * o.nb[1]; c++) {
            bool od = false; uint a = c / o.nb[1], b = c % o.nb[1]; uint2 e = o.ends[c];
            uint v = (uint)lies(o, map, e.x, e.y, 0, od) | (uint)lies(o, map, e.y, e.x, 1, od) << 8;
            if (v != (val[c] & 0xFFFF)) {
                uint at = atomic_fetch_add_explicit(&dbg[0], 1, memory_order_relaxed);
                if (at < 200) { device atomic_uint* q = dbg + 16 + 12 * at;
                    uint w[12] = {gid, lane, c, v, val[c], e.x, e.y, o.nb[0] | o.nb[1] << 8 | (uint)o.air[0] << 16 | (uint)o.air[1] << 17, width, sgs, tpt, m};
                    for (int i = 0; i < 12; i++) atomic_store_explicit(&q[i], w[i], memory_order_relaxed); }
            }
        }
        s[0] = sure_of(o, val, 0, turns + ((p.b >> 24) & 0xFFFFFF), nt[0], lane);
        s[1] = sure_of(o, val, 1, turns + ((p.c >> 24) & 0xFFFFFF), nt[1], lane);
        if (simd_any(odd)) why = F_INPUT;
    }
    uint2 on = uint2(r.o[0] == 0 ? TILES_ALL : TILES_ASK);
    if (why == 0 && r.o[0] == 0 && s[0].best == -s[1].best) {
        int pic = (int)(r.o[1] >> 60) & 7;
        for (uint z = 0; z < 2; z++) on[z] = tiles_turned(rests_on(o, val, z, s[z], lane), pic, false);
    }
    if (lane != 0) return;
    if (why != 0) {
        r.what = M_BACK;
        r.val = (short)((why & 0x1FFF) | why >> 7);
        return;
    }
    int lo = s[0].best, hi = -s[1].best;
    if (lo != hi) {
        r.what = M_MIXED;
        mixed[atomic_fetch_add_explicit(&n.n_mixed, 1, memory_order_relaxed)] = GMixed{gid, {s[0].at, s[1].at}, (short)lo, (short)hi};
        return;
    }
    int v = lo - r.here;
    r.what = M_SURE;
    r.val = (short)v;
    if (r.o[0] == 0) {
        r.o[1] = (r.o[1] & 0xF000000000000000UL) | (ulong)on.x | (ulong)on.y << 25;
    }
    last_put(last_table, lim[0], r.k[0], r.k[1], bits_of(v), v, -v, on);
    if (r.o[0] != 0) last_put(last_table, lim[0], r.o[0], r.o[1], bits_of(-v), -v, v, on);
}
