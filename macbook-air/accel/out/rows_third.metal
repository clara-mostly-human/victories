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
    GOver over[RSHOTS];
};
static_assert(sizeof(GReady) == 40 + 36 * RSHOTS, "GReady");
struct GOpen {                      // a game that needs a mix
    uint game;
    int lo, hi;                     // what is known of it
    ushort i, j;                    // the answer of theirs that leaves us least of those looked at, and our best to it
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
// the other's bodies. So a stand keeps for each body what it mostly comes to, and which pairs are otherwise (`odd`).
// A game then lays its hp, shots and zone over 25 bodies instead of 130 pairs, and a cell is a difference of two.
struct GPlain {
    uint one[2][32];        // as in `ends`, with bit 29: the other has power
    uint odd[32];           // of our bodies: which of theirs
    uint n_odd, pad[3];
};
constant uint E_OTHER = 1u << 29;
inline uint plain_of(uint2 e, uint z) { return z == 0 ? e.x | ((e.y & E_POWER) != 0 ? E_OTHER : 0) : e.y | ((e.x & E_POWER) != 0 ? E_OTHER : 0); }
kernel void plain_make(device const uint2* ends [[buffer(10)]],
                       device const GStand* stands [[buffer(11)]],
                       device GPlain* plain [[buffer(17)]],
                       device uint* plain_at [[buffer(18)]],
                       device atomic_uint& n [[buffer(19)]],
                       uint slot [[thread_position_in_grid]]) {
    GStand s = stands[slot];
    plain_at[slot] = 0xFFFFFFFF;
    if ((s.a | s.w) == 0) return;
    device const uint2* e = ends + ((uint)s.a - 1);
    uint nb[2] = {(uint)(s.a >> 32) & 255, (uint)(s.a >> 40) & 255};
    if (nb[0] == 0 || nb[1] == 0 || max(nb[0], nb[1]) > 32) return;
    uint at = atomic_fetch_add_explicit(&n, 1, memory_order_relaxed);
    device GPlain& o = plain[at];
    uint most[2][32];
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
            o.one[z][a] = best;
        }
    }
    uint all = 0;
    for (uint a = 0; a < nb[0]; a++) {
        uint m = 0;
        for (uint b = 0; b < nb[1]; b++) {
            uint2 v = e[a * nb[1] + b];
            if (plain_of(v, 0) != most[0][a] || plain_of(v, 1) != most[1][b]) m |= 1u << b;
        }
        o.odd[a] = m;
        all += popcount(m);
    }
    o.n_odd = all;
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

#ifndef GOES
#define GOES 6
#endif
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
                      device const uint2* ends [[buffer(10)]],
                      device const GStand* stands [[buffer(11)]],
                      device GOpen* open [[buffer(12)]],
                      device GOpen* wide [[buffer(13)]],
                      device ushort* hint [[buffer(14)]],
                      device Wave& n [[buffer(15)]],
                      device const GPlain* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      uint id [[thread_position_in_grid]]) {
    uint m = which[id], wx = world_x[m];
    constant GRules& R = worlds[wx & 127];
    ulong key = wave_key(R, states[m], wx);
    GStand p;
    uint slot;
    if (!stand_slot_find(stands, STAND_MASK, key, p, slot) || plain_at[slot] == 0xFFFFFFFF) {
        whys[id] = F_NO_ROOM;
        return;
    }
    device const GPlain& P = plain[plain_at[slot]];
#if defined(HALT) && HALT == 10
    worth[id] = float2(P.n_odd); return;
#endif
    GReady o;
    uint why = wave_lay(o, R, walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p);
    if (why != 0) {
        whys[id] = why;
        return;
    }
#if defined(HALT) && HALT == 11
    worth[id] = float2(o.over[o.nover % RSHOTS].on[o.nt[0] & 7] + o.hp[0] + o.hp[1] + o.zone[0] + o.zone[1] + o.turns[0] + o.turns[1]); return;
#endif
    thread const GReady* g = &o;
    const int n0 = o.nt[0], n1 = o.nt[1], nb1 = o.nb1;
    device const GTurn* ours = turns + o.turns[0], * theirs = turns + o.turns[1];
    device const uint2* e = ends + o.ends;
    bool odd = false;
    int lo = -FAR_OFF, hi = FAR_OFF, bi = 0, bj = 0;
    short2 u0[32], u1[32];
    for (int k = 0; k < o.nb0; k++) u0[k] = plain_worth(g, P.one[0][k], 0, odd);
    for (int k = 0; k < nb1; k++) u1[k] = plain_worth(g, P.one[1][k], 1, odd);
#if defined(HALT) && HALT == 12
    { int q = odd; for (int k = 0; k < o.nb0; k++) q += u0[k].x + u0[k].y; for (int k = 0; k < nb1; k++) q += u1[k].x + u1[k].y; worth[id] = float2(q); return; }
#endif
    // (a guess only: whoever wrote it last)
    int i = hint[slot], was = -1;
    if (i >= n0) i = 0;
    for (int go = 0; go < GOES; go++) {
        GTurn t = ours[i];
        const uint a = t.body, hits = t.shot < 0 ? 0 : mask_of(t), other = P.odd[a];
        int v = FAR_OFF, j = 0;
        for (int k = 0; k < n1; k++) {
            GTurn u = theirs[k];
            if (((other >> u.body) & 1) != 0) continue;
            int c = u0[a][u.shot >= 0 ? (mask_of(u) >> a) & 1 : 0] - u1[u.body][(hits >> u.body) & 1];
            if (c < v) { v = c; j = k; }
        }
        if (other != 0) {
            for (int k = 0; k < n1; k++) {
                while (k < n1 && ((other >> theirs[k].body) & 1) == 0) k++;
                if (k == n1) break;
                GTurn u = theirs[k];
                int c = cell_of(g, e[(int)a * nb1 + u.body], t, u, odd);
                if (c < v) { v = c; j = k; }
            }
        }
        lo = max(lo, v);
        if (lo == hi) break;
        was = i;
        GTurn u = theirs[j];
        const uint b = u.body, by = u.shot < 0 ? 0 : mask_of(u);
        v = -FAR_OFF;
        bool some = false;
        for (int k = 0; k < n0; k++) {
            GTurn s = ours[k];
            if (((P.odd[s.body] >> b) & 1) != 0) { some = true; continue; }
            int c = u0[s.body][(by >> s.body) & 1] - u1[b][s.shot >= 0 ? (mask_of(s) >> b) & 1 : 0];
            if (c > v) { v = c; i = k; }
        }
        if (some) {
            for (int k = 0; k < n0; k++) {
                while (k < n0 && ((P.odd[ours[k].body] >> b) & 1) == 0) k++;
                if (k == n0) break;
                GTurn s = ours[k];
                int c = cell_of(g, e[(int)s.body * nb1 + b], s, u, odd);
                if (c > v) { v = c; i = k; }
            }
        }
        if (v < hi) { hi = v; bi = i; bj = j; }
        if (lo == hi || i == was) break;
    }
    if (odd) {
        whys[id] = F_INPUT;
        return;
    }
    whys[id] = 0;
    worth[id] = float2(lo, hi);
    if (lo == hi) {
        hint[slot] = (ushort)i;
        return;
    }
#ifdef BYPAIRS
    bool small = o.nb0 * nb1 <= PAIRS && max(n0, n1) <= 64;
#else
    bool small = max(n0, n1) <= MOST;
#endif
    uint q = atomic_fetch_add_explicit(small ? &n.n_open : &n.n_wide, 1, memory_order_relaxed);
    if (q >= (small ? n.cap_open : n.cap_wide)) {
        whys[id] = F_NO_ROOM;
        return;
    }
    device GOpen& w = small ? open[q] : wide[q];
    w.game = id;
    w.lo = lo;
    w.hi = hi;
    w.i = (ushort)bi;
    w.j = (ushort)bj;
    w.g = o;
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
    ulong in = 0;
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
            if ((in >> i) & 1) continue;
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
                in &= ~(1ul << I[back]);
                I[back] = p;
            }
            in |= 1ul << p;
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
            in &= ~(1ul << I[back]);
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

// A game with every pair of its bodies laid out: the hp of ours without and with a shot that hits, and of theirs.
struct Pairs {
    thread const uchar4* val;
    thread const uint* hit0;        // whom each turn's shot hits, and its body
    thread const uint* hit1;
    thread const uchar* on0;
    thread const uchar* on1;
    int nb1, win;
    inline float side(uchar a, uchar b, uint hit) const thread {
        int h = hit != 0 ? b : a;
        return h > 0 ? h : -win;
    }
    inline float at(int i, int j) const thread {
        int a = on0[i], b = on1[j];
        uchar4 v = val[a * nb1 + b];
        return side(v.x, v.y, (hit1[j] >> a) & 1) - side(v.z, v.w, (hit0[i] >> b) & 1);
    }
};

kernel void wave_small(device float2* worth [[buffer(2)]],
                       device uint* whys [[buffer(5)]],
                       device const GTurn* turns [[buffer(9)]],
                       device const uint2* ends [[buffer(10)]],
                       device const GOpen* open [[buffer(12)]],
                       device Wave& count [[buffer(15)]],
                       uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_open, memory_order_relaxed), count.cap_open)) return;
    device const GOpen& w = open[id];
    GReady o = w.g;
    thread const GReady* g = &o;
    const int m = o.nt[0], n = o.nt[1], nb0 = o.nb0, nb1 = o.nb1;
    uint hit[2][64], any[2][32];
    uchar on[2][64];
    for (int z = 0; z < 2; z++) {
        device const GTurn* l = turns + o.turns[z];
        for (int i = 0; i < (z == 0 ? nb0 : nb1); i++) any[z][i] = 0;
        for (int i = 0; i < o.nt[z]; i++) {
            GTurn t = l[i];
            hit[z][i] = t.shot < 0 ? 0 : mask_of(t);
            on[z][i] = (uchar)t.body;
            any[z][t.body] |= hit[z][i];
        }
    }
#if defined(HALT) && HALT == 0
    { uint q = 0; for (int i = 0; i < 32; i++) q += any[0][i] + any[1][i]; worth[w.game] = float2(q); return; }
#endif
    device const uint2* e = ends + o.ends;
    uchar4 val[PAIRS];
    bool odd = false;
    for (int c = 0; c < nb0 * nb1; c++) {
        uint2 k = e[c];
        int us = left_of(g, k.x, k.y, 0, odd), them = left_of(g, k.y, k.x, 1, odd);
        val[c] = uchar4(us, max(us - g->hurt[(k.y & E_POWER) != 0 ? 1 : 0], 0), them, max(them - g->hurt[(k.x & E_POWER) != 0 ? 1 : 0], 0));
    }
    if (odd) {
        whys[w.game] = F_INPUT;
        return;
    }
#if defined(HALT) && HALT == 1
    { uint q = 0; for (int c = 0; c < nb0 * nb1; c++) q += as_type<uint>(val[c]); worth[w.game] = float2(q); return; }
#endif
    Pairs a{val, hit[0], hit[1], on[0], on[1], nb1, o.win};
    // what each turn is sure of, against every body of the other with its best shot at it
    float lo = w.lo, hi = w.hi, least = INFINITY, top = -INFINITY;
    for (int i = 0; i < m; i++) {
        float v = INFINITY;
        int b0 = on[0][i];
        for (int b = 0; b < nb1; b++) {
            uchar4 p = val[b0 * nb1 + b];
            v = min(v, a.side(p.x, p.y, (any[1][b] >> b0) & 1) - a.side(p.z, p.w, (hit[0][i] >> b) & 1));
        }
        lo = max(lo, v);
        least = min(least, v);
    }
    if (lo < hi) {
        for (int j = 0; j < n; j++) {
            float v = -INFINITY;
            int b1 = on[1][j];
            for (int b = 0; b < nb0; b++) {
                uchar4 p = val[b * nb1 + b1];
                v = max(v, a.side(p.x, p.y, (hit[1][j] >> b) & 1) - a.side(p.z, p.w, (any[0][b] >> b1) & 1));
            }
            hi = min(hi, v);
            top = max(top, v);
        }
    }
    if (lo == hi) {
        worth[w.game] = float2(lo, hi);
        return;
    }
#if defined(HALT) && HALT == 2
    { worth[w.game] = float2(lo, hi + least + top); return; }
#endif
    float2 v;
    uint steps;
    int bad = few<FEWK>(a, m, n, least, top, v, steps);
    v = float2(max(v.x, lo), min(v.y, hi));
    worth[w.game] = v;
    if (bad != 0 || !(v.y - v.x <= 1e-3f)) {
        whys[w.game] = F_CLAIM;
        atomic_fetch_add_explicit(&count.n_left, 1, memory_order_relaxed);
    }
}

// ---- a mix, from the turns in use alone
//
// The simplex of `few`, but no table is made: the cells of a row or a column are worked out when it comes into use
// and kept as long as it is (`R`, `C`). It begins with the turns that were in use in the last game on the same
// stand, which mostly are the right ones: then all there is to do is to check them against every other turn.
constant uint HINTS = (1u << 18) - 1;
#ifndef MIXK
#define MIXK 6
#endif
struct GHint { uchar k, row[7], pad, col[7]; };     // (which turns were in use; a guess only)

template <int K, int T>
inline void mix_game(device const GOpen& w, device float2* worth, device uint* whys, device const GTurn* turns, device const uint2* ends, device GHint* hints, device GOpen* more, device atomic_uint* n_more, uint cap_more, device atomic_uint* n_left) {
    GReady o = w.g;
    thread const GReady* g = &o;
    const int m = o.nt[0], n = o.nt[1], nb1 = o.nb1;
    device const GTurn* ours = turns + o.turns[0], * theirs = turns + o.turns[1];
    device const uint2* e = ends + o.ends;
    bool odd = false;
    // (its worth is between the two, so the scaled one between 1 and 2; cells may lie outside)
    const float low = w.lo, scale = 1.0f / max(w.hi - w.lo, 1);
    #define SCALED(c) fma((float)(c) - low, scale, 1.0f)
    short R[K][T], C[K][T], new_col[T];
    #define ROW(r, i) { GTurn t = ours[i]; device const uint2* at = e + (int)t.body * nb1; for (int j = 0; j < n; j++) { GTurn u = theirs[j]; R[r][j] = (short)cell_of(g, at[u.body], t, u, odd); } }
    #define COL(to, j) { GTurn u = theirs[j]; for (int i = 0; i < m; i++) { GTurn t = ours[i]; to[i] = (short)cell_of(g, e[(int)t.body * nb1 + u.body], t, u, odd); } }
    float inv[K * K];
    ushort I[K], J[K];
    float have[K], pay[K], d[K];
    int k = 0;
    ulong in = 0;
    GHint was = hints[o.ends & HINTS];
#ifndef NOHINT
    if (was.k > 0 && was.k <= min(K, 6)) {
        bool fits = true;
        for (int r = 0; r < was.k; r++) fits = fits && was.row[r] < m && was.col[r] < n;
        if (fits) {
            k = was.k;
            for (int r = 0; r < k; r++) { I[r] = was.row[r]; J[r] = was.col[r]; }
        }
    }
#endif
    for (int go = 0; go < 2; go++) {
        if (k == 0) { k = 1; I[0] = w.i; J[0] = w.j; }
        for (int r = 0; r < k; r++) { ROW(r, I[r]); COL(C[r], J[r]); }
        // the inverse of what they come to against each other
        float b[K * K];
        for (int r = 0; r < k; r++) for (int c = 0; c < k; c++) { b[r * K + c] = SCALED(R[r][J[c]]); inv[r * K + c] = r == c ? 1.0f : 0.0f; }
        bool good = true;
        for (int c = 0; c < k; c++) {
            int p = c;
            for (int r = c + 1; r < k; r++) if (abs(b[r * K + c]) > abs(b[p * K + c])) p = r;
            if (!(abs(b[p * K + c]) > 1e-4f)) { good = false; break; }
            const float f = 1.0f / b[p * K + c];
            for (int l = 0; l < k; l++) {
                const float v = b[p * K + l] * f, u = inv[p * K + l] * f;
                b[p * K + l] = b[c * K + l]; inv[p * K + l] = inv[c * K + l];
                b[c * K + l] = v; inv[c * K + l] = u;
            }
            for (int r = 0; r < k; r++) {
                if (r == c) continue;
                const float v = b[r * K + c];
                for (int l = 0; l < k; l++) { b[r * K + l] = fma(-v, b[c * K + l], b[r * K + l]); inv[r * K + l] = fma(-v, inv[c * K + l], inv[r * K + l]); }
            }
        }
        in = 0;
        for (int r = 0; r < k; r++) in |= 1ul << I[r];
        // (they have to be able to go on: nobody plays a turn less than never, and no other of our turns does better already than what theirs leave)
        if (good) {
            for (int r = 0; r < k; r++) { float v = 0, u = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], limit_at(I[c]), v); u += inv[c * K + r]; } have[r] = v; pay[r] = u; good = good && v > -1e-6f; }
            for (int i = 0; i < m; i++) {
                if ((in >> i) & 1) continue;
                float v = limit_at(i);
                for (int r = 0; r < k; r++) v = fma(-SCALED(C[r][i]), have[r], v);
                good = good && v > -1e-5f;
            }
        }
        if (good) break;
        k = 0;
    }
    bool full = false;
    int steps = 0;
    for (; steps < 48; steps++) {
        float best = -1e-6f; int q = -1, back = -1;
        for (int j = 0; j < n; j++) {
            float v = -1;
            for (int r = 0; r < k; r++) v = fma(pay[r], SCALED(R[r][j]), v);
            if (v < best) { best = v; q = j; }
        }
        for (int r = 0; r < k; r++) if (pay[r] < best) { best = pay[r]; back = r; }
        if (q < 0 && back < 0) break;
        if (back >= 0) q = -1;
        if (q >= 0) COL(new_col, q);
        for (int r = 0; r < k; r++) {
            float v = 0;
            if (q >= 0) for (int c = 0; c < k; c++) v = fma(inv[r * K + c], SCALED(new_col[I[c]]), v);
            else v = inv[r * K + back];
            d[r] = v;
        }
        float ratio = INFINITY, ep = 0; int p = -1, r_ = -1;
        for (int r = 0; r < k; r++) if (d[r] > 1e-5f) { const float v = max(have[r], 0.0f) / d[r]; if (v < ratio) { ratio = v; r_ = r; } }
        for (int i = 0; i < m; i++) {
            if ((in >> i) & 1) continue;
            float v = q >= 0 ? SCALED(new_col[i]) : 0, u = limit_at(i);
            for (int r = 0; r < k; r++) { const float c = SCALED(C[r][i]); v = fma(-c, d[r], v); u = fma(-c, have[r], u); }
            if (v > 1e-5f) { u = max(u, 0.0f) / v; if (u < ratio) { ratio = u; p = i; ep = v; } }
        }
        if (p < 0 && r_ < 0) break;
        if (p >= 0) {
            float h[K];
            if (q >= 0 && k == K) { full = true; break; }
            const int to = q >= 0 ? k : back;
            // (the row that goes is needed no more once `h` is known)
            float bp[K];
            for (int r = 0; r < k; r++) bp[r] = SCALED(C[r][p]);
            for (int c = 0; c < k; c++) { float v = 0; for (int r = 0; r < k; r++) v = fma(bp[r], inv[r * K + c], v); h[c] = v; }
            ROW(to, p);
            if (q >= 0) {
                const float f = 1.0f / ep;
                for (int r = 0; r < k; r++) for (int c = 0; c < k; c++) inv[r * K + c] = fma(d[r] * f, h[c], inv[r * K + c]);
                for (int r = 0; r < k; r++) { inv[r * K + k] = -d[r] * f; inv[k * K + r] = -h[r] * f; }
                inv[k * K + k] = f;
                I[k] = p; J[k] = q;
                for (int i = 0; i < m; i++) C[k][i] = new_col[i];
                k++;
            } else {
                const float f = 1.0f / h[back];
                for (int r = 0; r < k; r++) {
                    const float v = inv[r * K + back] * f;
                    for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-h[c], v, inv[r * K + c]);
                    inv[r * K + back] = v;
                }
                in &= ~(1ul << I[back]);
                I[back] = p;
            }
            in |= 1ul << p;
        } else if (q >= 0) {
            const float f = 1.0f / d[r_];
            for (int c = 0; c < k; c++) {
                const float v = inv[r_ * K + c] * f;
                for (int r = 0; r < k; r++) if (r != r_) inv[r * K + c] = fma(-d[r], v, inv[r * K + c]);
                inv[r_ * K + c] = v;
            }
            J[r_] = q;
            for (int i = 0; i < m; i++) C[r_][i] = new_col[i];
        } else {
            const float f = 1.0f / inv[r_ * K + back];
            for (int r = 0; r < k; r++) if (r != r_) {
                const float v = inv[r * K + back] * f;
                for (int c = 0; c < k; c++) if (c != back) inv[r * K + c] = fma(-v, inv[r_ * K + c], inv[r * K + c]);
            }
            in &= ~(1ul << I[back]);
            k--;
            for (int c = 0; c <= k; c++) inv[r_ * K + c] = inv[k * K + c];
            for (int r = 0; r < k; r++) inv[r * K + back] = inv[r * K + k];
            I[back] = I[k]; J[r_] = J[k];
            for (int j = 0; j < n; j++) R[back][j] = R[k][j];
            for (int i = 0; i < m; i++) C[r_][i] = C[k][i];
        }
        for (int r = 0; r < k; r++) { float v = 0, u = 0; for (int c = 0; c < k; c++) { v = fma(inv[r * K + c], limit_at(I[c]), v); u += inv[c * K + r]; } have[r] = v; pay[r] = u; }
    }
    if (odd) {
        whys[w.game] = F_INPUT;
        return;
    }
    for (int r = 0; r < k; r++) { float v = 0; for (int c = 0; c < k; c++) v += inv[r * K + c]; have[r] = max(v, 0.0f); pay[r] = max(pay[r], 0.0f); }
    float sx = 0, sy = 0, lo = INFINITY, hi = -INFINITY;
    int far = 1;
    for (int r = 0; r < k; r++) { sx += pay[r]; sy += have[r]; }
    for (int j = 0; j < n; j++) { float v = 0; for (int r = 0; r < k; r++) { const int c = R[r][j] - w.lo; far = max(far, abs(c)); v = fma(pay[r], (float)c, v); } lo = min(lo, v); }
    for (int i = 0; i < m; i++) { float v = 0; for (int r = 0; r < k; r++) { const int c = C[r][i] - w.lo; far = max(far, abs(c)); v = fma(have[r], (float)c, v); } hi = max(hi, v); }
    // (every rounding against it: k + 1 in the sum, k in the shares', two more here, of what is no larger than `far`)
    const float err = (2 * k + 6) * ULP24 * (far + abs(low));
    float2 v = float2(max(lo / sx + low - err, low), min(hi / sy + low + err, (float)w.hi));
    if (!full && v.y - v.x <= 1e-3f) {
        worth[w.game] = v;
        GHint h{};
        if (k <= 6) {
            h.k = (uchar)k;
            for (int r = 0; r < k; r++) { h.row[r] = (uchar)I[r]; h.col[r] = (uchar)J[r]; }
            hints[o.ends & HINTS] = h;
        }
        return;
    }
    // once more with more room, or it is left to the CPU
    if (cap_more != 0) {
        uint at = atomic_fetch_add_explicit(n_more, 1, memory_order_relaxed);
        if (at < cap_more) { more[at] = w; return; }
    }
    worth[w.game] = v;
    whys[w.game] = full ? F_MANY : F_CLAIM;
    atomic_fetch_add_explicit(n_left, 1, memory_order_relaxed);
}

kernel void wave_mix(device float2* worth [[buffer(2)]],
                     device uint* whys [[buffer(5)]],
                     device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* open [[buffer(12)]],
                     device GOpen* wide [[buffer(13)]],
                     device Wave& count [[buffer(15)]],
                     device GHint* hints [[buffer(16)]],
                     uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_open, memory_order_relaxed), count.cap_open)) return;
    mix_game<MIXK, MOST>(open[id], worth, whys, turns, ends, hints, wide, &count.n_wide, count.cap_wide, &count.n_left);
}
// (after it: `wave_groups` has to say again how many there are)
kernel void wave_few(device float2* worth [[buffer(2)]],
                     device uint* whys [[buffer(5)]],
                     device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* wide [[buffer(13)]],
                     device GOpen* none [[buffer(12)]],
                     device Wave& count [[buffer(15)]],
                     device GHint* hints [[buffer(16)]],
                     uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_wide, memory_order_relaxed), count.cap_wide)) return;
    mix_game<14, 64>(wide[id], worth, whys, turns, ends, hints, none, &count.n_open, 0, &count.n_left);
}

constant int WM = 16;
kernel void wave_lane(device float2* worth [[buffer(2)]],
                      device uint* whys [[buffer(5)]],
                      device const GTurn* turns [[buffer(9)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GOpen* open [[buffer(12)]],
                      device Wave& count [[buffer(15)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= min(atomic_load_explicit(&count.n_open, memory_order_relaxed), count.cap_open)) return;
    device const GOpen& w = open[id];
    GReady o = w.g;
    thread const GReady* g = &o;
    const int m = o.nt[0], n = o.nt[1], nb1 = o.nb1, by = WM + 1;
    device const GTurn* ours = turns + o.turns[0], * theirs = turns + o.turns[1];
    device const uint2* e = ends + o.ends;
    float t[(WM + 1) * (WM + 1)];
    short a[WM * WM];
    uchar row[WM], col[WM];
    bool odd = false;
    int least = FAR_OFF, top = -FAR_OFF;
    for (int i = 0; i < m; i++) {
        GTurn s = ours[i];
        device const uint2* r = e + (int)s.body * nb1;
        for (int j = 0; j < n; j++) {
            GTurn u = theirs[j];
            int c = cell_of(g, r[u.body], s, u, odd);
            a[i * WM + j] = (short)c;
            least = min(least, c);
            top = max(top, c);
        }
    }
    if (odd) {
        whys[w.game] = F_INPUT;
        return;
    }
    // (all the same: sure, and the table would be of nothing)
    const float low = least, scale = top > least ? 1.0f / (top - least) : 1.0f;
    for (int i = 0; i < m; i++) {
        for (int j = 0; j < n; j++) t[i * by + j] = fma((float)(a[i * WM + j] - least), scale, 1.0f);
        t[i * by + n] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
        row[i] = 128 + i;
    }
    for (int j = 0; j < n; j++) { t[m * by + j] = -1.0f; col[j] = j; }
    t[m * by + n] = 0.0f;
    for (int steps = 0; steps < 48; steps++) {
        int q = -1, p = -1;
        float best = -1e-6f;
        for (int j = 0; j < n; j++) { float v = t[m * by + j]; if (v < best) { best = v; q = j; } }
        if (q < 0) break;
        float ratio = INFINITY;
        for (int i = 0; i < m; i++) {
            float v = t[i * by + q];
            if (v > 1e-5f) {
                float r = max(t[i * by + n], 0.0f) / v;
                if (r < ratio) { ratio = r; p = i; }
            }
        }
        if (p < 0) break;
        const float inv = 1.0f / t[p * by + q];
        for (int j = 0; j <= n; j++) t[p * by + j] *= inv;
        for (int i = 0; i <= m; i++) {
            if (i == p) continue;
            const float f = t[i * by + q];
            t[i * by + q] = 0.0f;
            for (int j = 0; j <= n; j++) t[i * by + j] = fma(-f, t[p * by + j], t[i * by + j]);
            t[i * by + q] = -f * inv;
        }
        t[p * by + q] = inv;
        const uchar s = row[p]; row[p] = col[q]; col[q] = s;
    }
    float x[WM], y[WM], up[WM], sx = 0, sy = 0;
    int kx = 0, ky = 0;
    for (int i = 0; i < m; i++) x[i] = 0;
    for (int j = 0; j < n; j++) { y[j] = 0; up[j] = 0; }
    for (int i = 0; i < m; i++) if (row[i] < 128) { float v = max(t[i * by + n], 0.0f); y[row[i]] = v; sy += v; ky += v > 0; }
    for (int j = 0; j < n; j++) if (col[j] >= 128) { float v = max(t[m * by + j], 0.0f); x[col[j] - 128] = v; sx += v; kx += v > 0; }
    float lo = INFINITY, hi = -INFINITY;
    for (int i = 0; i < m; i++) {
        float s = 0;
        for (int j = 0; j < n; j++) {
            float v = a[i * WM + j] - least;
            s = fma(y[j], v, s);
            up[j] = fma(x[i], v, up[j]);
        }
        hi = max(hi, s);
    }
    for (int j = 0; j < n; j++) lo = min(lo, up[j]);
    lo = max(mix_down(lo, sx, kx, low), (float)w.lo);
    hi = min(mix_up(hi, sy, ky, low), (float)w.hi);
    worth[w.game] = float2(lo, hi);
    if (!(hi - lo <= 1e-3f)) {
        whys[w.game] = F_CLAIM;
        atomic_fetch_add_explicit(&count.n_left, 1, memory_order_relaxed);
    }
}
