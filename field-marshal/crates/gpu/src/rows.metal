// ---------------------------------------------------------------- a whole wave of last ticks at once
//
// In: a list of states (`which`, each once), who asks and in which world (`world_x`, as in `GNode`), their shots'
// tiles (`ways_make`) and the stands (`stands_put`). Out: for each two numbers that its worth lies between, as the
// lead of who asks after the tick, a kill counted as `GRules::kill` says; and why not, where the CPU has to.
//
// `wave_look`: which game it is, once everything that cannot matter is left out, and its place in the table of the known;
// `wave_sure`, `wave_mix`: those that are new; `wave_tell`: everybody's worth. Before them `plain_make`, for new stands.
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
    uchar pack, most, pad[2];
    uint plain;                     // where what its bodies come to is
    GOver over[RSHOTS];
};
static_assert(sizeof(GReady) == 44 + 16 * RSHOTS, "GReady");
struct GOpen {                      // a game that needs a mix
    uint game;                      // its place among the known
    int lo, hi, shift;              // what its worth is between; what goes off it for its place
    GReady g;
};
struct Wave {
    uint n;                         // how many are asked for
    uint cap_new, cap_open, cap_wide, known_mask;
    atomic_uint n_new, n_open, n_wide, n_left;
    uint g_all[3], g_new[3], g_open[3], g_wide[3];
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

constant uint E_OTHER = 1u << 29;   // (in `one`: the other has power)
constant uint PHEAD = 13;
constant int BODS = 40;             // bodies a side, at the most
struct Plain {
    device const uint* w;
    uint nb0, nb1;
    inline ulong two(uint at) const thread { return (ulong)w[at] | (ulong)w[at + 1] << 32; }
    inline ulong odd_ours() const thread { return two(0); }
    inline ulong odd_theirs() const thread { return two(2); }
    inline uint reach(uint z, uint i) const thread { return w[4 + 3 * z + i]; }
    inline char4 box(uint z) const thread { return as_type<char4>(w[10 + z]); }
    inline uint lost(uint z) const thread { return (w[12] >> (8 * z)) & 255; }
    inline bool packs(uint z) const thread { return ((w[12] >> (16 + z)) & 1) != 0; }
    inline uint one(uint z, uint a) const thread { return w[PHEAD + (z == 0 ? a : nb0 + a)]; }
    inline ulong by(uint z, uint a) const thread { return two(PHEAD + nb0 + nb1 + 2 * (z == 0 ? a : nb0 + a)); }
    inline ulong odd(uint a) const thread { return two(PHEAD + 3 * (nb0 + nb1) + 2 * a); }
};

// Lays what differs from game to game over the stand. 0, or why it cannot be played here.
inline uint wave_lay(thread GReady& o, constant GRules& R, device const uchar* walls, device const uchar* los, device const GState& s, device const GWay* ways, uint x, GStand p, Plain P) {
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
                int dx = w.on[2 * i] - f.px + NEAR, dy = w.on[2 * i + 1] - f.py + NEAR;
                if (dx < 0 || dy < 0 || dx >= NEARS || dy >= NEARS) continue;
                uint at = (uint)(dy * NEARS + dx);
                v.on[at >> 5] |= 1u << (at & 31);
            }
            // (where nobody of that side can end it does not matter)
            uint any = 0;
            for (uint i = 0; i < 3; i++) any |= v.on[i] &= P.reach(z, i);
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
            for (int py = max(max(b.py - b.radius, f.py - NEAR), 0); py <= min(min(b.py + b.radius, f.py + NEAR), R.h - 1); py++) {
                for (int px = max(max(b.px - b.radius, f.px - NEAR), 0); px <= min(min(b.px + b.radius, f.px + NEAR), R.w - 1); px++) {
                    if (walls[R.walls_off + py * R.w + px] != 0) continue;
                    if ((b.px != px || b.py != py) && los[R.los_off + (b.py * R.w + b.px) * LOSS * LOSS + (py - b.py + LOSR) * LOSS + (px - b.px + LOSR)] == 0) continue;
                    uint at = (uint)((py - f.py + NEAR) * NEARS + px - f.px + NEAR);
                    v.on[at >> 5] |= 1u << (at & 31);
                }
            }
            for (uint i = 0; i < 3; i++) v.on[i] &= P.reach(z, i);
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
// In `plain`, from `plain_at[slot of the stand]`, 32-bit words: odd bodies of ours (2), of theirs (2); the tiles ours
// can be hit on (3), theirs (3); how far each gets, left, right, up, down (1 each); the most they lose (8 bits each) and
// whether they get to a pack (bits 16, 17); one of each of ours, of theirs; by of each of ours (2 each), of theirs; odd
// of each of ours (2 each).
inline uint plain_words(uint nb0, uint nb1) { return PHEAD + 3 * (nb0 + nb1) + 2 * nb0; }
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
    // where they get to
    uint reach[2][3] = {{0, 0, 0}, {0, 0, 0}}, lost[2] = {0, 0}, packs = 0;
    int4 box[2] = {int4(0), int4(0)};
    for (uint c = 0; c < nb[0] * nb[1]; c++) {
        for (uint z = 0; z < 2; z++) {
            uint v = z == 0 ? e[c].x : e[c].y;
            int2 to = went_to(v);
            box[z] = int4(min(box[z].x, to.x), max(box[z].y, to.x), min(box[z].z, to.y), max(box[z].w, to.y));
            lost[z] = max(lost[z], v & 255);
            if ((v & (3u << 8 | E_LATE)) != 0) packs |= 1u << z;
            if ((v & E_DASH) != 0) continue;
            if (max(abs(to.x), abs(to.y)) > NEAR) return;
            uint i = (uint)((to.y + NEAR) * NEARS + to.x + NEAR);
            reach[z][i >> 5] |= 1u << (i & 31);
        }
    }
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
            o[PHEAD + (z == 0 ? a : nb[0] + a)] = best;
            hits[z][a] = 0;
        }
        device const GTurn* l = turns + ((uint)((z == 0 ? s.b : s.c) >> 24) & 0xFFFFFF);
        for (uint i = 0; i < nt[z]; i++) if (l[i].shot >= 0) hits[z][l[i].body] |= mask_of(l[i]);
    }
    for (uint z = 0; z < 2; z++) {
        for (uint a = 0; a < nb[z]; a++) {
            ulong m = 0;
            if (a < 32) for (uint b = 0; b < nb[1 - z]; b++) m |= (ulong)((hits[1 - z][b] >> a) & 1) << b;
            uint to = PHEAD + nb[0] + nb[1] + 2 * (z == 0 ? a : nb[0] + a);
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
        uint to = PHEAD + 3 * (nb[0] + nb[1]) + 2 * a;
        o[to] = (uint)m;
        o[to + 1] = (uint)(m >> 32);
        if (m != 0) ours |= 1ul << a;
        theirs |= m;
    }
    for (uint z = 0; z < 2; z++) {
        for (uint i = 0; i < 3; i++) o[4 + 3 * z + i] = reach[z][i];
        o[10 + z] = as_type<uint>(char4(box[z]));
    }
    o[12] = lost[0] | lost[1] << 8 | packs << 16;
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
// ---- each game once
//
// Most last ticks of a wave are the same game: shots that come down where nobody can be, a zone that reaches nobody,
// hp where nobody can die. What is left (`Known::tag`, `more`) is looked up in a table that stays from wave to wave, and
// only what is not there is solved, by the first that asks. A worth is kept without the hp of a side that cannot die.
struct Known {
    atomic_uint tag, more;          // the key (tag 0: free); `more` is written after it
    float lo, hi;                   // (lo > hi: not known yet, or not to be had here: see `why`)
};
struct Asked {                      // what a last tick is waiting for
    uint at, more;                  // its place, and the second half of its key
    int shift;                      // what to add to the worth there
};
constant uint KNOWN_TRIES = 32;
inline ulong stir(ulong a, ulong b) {
    a = (a ^ b) * 0x9E3779B97F4A7C15UL;
    a = (a ^ (a >> 32)) * 0xD6E8FEB86659FD93UL;
    return a ^ (a >> 32);
}

kernel void wave_begin(device Wave& n [[buffer(15)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_all, n.n);
    atomic_store_explicit(&n.n_new, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_open, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_wide, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_left, 0, memory_order_relaxed);
}

kernel void wave_look(constant GRules* worlds [[buffer(0)]],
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
                      device Wave& n [[buffer(15)]],
                      device Asked* asked [[buffer(16)]],
                      device const uint* plain [[buffer(17)]],
                      device const uint* plain_at [[buffer(18)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= n.n) return;
    uint m = which[id], wx = world_x[m];
    constant GRules& R = worlds[wx & 127];
    ulong key = wave_key(R, states[m], wx);
    GStand p;
    uint slot;
    asked[id].at = NONE32;
    if (!stand_slot_find(stands, STAND_MASK, key, p, slot) || plain_at[slot] == NONE32) {
        whys[id] = F_NO_ROOM;
        return;
    }
    GReady o;
    o.plain = plain_at[slot];
    o.nb0 = (uchar)(p.a >> 32);
    o.nb1 = (uchar)(p.a >> 40);
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    uint why = wave_lay(o, R, walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p, P);
    if (why != 0) {
        whys[id] = why;
        return;
    }
    // what matters of it
    ulong shots = 0;
    uint most[2] = {0, 0};
    for (int j = 0; j < o.nover; j++) {
        thread const GOver& v = o.over[j];
        shots += stir((ulong)v.on[0] | (ulong)v.on[1] << 32, (ulong)v.on[2] | (ulong)v.d << 32 | (ulong)v.p << 40 | (ulong)(v.side + 1) << 48);
        most[v.side] += max(v.d, v.p);
    }
    int shift = 0;
    ulong k = stir(key, shots);
    for (uint z = 0; z < 2; z++) {
        int4 b = int4(P.box(z));
        int2 at = int2(o.from[2 * z], o.from[2 * z + 1]);
        bool out = max(max(abs(at.x + b.x), abs(at.x + b.y)), max(abs(at.y + b.z), abs(at.y + b.w))) > o.radius;
        uint lost = most[z] + P.lost(z) + max(o.hurt[0], o.hurt[1]) + (out ? o.zone[z] : 0);
        bool lives = o.hp[z] > lost && !P.packs(z);
        if (lives) shift += z == 0 ? o.hp[z] : -(int)o.hp[z];
        k = stir(k, (lives ? 0 : (ulong)o.hp[z] + 1) | (out ? (ulong)(ushort)o.radius << 16 | (ulong)o.zone[z] << 32 | 1ul << 48 : 0));
    }
    const uint tag = max((uint)(k >> 32), 1u), more = max((uint)k, 1u);
    whys[id] = 0;
    asked[id].more = more;
    asked[id].shift = shift;
    uint at = (uint)(k >> 20) & n.known_mask;
    for (uint go = 0; go < KNOWN_TRIES; go++, at = (at + 1) & n.known_mask) {
        device Known& t = known[at];
        uint was = atomic_load_explicit(&t.tag, memory_order_relaxed);
        while (was == 0) {
            if (!atomic_compare_exchange_weak_explicit(&t.tag, &was, tag, memory_order_relaxed, memory_order_relaxed)) continue;
            // ours to solve
            atomic_store_explicit(&t.more, more, memory_order_relaxed);
            asked[id].at = at;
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
        // (0: it is being written; `wave_tell` looks again)
        uint other = atomic_load_explicit(&t.more, memory_order_relaxed);
        if (other != more && other != 0) continue;
        asked[id].at = at;
        return;
    }
    whys[id] = F_NO_ROOM;
}

// What everybody waited for.
kernel void wave_tell(device float2* worth [[buffer(2)]],
                      device uint* whys [[buffer(5)]],
                      device Known* known [[buffer(14)]],
                      device Wave& n [[buffer(15)]],
                      device const Asked* asked [[buffer(16)]],
                      uint id [[thread_position_in_grid]]) {
    if (id >= n.n || asked[id].at == NONE32) return;
    Asked a = asked[id];
    device const Known& t = known[a.at];
    float lo = t.lo, hi = t.hi;
    if (atomic_load_explicit(&known[a.at].more, memory_order_relaxed) != a.more || !(lo <= hi)) {
        // (bits 24 and up: how it was left, -hi)
        whys[id] = F_CLAIM | (lo == 1 && hi <= 0 ? (uint)(-hi) << 24 : 1u << 31);
        atomic_fetch_add_explicit(&n.n_left, 1, memory_order_relaxed);
        return;
    }
    // (whole numbers stay exact; of the others the sum is off by half of its last place at most)
    float2 v = float2(lo, hi) + (float)a.shift;
    if (lo != hi) v += float2(-1, 1) * ULP24 * 2 * abs(v);
    worth[id] = v;
}

kernel void wave_groups(device Wave& n [[buffer(15)]], uint gid [[thread_position_in_grid]]) {
    groups(n.g_new, min(atomic_load_explicit(&n.n_new, memory_order_relaxed), n.cap_new));
    // (a group each)
    n.g_open[0] = min(atomic_load_explicit(&n.n_open, memory_order_relaxed), n.cap_open);
    n.g_open[1] = 1;
    n.g_open[2] = 1;
}

// 1. The best answer to a turn, the best to that, and so on (a lane a game): what a turn is sure of against every
// answer is a floor, what an answer leaves at most a ceiling. Where they meet the game is done.
#ifndef GOES
#define GOES 3
#endif
kernel void wave_sure(device const GTurn* turns [[buffer(9)]],
                      device const uint2* ends [[buffer(10)]],
                      device const GOpen* fresh [[buffer(12)]],
                      device GOpen* open [[buffer(13)]],
                      device Known* known [[buffer(14)]],
                      device Wave& n [[buffer(15)]],
                      device const uint* plain [[buffer(17)]],
                      uint id [[thread_position_in_grid]]) {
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
    const ulong rows = P.odd_ours(), cols = P.odd_theirs();
    int i = 0, was = -1;
    for (int go = 0; go < GOES; go++) {
        GTurn t = ours[i];
        const uint a = t.body, hits = t.shot < 0 ? 0 : mask_of(t);
        const ulong other = ((rows >> a) & 1) != 0 ? P.odd(a) : 0;
        int v = FAR_OFF, j = 0;
        for (int k = 0; k < n1; k++) {
            GTurn u = theirs[k];
            int c = u0[a][u.shot >= 0 && a < 32 ? (mask_of(u) >> a) & 1 : 0] - u1[u.body][u.body < 32 ? (hits >> u.body) & 1 : 0];
            if (c < v && ((other >> u.body) & 1) == 0) { v = c; j = k; }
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
        const bool some = ((cols >> b) & 1) != 0;
        v = -FAR_OFF;
        for (int k = 0; k < n0; k++) {
            GTurn s = ours[k];
            int c = u0[s.body][s.body < 32 ? (by >> s.body) & 1 : 0] - u1[b][s.shot >= 0 && b < 32 ? (mask_of(s) >> b) & 1 : 0];
            if (c > v && !(some && ((P.odd(s.body) >> b) & 1) != 0)) { v = c; i = k; }
        }
        if (some) {
            for (int k = 0; k < n0; k++) {
                while (k < n0 && ((P.odd(ours[k].body) >> b) & 1) == 0) k++;
                if (k == n0) break;
                GTurn s = ours[k];
                int c = cell_of(g, e[(int)s.body * nb1 + b], s, u, odd);
                if (c > v) { v = c; i = k; }
            }
        }
        hi = min(hi, v);
        if (lo == hi || i == was) break;
    }
    if (odd) return;        // (the CPU's: its place says so)
    if (lo == hi) {
        device Known& t = known[fresh[id].game];
        t.lo = lo - fresh[id].shift;
        t.hi = lo - fresh[id].shift;
        return;
    }
    uint q = atomic_fetch_add_explicit(&n.n_open, 1, memory_order_relaxed);
    if (q >= n.cap_open) return;
    open[q] = fresh[id];
    open[q].lo = lo;
    open[q].hi = hi;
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
template <int K, typename C>
inline int few(thread const C& a, int m, int n, float low, float top, float nudge, float from, uint lane, thread float2& out) {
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
    return full ? 1 : 0;
}

// 2. The others, 32 lanes a game (there are few, and each is much work): the odd pairs too, what every turn is sure
// of, and a mix where that is not enough. All lanes know the same but for the turns each one looks at.
constant int TURNS = 128, ODDS = 640;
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
    inline float at(int i, int j) const thread {
        const int a = t->on[0][i], b = t->on[1][j];
        const uint h0 = a < 32 ? (t->hit[1][j] >> a) & 1 : 0, h1 = b < 32 ? (t->hit[0][i] >> b) & 1 : 0;
        const ulong odd = t->odd[a];
        if (((odd >> b) & 1) == 0) return t->u[0][a][h0] - t->u[1][b][h1];
        const short4 v = t->val[t->first[a] + popcount(odd & ((1ul << b) - 1))];
        return v[h0] - v[2 + h1];
    }
};
kernel void wave_mix(device const GTurn* turns [[buffer(9)]],
                     device const uint2* ends [[buffer(10)]],
                     device const GOpen* open [[buffer(13)]],
                     device Known* known [[buffer(14)]],
                     device const uint* plain [[buffer(17)]],
                     uint id [[threadgroup_position_in_grid]],
                     uint lane [[thread_index_in_simdgroup]]) {
    threadgroup Table T;
    device const GOpen& w = open[id];
    GReady o = w.g;
    thread const GReady* g = &o;
    const Plain P{plain + o.plain, o.nb0, o.nb1};
    const int m = o.nt[0], n = o.nt[1];
    device Known& to = known[w.game];
    if (m > TURNS || n > TURNS) {
        if (lane == 0) to.hi = -1;
        return;
    }
    bool bad = false;
    for (int z = 0; z < 2; z++) {
        for (int k = (int)lane; k < (z == 0 ? o.nb0 : o.nb1); k += 32) T.u[z][k] = plain_worth(g, P.one(z, k), z, bad);
        device const GTurn* l = turns + o.turns[z];
        for (int i = (int)lane; i < o.nt[z]; i += 32) {
            GTurn t = l[i];
            T.hit[z][i] = t.shot < 0 ? 0 : mask_of(t);
            T.on[z][i] = (uchar)t.body;
        }
    }
    uchar2 mine[ODDS / 32];
    int c = 0, has = 0;
    ulong rows = P.odd_ours();
    for (int a = 0; a < o.nb0; a++) {
        ulong q = ((rows >> a) & 1) != 0 ? P.odd(a) : 0;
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
    if (c > ODDS) {
        if (lane == 0) to.hi = -2;
        return;
    }
    device const uint2* e = ends + o.ends;
    for (int k = 0; k < has; k++) {
        const uint2 v = e[(int)mine[k].x * o.nb1 + mine[k].y];
        const int us = left_of(g, v.x, v.y, 0, bad), them = left_of(g, v.y, v.x, 1, bad);
        T.val[k * 32 + (int)lane] = short4(worth_of(us, g->win), worth_of(us - g->hurt[(v.y & E_POWER) != 0 ? 1 : 0], g->win), worth_of(them, g->win), worth_of(them - g->hurt[(v.x & E_POWER) != 0 ? 1 : 0], g->win));
    }
    threadgroup_barrier(mem_flags::mem_threadgroup);
    if (simd_any(bad)) {
        if (lane == 0) to.hi = -3;
        return;
    }
    const Laid A{&T};
    // what each turn is sure of, the least and the most
    float lo = -INFINITY, hi = INFINITY, least = INFINITY, top = -INFINITY;
    for (int i = (int)lane; i < m; i += 32) {
        float v = INFINITY;
        for (int j = 0; j < n; j++) v = min(v, A.at(i, j));
        lo = max(lo, v);
        least = min(least, v);
    }
    lo = simd_max(lo);
    least = simd_min(least);
    for (int j = (int)lane; j < n; j += 32) {
        float v = -INFINITY;
        for (int i = 0; i < m; i++) v = max(v, A.at(i, j));
        hi = min(hi, v);
        top = max(top, v);
    }
    hi = simd_min(hi);
    top = simd_max(top);
    if (lo == hi) {
        if (lane == 0) {
            to.lo = lo - w.shift;
            to.hi = lo - w.shift;
        }
        return;
    }
    // (a tiny difference between the turns' limits keeps the steps from going round; with another one what went wrong mostly goes right)
    #ifndef NUDGES
#define NUDGES 1e-4f, 1e-5f, 3e-5f, 3e-6f
#endif
    const float nudges[4] = {NUDGES};
    float2 v = float2(lo, hi);
    int left = 0;
    for (int go = 0; go < 4 && !(v.y - v.x <= 1e-3f); go++) {
        float2 u;
        left = 4 + go * 2 + few<16>(A, m, n, least, top, nudges[go], 0.1f + 0.37f * go, lane, u);
        // (each bound holds on its own)
        v = float2(max(v.x, u.x), min(v.y, u.y));
    }
    if (lane != 0) return;
    if (!(v.y - v.x <= 1e-3f)) {
        to.hi = -left;
#if defined(HALT) && HALT == 20
        to.lo = v.x - w.shift; to.hi = v.y - w.shift;
#endif
        return;
    }
    v -= (float)w.shift;
    v += float2(-1, 1) * ULP24 * 2 * (abs(v) + abs((float)w.shift));
    to.lo = v.x;
    to.hi = v.y;
}
