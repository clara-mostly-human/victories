#ifdef LEFT
// (which body the plan behind a floor and a ceiling rests on: `rows_rest`)
#define PLANS
// ---------------------------------------------------------------- a whole wave of last ticks at once
//
// In: a list of states (`which`, each once), who asks and in which world (`world_x`, as in `GNode`), their shots'
// tiles (`ways_make`) and the stands (`stands_put`). Out: for each two numbers that its worth lies between, as the
// lead of who asks after the tick, a kill counted as `GRules::kill` says; and why not, where the CPU has to.
//
// `rows_look`: which game it is, once everything that cannot matter is left out, and its place in the table of the known;
// `rows_sure`, `rows_mix`: those that are new; `rows_tell`: everybody's worth. Before them `plain_make`, for new stands.
constant float ULP24 = 5.9604645e-8f;
constant int RSHOTS = 6;            // in the air over one game: with more it goes to the CPU
constant int NEAR = 4, NEARS = 9;   // how far from where one stands it can end but for a dash (which nothing hits)
struct GOver {                      // a shot in the air, or frost that goes off
    uchar d, p;                     // what it takes, and with power
    ushort side;                    // whom it can hit
    uint on[3];                     // the tiles it is on, of 9 by 9 around where that one stands
};
struct GReady {
    uint ends;                      // its pairs of bodies
    uint turns[2];
    ushort nt[2];
    uchar nb1, nover, over0, nb0;  // bodies: theirs, ours; shots over it, the first `over0` of them over us
    short win, radius;
    uchar hp[2], hurt[2];
    ushort zone[2];
    char from[4];
    uchar pack, most, can[2];        // (`rows_can`)
    uint plain;                     // where what its bodies come to is
    GOver over[RSHOTS];
};
static_assert(sizeof(GReady) == 44 + 16 * RSHOTS, "GReady");
struct GOpen {                      // a game that needs a mix
    uint game;                      // its place among the known
    int lo, hi, shift;              // what its worth is between; what goes off it for its place
    GReady g;
};
struct Rows {
    uint n;                         // how many are asked for
    uint cap_new, cap_open, cap_wide, known_mask;
    atomic_uint n_new, n_open, n_wide, n_left;
    uint g_all[3], g_new[3], g_open[3], g_wide[3];
    // stands that are not there yet: how many are asked for and there is room for, done with, in the round before and in
    // this one, and the last slot of the table that keeps them apart
    atomic_uint n_want;
    uint cap_want, done, from, want_mask;
    uint g_clear[3], g_plain[3];
    // who waits for a game that is new, for one that needs its mix; mixes small enough for a lane each
    atomic_uint n_late, n_later, n_tiny;
    uint g_late[3], g_later[3], g_tiny[3];
};

// A stand is kept as if everything was ready for both (`rows_dress`): what is not only takes turns away. So all that
// is left of a key is where the two are, who has power and which pads are near: some 6,000 ways in a wave of 217,000
// last ticks, not 120,000. What is ready goes with the game, a number a side: 1 a step, 2 a dash, 4 the gun, 8 the repulsor.
constant uint CAN_STEP = 1, CAN_DASH = 2, CAN_SHOOT = 4, CAN_BURST = 8;
inline ulong rows_key(constant GRules& R, device const GState& s, uint world_x) {
    uint x = (world_x >> 8) & 1;
    ulong k = 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        k = k << 24 | (ulong)(uchar)f.px << 16 | (ulong)(uchar)f.py << 8 | 255;
    }
    k |= (ulong)(world_x & 127) << 48;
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
inline uint rows_can(constant GRules& R, device const GFighter& f, thread uint& why) {
    if (f.state != IDLE) return 0;
    uint can = (f.cd_move <= 0 ? CAN_STEP : 0) | (f.cd_dash <= 0 ? CAN_DASH : 0);
    if (R.gun >= 0 && f.cd_attack[R.gun] <= 0) can |= CAN_SHOOT;
    bool first = true;
    for (int k = 0; k < R.n_attacks; k++) {
        if (R.atk_kind[k] != 2) continue;
        if (f.cd_attack[k] <= 0) {
            // (the list has the first repulsor there is)
            if (!first) why |= F_INPUT;
            can |= CAN_BURST;
            break;
        }
        first = false;
    }
    return can;
}

constant uint E_OTHER = 1u << 29;   // (in `one`: the other has power)
constant uint PHEAD = 99;
constant int BODS = 40;             // bodies a side, at the most
struct Plain {
    device const uint* w;
    uint nb0, nb1;
    inline ulong two(uint at) const thread { return (ulong)w[at] | (ulong)w[at + 1] << 32; }
    inline ulong odd_ours() const thread { return two(0); }
    inline ulong odd_theirs() const thread { return two(2); }
    inline ulong name() const thread { return two(4); }
    inline uint has(uint z) const thread { return (w[18] >> (4 * z)) & 15; }
    // the bodies there are with what is ready
    inline ulong bodies(uint z, uint can) const thread {
        ulong m = ~0ul;
        if ((can & CAN_STEP) == 0) m &= ~two(6 + 6 * z);
        if ((can & CAN_DASH) == 0) m &= ~two(8 + 6 * z);
        if ((can & CAN_BURST) == 0) m &= ~two(10 + 6 * z);
        return m;
    }
    // where a side gets with what both have ready
    inline uint place(uint z, uint own, uint other) const thread { return 19 + 5 * (8 * z + (own & 3) + ((other & CAN_BURST) != 0 ? 4 : 0)); }
    inline uint reach(uint at, uint i) const thread { return w[at + i]; }
    inline char4 box(uint at) const thread { return as_type<char4>(w[at + 3]); }
    inline uint lost(uint at) const thread { return w[at + 4] & 255; }
    inline bool packs(uint at) const thread { return (w[at + 4] & 256) != 0; }
    inline uint one(uint z, uint a) const thread { return w[PHEAD + (z == 0 ? a : nb0 + a)]; }
    inline ulong odd(uint a) const thread { return two(PHEAD + nb0 + nb1 + 2 * a); }
};

// Lays what differs from game to game over the stand. 0, or why it cannot be played here.
inline uint rows_lay(thread GReady& o, constant GRules& R, device const uchar* walls, device const uchar* los, device const GState& s, device const GWay* ways, uint x, GStand p, Plain P) {
    uint why = s.res_set != 0 || R.max_hp > 255 ? F_INPUT : 0;
    o.ends = (uint)p.a - 1;
    o.nb0 = (uchar)(p.a >> 32);
    o.nb1 = (uchar)(p.a >> 40);
    o.nt[0] = (ushort)(p.a >> 48);
    o.nt[1] = (ushort)(p.b >> 48);
    if (o.nt[0] == 0 || o.nt[1] == 0) why |= F_MANY;
    o.turns[0] = (uint)(p.b >> 24) & 0xFFFFFF;
    o.turns[1] = (uint)(p.c >> 24) & 0xFFFFFF;
    o.radius = (short)s.zone_radius;
    o.win = (short)R.kill;
    o.pack = (uchar)R.health_amount;
    o.most = (uchar)R.max_hp;
    for (int k = 0; k < 2; k++) o.hurt[k] = R.gun >= 0 ? (uchar)shot_damage(R, R.gun, k == 1) : 0;
    for (uint z = 0; z < 2; z++) o.can[z] = (uchar)(rows_can(R, s.f[z == 0 ? x : 1 - x], why) & P.has(z));
    int nw = imin_(imax_(s.n_proj, 0), GP), na = imin_(imax_(s.n_areas, 0), GA), n = 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        const uint place = P.place(z, o.can[z], o.can[1 - z]);
        o.hp[z] = (uchar)f.hp;
        o.from[2 * z] = (char)(f.px - R.cx);
        o.from[2 * z + 1] = (char)(f.py - R.cy);
        o.zone[z] = (ushort)(R.z_dbase + R.z_dstep * idiv_e(f.ticks_outside, R.z_dstep_ticks));
        if (f.alive == 0 || f.hp <= 0 || f.invulnerable != 0) why |= F_INPUT;
        for (int j = 0; j < nw; j++) {
            device const GWay& w = ways[j];
            if (w.n < 0) why |= F_RAY;
            if (w.n <= 0 || (w.owner == (int)x ? 1u : 0u) != z) continue;
            GOver v{};
            for (int i = 0; i < min((int)w.n, 7); i++) {
                int dx = w.on[2 * i] - f.px + NEAR, dy = w.on[2 * i + 1] - f.py + NEAR;
                if (dx < 0 || dy < 0 || dx >= NEARS || dy >= NEARS) continue;
                uint at = (uint)(dy * NEARS + dx);
                v.on[at >> 5] |= 1u << (at & 31);
            }
            // (where nobody of that side can end it does not matter)
            uint any = 0;
            for (uint i = 0; i < 3; i++) any |= v.on[i] &= P.reach(place, i);
            if (any == 0) continue;
            if (n == RSHOTS) { why |= F_MANY; break; }
            int d = hit_damage(w.damage, R.armor);
            v.d = (uchar)min(d, 255);
            v.p = (uchar)min(R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d, 255);
            v.side = (ushort)z;
            o.over[n++] = v;
        }
        for (int j = 0; j < na; j++) {
            if (s.a[j].explodes != s.tick) continue;
            GArea b = s.a[j];
            if ((b.owner == (int)x ? 1u : 0u) != z) continue;
            if (b.radius > LOSR) { why |= F_SIGHT; break; }
            GOver v{};
            int d = hit_damage(b.damage, R.armor);
            v.d = (uchar)min(d, 255);
            v.p = (uchar)min(R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d, 255);
            v.side = (ushort)z;
            for (int py = max(max(b.py - b.radius, f.py - NEAR), 0); py <= min(min(b.py + b.radius, f.py + NEAR), R.h - 1); py++) {
                for (int px = max(max(b.px - b.radius, f.px - NEAR), 0); px <= min(min(b.px + b.radius, f.px + NEAR), R.w - 1); px++) {
                    if (walls[R.walls_off + py * R.w + px] != 0) continue;
                    if ((b.px != px || b.py != py) && los[R.los_off + (b.py * R.w + b.px) * LOSS * LOSS + (py - b.py + LOSR) * LOSS + (px - b.px + LOSR)] == 0) continue;
                    uint at = (uint)((py - f.py + NEAR) * NEARS + px - f.px + NEAR);
                    v.on[at >> 5] |= 1u << (at & 31);
                }
            }
            uint any = 0;
            for (uint i = 0; i < 3; i++) any |= v.on[i] &= P.reach(place, i);
            if (any == 0) continue;
            if (n == RSHOTS) { why |= F_MANY; break; }
            o.over[n++] = v;
        }
        if (z == 0) o.over0 = (uchar)n;
    }
    o.nover = (uchar)n;
    return why;
}

// The hp of side `z` after the tick, but for this tick's shots.
template <typename G> inline int left_of(G g, uint e, uint other, int z, thread bool& odd) {
    int h = g->hp[z], lost = (int)(e & 255), packs = (int)(e >> 8) & 3;
    if (packs != 0) h = min((int)g->most, h + packs * g->pack);
    odd = odd || (e & E_BAD) != 0;
    if ((e & E_LATE) != 0) {
        int before = (int)(e >> 22) & 63;
        h = h > before ? min((int)g->most, h - before + g->pack) : 0;
        lost -= before;
    }
    h -= lost;
    int2 to = went_to(e);
    if ((e & E_DASH) == 0) {
        uint at = (uint)((clamp(to.y, -NEAR, NEAR) + NEAR) * NEARS + clamp(to.x, -NEAR, NEAR) + NEAR);
        for (int j = z == 0 ? 0 : g->over0, end = z == 0 ? g->over0 : g->nover; j < end; j++) {
            if (((g->over[j].on[at >> 5] >> (at & 31)) & 1) != 0) h -= (other & E_POWER) != 0 ? g->over[j].p : g->over[j].d;
        }
    }
    int2 at = abs(int2(g->from[2 * z], g->from[2 * z + 1]) + to);
    if (max(at.x, at.y) > g->radius) h -= g->zone[z];
    return max(h, 0);
}
// What turn `t` of ours comes to against `u` of theirs.
template <typename G> inline int cell_of(G g, uint2 e, GTurn t, GTurn u, thread bool& odd) {
    int h0 = left_of(g, e.x, e.y, 0, odd), h1 = left_of(g, e.y, e.x, 1, odd);
    if (u.shot >= 0 && t.body < 32 && ((mask_of(u) >> t.body) & 1) != 0) h0 -= g->hurt[(e.y & E_POWER) != 0 ? 1 : 0];
    if (t.shot >= 0 && u.body < 32 && ((mask_of(t) >> u.body) & 1) != 0) h1 -= g->hurt[(e.x & E_POWER) != 0 ? 1 : 0];
    return worth_of(h0, g->win) - worth_of(h1, g->win);
}

// ---- what each body of a stand comes to on its own
//
// In 95 of 100 pairs neither does anything to the other: where one ends and what it loses is the same against all
// the other's bodies. So a stand keeps for each body what it mostly comes to (`one`), and which pairs are otherwise
// (`odd`). A game lays its hp, shots and zone over 25 bodies instead of 130 pairs, a cell is a difference of two, and
// what a turn is sure of comes from sets: which of the other's bodies can hit it (`by`), whom its shot hits, and
// which bodies are left with how much.
// In `plain`, from `plain_at[slot of the stand]` (0: not there), 32-bit words: 0 odd bodies of ours (2), 2 of theirs
// (2); 4 a name that two stands share when all they come to is the same, wherever they are (2); 6 which of our bodies
// need a step, a dash, the repulsor (2 each), 12 theirs; 18 what a side can use at all (4 bits each); 19 for each side,
// by whether it has a step (1), a dash (2) and the other the repulsor (4): the tiles it can be hit on (3), how far it
// gets left, right, up, down (1), the most it loses, and whether it gets to a pack (256) (1). Then `one` of each of
// ours, of theirs; `odd` of each of ours (2 each).
inline uint plain_words(uint nb0, uint nb1) { return PHEAD + nb0 + nb1 + 2 * nb0; }
inline uint plain_of(uint2 e, uint z) { return z == 0 ? e.x | ((e.y & E_POWER) != 0 ? E_OTHER : 0) : e.y | ((e.x & E_POWER) != 0 ? E_OTHER : 0); }
inline ulong blend(ulong a, ulong b) {
    // (each stirred on its own first: parts of the one must not make up for parts of the other)
    a = rotl(a * 0x9E3779B97F4A7C15UL, 31) ^ (b + 1) * 0xC2B2AE3D27D4EB4FUL;
    a = (a ^ (a >> 32)) * 0xD6E8FEB86659FD93UL;
    return a ^ (a >> 32);
}
struct Gets { uint reach[3]; int4 box; uint lost; };
inline void gets_too(thread Gets& a, thread const Gets& b) {
    for (int i = 0; i < 3; i++) a.reach[i] |= b.reach[i];
    a.box = int4(min(a.box.x, b.box.x), max(a.box.y, b.box.y), min(a.box.z, b.box.z), max(a.box.w, b.box.w));
    a.lost = max(a.lost & 255, b.lost & 255) | ((a.lost | b.lost) & 256);
}
// (32 lanes a stand: one alone takes a thousandth of a second)
struct PlainRoom { uint most[2][BODS]; };
inline uint plain_put(GStand s, ulong key, device const GBody* bodies, device const GTurn* turns, device const uint2* ends, device uint* plain, device atomic_uint* n, threadgroup PlainRoom& T, uint lane) {
    device const uint2* e = ends + ((uint)s.a - 1);
    const uint nb[2] = {(uint)(s.a >> 32) & 255, (uint)(s.a >> 40) & 255}, nt[2] = {(uint)(s.a >> 48), (uint)(s.b >> 48)};
    if (nt[0] == 0 || nt[1] == 0 || max(nb[0], nb[1]) > (uint)BODS) return 0;
    device const GBody* body[2] = {bodies + ((uint)s.b & 0xFFFFFF), bodies + ((uint)s.c & 0xFFFFFF)};
    device const GTurn* list[2] = {turns + ((uint)(s.b >> 24) & 0xFFFFFF), turns + ((uint)(s.c >> 24) & 0xFFFFFF)};
    // what each body needs
    ulong needs[2][3] = {{0, 0, 0}, {0, 0, 0}};
    uint has = 0;
    ulong name = 0;
    for (uint z = 0; z < 2; z++) {
        for (uint a = 0; a < nb[z]; a++) {
            uint code = body[z][a].code;
            if ((code & 15) >= 2) needs[z][0] |= 1ul << a;
            if ((code >> 4 & 15) >= 2) needs[z][1] |= 1ul << a;
            if (code > 255) needs[z][2] |= 1ul << a;
            if ((a & 31) == lane) name ^= blend(code, 1000 * z + a);
        }
        for (uint i = 0; i < 3; i++) if (needs[z][i] != 0) has |= (i == 2 ? CAN_BURST : 1u << i) << (4 * z);
        if (nt[z] > nb[z]) has |= CAN_SHOOT << (4 * z);
        for (uint i = nb[z] + lane; i < nt[z]; i += 32) name ^= blend((ulong)list[z][i].body << 32 | mask_of(list[z][i]), 1000 * z + 100 + i);
    }
    // where they get to: standing, with a step, with a dash; the other without the repulsor, with it
    Gets gets[2][3][2];
    for (uint i = 0; i < 12; i++) gets[i / 6][i / 2 % 3][i & 1] = Gets{{0, 0, 0}, int4(0), 0};
    bool far = false;
    for (uint c = lane; c < nb[0] * nb[1]; c += 32) {
        const uint2 v = e[c];
        const uint at[2] = {c / nb[1], c % nb[1]};
        name ^= blend((ulong)v.x | (ulong)v.y << 32, 10000 + c);
        for (uint z = 0; z < 2; z++) {
            const uint u = z == 0 ? v.x : v.y, own = at[z], other = at[1 - z];
            const int2 to = went_to(u);
            Gets g{{0, 0, 0}, int4(to.x, to.x, to.y, to.y), (u & 255) | ((u & (3u << 8 | E_LATE)) != 0 ? 256 : 0)};
            if ((u & E_DASH) == 0) {
                if (max(abs(to.x), abs(to.y)) > NEAR) { far = true; continue; }
                const uint i = (uint)((to.y + NEAR) * NEARS + to.x + NEAR);
                g.reach[i >> 5] = 1u << (i & 31);
            }
            const uint how = ((needs[z][0] >> own) & 1) != 0 ? 1 : ((needs[z][1] >> own) & 1) != 0 ? 2 : 0;
            gets_too(gets[z][how][(needs[1 - z][2] >> other) & 1], g);
        }
    }
    if (simd_any(far)) return 0;
    for (uint i = 0; i < 12; i++) {
        thread Gets& g = gets[i / 6][i / 2 % 3][i & 1];
        for (int k = 0; k < 3; k++) g.reach[k] = simd_or(g.reach[k]);
        const int4 lo = simd_min(g.box), hi = simd_max(g.box);
        g.box = int4(lo.x, hi.y, lo.z, hi.w);
        g.lost = simd_max(g.lost & 255) | (simd_or(g.lost) & 256);
    }
    name = blend((ulong)simd_xor((uint)name) | (ulong)simd_xor((uint)(name >> 32)) << 32, (ulong)nb[0] | (ulong)nb[1] << 8 | (ulong)nt[0] << 16 | (ulong)nt[1] << 32 | (key >> 48 & 127) << 48);
    const uint words = plain_words(nb[0], nb[1]);
    uint at = 0;
    if (lane == 0) at = atomic_fetch_add_explicit(&n[0], words, memory_order_relaxed) + 1;
    at = simd_broadcast_first(at);
    if (at + words > atomic_load_explicit(&n[1], memory_order_relaxed)) return 0;
    device uint* o = plain + at;
    for (uint z = 0; z < 2; z++) {
        for (uint a = lane; a < nb[z]; a += 32) {
            // (the one of more than half, if any is)
            uint best = 0; int lead = 0;
            for (uint b = 0; b < nb[1 - z]; b++) {
                uint v = plain_of(e[z == 0 ? a * nb[1] + b : b * nb[1] + a], z);
                if (lead == 0) best = v;
                lead += v == best ? 1 : -1;
            }
            T.most[z][a] = best;
            o[PHEAD + (z == 0 ? a : nb[0] + a)] = best;
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    ulong ours = 0, theirs = 0;
    for (uint a = lane; a < nb[0]; a += 32) {
        ulong m = 0;
        for (uint b = 0; b < nb[1]; b++) {
            uint2 v = e[a * nb[1] + b];
            if (plain_of(v, 0) != T.most[0][a] || plain_of(v, 1) != T.most[1][b]) m |= 1ul << b;
        }
        uint to = PHEAD + nb[0] + nb[1] + 2 * a;
        o[to] = (uint)m;
        o[to + 1] = (uint)(m >> 32);
        if (m != 0) ours |= 1ul << a;
        theirs |= m;
    }
    const uint2 of0 = uint2(simd_or((uint)ours), simd_or((uint)(ours >> 32))), of1 = uint2(simd_or((uint)theirs), simd_or((uint)(theirs >> 32)));
    if (lane < 16) {
        const uint z = lane >> 3, v = lane & 7;
        Gets g = gets[z][0][0];
        for (uint how = 0; how < 3; how++) {
            if (how != 0 && (v & how) == 0) continue;
            gets_too(g, gets[z][how][0]);
            if ((v & 4) != 0) gets_too(g, gets[z][how][1]);
        }
        device uint* w = o + 19 + 5 * lane;
        for (uint i = 0; i < 3; i++) w[i] = g.reach[i];
        w[3] = as_type<uint>(char4(g.box));
        w[4] = g.lost;
    }
    if (lane == 0) {
        for (uint i = 0; i < 6; i++) {
            o[6 + 2 * i] = (uint)needs[i / 3][i % 3];
            o[7 + 2 * i] = (uint)(needs[i / 3][i % 3] >> 32);
        }
        o[0] = of0.x, o[1] = of0.y, o[2] = of1.x, o[3] = of1.y;
        o[4] = (uint)name, o[5] = (uint)(name >> 32);
        o[18] = has;
    }
    return at;
}
inline bool stand_slot_find(device const GStand* stands, uint mask, ulong key, thread GStand& o, thread uint& slot) {
    uint at = stand_slot(key);
    for (int k = 0; k < 64; k++, at++) {
        GStand s = stands[at & mask];
        if ((s.a | s.w) == 0) return false;
        if ((s.w ^ s.a ^ rotl(s.b, 29) ^ rotl(s.c, 13)) == key) {
            o = s;
            slot = at & mask;
            return true;
        }
    }
    return false;
}
// What a body comes to for its side in one game, without and with a shot of the other's that hits it.
template <typename G> inline short2 plain_worth(G g, uint e, int z, thread bool& odd) {
    int h = left_of(g, e, (e & E_OTHER) != 0 ? E_POWER : 0, z, odd);
    return short2(worth_of(h, g->win), worth_of(h - g->hurt[(e & E_OTHER) != 0 ? 1 : 0], g->win));
}
// ---- each game once
//
// Most last ticks of a wave are the same game: shots that come down where nobody can be, a zone that reaches nobody,
// hp where nobody can die. What is left (`Known::tag`, `more`) is looked up in a table that stays from wave to wave, and
// only what is not there is solved, by the first that asks. A worth is kept without the hp of a side that cannot die.
struct Known {
    atomic_uint tag, more;          // the key (tag 0: free); `more` is written after it
    float lo, hi;                   // (lo > hi: the CPU's)
};
constant uint READY = 1u << 30;     // (in `more`: its bounds are there)
constant uint MIXED = 1u << 31;     // (its mix is asked for: they get no better after that)
struct Asked {                      // what a last tick is waiting for
    uint at, more;                  // its place, and the second half of its key
    int shift;                      // what to add to the worth there
    uint slot;                      // its stand
};
// The plan that a floor (side 0) or a ceiling (side 1) of a game rests on: bodies and how often, in 255ths, rounded up.
// n: how many; 255: more than there is room for.
#define PLAN 7
struct GPlan {
    uchar n[2], body[2][PLAN], odds[2][PLAN];
};
#ifdef PLANS
#define PLAN_ARG , device GPlan* plans [[buffer(23)]]
#define PLAN_TO , device GPlan& plan
#define PLAN_GIVE(x) , plans[x]
#define PLAN_ON , plan
// (from: 0 to add up to 1)
inline void plan_put(device GPlan& to, int z, int k, thread const uchar* body, thread const float* odds, float all) {
    uchar b[PLAN]; float o[PLAN]; int n = 0;
    for (int r = 0; r < k; r++) {
        if (!(odds[r] > 0)) continue;
        int at = 0;
        while (at < n && b[at] != body[r]) at++;
        if (at == PLAN) { to.n[z] = 255; return; }
        if (at == n) { b[n] = body[r]; o[n++] = 0; }
        o[at] += odds[r];
    }
    to.n[z] = (uchar)n;
    for (int r = 0; r < n; r++) { to.body[z][r] = b[r]; to.odds[z][r] = (uchar)min(255.0f, ceil(o[r] / all * 255.0f + 0.001f)); }
}
inline void plan_one(device GPlan& to, int z, uchar body) {
    to.n[z] = 1; to.body[z][0] = body; to.odds[z][0] = 255;
}
#else
#define PLAN_ARG
#define PLAN_TO
#define PLAN_GIVE(x)
#define PLAN_ON
#endif
#ifndef SMALL
#define SMALL 40                    // turns a side of a mix that is laid out whole
#endif
// What is known of a last tick from its place, and whether that will do: it is as good as exact, or on one side of the
// window it was asked with.
inline bool told(float lo, float hi, int shift, float2 window, thread float2& v) {
    // (whole numbers stay exact; of the others the sum is off by half of its last place at most)
    v = float2(lo, hi) + (float)shift;
    if (lo != hi) v += float2(-1, 1) * ULP24 * 2 * abs(v);
    return hi - lo <= 1.001e-3f || v.x >= window.y || v.y <= window.x;
}
constant uint KNOWN_TRIES = 32;

kernel void rows_begin(device Rows& n [[buffer(15)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_all, n.n);
    atomic_store_explicit(&n.n_new, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_open, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_wide, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_left, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_want, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_late, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_later, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_tiny, 0, memory_order_relaxed);
    n.done = 0;
    groups(n.g_clear, n.want_mask + 1);
}

// ---- stands that are not there yet
//
// `rows_want` lists them, each once. Then so many a round: `rows_round`, `rows_dress` (the games they are made with, as
// if everything was ready), the kernels that make stands for the search (`ones_need` to `stands_put`), `rows_plain`.
kernel void rows_want(constant GRules* worlds [[buffer(0)]],
                      device const GState* states [[buffer(4)]],
                      device const uint* which [[buffer(7)]],
                      device const uint* world_x [[buffer(8)]],
                      device const GStand* stands [[buffer(11)]],
                      device atomic_uint* asked [[buffer(13)]],
                      device Rows& n [[buffer(15)]],
                      device Asked* out [[buffer(16)]],
                      device const uint* plain_at [[buffer(18)]],
                      device uint* want [[buffer(20)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= n.n) return;
    const uint m = which[id], wx = world_x[m];
    const ulong key = rows_key(worlds[wx & 127], states[m], wx);
    GStand p;
    uint slot;
    out[id].at = NONE32;
    if (stand_slot_find(stands, STAND_MASK, key, p, slot) && plain_at[slot] != 0) {
        out[id].at = slot;
        return;
    }
    // (over is no last tick)
    if (states[m].f[0].alive == 0 || states[m].f[1].alive == 0) return;
    uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 36);
    for (uint go = 0; go < 256; go++, at++) {
        device atomic_uint& s = asked[at & n.want_mask];
        uint was = atomic_load_explicit(&s, memory_order_relaxed);
        while (was == 0) {
            if (atomic_compare_exchange_weak_explicit(&s, &was, m + 1, memory_order_relaxed, memory_order_relaxed)) {
                uint q = atomic_fetch_add_explicit(&n.n_want, 1, memory_order_relaxed);
                if (q < n.cap_want) want[q] = m;
                return;
            }
        }
        const uint o = world_x[was - 1];
        if (rows_key(worlds[o & 127], states[was - 1], o) == key) return;
    }
}

kernel void rows_round(device Rows& n [[buffer(15)]], device Trip& t [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    const uint all = min(atomic_load_explicit(&n.n_want, memory_order_relaxed), n.cap_want), k = min(all - n.done, t.cap_need / 2);
    n.from = n.done;
    n.done += k;
    atomic_store_explicit(&t.n_ones, k, memory_order_relaxed);
    groups(t.g_ones, k);
    // (a group each)
    n.g_plain[0] = k;
    n.g_plain[1] = 1;
    n.g_plain[2] = 1;
    groups(n.g_clear, k == 0 ? 0 : t.need_mask + 1);
    atomic_store_explicit(&t.n_ends, 0, memory_order_relaxed);
    atomic_store_explicit(&t.n_any, 0, memory_order_relaxed);
    atomic_store_explicit(&t.n_need, 0, memory_order_relaxed);
    atomic_store_explicit(&t.n_hard, 0, memory_order_relaxed);
    atomic_store_explicit(&t.n_stands, 0, memory_order_relaxed);
}

kernel void rows_dress(device const GState* states [[buffer(4)]],
                       device const uint* world_x [[buffer(8)]],
                       device const Rows& n [[buffer(15)]],
                       device GNode* nodes [[buffer(16)]],
                       device GLine* lines [[buffer(18)]],
                       device uint* cell_line [[buffer(19)]],
                       device const uint* want [[buffer(20)]],
                       device GState* dressed [[buffer(21)]],
                       device uint* game_miss [[buffer(22)]],
                       device const Trip& t [[buffer(26)]],
                       device GMiss* misses [[buffer(27)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&t.n_ones, memory_order_relaxed)) return;
    const uint m = want[n.from + gid], wx = world_x[m], x = (wx >> 8) & 1;
    device const GState& s = states[m];
    device GState& d = dressed[gid];
    d.tick = s.tick;
    d.n_proj = 0;
    d.n_areas = 0;
    d.zone_radius = s.zone_radius;
    d.res_set = 0;
    ulong tile[2];
    for (uint i = 0; i < 2; i++) {
        GFighter f = s.f[i];
#ifndef AS_IT_IS
        f.state = IDLE;
        f.cd_move = 0;
        f.cd_dash = 0;
        for (int a = 0; a < NATK; a++) f.cd_attack[a] = 0;
#endif
        d.f[i] = f;
        tile[i] = (ulong)(uchar)f.px << 16 | (ulong)(uchar)f.py << 8 | 255;
    }
    for (int p = 0; p < NPADS; p++) {
        d.pad_avail[p] = s.pad_avail[p];
        d.pad_respawn[p] = s.pad_respawn[p];
    }
    misses[gid].side[0] = tile[x] << 24 | tile[1 - x];
    misses[gid].side[1] = tile[1 - x] << 24 | tile[x];
    misses[gid].cell = gid;
    cell_line[gid] = gid;
    lines[gid].node = gid;
    nodes[gid].world_x = wx;
    game_miss[gid] = gid;
}

kernel void rows_plain(device const GBody* bodies [[buffer(8)]],
                       device const GTurn* turns [[buffer(9)]],
                       device const uint2* ends [[buffer(10)]],
                       device const GStand* stands [[buffer(11)]],
                       device const ulong* keys [[buffer(12)]],
                       device uint* plain [[buffer(17)]],
                       device uint* plain_at [[buffer(18)]],
                       device atomic_uint* n [[buffer(19)]],     // words taken, and how many there are
                       uint gid [[threadgroup_position_in_grid]],
                       uint lane [[thread_index_in_simdgroup]]) {
    threadgroup PlainRoom T;
    GStand p;
    uint slot;
    if (!stand_slot_find(stands, STAND_MASK, keys[gid], p, slot)) return;
    if (simd_any(plain_at[slot] != 0)) return;
    const uint at = plain_put(p, keys[gid], bodies, turns, ends, plain, n, T, lane);
    if (lane == 0) plain_at[slot] = at;
}

kernel void rows_look(constant GRules* worlds [[buffer(0)]],
                      device const uchar* walls [[buffer(1)]],
                      device const uchar* los [[buffer(3)]],
                      device const GState* states [[buffer(4)]],
                      device uint* whys [[buffer(5)]],
                      device const GWay* ways [[buffer(6)]],
                      device const uint* which [[buffer(7)]],
                      device const uint* world_x [[buffer(8)]],
                      device const GStand* stands [[buffer(11)]],
                      device GOpen* fresh [[buffer(12)]],
                      device Known* known [[buffer(14)]],
                      device Rows& n [[buffer(15)]],
                      device Asked* asked [[buffer(16)]],
                      device const uint* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      device float2* worth [[buffer(2)]],
                      device const float2* window [[buffer(20)]],
                      device uint* late [[buffer(21)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= n.n) return;
    uint m = which[id], wx = world_x[m];
    constant GRules& R = worlds[wx & 127];
    GStand p;
    uint slot = asked[id].at;
    asked[id].at = NONE32;
    if (slot != NONE32) p = stands[slot];
    else if (!stand_slot_find(stands, STAND_MASK, rows_key(R, states[m], wx), p, slot) || plain_at[slot] == 0) {
        whys[id] = F_NO_ROOM;
        return;
    }
    GReady o;
    o.plain = plain_at[slot];
    o.nb0 = (uchar)(p.a >> 32);
    o.nb1 = (uchar)(p.a >> 40);
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    uint why = rows_lay(o, R, walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p, P);
    if (why != 0) {
        whys[id] = why;
        return;
    }
    // what matters of it
    ulong shots = 0;
    uint most[2] = {0, 0};
    for (int j = 0; j < o.nover; j++) {
        thread const GOver& v = o.over[j];
        shots += blend((ulong)v.on[0] | (ulong)v.on[1] << 32, (ulong)v.on[2] | (ulong)v.d << 32 | (ulong)v.p << 40 | (ulong)(v.side + 1) << 48);
        most[v.side] += max(v.d, v.p);
    }
    int shift = 0;
    ulong k = blend(P.name(), shots + ((ulong)(o.can[0] | o.can[1] << 4) << 56));
    for (uint z = 0; z < 2; z++) {
        const uint place = P.place(z, o.can[z], o.can[1 - z]);
        int4 b = int4(P.box(place));
        int2 at = int2(o.from[2 * z], o.from[2 * z + 1]);
        bool out = max(max(abs(at.x + b.x), abs(at.x + b.y)), max(abs(at.y + b.z), abs(at.y + b.w))) > o.radius;
        uint lost = most[z] + P.lost(place) + max(o.hurt[0], o.hurt[1]) + (out ? o.zone[z] : 0);
        bool lives = o.hp[z] > lost && !P.packs(place);
        if (lives) shift += z == 0 ? o.hp[z] : -(int)o.hp[z];
        k = blend(k, (lives ? 0 : (ulong)o.hp[z]) | (out ? (ulong)(uchar)o.radius << 8 | (ulong)(uchar)at.x << 16 | (ulong)(uchar)at.y << 24 | (ulong)o.zone[z] << 32 | 1ul << 48 : 0));
    }
    const uint tag = max((uint)(k >> 32), 1u), more = max((uint)k & (READY - 1), 1u);
    whys[id] = 0;
    asked[id].more = more;
    asked[id].shift = shift;
    asked[id].slot = slot;
    uint at = (uint)(k >> 20) & n.known_mask;
    for (uint go = 0; go < KNOWN_TRIES; go++, at = (at + 1) & n.known_mask) {
        device Known& t = known[at];
        uint was = atomic_load_explicit(&t.tag, memory_order_relaxed);
        while (was == 0) {
            if (!atomic_compare_exchange_weak_explicit(&t.tag, &was, tag, memory_order_relaxed, memory_order_relaxed)) continue;
            // ours to solve
            atomic_store_explicit(&t.more, more, memory_order_relaxed);
            asked[id].at = at;
            late[atomic_fetch_add_explicit(&n.n_late, 1, memory_order_relaxed)] = id;
            uint q = atomic_fetch_add_explicit(&n.n_new, 1, memory_order_relaxed);
            t.lo = 1;
            t.hi = 0;
            if (q >= n.cap_new) return;
            fresh[q].game = at;
            fresh[q].shift = shift;
            fresh[q].g = o;
            return;
        }
        if (was != tag) continue;
        // (0: it is being written; `rows_tell` looks again)
        const uint other = atomic_load_explicit(&t.more, memory_order_relaxed), its = other & (READY - 1);
        if (its != more && its != 0) continue;
        float2 v;
        asked[id].at = at;
        if ((other & READY) != 0 && t.lo <= t.hi && told(t.lo, t.hi, shift, window[m], v)) {
            worth[id] = v;
            return;
        }
        late[atomic_fetch_add_explicit(&n.n_late, 1, memory_order_relaxed)] = id;
        return;
    }
    whys[id] = F_NO_ROOM;
}

// Those that waited for a new game. Where its bounds will not do, the first of them has its mix solved.
kernel void rows_late(constant GRules* worlds [[buffer(0)]],
                      device const uchar* walls [[buffer(1)]],
                      device float2* worth [[buffer(2)]],
                      device const uchar* los [[buffer(3)]],
                      device const GState* states [[buffer(4)]],
                      device uint* whys [[buffer(5)]],
                      device const GWay* ways [[buffer(6)]],
                      device const uint* which [[buffer(7)]],
                      device const uint* world_x [[buffer(8)]],
                      device const GTurn* turns [[buffer(9)]],
                      device const GStand* stands [[buffer(11)]],
                      device GOpen* open [[buffer(13)]],
                      device Known* known [[buffer(14)]],
                      device Rows& n [[buffer(15)]],
                      device const Asked* asked [[buffer(16)]],
                      device const uint* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      device GOpen* wide [[buffer(19)]],
                      device const float2* window [[buffer(20)]],
                      device const uint* late [[buffer(21)]],
                      device uint* later [[buffer(22)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_late, memory_order_relaxed)) return;
    const uint id = late[gid], m = which[id];
    const Asked a = asked[id];
    device Known& t = known[a.at];
    const uint more = atomic_load_explicit(&t.more, memory_order_relaxed);
    const float lo = t.lo, hi = t.hi;
    float2 v;
    if ((more & (READY - 1)) != a.more || (more & READY) == 0 || !(lo <= hi)) {
        whys[id] = F_CLAIM;
        atomic_fetch_add_explicit(&n.n_left, 1, memory_order_relaxed);
        return;
    }
    if (told(lo, hi, a.shift, window[m], v)) {
        worth[id] = v;
        return;
    }
    later[atomic_fetch_add_explicit(&n.n_later, 1, memory_order_relaxed)] = id;
    if ((more & MIXED) != 0 || (atomic_fetch_or_explicit(&t.more, MIXED, memory_order_relaxed) & MIXED) != 0) return;
    const uint wx = world_x[m];
    const GStand p = stands[a.slot];
    GReady o;
    o.plain = plain_at[a.slot];
    const Plain P{plain + o.plain, (uint)(p.a >> 32) & 255, (uint)(p.a >> 40) & 255};
    rows_lay(o, worlds[wx & 127], walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p, P);
    int most = 0;
    for (uint z = 0; z < 2; z++) {
        device const GTurn* l = turns + o.turns[z];
        const ulong ok = P.bodies(z, o.can[z]);
        const int all = (o.can[z] & CAN_SHOOT) != 0 ? o.nt[z] : z == 0 ? o.nb0 : o.nb1;
        int c = 0;
        for (int i = 0; i < all; i++) c += (int)((ok >> l[i].body) & 1);
        most = max(most, c);
    }
    const bool small = most <= SMALL;
    const uint q = atomic_fetch_add_explicit(small ? &n.n_open : &n.n_wide, 1, memory_order_relaxed);
    if (q >= (small ? n.cap_open : n.cap_wide)) return;
    device GOpen& to = small ? open[q] : wide[q];
    to.game = a.at;
    to.shift = a.shift;
    to.g = o;
}

// And those that waited for a mix.
kernel void rows_later(device float2* worth [[buffer(2)]],
                       device uint* whys [[buffer(5)]],
                       device const uint* which [[buffer(7)]],
                       device const Known* known [[buffer(14)]],
                       device Rows& n [[buffer(15)]],
                       device const Asked* asked [[buffer(16)]],
                       device const float2* window [[buffer(20)]],
                       device const uint* later [[buffer(22)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_later, memory_order_relaxed)) return;
    const uint id = later[gid];
    const Asked a = asked[id];
    device const Known& t = known[a.at];
    float2 v;
    if (!told(t.lo, t.hi, a.shift, window[which[id]], v)) {
        // (its bounds hold, but they are not close enough)
        whys[id] = F_CLAIM;
        atomic_fetch_add_explicit(&n.n_left, 1, memory_order_relaxed);
    }
    worth[id] = v;
}

kernel void rows_groups(device Rows& n [[buffer(15)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_new, min(atomic_load_explicit(&n.n_new, memory_order_relaxed), n.cap_new));
    groups(n.g_late, atomic_load_explicit(&n.n_late, memory_order_relaxed));
    groups(n.g_later, atomic_load_explicit(&n.n_later, memory_order_relaxed));
    groups(n.g_tiny, atomic_load_explicit(&n.n_tiny, memory_order_relaxed));
    // (a group each)
    n.g_open[0] = min(atomic_load_explicit(&n.n_open, memory_order_relaxed), n.cap_open);
    n.g_open[1] = 1;
    n.g_open[2] = 1;
    n.g_wide[0] = min(atomic_load_explicit(&n.n_wide, memory_order_relaxed), n.cap_wide);
    n.g_wide[1] = 1;
    n.g_wide[2] = 1;
}

// 1. The best answer to a turn, the best to that, and so on (a lane a game): what a turn is sure of against every
// answer is a floor, what an answer leaves at most a ceiling. Where they meet the game is done.
#ifndef GOES
#define GOES 3
#endif
kernel void rows_sure(device const GTurn* turns [[buffer(9)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GOpen* fresh [[buffer(12)]],
                      device Known* known [[buffer(14)]],
                      device Rows& n [[buffer(15)]],
                      device const uint* plain [[buffer(17)]],
                      uint id [[thread_position_in_grid]] PLAN_ARG) {
    if (id >= min(atomic_load_explicit(&n.n_new, memory_order_relaxed), n.cap_new)) return;
    GReady o = fresh[id].g;
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    const int n0 = o.nt[0], n1 = o.nt[1], nb1 = o.nb1;
    device const GTurn* ours = turns + o.turns[0], * theirs = turns + o.turns[1];
    device const uint2* e = ends + o.ends;
    bool odd = false;
    int lo = -FAR_OFF, hi = FAR_OFF;
    short2 u0[BODS], u1[BODS];
    for (int k = 0; k < o.nb0; k++) u0[k] = plain_worth(g, P.one(0, k), 0, odd);
    for (int k = 0; k < nb1; k++) u1[k] = plain_worth(g, P.one(1, k), 1, odd);
    const ulong rows = P.odd_ours(), cols = P.odd_theirs(), ok0 = P.bodies(0, o.can[0]), ok1 = P.bodies(1, o.can[1]);
    const bool gun0 = (o.can[0] & CAN_SHOOT) != 0, gun1 = (o.can[1] & CAN_SHOOT) != 0;
    int i = 0, was = -1;
    uchar best0 = 0, best1 = 0;
    for (int go = 0; go < GOES; go++) {
        GTurn t = ours[i];
        const uint a = t.body, hits = t.shot < 0 ? 0 : mask_of(t);
        const ulong other = ((rows >> a) & 1) != 0 ? P.odd(a) & ok1 : 0;
        int v = FAR_OFF, j = 0;
        for (int k = 0; k < n1; k++) {
            GTurn u = theirs[k];
            if (((ok1 >> u.body) & 1) == 0 || (u.shot >= 0 && !gun1)) continue;
            int c = u0[a][u.shot >= 0 && a < 32 ? (mask_of(u) >> a) & 1 : 0] - u1[u.body][u.body < 32 ? (hits >> u.body) & 1 : 0];
            if (c < v && ((other >> u.body) & 1) == 0) { v = c; j = k; }
        }
        if (other != 0) {
            for (int k = 0; k < n1; k++) {
                while (k < n1 && ((other >> theirs[k].body) & 1) == 0) k++;
                if (k == n1) break;
                GTurn u = theirs[k];
                if (u.shot >= 0 && !gun1) continue;
                int c = cell_of(g, e[(int)a * nb1 + u.body], t, u, odd);
                if (c < v) { v = c; j = k; }
            }
        }
        if (v > lo) { lo = v; best0 = (uchar)a; }
        if (lo == hi) break;
        was = i;
        GTurn u = theirs[j];
        const uint b = u.body, by = u.shot < 0 ? 0 : mask_of(u);
        const bool some = ((cols >> b) & 1) != 0;
        v = -FAR_OFF;
        for (int k = 0; k < n0; k++) {
            GTurn s = ours[k];
            if (((ok0 >> s.body) & 1) == 0 || (s.shot >= 0 && !gun0)) continue;
            int c = u0[s.body][s.body < 32 ? (by >> s.body) & 1 : 0] - u1[b][s.shot >= 0 && b < 32 ? (mask_of(s) >> b) & 1 : 0];
            if (c > v && !(some && ((P.odd(s.body) >> b) & 1) != 0)) { v = c; i = k; }
        }
        if (some) {
            for (int k = 0; k < n0; k++) {
                while (k < n0 && ((P.odd(ours[k].body) >> b) & 1) == 0) k++;
                if (k == n0) break;
                GTurn s = ours[k];
                if (((ok0 >> s.body) & 1) == 0 || (s.shot >= 0 && !gun0)) continue;
                int c = cell_of(g, e[(int)s.body * nb1 + b], s, u, odd);
                if (c > v) { v = c; i = k; }
            }
        }
        if (v < hi) { hi = v; best1 = (uchar)b; }
        if (lo == hi || i == was) break;
    }
    device Known& t = known[fresh[id].game];
#ifdef PLANS
    plan_one(plans[fresh[id].game], 0, best0);
    plan_one(plans[fresh[id].game], 1, best1);
#endif
    // (odd: the CPU's)
    if (!odd) {
        t.lo = lo - fresh[id].shift;
        t.hi = hi - fresh[id].shift;
    }
    atomic_fetch_or_explicit(&t.more, READY, memory_order_relaxed);
}

// A mix is sure of no less, and no more, than this, with all rounding taken against it (`games.metal`).
inline float mix_down(float s, float w, int k, float low) {
    float v = s / w * (1.0f - (2 * k + 6) * ULP24);
    return v + low - 2 * ULP24 * (abs(v) + abs(low));
}
inline float mix_up(float s, float w, int k, float low) {
    float v = s / w * (1.0f + (2 * k + 6) * ULP24);
    return v + low + 2 * ULP24 * (abs(v) + abs(low));
}

// The simplex of `games.metal` that keeps only the turns in use (`by_few`): I, J and the inverse of the cells between
// them; a step reads the rows and columns in use. 32 lanes: each looks at every 32nd turn.
// 0 done, 1 more turns in use than there is room for
// (what they rest on: turns and how much of each)
template <int K> struct Mixes { int k = 0; ushort I[K], J[K]; float x[K], y[K], sx, sy; };
template <int K, typename C>
inline int few(thread const C& a, int m, int n, float low, float top, float nudge, float from, uint lane, thread float2& out, thread Mixes<K>& mix) {
    const float scale = top > low ? 1.0f / (top - low) : 1.0f;
    #define FCELL(i, j) fma(a.at(i, j) - low, scale, 1.0f)
    #define LIMIT(i) (1.0f + nudge * fract((i) * 0.6180340f + from))
    float inv[K * K];
    ushort I[K], J[K];
    float have[K], pay[K], d[K];
    ulong in[2] = {0, 0};
    int k = 0;
    bool full = false;
    for (int steps = 0; steps < 96; steps++) {
        float best = -1e-6f; int q = -1, back = -1;
        for (int j = (int)lane; j < n; j += 32) {
            float v = -1;
            for (int r = 0; r < k; r++) v = fma(pay[r], FCELL(I[r], j), v);
            if (v < best) { best = v; q = j; }
        }
        {
            const float b = simd_min(best);
            q = simd_min(best == b && q >= 0 ? q : 1 << 30);
            if (q == 1 << 30) q = -1;
            best = b;
        }
        for (int r = 0; r < k; r++) if (pay[r] < best) { best = pay[r]; back = r; }
        if (q < 0 && back < 0) break;
        if (back >= 0) q = -1;
        for (int r = 0; r < k; r++) {
            float v = 0;
            if (q >= 0) for (int c = 0; c < k; c++) v = fma(inv[r * K + c], FCELL(I[c], q), v);
            else v = inv[r * K + back];
            d[r] = v;
        }
        float ratio = INFINITY, ep = 0; int p = -1, r_ = -1;
        for (int r = 0; r < k; r++) if (d[r] > 1e-5f) { const float v = max(have[r], 0.0f) / d[r]; if (v < ratio) { ratio = v; r_ = r; } }
        const float among = ratio;
        for (int i = (int)lane; i < m; i += 32) {
            if ((in[i >> 6] >> (i & 63)) & 1) continue;
            float v = q >= 0 ? FCELL(i, q) : 0, w = LIMIT(i);
            for (int r = 0; r < k; r++) { const float c = FCELL(i, J[r]); v = fma(-c, d[r], v); w = fma(-c, have[r], w); }
            if (v > 1e-5f) { w = max(w, 0.0f) / v; if (w < ratio) { ratio = w; p = i; ep = v; } }
        }
        {
            const float b = simd_min(ratio);
            const int w = simd_min(ratio == b && p >= 0 ? p : 1 << 30);
            ep = simd_max(p == w ? ep : 0.0f);
            p = b < among && w < 1 << 30 ? w : -1;
            ratio = b;
        }
        if (p < 0 && r_ < 0) break;
        if (p >= 0) {
            float h[K];
            for (int c = 0; c < k; c++) { float v = 0; for (int r = 0; r < k; r++) v = fma(FCELL(p, J[r]), inv[r * K + c], v); h[c] = v; }
            if (q >= 0) {
                if (k == K) { full = true; break; }
                const float f = 1.0f / ep;
                for (int r = 0; r < k; r++) for (int c = 0; c < k; c++) inv[r * K + c] = fma(d[r] * f, h[c], inv[r * K + c]);
                for (int r = 0; r < k; r++) { inv[r * K + k] = -d[r] * f; inv[k * K + r] = -h[r] * f; }
                inv[k * K + k] = f;
                I[k] = p; J[k] = q; k++;
            } else {
                const float f = 1.0f / h[back];
                for (int r = 0; r < k; r++) {
                    const float v = inv[r * K + back] * f;
                    for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-h[c], v, inv[r * K + c]);
                    inv[r * K + back] = v;
                }
                in[I[back] >> 6] &= ~(1ul << (I[back] & 63));
                I[back] = p;
            }
            in[p >> 6] |= 1ul << (p & 63);
        } else if (q >= 0) {
            const float f = 1.0f / d[r_];
            for (int c = 0; c < k; c++) {
                const float v = inv[r_ * K + c] * f;
                for (int r = 0; r < k; r++) if (r != r_) inv[r * K + c] = fma(-d[r], v, inv[r * K + c]);
                inv[r_ * K + c] = v;
            }
            J[r_] = q;
        } else {
            const float f = 1.0f / inv[r_ * K + back];
            for (int r = 0; r < k; r++) if (r != r_) {
                const float v = inv[r * K + back] * f;
                for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-v, inv[r_ * K + c], inv[r * K + c]);
            }
            in[I[back] >> 6] &= ~(1ul << (I[back] & 63));
            k--;
            for (int c = 0; c <= k; c++) inv[r_ * K + c] = inv[k * K + c];
            for (int r = 0; r < k; r++) inv[r * K + back] = inv[r * K + k];
            I[back] = I[k]; J[r_] = J[k];
        }
        for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], LIMIT(I[c]), v); w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    }
    // (the inverse is off by what the steps have rounded: put right from the cells)
    for (int again = 0; again < 2; again++) {
        float off[K * K];           // 1 - cells * inverse
        for (int r = 0; r < k; r++) {
            for (int c = 0; c < k; c++) off[r * K + c] = r == c ? 1 : 0;
            for (int l = 0; l < k; l++) { const float b = FCELL(I[r], J[l]); for (int c = 0; c < k; c++) off[r * K + c] = fma(-b, inv[l * K + c], off[r * K + c]); }
        }
        for (int r = 0; r < k; r++) {
            float b[K];
            for (int c = 0; c < k; c++) b[c] = inv[r * K + c];
            for (int c = 0; c < k; c++) { float v = b[c]; for (int l = 0; l < k; l++) v = fma(b[l], off[l * K + c], v); inv[r * K + c] = v; }
        }
    }
    for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v += inv[r * K + c]; w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    float sx = 0, sy = 0; int kx = 0, ky = 0;
    for (int r = 0; r < k; r++) { have[r] = max(have[r], 0.0f); pay[r] = max(pay[r], 0.0f); sx += pay[r]; sy += have[r]; kx += pay[r] > 0; ky += have[r] > 0; }
    float lo = INFINITY, hi = -INFINITY;
    for (int j = (int)lane; j < n; j += 32) { float v = 0; for (int r = 0; r < k; r++) v = fma(pay[r], a.at(I[r], j) - low, v); lo = min(lo, v); }
    for (int i = (int)lane; i < m; i += 32) { float v = 0; for (int r = 0; r < k; r++) v = fma(have[r], a.at(i, J[r]) - low, v); hi = max(hi, v); }
    lo = simd_min(lo);
    hi = simd_max(hi);
    out = float2(mix_down(lo, sx, kx, low), mix_up(hi, sy, ky, low));
#ifdef PLANS
    mix.k = k; mix.sx = sx; mix.sy = sy;
    for (int r = 0; r < k; r++) { mix.I[r] = I[r]; mix.J[r] = J[r]; mix.x[r] = pay[r]; mix.y[r] = have[r]; }
#endif
    return full ? 1 : 0;
}

// 2. The others, 32 lanes a game (there are few, and each is much work): the odd pairs too, what every turn is sure
// of, and a mix where that is not enough. All lanes know the same but for the turns each one looks at.
constant int TURNS = 128, ODDS = 1184;
struct Table {
    short2 u[2][BODS];
    ulong odd[BODS];
    ushort first[BODS];             // where the odd pairs of each of our bodies begin
    short4 val[ODDS];               // ours without and with a hit, theirs
    uint hit[2][TURNS];
    uchar on[2][TURNS];
};
struct Laid {
    threadgroup const Table* t;
    inline int at(int i, int j) const thread {
        const int a = t->on[0][i], b = t->on[1][j];
        const uint h0 = a < 32 ? (t->hit[1][j] >> a) & 1 : 0, h1 = b < 32 ? (t->hit[0][i] >> b) & 1 : 0;
        const ulong odd = t->odd[a];
        if (((odd >> b) & 1) == 0) return t->u[0][a][h0] - t->u[1][b][h1];
        const short4 v = t->val[t->first[a] + popcount(odd & ((1ul << b) - 1))];
        return v[h0] - v[2 + h1];
    }
};
constant int TINY = 8;
#ifndef WGOES
#define WGOES 99
#endif
template <int K, typename C>
inline int few_alone(thread const C& a, int m, int n, float low, float top, float nudge, float from, thread float2& out, thread Mixes<K>& mix) {
    const float scale = top > low ? 1.0f / (top - low) : 1.0f;
    float inv[K * K];
    ushort I[K], J[K];
    float have[K], pay[K], d[K];
    uint in = 0;
    int k = 0;
    bool full = false;
    for (int steps = 0; steps < 64; steps++) {
        float best = -1e-6f; int q = -1, back = -1;
        for (int j = 0; j < n; j++) {
            float v = -1;
            for (int r = 0; r < k; r++) v = fma(pay[r], FCELL(I[r], j), v);
            if (v < best) { best = v; q = j; }
        }
        for (int r = 0; r < k; r++) if (pay[r] < best) { best = pay[r]; back = r; }
        if (q < 0 && back < 0) break;
        if (back >= 0) q = -1;
        for (int r = 0; r < k; r++) {
            float v = 0;
            if (q >= 0) for (int c = 0; c < k; c++) v = fma(inv[r * K + c], FCELL(I[c], q), v);
            else v = inv[r * K + back];
            d[r] = v;
        }
        float ratio = INFINITY, ep = 0; int p = -1, r_ = -1;
        for (int r = 0; r < k; r++) if (d[r] > 1e-5f) { const float v = max(have[r], 0.0f) / d[r]; if (v < ratio) { ratio = v; r_ = r; } }
        for (int i = 0; i < m; i++) {
            if ((in >> i) & 1) continue;
            float v = q >= 0 ? FCELL(i, q) : 0, w = LIMIT(i);
            for (int r = 0; r < k; r++) { const float c = FCELL(i, J[r]); v = fma(-c, d[r], v); w = fma(-c, have[r], w); }
            if (v > 1e-5f) { w = max(w, 0.0f) / v; if (w < ratio) { ratio = w; p = i; ep = v; } }
        }
        if (p < 0 && r_ < 0) break;
        if (p >= 0) {
            float h[K];
            for (int c = 0; c < k; c++) { float v = 0; for (int r = 0; r < k; r++) v = fma(FCELL(p, J[r]), inv[r * K + c], v); h[c] = v; }
            if (q >= 0) {
                if (k == K) { full = true; break; }
                const float f = 1.0f / ep;
                for (int r = 0; r < k; r++) for (int c = 0; c < k; c++) inv[r * K + c] = fma(d[r] * f, h[c], inv[r * K + c]);
                for (int r = 0; r < k; r++) { inv[r * K + k] = -d[r] * f; inv[k * K + r] = -h[r] * f; }
                inv[k * K + k] = f;
                I[k] = p; J[k] = q; k++;
            } else {
                const float f = 1.0f / h[back];
                for (int r = 0; r < k; r++) {
                    const float v = inv[r * K + back] * f;
                    for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-h[c], v, inv[r * K + c]);
                    inv[r * K + back] = v;
                }
                in &= ~(1u << I[back]);
                I[back] = p;
            }
            in |= 1u << p;
        } else if (q >= 0) {
            const float f = 1.0f / d[r_];
            for (int c = 0; c < k; c++) {
                const float v = inv[r_ * K + c] * f;
                for (int r = 0; r < k; r++) if (r != r_) inv[r * K + c] = fma(-d[r], v, inv[r * K + c]);
                inv[r_ * K + c] = v;
            }
            J[r_] = q;
        } else {
            const float f = 1.0f / inv[r_ * K + back];
            for (int r = 0; r < k; r++) if (r != r_) {
                const float v = inv[r * K + back] * f;
                for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-v, inv[r_ * K + c], inv[r * K + c]);
            }
            in &= ~(1u << I[back]);
            k--;
            for (int c = 0; c <= k; c++) inv[r_ * K + c] = inv[k * K + c];
            for (int r = 0; r < k; r++) inv[r * K + back] = inv[r * K + k];
            I[back] = I[k]; J[r_] = J[k];
        }
        for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], LIMIT(I[c]), v); w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    }
    // (the inverse is off by what the steps have rounded: put right from the cells)
    for (int again = 0; again < 2; again++) {
        float off[K * K];           // 1 - cells * inverse
        for (int r = 0; r < k; r++) {
            for (int c = 0; c < k; c++) off[r * K + c] = r == c ? 1 : 0;
            for (int l = 0; l < k; l++) { const float b = FCELL(I[r], J[l]); for (int c = 0; c < k; c++) off[r * K + c] = fma(-b, inv[l * K + c], off[r * K + c]); }
        }
        for (int r = 0; r < k; r++) {
            float b[K];
            for (int c = 0; c < k; c++) b[c] = inv[r * K + c];
            for (int c = 0; c < k; c++) { float v = b[c]; for (int l = 0; l < k; l++) v = fma(b[l], off[l * K + c], v); inv[r * K + c] = v; }
        }
    }
    for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v += inv[r * K + c]; w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    float sx = 0, sy = 0; int kx = 0, ky = 0;
    for (int r = 0; r < k; r++) { have[r] = max(have[r], 0.0f); pay[r] = max(pay[r], 0.0f); sx += pay[r]; sy += have[r]; kx += pay[r] > 0; ky += have[r] > 0; }
    float lo = INFINITY, hi = -INFINITY;
    for (int j = 0; j < n; j++) { float v = 0; for (int r = 0; r < k; r++) v = fma(pay[r], a.at(I[r], j) - low, v); lo = min(lo, v); }
    for (int i = 0; i < m; i++) { float v = 0; for (int r = 0; r < k; r++) v = fma(have[r], a.at(i, J[r]) - low, v); hi = max(hi, v); }
    out = float2(mix_down(lo, sx, kx, low), mix_up(hi, sy, ky, low));
#ifdef PLANS
    mix.k = k; mix.sx = sx; mix.sy = sy;
    for (int r = 0; r < k; r++) { mix.I[r] = I[r]; mix.J[r] = J[r]; mix.x[r] = pay[r]; mix.y[r] = have[r]; }
#endif
    return full ? 1 : 0;
}

struct Flat {
    threadgroup const short* c;
    int n;
    inline int at(int i, int j) const thread { return c[i * n + j]; }
};
template <int S> struct Whole {
    threadgroup const short* c;
    inline int at(int i, int j) const thread { return c[i * S + j]; }
};
// what is left of a table
template <typename A> struct Rest {
    A a;
    threadgroup const uchar* rows, * cols;
    inline int at(int i, int j) const thread { return a.at(rows[i], cols[j]); }
};
// A turn that does nowhere better than another is not needed (of two alike the first stays), and without it others are
// not either: a table of 20 by 20 mostly comes down to 2 by 2, or to one cell. What does nowhere better adds up to no
// more, however the cells are weighed: four such sums tell most pairs apart before any cell is looked at.
inline bool all_of(bool4 b) { return all(b); }
template <typename A> inline void needless(thread const A& a, threadgroup uchar* rows, threadgroup uchar* cols, threadgroup int4* sum, thread int* k, uint lane, int goes = 99) {
    threadgroup uchar* const of[2] = {rows, cols};
    int same = 0;
    for (int z = 0, go = 0; same < 2 && k[0] * k[1] > 1 && go < goes; z ^= 1, go++) {
        const int all = k[z], over = k[1 - z];
        for (int i = (int)lane; i < all; i += 32) {
            const int own = of[z][i];
            int4 v = 0;
            for (int j = 0; j < over; j++) {
                const int q = of[1 - z][j];
                v += (z == 0 ? a.at(own, q) : -a.at(q, own)) * int4(1, 1 + (q * 7919 & 0x1FFF), 1 + (q * 5381 + 977 & 0x1FFF), 1 + (q * 3571 + 4801 & 0x1FFF));
            }
            sum[i] = v;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        uint4 gone = uint4(0);
        for (int i = (int)lane; i < all; i += 32) {
            const int own = of[z][i];
            const int4 mine = sum[i];
            bool out = false;
            for (int o = 0; o < all && !out; o++) {
                const int4 d = sum[o] - mine;
                if (o == i || any(d < 0) || (o > i && all_of(d == 0))) continue;
                const int b = of[z][o];
                bool worse = false;
                for (int j = 0; j < over && !worse; j++) {
                    const int q = of[1 - z][j];
                    worse = z == 0 ? a.at(b, q) < a.at(own, q) : a.at(q, b) > a.at(q, own);
                }
                out = !worse;
            }
            if (out) gone[i >> 5] |= 1u << (i & 31);
        }
        gone = simd_or(gone);
        const int less = (int)(popcount(gone.x) + popcount(gone.y) + popcount(gone.z) + popcount(gone.w));
        same = less == 0 ? same + 1 : 0;
        if (less == 0) continue;
        uchar mine[4];
        for (int i = (int)lane, h = 0; i < all; i += 32, h++) mine[h] = of[z][i];
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (int i = (int)lane, h = 0; i < all; i += 32, h++) {
            if (((gone[i >> 5] >> (i & 31)) & 1) != 0) continue;
            int at = (i & 31) - (int)popcount(gone[i >> 5] & ((1u << (i & 31)) - 1));
            for (int w = 0; w < i >> 5; w++) at += 32 - (int)popcount(gone[w]);
            of[z][at] = mine[h];
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        k[z] = all - less;
    }
}
// what one turn is sure of, and the least and the most there is
template <typename A> inline void sure_of(thread const A& a, int m, int n, uint lane, thread float& lo, thread float& hi, thread float& least, thread float& top, thread int2& at) {
    for (int i = (int)lane; i < m; i += 32) {
        float v = INFINITY;
        for (int j = 0; j < n; j++) v = min(v, (float)a.at(i, j));
        if (v > lo) { lo = v; at.x = i; }
        least = min(least, v);
    }
    for (int j = (int)lane; j < n; j += 32) {
        float v = -INFINITY;
        for (int i = 0; i < m; i++) v = max(v, (float)a.at(i, j));
        if (v < hi) { hi = v; at.y = j; }
        top = max(top, v);
    }
    const float l = simd_max(lo), h = simd_min(hi);
    at = int2(simd_min(lo == l ? at.x : 1000), simd_min(hi == h ? at.y : 1000));
    lo = l;
    least = simd_min(least);
    hi = h;
    top = simd_max(top);
}
// (a tiny difference between the turns' limits keeps the steps from going round; with another one what went wrong mostly
// goes right)
#ifndef NUDGES
#define NUDGES 1e-4f, 1e-5f, 3e-5f, 3e-6f
#endif
inline void mix_put(float2 v, int shift, device Known& to) {
    v -= (float)shift;
    if (v.x != v.y) v += float2(-1, 1) * ULP24 * 2 * (abs(v) + abs((float)shift));
    to.lo = max(to.lo, v.x);
    to.hi = min(to.hi, v.y);
}
template <typename A> inline void mix_of(thread const Rest<A>& a, int m, int n, int shift, device Known& to, uint lane, threadgroup const uchar* on0, threadgroup const uchar* on1 PLAN_TO) {
    float lo = -INFINITY, hi = INFINITY, least = INFINITY, top = -INFINITY;
    int2 at = 1000;
    sure_of(a, m, n, lane, lo, hi, least, top, at);
#ifdef PLANS
    if (lane == 0) {
        plan_one(plan, 0, on0[a.rows[at.x]]);
        plan_one(plan, 1, on1[a.cols[at.y]]);
    }
#endif
    const float nudges[4] = {NUDGES};
    float2 v = float2(lo, hi);
    for (int go = 0; go < 4 && !(v.y - v.x <= 1e-3f); go++) {
        float2 u;
        Mixes<16> mix;
        few<16>(a, m, n, least, top, nudges[go], 0.1f + 0.37f * go, lane, u, mix);
#ifdef PLANS
        if (lane == 0) {
            uchar body[16];
            if (u.x > v.x) { for (int r = 0; r < mix.k; r++) body[r] = on0[a.rows[mix.I[r]]]; plan_put(plan, 0, mix.k, body, mix.x, mix.sx); }
            if (u.y < v.y) { for (int r = 0; r < mix.k; r++) body[r] = on1[a.cols[mix.J[r]]]; plan_put(plan, 1, mix.k, body, mix.y, mix.sy); }
        }
#endif
        // (each bound holds on its own)
        v = float2(max(v.x, u.x), min(v.y, u.y));
    }
    if (lane == 0) mix_put(v, shift, to);
}

// What is left when it is small, for a lane on its own.
struct GTiny {
    uint game;
    int shift;
    ushort m, n;
    short c[TINY * TINY];
    uchar on[2][TINY];              // the bodies
};
template <typename A> inline void rest_of(thread const Rest<A>& a, int m, int n, int shift, uint game, device Known* known, device GTiny* tiny, device atomic_uint* n_tiny, uint lane, threadgroup const uchar* on0, threadgroup const uchar* on1 PLAN_TO) {
    if (m > TINY || n > TINY) {
        mix_of(a, m, n, shift, known[game], lane, on0, on1 PLAN_ON);
        return;
    }
    if (m * n == 1) {
        if (lane == 0) {
            mix_put(float2(a.at(0, 0)), shift, known[game]);
#ifdef PLANS
            plan_one(plan, 0, on0[a.rows[0]]);
            plan_one(plan, 1, on1[a.cols[0]]);
#endif
        }
        return;
    }
    uint q = 0;
    if (lane == 0) q = atomic_fetch_add_explicit(n_tiny, 1, memory_order_relaxed);
    q = simd_broadcast_first(q);
    device GTiny& to = tiny[q];
    for (int c = (int)lane; c < m * n; c += 32) to.c[c] = (short)a.at(c / n, c % n);
    if (lane == 0) {
        for (int i = 0; i < m; i++) to.on[0][i] = on0[a.rows[i]];
        for (int i = 0; i < n; i++) to.on[1][i] = on1[a.cols[i]];
        to.game = game;
        to.shift = shift;
        to.m = (ushort)m;
        to.n = (ushort)n;
    }
}
struct Tiny {
    thread const short* c;
    int n;
    inline int at(int i, int j) const thread { return c[i * n + j]; }
};
kernel void rows_tiny(device Known* known [[buffer(14)]],
                      device const Rows& n [[buffer(15)]],
                      device const GTiny* tiny [[buffer(20)]],
                      uint id [[thread_position_in_grid]] PLAN_ARG) {
    if (id >= atomic_load_explicit(&n.n_tiny, memory_order_relaxed)) return;
    device const GTiny& t = tiny[id];
    short c[TINY * TINY];
    const int m = t.m, nn = t.n;
    int least = 1000, top = -1000, lo = -1000, hi = 1000, at0 = 0, at1 = 0;
    for (int i = 0; i < m; i++) {
        int v = 1000;
        for (int j = 0; j < nn; j++) {
            const int x = t.c[i * nn + j];
            c[i * nn + j] = (short)x;
            v = min(v, x);
            top = max(top, x);
        }
        if (v > lo) { lo = v; at0 = i; }
        least = min(least, v);
    }
    for (int j = 0; j < nn; j++) {
        int v = -1000;
        for (int i = 0; i < m; i++) v = max(v, (int)c[i * nn + j]);
        if (v < hi) { hi = v; at1 = j; }
    }
    const Tiny a{c, nn};
#ifdef PLANS
    plan_one(plans[t.game], 0, t.on[0][at0]);
    plan_one(plans[t.game], 1, t.on[1][at1]);
#endif
    const float nudges[4] = {NUDGES};
    float2 v = float2(lo, hi);
    for (int go = 0; go < 4 && !(v.y - v.x <= 1e-3f); go++) {
        float2 u;
        Mixes<TINY> mix;
        few_alone<TINY>(a, m, nn, least, top, nudges[go], 0.1f + 0.37f * go, u, mix);
#ifdef PLANS
        uchar body[TINY];
        if (u.x > v.x) { for (int r = 0; r < mix.k; r++) body[r] = t.on[0][mix.I[r]]; plan_put(plans[t.game], 0, mix.k, body, mix.x, mix.sx); }
        if (u.y < v.y) { for (int r = 0; r < mix.k; r++) body[r] = t.on[1][mix.J[r]]; plan_put(plans[t.game], 1, mix.k, body, mix.y, mix.sy); }
#endif
        v = float2(max(v.x, u.x), min(v.y, u.y));
    }
    mix_put(v, t.shift, known[t.game]);
}

// Those of up to SMALL turns a side: the room a group takes says how many the GPU has under way at once, and this takes
// 4 KB, not 30.
kernel void rows_mix(device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* open [[buffer(13)]],
                     device Known* known [[buffer(14)]],
                     device Rows& count [[buffer(15)]],
                     device const uint* plain [[buffer(17)]],
                     device GTiny* tiny [[buffer(20)]],
                     uint id [[threadgroup_position_in_grid]],
                     uint lane [[thread_index_in_simdgroup]] PLAN_ARG) {
    threadgroup short C[SMALL * SMALL];
    threadgroup short2 u[2][BODS];
    threadgroup uint hit[2][SMALL];
    threadgroup uchar on[2][SMALL], of[2][SMALL];
    threadgroup int4 sum[SMALL];
    device const GOpen& w = open[id];
    GReady o = w.g;
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    int k[2];
    bool bad = false;
    for (int z = 0; z < 2; z++) {
        for (int b = (int)lane; b < (z == 0 ? o.nb0 : o.nb1); b += 32) u[z][b] = plain_worth(g, P.one(z, b), z, bad);
        device const GTurn* l = turns + o.turns[z];
        const ulong ok = P.bodies(z, o.can[z]);
        const int all = (o.can[z] & CAN_SHOOT) != 0 ? o.nt[z] : z == 0 ? o.nb0 : o.nb1;
        int c = 0;
        for (int i = 0; i < all; i++) {
            const uint body = l[i].body;
            if (((ok >> body) & 1) == 0) continue;
            if (c < SMALL && (c & 31) == (int)lane) {
                GTurn t = l[i];
                hit[z][c] = t.shot < 0 ? 0 : mask_of(t);
                on[z][c] = (uchar)body;
                of[z][c] = (uchar)c;
            }
            c++;
        }
        k[z] = min(c, SMALL);
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    const int m = k[0], n = k[1];
    device const uint2* e = ends + o.ends;
    int was = -1;
    ulong odd = 0;
    for (int c = (int)lane; c < m * n; c += 32) {
        const int i = c / n, j = c - i * n, a = on[0][i], b = on[1][j];
        const uint h0 = a < 32 ? (hit[1][j] >> a) & 1 : 0, h1 = b < 32 ? (hit[0][i] >> b) & 1 : 0;
        if (a != was) { odd = P.odd(a); was = a; }
        int v;
        if (((odd >> b) & 1) == 0) v = u[0][a][h0] - u[1][b][h1];
        else {
            const uint2 q = e[a * o.nb1 + b];
            const int us = left_of(g, q.x, q.y, 0, bad), them = left_of(g, q.y, q.x, 1, bad);
            v = worth_of(us - (h0 != 0 ? g->hurt[(q.y & E_POWER) != 0 ? 1 : 0] : 0), g->win) - worth_of(them - (h1 != 0 ? g->hurt[(q.x & E_POWER) != 0 ? 1 : 0] : 0), g->win);
        }
        C[i * SMALL + j] = (short)v;
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    if (simd_any(bad)) return;
    const Whole<SMALL> A{C};
    needless(A, of[0], of[1], sum, k, lane);
    rest_of(Rest<Whole<SMALL>>{A, of[0], of[1]}, k[0], k[1], w.shift, w.game, known, tiny, &count.n_tiny, lane, on[0], on[1] PLAN_GIVE(w.game));
}

kernel void rows_wide(device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* open [[buffer(19)]],
                     device Known* known [[buffer(14)]],
                     device Rows& count [[buffer(15)]],
                     device const uint* plain [[buffer(17)]],
                     device GTiny* tiny [[buffer(20)]],
                     uint id [[threadgroup_position_in_grid]],
                     uint lane [[thread_index_in_simdgroup]] PLAN_ARG) {
    // (the table itself when it fits, else what each cell comes from)
    threadgroup ulong room[(sizeof(Table) + 7) / 8];
    threadgroup Table& T = *(threadgroup Table*)room;
    threadgroup short* C = (threadgroup short*)room;
    threadgroup short2 u[2][BODS];
    threadgroup uint hit[2][TURNS];
    threadgroup uchar on[2][TURNS];
    threadgroup uchar of[2][TURNS];
    threadgroup int4 sum[TURNS];
    device const GOpen& w = open[id];
    GReady o = w.g;
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    const ulong ok1 = P.bodies(1, o.can[1]), ok0 = P.bodies(0, o.can[0]);
    int nt[2];
    bool bad = false;
    for (int z = 0; z < 2; z++) {
        for (int k = (int)lane; k < (z == 0 ? o.nb0 : o.nb1); k += 32) u[z][k] = plain_worth(g, P.one(z, k), z, bad);
        device const GTurn* l = turns + o.turns[z];
        const ulong ok = z == 0 ? ok0 : ok1;
        const int all = (o.can[z] & CAN_SHOOT) != 0 ? o.nt[z] : z == 0 ? o.nb0 : o.nb1;
        int c = 0;
        for (int i = 0; i < all; i++) {
            const uint body = l[i].body;
            if (((ok >> body) & 1) == 0) continue;
            if (c < TURNS && (c & 31) == (int)lane) {
                GTurn t = l[i];
                hit[z][c] = t.shot < 0 ? 0 : mask_of(t);
                on[z][c] = (uchar)body;
                of[z][c] = (uchar)c;
            }
            c++;
        }
        nt[z] = c;
    }
    const int m = nt[0], n = nt[1];
    if (m > TURNS || n > TURNS) return;
    int k[2] = {m, n};
#if defined(HALT) && HALT == 15
    return;
#endif
    if (m * n * 2 <= (int)sizeof(Table)) {
        simdgroup_barrier(mem_flags::mem_threadgroup);
        device const uint2* e = ends + o.ends;
        int was = -1;
        ulong odd = 0;
        for (int c = (int)lane; c < m * n; c += 32) {
            const int i = c / n, j = c - i * n, a = on[0][i], b = on[1][j];
            const uint h0 = a < 32 ? (hit[1][j] >> a) & 1 : 0, h1 = b < 32 ? (hit[0][i] >> b) & 1 : 0;
            if (a != was) { odd = P.odd(a); was = a; }
            int v;
            if (((odd >> b) & 1) == 0) v = u[0][a][h0] - u[1][b][h1];
            else {
                const uint2 q = e[a * o.nb1 + b];
                const int us = left_of(g, q.x, q.y, 0, bad), them = left_of(g, q.y, q.x, 1, bad);
                v = worth_of(us - (h0 != 0 ? g->hurt[(q.y & E_POWER) != 0 ? 1 : 0] : 0), g->win) - worth_of(them - (h1 != 0 ? g->hurt[(q.x & E_POWER) != 0 ? 1 : 0] : 0), g->win);
            }
            C[c] = (short)v;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        if (simd_any(bad)) return;
#if defined(HALT) && HALT == 13
        return;
#endif
        const Flat A{C, n};
        needless(A, of[0], of[1], sum, k, lane, WGOES);
#if defined(HALT) && HALT == 14
        return;
#endif
        rest_of(Rest<Flat>{A, of[0], of[1]}, k[0], k[1], w.shift, w.game, known, tiny, &count.n_tiny, lane, on[0], on[1] PLAN_GIVE(w.game));
        return;
    }
    for (int z = 0; z < 2; z++) {
        for (int k = (int)lane; k < BODS; k += 32) T.u[z][k] = u[z][k];
        for (int k = (int)lane; k < TURNS; k += 32) { T.hit[z][k] = hit[z][k]; T.on[z][k] = on[z][k]; }
    }
    uchar2 mine[ODDS / 32];
    int c = 0, has = 0;
    ulong rows = P.odd_ours();
    for (int a = 0; a < o.nb0; a++) {
        ulong q = ((rows >> a) & 1) != 0 && ((ok0 >> a) & 1) != 0 ? P.odd(a) & ok1 : 0;
        if (lane == 0) {
            T.first[a] = (ushort)c;
            T.odd[a] = q;
        }
        // (every 32nd)
        const int all = popcount(q);
        int skip = ((int)lane - c) & 31;
        if (c + all <= ODDS) {
            for (int k = 0; k < all; k++) {
                if (k == skip) { mine[has++] = uchar2((uchar)a, (uchar)ctz(q)); skip += 32; }
                q &= q - 1;
            }
        }
        c += all;
    }
    if (c > ODDS) return;
    device const uint2* e = ends + o.ends;
    for (int k = 0; k < has; k++) {
        const uint2 v = e[(int)mine[k].x * o.nb1 + mine[k].y];
        const int us = left_of(g, v.x, v.y, 0, bad), them = left_of(g, v.y, v.x, 1, bad);
        T.val[k * 32 + (int)lane] = short4(worth_of(us, g->win), worth_of(us - g->hurt[(v.y & E_POWER) != 0 ? 1 : 0], g->win), worth_of(them, g->win), worth_of(them - g->hurt[(v.x & E_POWER) != 0 ? 1 : 0], g->win));
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (simd_any(bad)) return;
    const Laid A{&T};
    needless(A, of[0], of[1], sum, k, lane, WGOES);
    rest_of(Rest<Laid>{A, of[0], of[1]}, k[0], k[1], w.shift, w.game, known, tiny, &count.n_tiny, lane, T.on[0], T.on[1] PLAN_GIVE(w.game));
}

#ifdef PLANS
// ---- where the plans behind it stand when the shots of the tick fly
//
// For each last tick and side: how likely at most, whatever the other does, the plan its floor (side 1: its ceiling) rests on is on
// a tile. 15 x 15 around where that one stands before, in the picture `goes` asks for: 170 for sure, 255 for sure and hit by
// one with power, rounded up. A shot more in the air takes at most its damage times the sum along its way.
// goes: by state, picture (3 bits) and place in `rest`, 2 x REST bytes each.
constant int REST = 228, REST_W = 15;
kernel void rows_rest(constant GRules* worlds [[buffer(0)]],
                      device const uint* whys [[buffer(5)]],
                      device const GState* states [[buffer(4)]],
                      device const uint* which [[buffer(7)]],
                      device const uint* world_x [[buffer(8)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GStand* stands [[buffer(11)]],
                      device const Rows& n [[buffer(15)]],
                      device const Asked* asked [[buffer(16)]],
                      device const uint* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      device const GPlan* plans [[buffer(23)]],
                      device const uint* goes [[buffer(24)]],
                      device uint* rest [[buffer(25)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= n.n) return;
    const uint m = which[id], wx = world_x[m], x = (wx >> 8) & 1, pic = goes[m] & 7;
    constant GRules& R = worlds[wx & 127];
    const Asked a = asked[id];
    device uint* to = rest + (ulong)(goes[m] >> 3) * (2 * REST / 4);
    const bool fine = whys[id] == 0 && a.at != NONE32 && a.slot != NONE32;
    const GStand p = fine ? stands[a.slot] : GStand{0, 0, 0, 0};
    const uint nb[2] = {(uint)(p.a >> 32) & 255, (uint)(p.a >> 40) & 255};
    device const uint2* e = ends + ((uint)p.a - 1);
    ulong ok[2] = {0, 0};
    if (fine) {
        const Plain P{plain + plain_at[a.slot], nb[0], nb[1]};
        uint why = 0;
        for (uint z = 0; z < 2; z++) ok[z] = P.bodies(z, rows_can(R, states[m].f[z == 0 ? x : 1 - x], why) & P.has(z)) & (nb[z] < 64 ? (1ul << nb[z]) - 1 : ~0ul);
    }
    for (uint z = 0; z < 2; z++) {
        uint sum[NEARS * NEARS];
        for (int t = 0; t < NEARS * NEARS; t++) sum[t] = 0;
        const uint k = fine ? plans[a.at].n[z] : 255;
        const bool any = k == 0 || k > PLAN;             // (no plan at hand: wherever it can get to)
        ulong rows = any ? ok[z] : 0;
        for (uint i = 0; any ? rows != 0 : i < k; i++) {
            const uint b = any ? ctz(rows) : plans[a.at].body[z][i], odds = any ? 255 : plans[a.at].odds[z][i];
            rows &= rows - 1;
            ulong on[2] = {0, 0}, hard[2] = {0, 0};
            for (ulong q = ok[1 - z]; q != 0; q &= q - 1) {
                const uint o = ctz(q);
                const uint2 v = e[z == 0 ? b * nb[1] + o : o * nb[1] + b];
                const uint own = z == 0 ? v.x : v.y, other = z == 0 ? v.y : v.x;
                if ((own & E_DASH) != 0) continue;
                const int2 w = went_to(own);
                if (max(abs(w.x), abs(w.y)) > NEAR) continue;           // (`plain_put` gives none that gets further)
                const uint t = (uint)((w.y + NEAR) * NEARS + w.x + NEAR);
                on[t >> 6] |= 1ul << (t & 63);
                if ((other & E_POWER) != 0) hard[t >> 6] |= 1ul << (t & 63);
            }
            for (uint h = 0; h < 2; h++) {
                for (ulong q = on[h]; q != 0; q &= q - 1) {
                    const uint t = ctz(q), more = (odds * (2 + (uint)((hard[h] >> t) & 1)) + 2) / 3;
                    sum[h * 64 + t] = any ? max(sum[h * 64 + t], more) : min(sum[h * 64 + t] + more, 255u);
                }
            }
        }
        uint w[REST / 4];
        for (int t = 0; t < REST / 4; t++) w[t] = fine ? 0 : 0xFFFFFFFF;
        for (int t = 0; t < NEARS * NEARS; t++) {
            if (sum[t] == 0) continue;
            const int2 v = turned((int)pic, t % NEARS - NEAR, t / NEARS - NEAR);
            const uint c = (uint)((v.y + REST_W / 2) * REST_W + v.x + REST_W / 2);
            w[c >> 2] |= sum[t] << (8 * (c & 3));
        }
        for (int t = 0; t < REST / 4; t++) to[z * (REST / 4) + t] = w[t];
    }
}
#endif
#endif
