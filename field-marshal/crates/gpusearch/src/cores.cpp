// A search's batches on many of the processor's cores, the network's part on the Neural Engine (cores.rs): several threads have a piece of one
// batch each. What `gs.h` has as the graphics chip needs it, all things read at once and nothing left out, is here once more as a processor
// is quick at it: the whole row of a board's inputs at once, and a list by the kinds of turn, which share one number of the network each.
// (tests/kernels.rs holds both against each other.)
#include "cpu.h"
typedef uint uint4_ __attribute__((vector_size(16)));
typedef float float4_ __attribute__((vector_size(16)));
typedef ushort ushort8_ __attribute__((vector_size(16)));

// ---------------------------------------------------------------- a board's inputs

#define BOARD 672       /* NET_IN, and room for whole vectors */
// The lowest 8 bits as inputs of 1.
static inline void ones(half* at, uint bits) {
    const ushort8_ bit = {1, 2, 4, 8, 16, 32, 64, 128};
    ushort8_ v = (ushort)bits - (ushort8_){};
    v = (ushort8_)((v & bit) == bit) & (ushort)0x3c00;
    memcpy(at, &v, sizeof v);
}
static inline void fighter(const World& c, const GF& f, int tick, int zone, half* r) {
    r[0] = (half)((float)f.hp / (float)c.R->max_hp);
    int buff = f.power == NO_POWER ? 0 : imax_((int)f.power - tick, 0);
    r[1] = (half)((float)buff / 50.0f);
    r[2] = buff > 0 ? 1 : 0;
    if (f.st != ST_DEAD) r[f.st == ST_IDLE ? 3 : (f.st == ST_STUNNED ? 4 : 5)] = 1;
    if (f.st != ST_IDLE) r[6] = (half)((float)iclamp_((int)f.st_end - tick, 0, 12) / 12.0f);
    r[7 + imin_((int)f.cd_move, 4)] = 1;
    r[12] = (half)((float)imin_((int)f.cd_dash, 12) / 12.0f);
    if (f.cd_dash <= 2) r[f.cd_dash == 0 ? 13 : 14] = 1;
    for (int want = 0; want < 3; want++) {
        int ai = c.R->kind_of[want];
        if (ai < 0) continue;
        int cd = f.cd_atk[ai], m = imax_(c.R->acd[ai], 1);
        r[15 + want] = (half)((float)imin_(cd, m) / (float)m);
        if (cd <= 2) r[(cd == 0 ? 18 : 21) + want] = 1;
    }
    int far = cheb(f.px, f.py, c.R->cx, c.R->cy);
    r[24] = (half)((float)imin_(far, 15) / 15.0f);
    r[25] = far > zone ? 1 : 0;
    r[26] = (half)((float)iclamp_(zone - far, -5, 10) / 10.0f);
}
// The board as fighter `x` stands in it: `encode` of `gs.h` without `sums`, all `NET_IN` inputs with the zeros, into the `BOARD` numbers at `r`.
static void board_of(const World& c, const GPos& s, int x, half* r) {
    memset(r, 0, BOARD * sizeof *r);
    const int tick = s.tick, zone = s.zone, n_shot = s.n_shot, n_area = s.n_area;
    const GF f = s.f[x], q = s.f[1 - x];
    const int dx = (int)q.px - f.px, dy = (int)q.py - f.py, w = c.R->w, h = c.R->h, gap = imax_(iabs_(dx), iabs_(dy));

    // the walls around both, first: they are written in whole vectors, and what lies behind them comes after
    const ulong mine = c.near7[f.py * w + f.px], around = c.near7[q.py * w + q.px];
    for (int k = 0; k < 7; k++) ones(r + B_WALL_ + 7 * k, (uint)(mine >> (7 * k)) & 127);
    uint ring = (uint)around & 127;
    for (int k = 1; k < 6; k++) {
        uint row = (uint)(around >> (7 * k)) & 127;
        ones(r + B_WALL_T_ + 5 * (k - 1), row >> 1 & 31);
        ring |= ((row & 1) | row >> 6 << 1) << (5 + 2 * k);
    }
    ring |= ((uint)(around >> 42) & 127) << 17;
    for (int k = 0; k < 3; k++) ones(r + B_RING_ + 8 * k, ring >> (8 * k) & 255);

    fighter(c, f, tick, zone, r);
    fighter(c, q, tick, zone, r + FS_);
    if (sees(c, f.px, f.py, q.px, q.py, c.R->sight)) r[B_SEE_] = 1;
    if (gap <= 6) r[B_OPP_ + (dy + 6) * 13 + dx + 6] = 1;
    r[B_OFF_] = (half)((float)dx / 20.0f);
    r[B_OFF_ + 1] = (half)((float)dy / 20.0f);
    if (gap >= 1) r[B_DIST_ + imin_(gap, 13) - 1] = 1;
    r[B_SIDE_ + isign_(dx) + 1] = 1;
    r[B_SIDE_ + 3 + isign_(dy) + 1] = 1;
    r[B_SIDE_ + 6 + isign_(iabs_(dx) - iabs_(dy)) + 1] = 1;

    // what each has on its way to the other (0: `f`)
    int soonest[2] = {99, 99}, near_d[2] = {999, 999}, near_dir[2] = {-1, -1}, fuse[2] = {99, 99}, bd[2] = {999, 999}, bx[2] = {0, 0}, by[2] = {0, 0};
    for (int j = 0; j < n_shot; j++) {
        const GShot& p = s.s[j];
        const GDir& d = c.dirs[p.dir];
        const GSweep& g = c.sweeps[(int)p.dir * c.R->kmax + imin_((int)p.k, c.R->kmax - 1)];
        const int a = (p.meta & 1) == x ? 1 : 0;
        const int vx = a != 0 ? q.px : f.px, vy = a != 0 ? q.py : f.py, lx = d.dx, ly = d.dy, sx = (int)p.px - vx, sy = (int)p.py - vy;
        if (iabs_(sx) <= 4 && iabs_(sy) <= 4) r[B_THREAT_ + a * THN + (sy + 4) * 9 + sx + 4] = 1;
        const int rx = (vx - (int)p.ox) * 1000 - (lx < 0 ? -(int)g.fx : (int)g.fx), ry = (vy - (int)p.oy) * 1000 - (ly < 0 ? -(int)g.fy : (int)g.fy);
        const int along = rx * lx + ry * ly, off = iabs_(rx * ly - ry * lx), at = imax_(iabs_(sx), iabs_(sy));
        if (along >= 0 && off <= d.near) soonest[a] = imin_(soonest[a], 1 + (along > d.far[0] ? 1 : 0) + (along > d.far[1] ? 1 : 0) + (along > d.far[2] ? 1 : 0));
        if (at < near_d[a]) near_d[a] = at, near_dir[a] = d.octant;
    }
    for (int j = 0; j < n_area; j++) {
        const GArea& b = s.a[j];
        const int a = (b.owner & 1) == x ? 1 : 0, vx = a != 0 ? q.px : f.px, vy = a != 0 ? q.py : f.py, rx = (int)b.px - vx, ry = (int)b.py - vy, d = imax_(iabs_(rx), iabs_(ry));
        if (sees(c, b.px, b.py, vx, vy, c.R->aradius[imax_(c.R->kind_of[1], 0)])) fuse[a] = imin_(fuse[a], iclamp_((int)b.explodes - tick, 0, 6));
        if (d < bd[a]) bd[a] = d, bx[a] = rx, by[a] = ry;
    }
    for (int a = 0; a < 2; a++) {
        half* t = r + B_THREAT_ + a * THN + 81;
        if (soonest[a] < 99) t[0] = t[soonest[a]] = 1;
        if (near_dir[a] >= 0) t[5 + ((near_dir[a] + 6) & 7)] = 1;
        if (fuse[a] < 99) t[13] = t[14 + fuse[a]] = 1;
        if (bd[a] <= 2) t[21 + (by[a] + 2) * 5 + bx[a] + 2] = 1;
    }

    for (int i = 0; i < c.R->n_pads; i++) {
        half* t = r + B_PADS_ + 8 * i;
        const int px = c.R->pad_x[i], py = c.R->pad_y[i], left = s.respawn[i] - tick, m = cheb(px, py, f.px, f.py), n = cheb(px, py, q.px, q.py);
        t[0] = (half)((float)(px - f.px) / (float)w);
        t[1] = (half)((float)(py - f.py) / (float)h);
        t[3] = c.R->pad_kind[i] == 1 ? 1 : -1;
        t[5] = (half)((float)imin_(m, 20) / 20.0f);
        t[6] = (half)((float)imin_(n, 20) / 20.0f);
        if ((s.avail >> i & 1) != 0) {
            t[4] = 1;
        } else {
            t[2] = (half)((float)iclamp_(left, 0, 200) / 200.0f);
            r[B_SOON_ + 2 * i] = (half)((float)imax_(10 - imax_(left, 0), 0) / 10.0f);
            r[B_SOON_ + 2 * i + 1] = (half)((float)imax_(40 - imax_(left, 0), 0) / 40.0f);
        }
        if (m < n) t[7] = 1;
    }
    r[B_CTX_] = (half)((float)tick / 600.0f);
    r[B_CTX_ + 1] = (half)((float)iclamp_(zone, 0, 15) / 15.0f);
    r[B_CTX_ + 2] = 1;
    if (s.who < 2) {
        half* t = r + B_SINCE_ + (s.who == x ? 0 : 2 * (1 + GPADS));
        t[0] = (half)((float)imin_(s.other, 10) / 10.0f);
        t[1] = (half)((float)imin_(s.other, 40) / 40.0f);
        for (int i = 0; i < c.R->n_pads; i++) {
            if ((s.avail >> i & 1) == 0) continue;
            t[2 + 2 * i] = (half)((float)imin_(s.seen[i], 10) / 10.0f);
            t[3 + 2 * i] = (half)((float)imin_(s.seen[i], 40) / 40.0f);
        }
    }
}
// A board's name, by all of its inputs: products of two words each with a key of their own, added up. Two boards have the same one in one of 2^32 cases at
// most, whatever they are.
struct Keys {
    uint k[BOARD / 2];
    Keys() {
        ulong h = 0x243f6a8885a308d3ull;
        for (uint& v : k) {
            h += 0x9e3779b97f4a7c15ull;
            ulong z = (h ^ h >> 30) * 0xbf58476d1ce4e5b9ull;
            z = (z ^ z >> 27) * 0x94d049bb133111ebull;
            v = (uint)(z ^ z >> 31);
        }
    }
};
static const Keys KEYS;
static GName name_of_board(const half* r, uint salt) {
    uint w[BOARD / 2];
    memcpy(w, r, sizeof w);
    ulong h = 0;
    for (int i = 0; i < BOARD / 4; i++) h += (ulong)(w[i] + KEYS.k[i]) * (ulong)(w[i + BOARD / 4] + KEYS.k[i + BOARD / 4]);
    h = (h ^ salt ^ h >> 32) * 0xd6e8feb86659fd93ull;
    h ^= h >> 32;
    return GName{(uint)h, (uint)(h >> 32)};
}

// ---------------------------------------------------------------- a list of turns

static inline float4_ exp_of(float4_ x) {
    // (2^n * e^r, r within half of ln 2: right to some 2 parts in 10 million)
    x = x < -80.0f ? x - x - 80.0f : x;
    float4_ t = x * 1.44269504f + 12582912.0f, n = t - 12582912.0f, r = x - n * 0.693145752f - n * 1.42860677e-6f;
    float4_ p = r * (r * (r * (r * (r * (1.0f / 720) + 1.0f / 120) + 1.0f / 24) + 1.0f / 6) + 0.5f) + 1.0f;
    p = p * r + 1.0f;
    uint4_ e = ((uint4_)t << 23) + (127u << 23);
    return p * (float4_)e;
}
// Fighter `x`'s turns with their shares, the largest first: what `turns` and `shares` of `gs.h` give, by the network's numbers `said` (its score, then the kinds).
// `put` is told how many there are and says where they go.
template <typename Put>
static uint list_of(const World& c, const GPos& s, int x, const GAims& aim, const half* said, float even, Put put) {
    const GF f = s.f[x], o = s.f[1 - x];
    if (f.st != ST_IDLE) {
        GAct* to = put(1);
        if (to) new_act(to[0], 0, 1.0f);
        return 1;
    }
    const int w = c.R->w, h = c.R->h, gun = c.R->kind_of[0], ice = c.R->kind_of[1], ring = c.R->kind_of[2], gap = cheb(f.px, f.py, o.px, o.py);
    const bool sight = sees(c, f.px, f.py, o.px, o.py, c.R->sight), shoots = gun >= 0 && f.cd_atk[gun] == 0, throws = ice >= 0 && f.cd_atk[ice] == 0, bursts = ring >= 0 && f.cd_atk[ring] == 0;
    const int asked = aim.corner[x], corner = sight ? 0 : asked & 3, sharp = imin_(ice >= 0 ? c.R->arange[ice] : 0, c.R->sight);
    const bool reach = (asked & 4) != 0, whole = (asked & 8) != 0;  // (pvnet.rs `REACH`, `WHOLE`)
    // what it aims at, the same for every way of moving
    uint guns[3], ices[3], aimed[3];
    int tile[3][2];
    uint n_gun = 0, n_ice = 0, n_aim = 0;
    for (int k = 0; k < (sight ? 1 : imin_(aim.n[x], 3)); k++) {
        const int tx = sight ? o.px : aim.x[x][k], ty = sight ? o.py : aim.y[x][k];
        bool had = !sight && tx == f.px && ty == f.py;
        for (int j = 0; j < k; j++) had = had || (aim.x[x][j] == tx && aim.y[x][j] == ty);
        if (had) continue;
        if (shoots) guns[n_gun++] = code_attack(gun, tx, ty);
        if (!throws) continue;
        aimed[n_aim] = code_attack(ice, tx, ty);
        tile[n_aim][0] = tx, tile[n_aim++][1] = ty;
        if (!reach && cheb(f.px, f.py, tx, ty) <= c.R->arange[ice]) ices[n_ice++] = code_attack(ice, tx, ty);
    }
    const bool past = shoots && corner > 0, over = throws && corner > 2;

    // the turns by their kinds, which come in the engine's order: a way of moving, and what it does beside it
    struct Kind {
        uint mv, first, n, way;
    };
    Kind kind[KINDS];
    float logit[KINDS + 4];
    // (the attacks of all of them, one after another; the ones that every way has are there once)
    uint code[8 + MOVES * 8], n_code = 0, n = 0, turns = 0;
    code[n_code++] = 0;
    code[n_code++] = code_burst(ring);
    const uint gun_at = n_code;
    for (uint k = 0; k < n_gun; k++) code[n_code++] = guns[k];
    const uint ice_at = n_code;
    for (uint k = 0; k < n_ice; k++) code[n_code++] = ices[k];
    const int gun_kind = 1 + imin_(gun, 2), ice_kind = 1 + imin_(ice, 2), ring_kind = 1 + imin_(ring, 2);
    auto add = [&](int m, int what, uint mv, uint first, uint many) {
        kind[n] = Kind{mv, first, many, (uint)m};
        logit[n++] = (float)said[1 + m * 4 + what];
        turns += many;
    };
    // what the way of moving `m` has, which ends at (fx, fy). `from_here`: also what only hits from there
    auto way = [&](int m, uint mv, int fx, int fy, bool near, bool from_here) {
        add(m, 0, mv, 0, 1);
        uint g = gun_at, gs = n_gun, i = ice_at, is = n_ice;
        if (reach && n_aim > 0) {
            // (the engine's own rule, from the tile the turn ends on)
            i = n_code;
            for (uint k = 0; k < n_aim; k++) {
                const int tx = tile[k][0], ty = tile[k][1];
                if (in_bounds(c, tx, ty) && c.walls[ty * w + tx] == 0 && !(tx == fx && ty == fy) && sees(c, fx, fy, tx, ty, sharp)) code[n_code++] = aimed[k];
            }
            is = n_code - i;
        }
        const uint ices_from = i;
        if (past && from_here && cheb(fx, fy, o.px, o.py) <= c.R->sight && !(fx == o.px && fy == o.py)) {
            // the shot that reaches the other past a corner (at its own tile when it points there), or off a wall
            const int at = 2 * ((fy * w + fx) * w * h + o.py * w + o.px), ax = c.reach[at], ay = c.reach[at + 1];
            uint a = 0;
            if (ax != 0 || ay != 0) a = ax * (o.py - fy) == ay * (o.px - fx) ? code_attack(gun, o.px, o.py) : code_attack(gun, fx + ax, fy + ay);
            else if (corner > 1 && c.R->abounce[gun] > 0 && c.R->aspeed[gun] == 2) {
                const int bx = c.bounce[at], by = c.bounce[at + 1];
                if (bx != 0 || by != 0) a = code_attack(gun, fx + bx, fy + by);
            }
            bool had = a == 0;
            for (uint k = 0; k < n_gun; k++) had = had || guns[k] == a;
            if (!had) {
                g = n_code;
                for (uint k = 0; k < n_gun; k++) code[n_code++] = guns[k];
                code[n_code++] = a;
                gs++;
            }
        }
        if (over && from_here) {
            // at the other's tile when that is in view from here, else beside it (`MapData::throw_aim`)
            int ix = o.px, iy = o.py;
            uint round = c.free[w * h + o.py * w + o.px], most = 0;
            const bool own = !(fx == o.px && fy == o.py) && sees(c, fx, fy, o.px, o.py, sharp);
            for (int k = 0; k < 8 && !own; k++) {
                const int qx = o.px + ((0x9224 >> (2 * k)) & 3) - 1, qy = o.py + ((0xa940 >> (2 * k)) & 3) - 1;  // (row by row)
                const uint many = (round >> (4 * k)) & 15;
                if (many > most && !(qx == fx && qy == fy) && sees(c, fx, fy, qx, qy, sharp)) most = many, ix = qx, iy = qy;
            }
            const uint a = code_attack(ice, ix, iy);
            bool had = !own && most == 0;
            for (uint k = 0; k < n_aim; k++) had = had || (!own && aimed[k] == a);
            if (!had) {
                i = n_code;
                for (uint k = 0; k < is; k++) code[n_code++] = code[ices_from + k];
                code[n_code++] = a;
                is++;
            }
        }
        if (gs > 0) add(m, gun_kind, mv, g, gs);
        if (near) add(m, ring_kind, mv, 1, 1);
        if (is > 0) add(m, ice_kind, mv, i, is);
    };
    for (int m = 0; m < 9; m++) {
        int fx = f.px, fy = f.py;
        if (m > 0) {
            if (f.cd_move != 0) break;
            fx += dxs(m - 1), fy += dys(m - 1);
            if (step_blocked(c, f.px, f.py, m - 1)) continue;
            if (fx == o.px && fy == o.py) {
                // (onto the other's tile, with nothing to aim from there)
                if (whole) add(m, 0, (uint)(m + 1), 0, 1);
                if (whole && bursts && gap <= 3) add(m, ring_kind, (uint)(m + 1), 1, 1);
                continue;
            }
            fx = iclamp_(fx, 0, w - 1), fy = iclamp_(fy, 0, h - 1);
        }
        way(m, m == 0 ? 0u : (uint)(m + 1), fx, fy, bursts && gap <= 3, true);
    }
    if (f.cd_dash == 0) {
        for (int m = 9; m < MOVES; m++) {
            int fx = f.px, fy = f.py;
            if (reach || whole) {
                // (it ends at the first wall, or beside the other)
                int run = imin_((int)((c.free[f.py * w + f.px] >> (4 * (m - 9))) & 15), c.R->dash_dist);
                if (gap > 0 && o.px - f.px == gap * dxs(m - 9) && o.py - f.py == gap * dys(m - 9)) run = imin_(run, gap - 1);
                fx = iclamp_(fx + run * dxs(m - 9), 0, w - 1), fy = iclamp_(fy + run * dys(m - 9), 0, h - 1);
            }
            way(m, (uint)(m - 7) << 4, fx, fy, bursts && gap <= 3 + c.R->dash_dist, whole && (past || over) && sees(c, fx, fy, o.px, o.py, c.R->sight));
        }
    }

    // a kind's part is shared by its turns, and `even` of all is spread evenly
    float top = logit[0], share[KINDS + 4], total = 0;
    for (uint k = 1; k < n; k++) top = logit[k] > top ? logit[k] : top;
    for (uint k = 0; k < n; k += 4) {
        float4_ v;
        memcpy(&v, logit + k, sizeof v);
        v = exp_of(v - top);
        memcpy(share + k, &v, sizeof v);
    }
    for (uint k = 0; k < n; k++) total += share[k];
    // (who sees a shot that would hit it has its shares on the ways of moving that get it out)
    if (const uint out = ways_out(c, s, x, aim)) {
        float saved = 0;
        for (uint k = 0; k < n; k++) saved += (out >> kind[k].way & 1) != 0 ? share[k] : 0;
        if (saved > 1e-6f * total) {
            for (uint k = 0; k < n; k++) share[k] = (out >> kind[k].way & 1) != 0 ? share[k] : 0;
            total = saved;
        }
    }
    const float flat = even / (float)turns, scale = (1.0f - even) / total, part[5] = {0, scale, scale / 2, scale / 3, scale / 4};
    for (uint k = 0; k < n; k++) share[k] = part[kind[k].n] * share[k] + flat;
    // in order of their shares (those with the same one as they came): each stands behind as many as are larger. Every two are held against each other once,
    // four at a time, and the answer counts for both
    uint place[KINDS + 4] = {};
    for (uint k = 1; k < n; k++) {
        uint4_ before = {};
        for (uint j = 0; j < k; j += 4) {
            float4_ v;
            uint4_ at;
            memcpy(&v, share + j, sizeof v), memcpy(&at, place + j, sizeof at);
            const uint4_ there = (uint4_)(uint4_{0, 1, 2, 3} + j < k), first = (uint4_)(v >= share[k]) & there;
            before -= first, at -= there ^ first;
            memcpy(place + j, &at, sizeof at);
        }
        place[k] = before[0] + before[1] + before[2] + before[3];
    }
    uchar order[KINDS];
    for (uint k = 0; k < n; k++) order[place[k]] = (uchar)k;
    GAct* to = put(turns);
    if (to) {
        for (uint k = 0; k < n; k++) {
            const Kind& d = kind[order[k]];
            for (uint i = 0; i < d.n; i++) new_act(*to++, d.mv | code[d.first + i], share[order[k]]);
        }
    }
    return turns;
}

// ---------------------------------------------------------------- a batch

// What the network said of a board, found by the board's name. Threads write here while others read, so a sum over it all goes with it:
// a board that is half one and half another does not count.
struct CoresKept {
    uint a, b, sum, there;
    half out[OUT];
};
static uint kept_sum(const CoresKept& k) {
    ulong h = (ulong)k.a << 32 | k.b, w[OUT / 4];
    memcpy(w, k.out, sizeof w);
    for (int i = 0; i < OUT / 4; i += 2) h = (h ^ w[i] ^ (w[i + 1] << 23 | w[i + 1] >> 41)) * 0x9e3779b97f4a7c15ull, h ^= h >> 29;
    return (uint)(h >> 32);
}
// A batch, as all of its threads see it.
struct CoresJob {
    const Tables* w;
    const GAims* aim;
    const GAsk* asks;
    GGot* got;
    GPos* pos;
    GAct* acts;
    uint* n_acts;           // where the next list goes, which ends before `acts_end`
    uint* rows;             // boards that the network has to read
    int* row;               // of each view: where it stands among these, -1: it is in `said`
    GName* name;
    half* said;
    half* x;                // the network's inputs, `x_row` numbers from one board to the next, and what it says of them
    const half* y;
    size_t x_row, y_row;
    CoresKept* kept;        // none, or `mask` + 1 of them
    uint mask, salt, n_in, acts_end;
    float even;
};
enum { CORES_PIECE = 32, AT_ONCE = 8 };
extern "C" {
// Positions `from` to `to` of the batch: the turns played, and the inputs of the boards the network has not seen.
void gs_cores_make(const CoresJob* j, unsigned from, unsigned to) {
    World c = world(j->w);
    alignas(64) half r[AT_ONCE][BOARD];
    for (uint i = from; i < to; i += AT_ONCE / 2) {
        const uint n = 2 * std::min(to - i, (uint)AT_ONCE / 2);
        for (uint k = 0; k < n; k++) {
            const GAsk& a = j->asks[i + k / 2];
            if (k % 2 == 0) {
                if (a.from != NONE) step(c, j->pos[a.from], j->pos[a.id], a.code[0], a.code[1]);
                j->got[i + k / 2].name = GName{0, 0};
                j->got[i + k / 2].result = (uint)j->pos[a.id].result | (j->pos[a.id].flags != 0 ? 256u : 0u);
            }
            board_of(c, j->pos[a.id], (int)(k % 2), r[k]);
            if (j->kept) {
                const GName name = name_of_board(r[k], j->salt);
                j->name[2 * i + k] = name;
                const char* at = (const char*)&j->kept[name.a & j->mask];
                __builtin_prefetch(at), __builtin_prefetch(at + sizeof(CoresKept) - 1);
            }
        }
        for (uint k = 0; k < n; k++) {
            const uint v = 2 * i + k;
            if (j->kept) {
                const GName name = j->name[v];
                CoresKept e;
                memcpy(&e, &j->kept[name.a & j->mask], sizeof e);
                if (e.there != 0 && e.a == name.a && e.b == name.b && e.sum == kept_sum(e)) {
                    j->row[v] = -1;
                    memcpy(j->said + (size_t)v * OUT, e.out, sizeof e.out);
                    continue;
                }
            }
            const uint row = __atomic_fetch_add(j->rows, 1, __ATOMIC_RELAXED);
            j->row[v] = (int)row;
            memcpy(j->x + row * j->x_row, r[k], j->n_in * sizeof(half));
        }
    }
}
static const half* said_of(const CoresJob* j, uint v) { return j->row[v] < 0 ? j->said + (size_t)v * OUT : j->y + (size_t)j->row[v] * j->y_row; }
// What the first `n` positions are worth, once the network has read its boards.
void gs_cores_values(const CoresJob* j, unsigned n) {
    for (uint i = 0; i < n; i++) j->got[i].v = tanh(((float)said_of(j, 2 * i)[0] - (float)said_of(j, 2 * i + 1)[0]) * 0.5f);
}
// The lists of turns of positions `from` to `to`, after that.
void gs_cores_lists(const CoresJob* j, unsigned from, unsigned to) {
    World c = world(j->w);
    for (uint v = 2 * from; v < 2 * to; v++) {
        const half* said = said_of(j, v);
        uint at = 0;
        const uint k = list_of(c, j->pos[j->asks[v / 2].id], (int)(v & 1), *j->aim, said, j->even, [&](uint n) {
            at = __atomic_fetch_add(j->n_acts, (n + LIST_STEP - 1) / LIST_STEP * LIST_STEP, __ATOMIC_RELAXED);
            return at + TURNS_MAX <= j->acts_end ? j->acts + at : nullptr;
        });
        j->got[v / 2].acts[v & 1] = at;
        j->got[v / 2].len[v & 1] = k;
        if (at + TURNS_MAX <= j->acts_end) first_of(j->acts + at, k, j->got[v / 2].first[v & 1]);
        if (j->kept && j->row[v] >= 0) {
            CoresKept e;
            e.a = j->name[v].a, e.b = j->name[v].b, e.there = 1;
            memcpy(e.out, said, sizeof e.out);
            e.sum = kept_sum(e);
            memcpy(&j->kept[e.a & j->mask], &e, sizeof e);
        }
    }
}
// (both by themselves, for the tests: the inputs of both views of each position, and their lists from the network's numbers)
unsigned gs_cores_board(const Tables* t, const GPos* in, half* out, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) board_of(c, in[v / 2], v & 1, out + (size_t)v * BOARD);
    return BOARD;
}
void gs_cores_list(const Tables* t, const GPos* in, const GAims* aim, const half* said, float even, GAct* acts, ushort* cnt, int n) {
    World c = world(t);
    for (int v = 0; v < 2 * n; v++) cnt[v] = (ushort)list_of(c, in[v / 2], v & 1, *aim, said + (size_t)v * OUT, even, [&](uint) { return acts + (size_t)v * TURNS_MAX; });
}
}
