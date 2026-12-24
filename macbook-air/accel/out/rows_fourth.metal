// ---------------------------------------------------------------- a whole wave of last ticks at once
//
// In: a list of states (`which`, each once), who asks and in which world (`world_x`, as in `GNode`), their shots'
// tiles (`ways_make`) and the stands (`stands_put`). Out: for each two numbers that its worth lies between, as the
// lead of who asks after the tick, a kill counted as `GRules::kill` says; and why not, where the CPU has to.
//
// 1. `wave_sure`, a lane a game: from the turn that was good for the last game on the same stand, the best answer to
//    it, the best to that, and so on. What a turn is sure of against every answer is a floor, what an answer leaves
//    at most a ceiling: where they meet the game is done, after 20 to 50 cells of the 130 it has. Most do.
// 2. The rest needs a mix: `wave_lane` for tables up to 16 by 16, a lane a game, all of the table; `wave_table` and
//    `wave_few` for wider ones.
constant int RSHOTS = 6;            // in the air over one game: with more it goes to the CPU
#ifndef PAIRSX
#define PAIRSX 512
#endif
constant int PAIRS = PAIRSX;           // pairs of bodies a lane holds itself
constant short CELL_BAD = -32768;
constant int MOST = 48;             // turns a side of a game in the first go for mixes
struct GOver {                      // a shot in the air, or frost that goes off
    uchar d, p;                     // what it takes, and with power
    ushort side;                    // whom it can hit
    uint on[8];                     // the tiles it is on, of 15 by 15 around where that one stands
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
    uchar pack, most, pad[2];
    uint plain;                     // where what its bodies come to is
    GOver over[RSHOTS];
};
static_assert(sizeof(GReady) == 44 + 36 * RSHOTS, "GReady");
struct GOpen {                      // a game that needs a mix
    uint game;
    int lo, hi;                     // what is known of it
    GReady g;
};
struct Wave {
    uint n;                         // how many are asked for
    uint cap_open, cap_wide, cap_cells;
    atomic_uint n_open, n_wide, n_cells, n_left;
    uint g_open[3], g_wide[3];
};

inline ulong wave_key(constant GRules& R, device const GState& s, uint world_x) {
    uint x = (world_x >> 8) & 1;
    ulong k = 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
        k = k << 8 | (ulong)(uchar)f.px;
        k = k << 8 | (ulong)(uchar)f.py;
        k = k << 1 | (ulong)(f.alive != 0);
        k = k << 1 | (ulong)(f.state == IDLE);
        k = k << 1 | (ulong)(f.cd_move <= 0);
        k = k << 1 | (ulong)(f.cd_dash <= 0);
        for (int a = 0; a < 4; a++) k = k << 1 | (ulong)(f.cd_attack[a] <= 0);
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

// Lays what differs from game to game over the stand. 0, or why it cannot be played here.
inline uint wave_lay(thread GReady& o, constant GRules& R, device const uchar* walls, device const uchar* los, device const GState& s, device const GWay* ways, uint x, GStand p) {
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
    int nw = imin_(imax_(s.n_proj, 0), GP), na = imin_(imax_(s.n_areas, 0), GA), n = 0;
    for (uint z = 0; z < 2; z++) {
        device const GFighter& f = s.f[z == 0 ? x : 1 - x];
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
                int dx = w.on[2 * i] - f.px + AIR, dy = w.on[2 * i + 1] - f.py + AIR;
                if (dx < 0 || dy < 0 || dx >= AIRS || dy >= AIRS) continue;
                uint at = (uint)(dy * AIRS + dx);
                v.on[at >> 5] |= 1u << (at & 31);
            }
            uint any = 0;
            for (int i = 0; i < 8; i++) any |= v.on[i];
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
            if (n == RSHOTS) { why |= F_MANY; break; }
            if (b.radius > LOSR) { why |= F_SIGHT; break; }
            GOver v{};
            int d = hit_damage(b.damage, R.armor);
            v.d = (uchar)min(d, 255);
            v.p = (uchar)min(R.pickups_on && R.has_power ? d * R.power_num / R.power_den : d, 255);
            v.side = (ushort)z;
            for (int py = max(max(b.py - b.radius, f.py - AIR), 0); py <= min(min(b.py + b.radius, f.py + AIR), R.h - 1); py++) {
                for (int px = max(max(b.px - b.radius, f.px - AIR), 0); px <= min(min(b.px + b.radius, f.px + AIR), R.w - 1); px++) {
                    if (walls[R.walls_off + py * R.w + px] != 0) continue;
                    if ((b.px != px || b.py != py) && los[R.los_off + (b.py * R.w + b.px) * LOSS * LOSS + (py - b.py + LOSR) * LOSS + (px - b.px + LOSR)] == 0) continue;
                    uint at = (uint)((py - f.py + AIR) * AIRS + px - f.px + AIR);
                    v.on[at >> 5] |= 1u << (at & 31);
                }
            }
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
        uint at = (uint)((clamp(to.y, -AIR, AIR) + AIR) * AIRS + clamp(to.x, -AIR, AIR) + AIR);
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
// In `plain`, from `plain_at[slot of the stand]`, 32-bit words: odd bodies of ours (2), of theirs (2); one of each of
// ours, of theirs; by of each of ours (2 each), of theirs; odd of each of ours (2 each).
constant uint E_OTHER = 1u << 29;   // (in `one`: the other has power)
constant int BODS = 40;             // bodies a side, at the most
struct Plain {
    device const uint* w;
    uint nb0, nb1;
    inline ulong two(uint at) const thread { return (ulong)w[at] | (ulong)w[at + 1] << 32; }
    inline ulong odd_ours() const thread { return two(0); }
    inline ulong odd_theirs() const thread { return two(2); }
    inline uint one(uint z, uint a) const thread { return w[4 + (z == 0 ? a : nb0 + a)]; }
    inline ulong by(uint z, uint a) const thread { return two(4 + nb0 + nb1 + 2 * (z == 0 ? a : nb0 + a)); }
    inline ulong odd(uint a) const thread { return two(4 + 3 * (nb0 + nb1) + 2 * a); }
};
inline uint plain_words(uint nb0, uint nb1) { return 4 + 3 * (nb0 + nb1) + 2 * nb0; }
inline uint plain_of(uint2 e, uint z) { return z == 0 ? e.x | ((e.y & E_POWER) != 0 ? E_OTHER : 0) : e.y | ((e.x & E_POWER) != 0 ? E_OTHER : 0); }
kernel void plain_make(device const GTurn* turns [[buffer(9)]],
                       device const uint2* ends [[buffer(10)]],
                       device const GStand* stands [[buffer(11)]],
                       device uint* plain [[buffer(17)]],
                       device uint* plain_at [[buffer(18)]],
                       device atomic_uint* n [[buffer(19)]],     // words taken, and how many there are
                       uint slot [[thread_position_in_grid]]) {
    GStand s = stands[slot];
    plain_at[slot] = NONE32;
    if ((s.a | s.w) == 0) return;
    device const uint2* e = ends + ((uint)s.a - 1);
    uint nb[2] = {(uint)(s.a >> 32) & 255, (uint)(s.a >> 40) & 255}, nt[2] = {(uint)(s.a >> 48), (uint)(s.b >> 48)};
    if (nt[0] == 0 || nt[1] == 0 || max(nb[0], nb[1]) > (uint)BODS) return;
    uint words = plain_words(nb[0], nb[1]), at = atomic_fetch_add_explicit(&n[0], words, memory_order_relaxed);
    if (at + words > atomic_load_explicit(&n[1], memory_order_relaxed)) return;
    device uint* o = plain + at;
    uint most[2][BODS], hits[2][BODS];
    for (uint z = 0; z < 2; z++) {
        for (uint a = 0; a < nb[z]; a++) {
            // (the one of more than half, if any is)
            uint best = 0; int lead = 0;
            for (uint b = 0; b < nb[1 - z]; b++) {
                uint v = plain_of(e[z == 0 ? a * nb[1] + b : b * nb[1] + a], z);
                if (lead == 0) best = v;
                lead += v == best ? 1 : -1;
            }
            most[z][a] = best;
            o[4 + (z == 0 ? a : nb[0] + a)] = best;
            hits[z][a] = 0;
        }
        device const GTurn* l = turns + ((uint)((z == 0 ? s.b : s.c) >> 24) & 0xFFFFFF);
        for (uint i = 0; i < nt[z]; i++) if (l[i].shot >= 0) hits[z][l[i].body] |= mask_of(l[i]);
    }
    for (uint z = 0; z < 2; z++) {
        for (uint a = 0; a < nb[z]; a++) {
            ulong m = 0;
            if (a < 32) for (uint b = 0; b < nb[1 - z]; b++) m |= (ulong)((hits[1 - z][b] >> a) & 1) << b;
            uint to = 4 + nb[0] + nb[1] + 2 * (z == 0 ? a : nb[0] + a);
            o[to] = (uint)m;
            o[to + 1] = (uint)(m >> 32);
        }
    }
    ulong ours = 0, theirs = 0;
    for (uint a = 0; a < nb[0]; a++) {
        ulong m = 0;
        for (uint b = 0; b < nb[1]; b++) {
            uint2 v = e[a * nb[1] + b];
            if (plain_of(v, 0) != most[0][a] || plain_of(v, 1) != most[1][b]) m |= 1ul << b;
        }
        uint to = 4 + 3 * (nb[0] + nb[1]) + 2 * a;
        o[to] = (uint)m;
        o[to + 1] = (uint)(m >> 32);
        if (m != 0) ours |= 1ul << a;
        theirs |= m;
    }
    o[0] = (uint)ours, o[1] = (uint)(ours >> 32), o[2] = (uint)theirs, o[3] = (uint)(theirs >> 32);
    plain_at[slot] = at;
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
// A side's bodies by what they come to, the best first.
constant int RANKS = 8;
struct Ranks {
    ulong who[RANKS];
    short v[RANKS];
    int n;
    // the best of a set (-FAR_OFF: nobody in it)
    inline int best(ulong of) const thread {
        for (int c = 0; c < n; c++) if ((who[c] & of) != 0) return v[c];
        return -FAR_OFF;
    }
    inline bool add(short x, int k) thread {
        int c = 0;
        while (c < n && v[c] > x) c++;
        if (c < n && v[c] == x) { who[c] |= 1ul << k; return true; }
        if (n == RANKS) return false;
        for (int i = n; i > c; i--) { v[i] = v[i - 1]; who[i] = who[i - 1]; }
        v[c] = x;
        who[c] = 1ul << k;
        n++;
        return true;
    }
};
// The best a side has among the bodies `of`, when those of `hit` are hit.
inline int best_of(thread const Ranks& bare, thread const Ranks& struck, ulong of, uint hit) {
    return max(bare.best(of & ~(ulong)hit), struck.best(of & (ulong)hit));
}

// 1. A lane a game: what every turn is sure of whose body does nothing to anybody and has nothing done to it. The most
// of ours is a floor, the least of theirs a ceiling: mostly they meet.
kernel void wave_sure(constant GRules* worlds [[buffer(0)]],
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
                      device GOpen* open [[buffer(12)]],
                      device Wave& n [[buffer(15)]],
                      device const uint* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      uint id [[thread_position_in_grid]]) {
    uint m = which[id], wx = world_x[m];
    constant GRules& R = worlds[wx & 127];
    ulong key = wave_key(R, states[m], wx);
    GStand p;
    uint slot;
    if (!stand_slot_find(stands, STAND_MASK, key, p, slot) || plain_at[slot] == NONE32) {
        whys[id] = F_NO_ROOM;
        return;
    }
    GReady o;
    uint why = wave_lay(o, R, walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p);
    if (why != 0) {
        whys[id] = why;
        return;
    }
    o.plain = plain_at[slot];
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    bool odd = false, fits = true;
    short2 u[2][BODS];
    Ranks bare[2], struck[2];
    ulong all[2];
    for (int z = 0; z < 2; z++) {
        int nb = z == 0 ? o.nb0 : o.nb1;
        bare[z].n = 0;
        struck[z].n = 0;
        all[z] = (1ul << nb) - 1;
        for (int k = 0; k < nb; k++) {
            short2 v = plain_worth(g, P.one(z, k), z, odd);
            u[z][k] = v;
#if !defined(HALT) || HALT != 11
            fits = bare[z].add(v.x, k) && fits;
            if (k < 32) fits = struck[z].add(v.y, k) && fits;
#endif
        }
    }
#if defined(HALT) && HALT == 11
    { int q = odd; for (int k = 0; k < o.nb0; k++) q += u[0][k].x + u[0][k].y; for (int k = 0; k < o.nb1; k++) q += u[1][k].x + u[1][k].y; worth[id] = float2(q); return; }
#endif
#if defined(HALT) && HALT == 12
    { int q = odd + fits + bare[0].n + bare[1].n + struck[0].n + struck[1].n; worth[id] = float2(q); return; }
#endif
    int sure[2] = {-FAR_OFF, -FAR_OFF};
    if (fits) {
        for (int z = 0; z < 2; z++) {
            device const GTurn* l = turns + o.turns[z];
            const ulong not_from = z == 0 ? P.odd_ours() : P.odd_theirs();
            for (int i = 0; i < o.nt[z]; i++) {
                GTurn t = l[i];
                if (((not_from >> t.body) & 1) != 0) continue;
                const uint hits = t.shot < 0 ? 0 : mask_of(t);
                const ulong by = P.by(z, t.body);
                int v = min(u[z][t.body].x - best_of(bare[1 - z], struck[1 - z], all[1 - z] & ~by, hits),
                            u[z][t.body].y - best_of(bare[1 - z], struck[1 - z], by, hits));
                sure[z] = max(sure[z], v);
            }
        }
    }
    if (odd) {
        whys[id] = F_INPUT;
        return;
    }
    whys[id] = 0;
    worth[id] = float2(sure[0], -sure[1]);
    if (sure[0] == -sure[1]) return;
    uint q = atomic_fetch_add_explicit(&n.n_open, 1, memory_order_relaxed);
    if (q >= n.cap_open) {
        whys[id] = F_NO_ROOM;
        return;
    }
    open[q].game = id;
    open[q].lo = sure[0];
    open[q].hi = -sure[1];
    open[q].g = o;
}

kernel void wave_groups(device Wave& n [[buffer(15)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_open, min(atomic_load_explicit(&n.n_open, memory_order_relaxed), n.cap_open));
    groups(n.g_wide, min(atomic_load_explicit(&n.n_wide, memory_order_relaxed), n.cap_wide));
}

// A mix is sure of no less, and no more, than this, with all rounding taken against it (`games.metal`).
constant float ULP24 = 5.9604645e-8f;
inline float mix_down(float s, float w, int k, float low) {
    float v = s / w * (1.0f - (2 * k + 6) * ULP24);
    return v + low - 2 * ULP24 * (abs(v) + abs(low));
}
inline float mix_up(float s, float w, int k, float low) {
    float v = s / w * (1.0f + (2 * k + 6) * ULP24);
    return v + low + 2 * ULP24 * (abs(v) + abs(low));
}

// The simplex of `games.metal` that keeps only the turns in use (`by_few`): I, J and the inverse of the cells between
// them; a step reads the rows and columns in use. The table lies in the lane's own memory.
#ifndef FEWK
#define FEWK 8
#endif
inline float limit_at(int i) { return 1.0f + 1e-4f * fract(i * 0.6180340f + 0.1f); }
// 0 done, 1 more turns in use than there is room for
template <int K, typename C>
inline int few(thread const C& a, int m, int n, float low, float top, thread float2& out, thread uint& steps) {
    const float scale = top > low ? 1.0f / (top - low) : 1.0f;
    #define FCELL(i, j) fma(a.at(i, j) - low, scale, 1.0f)
    float inv[K * K];
    ushort I[K], J[K];
    float have[K], pay[K], d[K];
    ulong in[2] = {0, 0};
    int k = 0;
    bool full = false;
    for (steps = 0; steps < 64; steps++) {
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
            if ((in[i >> 6] >> (i & 63)) & 1) continue;
            float v = q >= 0 ? FCELL(i, q) : 0, w = limit_at(i);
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
        for (int r = 0; r < k; r++) { float v = 0, w = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], limit_at(I[c]), v); w += inv[c * K + r]; } have[r] = v; pay[r] = w; }
    }
    for (int r = 0; r < k; r++) { float v = 0; for (int c = 0; c < k; c++) v += inv[r * K + c]; have[r] = v; }
    float sx = 0, sy = 0; int kx = 0, ky = 0;
    for (int r = 0; r < k; r++) { have[r] = max(have[r], 0.0f); pay[r] = max(pay[r], 0.0f); sx += pay[r]; sy += have[r]; kx += pay[r] > 0; ky += have[r] > 0; }
    float lo = INFINITY, hi = -INFINITY;
    for (int j = 0; j < n; j++) { float v = 0; for (int r = 0; r < k; r++) v = fma(pay[r], a.at(I[r], j) - low, v); lo = min(lo, v); }
    for (int i = 0; i < m; i++) { float v = 0; for (int r = 0; r < k; r++) v = fma(have[r], a.at(i, J[r]) - low, v); hi = max(hi, v); }
    out = float2(mix_down(lo, sx, kx, low), mix_up(hi, sy, ky, low));
    return full ? 1 : 0;
}

// 2. The others: the odd pairs too, what every turn is sure of, and a mix where that is not enough.
struct Laid {
    thread const short2* u0;
    thread const short2* u1;
    thread const short4* val;       // the odd pairs: ours without and with a hit, theirs
    thread const uchar* first;      // where those of each of our bodies begin
    thread const ulong* odd;
    thread const uint* hit0;
    thread const uint* hit1;
    thread const uchar* on0;
    thread const uchar* on1;
    inline float at(int i, int j) const thread {
        const int a = on0[i], b = on1[j];
        const uint h0 = a < 32 ? (hit1[j] >> a) & 1 : 0, h1 = b < 32 ? (hit0[i] >> b) & 1 : 0;
        if (((odd[a] >> b) & 1) == 0) return u0[a][h0] - u1[b][h1];
        short4 v = val[first[a] + popcount(odd[a] & ((1ul << b) - 1))];
        return v[h0] - v[2 + h1];
    }
};
template <int K, int T, int O>
inline void mix_game(device const GOpen& w, device float2* worth, device uint* whys, device const GTurn* turns, device const uint2* ends, device const uint* plain, device GOpen* more, device atomic_uint* n_more, uint cap_more, device atomic_uint* n_left) {
    GReady o = w.g;
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    const int m = o.nt[0], n = o.nt[1];
    bool bad = false, fits = m <= T && n <= T;
    short2 u[2][BODS];
    for (int z = 0; z < 2; z++) for (int k = 0; k < (z == 0 ? o.nb0 : o.nb1); k++) u[z][k] = plain_worth(g, P.one(z, k), z, bad);
    ulong odd[BODS];
    uchar first[BODS];
    short4 val[O];
    device const uint2* e = ends + o.ends;
    int c = 0;
    for (int a = 0; a < o.nb0; a++) {
        first[a] = (uchar)c;
        ulong q = P.odd(a);
        odd[a] = q;
        while (q != 0) {
            const int b = ctz(q);
            q &= q - 1;
            if (c == O) { fits = false; break; }
            const uint2 k = e[a * o.nb1 + b];
            const int us = left_of(g, k.x, k.y, 0, bad), them = left_of(g, k.y, k.x, 1, bad);
            val[c++] = short4(worth_of(us, g->win), worth_of(us - g->hurt[(k.y & E_POWER) != 0 ? 1 : 0], g->win), worth_of(them, g->win), worth_of(them - g->hurt[(k.x & E_POWER) != 0 ? 1 : 0], g->win));
        }
    }
    uint hit[2][T];
    uchar on[2][T];
    if (fits) {
        for (int z = 0; z < 2; z++) {
            device const GTurn* l = turns + o.turns[z];
            for (int i = 0; i < o.nt[z]; i++) {
                GTurn t = l[i];
                hit[z][i] = t.shot < 0 ? 0 : mask_of(t);
                on[z][i] = (uchar)t.body;
            }
        }
    }
    if (bad) {
        whys[w.game] = F_INPUT;
        return;
    }
    const Laid A{u[0], u[1], val, first, odd, hit[0], hit[1], on[0], on[1]};
    float2 v = float2(w.lo, w.hi);
    int out = 1;
    if (fits) {
        // (all of the table once: what each turn is sure of, the least and the most)
        float least = INFINITY, top = -INFINITY, lo = -INFINITY, best[T];
        for (int j = 0; j < n; j++) best[j] = -INFINITY;
        for (int i = 0; i < m; i++) {
            float low = INFINITY;
            for (int j = 0; j < n; j++) {
                const float x = A.at(i, j);
                low = min(low, x);
                best[j] = max(best[j], x);
            }
            lo = max(lo, low);
            least = min(least, low);
        }
        float hi = INFINITY;
        for (int j = 0; j < n; j++) { hi = min(hi, best[j]); top = max(top, best[j]); }
        if (lo == hi) {
            worth[w.game] = float2(lo, hi);
            return;
        }
        uint steps;
        out = few<K>(A, m, n, least, top, v, steps);
        v = float2(max(v.x, lo), min(v.y, hi));
        if (out == 0 && v.y - v.x <= 1e-3f) {
            worth[w.game] = v;
            return;
        }
    }
    // once more with more room, or it is left to the CPU
    if (cap_more != 0) {
        uint at = atomic_fetch_add_explicit(n_more, 1, memory_order_relaxed);
        if (at < cap_more) { more[at] = w; return; }
    }
    worth[w.game] = v;
    whys[w.game] = out != 0 ? F_MANY : F_CLAIM;
    atomic_fetch_add_explicit(n_left, 1, memory_order_relaxed);
}

kernel void wave_mix(device float2* worth [[buffer(2)]],
                     device uint* whys [[buffer(5)]],
                     device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* open [[buffer(12)]],
                     device GOpen* wide [[buffer(13)]],
                     device Wave& count [[buffer(15)]],
                     device const uint* plain [[buffer(17)]],
                     uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_open, memory_order_relaxed), count.cap_open)) return;
    mix_game<FEWK, 64, 80>(open[id], worth, whys, turns, ends, plain, wide, &count.n_wide, count.cap_wide, &count.n_left);
}
kernel void wave_few(device float2* worth [[buffer(2)]],
                     device uint* whys [[buffer(5)]],
                     device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device GOpen* open [[buffer(12)]],
                     device const GOpen* wide [[buffer(13)]],
                     device Wave& count [[buffer(15)]],
                     device const uint* plain [[buffer(17)]],
                     uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_wide, memory_order_relaxed), count.cap_wide)) return;
    mix_game<16, 128, 255>(wide[id], worth, whys, turns, ends, plain, open, &count.n_open, 0, &count.n_left);
}
