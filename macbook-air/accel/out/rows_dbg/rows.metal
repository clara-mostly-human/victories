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
constant short CELL_BAD = -32768;
struct GOver {                      // a shot in the air, or frost that goes off
    uchar d, p;                     // what it takes, and with power
    ushort side;                    // whom it can hit
    uint on[8];                     // the tiles it is on, of 15 by 15 around where that one stands
};
struct GReady {
    uint ends;                      // its pairs of bodies
    uint turns[2];
    ushort nt[2];
    uchar nb1, nover, over0, spare; // their bodies; shots over it, the first `over0` of them over us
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
    uint at;                        // where its cells go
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
                      uint id [[thread_position_in_grid]]) {
    uint m = which[id], wx = world_x[m];
    constant GRules& R = worlds[wx & 127];
    ulong key = wave_key(R, states[m], wx);
    GStand p;
    if (!stand_find(stands, STAND_MASK, key, p)) {
        whys[id] = F_NO_ROOM;
        return;
    }
    GReady o;
    uint why = wave_lay(o, R, walls, los, states[m], ways + (ulong)m * GP, (wx >> 8) & 1, p);
    if (why != 0) {
        whys[id] = why;
        return;
    }
    thread const GReady* g = &o;
    const int n0 = o.nt[0], n1 = o.nt[1], nb1 = o.nb1;
    device const GTurn* ours = turns + o.turns[0], * theirs = turns + o.turns[1];
    device const uint2* e = ends + o.ends;
    bool odd = false;
    int lo = -FAR_OFF, hi = FAR_OFF;
    // (a guess only: whoever wrote it last)
    uint slot = stand_slot(key) & STAND_MASK;
    int i = hint[slot], was = -1;
    if (i >= n0) i = 0;
    for (int go = 0; go < GOES; go++) {
        GTurn t = ours[i];
        int v = FAR_OFF, j = 0;
        device const uint2* row = e + (int)t.body * nb1;
        for (int k = 0; k < n1; k++) {
            GTurn u = theirs[k];
            int c = cell_of(g, row[u.body], t, u, odd);
            if (c < v) { v = c; j = k; }
        }
        lo = max(lo, v);
        if (lo == hi) break;
        was = i;
        GTurn u = theirs[j];
        v = -FAR_OFF;
        for (int k = 0; k < n0; k++) {
            GTurn s = ours[k];
            int c = cell_of(g, e[(int)s.body * nb1 + u.body], s, u, odd);
            if (c > v) { v = c; i = k; }
        }
        hi = min(hi, v);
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
    bool small = n0 <= 16 && n1 <= 16;
    uint at = 0;
    if (!small) at = atomic_fetch_add_explicit(&n.n_cells, n0 * n1, memory_order_relaxed);
    uint q = atomic_fetch_add_explicit(small ? &n.n_open : &n.n_wide, 1, memory_order_relaxed);
    if (q >= (small ? n.cap_open : n.cap_wide) || at + (small ? 0 : n0 * n1) > n.cap_cells) {
        whys[id] = F_NO_ROOM;
        return;
    }
    device GOpen& w = small ? open[q] : wide[q];
    w.game = id;
    w.lo = lo;
    w.hi = hi;
    w.at = at;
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
