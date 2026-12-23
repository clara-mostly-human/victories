// ---------------------------------------------------------------- what can still happen
//
// `marshal::window` on the GPU: the fingerprint of a position for the next `d` ticks, bit for
// bit the CPU's (both read and fill one table), and the last ticks that need no game.

#define WD 16
#define WN (WD + 1)
#define RADII 21

struct GWin {
    ulong seed;
    int gun_every, gun_damage, gun_far;
    int burst_every, burst_damage, burst_far;
    int frost_every, frost_damage, frost_far;
    int gun_at, burst_at, frost_at;
    int fuse, late, slam, heal;
    int lox, loy, hix, hiy;
    int walls;   // the map has walls but for its edge
    int around;  // `Window::around` starts here
    int reach;   // `Window::far` starts here, and `still` after it
    int speed;   // the shots whose lines are on the table
};
static_assert(sizeof(GWin) == 104, "GWin");

struct Win {
    constant GWin* w;
    device const ulong* around;
    device const uchar* reach;
    device const uchar* legs;
};

constant int4 SYMS[8] = {int4(1, 0, 0, 1), int4(-1, 0, 0, 1), int4(1, 0, 0, -1), int4(-1, 0, 0, -1), int4(0, 1, 1, 0), int4(0, -1, 1, 0), int4(0, 1, -1, 0), int4(0, -1, -1, 0)};
inline int2 turned(int t, int x, int y) {
    constant int4& m = SYMS[t];
    return int2(m.x * x + m.y * y, m.z * x + m.w * y);
}

inline int2 turned_back(int t, int x, int y) {
    constant int4& m = SYMS[t];
    return int2(m.x * x + m.z * y, m.y * x + m.w * y);
}

// The tiles a last tick's answer rests on: those the one who holds the other down is on when shots
// fly, in the 5 x 5 around where it stands before the tick. With one more shot that touches none of
// them the answer is the same. (A dash is on none: nothing hits it.) All of them: not known. One that is
// pushed can be up to 4 away: it is written down 5 nearer, and whoever reads it takes both (`around8`).
constant uint TILES_ALL = 0x1FFFFFF;
// (in the table: they were not asked for when it was worked out; whoever needs them has it done again)
constant uint TILES_ASK = 0x1FFFFFE;
inline uint tiles_put(int dx, int dy) { return iabs_(dx) > 4 || iabs_(dy) > 4 ? TILES_ALL : 1u << (((dy + 7) % 5) * 5 + (dx + 7) % 5); }
// as picture `t` shows them, and back
inline uint tiles_turned(uint m, int t, bool back) {
    if (m == TILES_ALL || t == 0) return m;
    uint o = 0;
    for (; m != 0; m &= m - 1) {
        int k = (int)ctz(m), x = k % 5 - 2, y = k / 5 - 2;
        int2 v = back ? turned_back(t, x, y) : turned(t, x, y);
        o |= tiles_put(v.x, v.y);
    }
    return o;
}

// things with no order: the same things give the same sum
struct Sum {
    ulong a, b;
};
inline void sput(thread Sum& s, ulong x) {
    ulong a = (x ^ 0x2545F4914F6CDD1DUL) * 0x9E3779B97F4A7C15UL;
    a = (a ^ (a >> 32)) * 0xD6E8FEB86659FD93UL;
    ulong b = (x ^ 0xA0761D6478BD642FUL) * 0xE7037ED1A0B428DBUL;
    b = (b ^ (b >> 29)) * 0x8EBC6AF09C88C6E3UL;
    s.a += a ^ (a >> 32);
    s.b += b ^ (b >> 32);
}
inline void sat(thread Sum& s, ulong what, int2 at, ulong v) {
    sput(s, what << 56 | ((ulong)(long)(at.x + 128) & 0xFFFF) << 40 | ((ulong)(long)(at.y + 128) & 0xFFFF) << 24 | v);
}
constant ulong W_SHOT = 1, W_GROUP = 2, W_FROST = 3, W_PAD = 4, W_EDGE = 5, W_ZONE = 6;

// A shot in flight off the table of lines (`marshal::flight`).
// (`mill::SPAN`)
#define SPAN 72
#define LEGS 24
#define LEG 17
struct Fl {
    int ox, oy, dx, dy, k, bounces;
};
inline bool fl_of(thread const Ctx& c, thread const Win& W, thread const GProj& p, thread Fl& q) {
    int leg = W.w->speed * (int)SUB;
    if (W.w->speed <= 0 || p.speed != W.w->speed || p.traveled % leg != 0 || p.max_travel < 100000000) return false;
    q = Fl{p.ox, p.oy, p.tx - p.ox, p.ty - p.oy, p.traveled / leg, p.bounces_left};
    return true;
}
// One tick: the open tiles it crosses. 0 it flies on, 1 it ends, 2 not on the table.
inline int fl_tick(thread const Ctx& c, thread const Win& W, thread Fl& q, thread int2* on, thread int& n) {
    n = 0;
    if (iabs_(q.dx) > SPAN || iabs_(q.dy) > SPAN || q.k < 0 || q.k >= LEGS) return 2;
    device const char* l = (device const char*)W.legs + (((q.dy + SPAN) * (2 * SPAN + 1) + q.dx + SPAN) * LEGS + q.k) * LEG;
    int m = (uchar)l[0];
    if (m == 255) return 2;
    int lx = q.ox + l[1], ly = q.oy + l[2];
    for (int i = 0; i < m; i++) {
        int x = q.ox + l[3 + 2 * i], y = q.oy + l[4 + 2 * i];
        if (is_wall(c, x, y)) {
            int wx = x - lx, wy = y - ly;
            if (q.bounces > 0 && iabs_(wx) + iabs_(wy) == 1) {
                q.ox = lx;
                q.oy = ly;
                if (wx != 0) q.dx = -q.dx;
                if (wy != 0) q.dy = -q.dy;
                q.k = 0;
                q.bounces -= 1;
                return 0;
            }
            return 1;
        }
        on[n++] = int2(x, y);
        lx = x;
        ly = y;
    }
    q.k += 1;
    return 0;
}

#ifdef WAVE
// A shot that was in the air before the tick, one tick on (as `fly_new`).
inline int fly_on(thread Ctx& c, thread GProj& p, thread int& hit) {
    Fl q;
    int2 at[7];
    int n = 0;
    if (!fl_of(c, *c.win, p, q)) {
        c.flags |= F_RAY;
        return 0;
    }
    int end = fl_tick(c, *c.win, q, at, n);
    if (end == 2) {
        c.flags |= F_RAY;
        return 0;
    }
    for (int k = 0; k < n; k++) {
        if (stops_on(c, p.owner, at[k].x, at[k].y, hit)) return 0;
    }
    if (end == 1) return 0;
    if (n > 0) {
        p.px = at[n - 1].x;
        p.py = at[n - 1].y;
    }
    if (q.k == 0) {
        p.px = q.ox;
        p.py = q.oy;
    }
    p.ox = q.ox;
    p.oy = q.oy;
    p.tx = q.ox + q.dx;
    p.ty = q.oy + q.dy;
    p.traveled = q.k * c.win->w->speed * (int)SUB;
    p.bounces_left = q.bounces;
    return 1;
}
#endif

inline int uses(int wait, int every, int d) { return wait >= d ? 0 : 1 + (d - 1 - wait) / imax_(every, 1); }
inline int powered(thread const Ctx& c, int v) {
    return c.R->pickups_on && c.R->has_power ? v * c.R->power_num / c.R->power_den : v;
}

#ifdef LEFT
#define WA (LEFT + 1)
#else
#define WA WN
#endif
struct WSide {
    int far[WA], hit[WA];
    int step, dash, gun, burst, frost;
    bool can_gun, can_burst, can_frost;
};
struct WLook {
    int d;
    WSide s[2];
    bool meet, act;
};

inline void look(thread const Ctx& c, thread const Win& W, int d, thread WLook& l) {
    thread const TState& s = c.s;
    constant GWin& w = *W.w;
    l.d = d;
    int apart = cheb(s.f[0].px, s.f[0].py, s.f[1].px, s.f[1].py);
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = s.f[i];
        thread WSide& z = l.s[i];
        int busy = f.state == IDLE ? 0 : imax_(f.state_end - s.tick + 1, 1);
        z.step = iclamp(imax_(f.cd_move, busy), 0, d);
        z.dash = iclamp(imax_(f.cd_dash, busy), 0, d);
        z.gun = w.gun_at < 0 ? d : iclamp(imax_(f.cd_attack[w.gun_at], busy), 0, d);
        z.burst = w.burst_at < 0 ? d : iclamp(imax_(f.cd_attack[w.burst_at], busy), 0, d);
        z.frost = w.frost_at < 0 ? d : iclamp(imax_(f.cd_attack[w.frost_at], busy), 0, d);
    }
    device const uchar* own[2];
    device const uchar* still[2];
    for (int i = 0; i < 2; i++) {
        own[i] = W.reach + w.reach + l.s[i].step * WN + l.s[i].dash;
        still[i] = own[i] + WN * WN * WN;
    }
    const int K = WN * WN;
    for (int i = 0; i < 2; i++) l.s[i].can_burst = l.s[i].burst < d && apart <= (int)own[i][d * K] + (int)still[1 - i][d * K] + 1;
    l.meet = apart <= (int)own[0][d * K] + (int)own[1][d * K] || l.s[0].can_burst || l.s[1].can_burst;
    for (int i = 0; i < 2; i++) {
        thread WSide& z = l.s[i];
        thread const WSide& o = l.s[1 - i];
        z.far[0] = 0;
        z.hit[0] = 0;
        for (int k = 1; k <= d; k++) {
            int push = o.can_burst ? uses(o.burst, w.burst_every, k) * w.burst_far : 0;
            z.hit[k] = (int)still[i][k * K] + push;
            z.far[k] = k == 1 ? imax_((int)own[i][K], z.hit[k]) : (int)own[i][k * K] + push;
        }
    }
    for (int i = 0; i < 2; i++) {
        thread WSide& z = l.s[i];
        z.can_gun = false;
        for (int k = z.gun; k < d; k++) {
            if (apart <= z.far[k + 1] + l.s[1 - i].hit[d] + w.gun_far * (d - k) + 1) {
                z.can_gun = true;
                break;
            }
        }
        z.can_frost = d - z.frost > w.late && apart <= l.s[0].far[d] + l.s[1].far[d] + w.frost_far;
    }
    l.act = l.s[0].can_gun || l.s[1].can_gun || l.s[0].can_burst || l.s[1].can_burst || l.s[0].can_frost || l.s[1].can_frost;
}

// `Window::settled`: the gain of a last tick that takes no game. `on`: the tiles each fighter's answer
// rests on.
inline bool settled(thread Ctx& c, thread const Win& W, int x, thread const WLook& l, thread int& gain, thread uint* on) {
    if (l.act || l.d != 1 || W.w->fuse < 1) return false;
    thread const TState& s = c.s;
    int lost[2] = {0, 0};
    on[0] = on[1] = 0;
    for (int i = 0; i < 2; i++) {
        thread const GFighter& f = s.f[i];
        thread const WSide& me = l.s[i];
        int far = me.far[1];
        if (!f.alive || f.hp <= 0 || cheb(f.px, f.py, c.R->cx, c.R->cy) + far > s.zone_radius) return false;
        for (int k = 0; k < c.R->n_pads; k++) {
            if (s.pad_avail[k] && cheb(c.R->pad_x[k], c.R->pad_y[k], f.px, f.py) <= far) return false;
        }
        if (me.dash < 1) continue;
        bool runs = s.f[1 - i].power_until != NO_BUFF;
        int cost[9] = {0, 0, 0, 0, 0, 0, 0, 0, 0};
        for (int j = 0; j < s.n_proj; j++) {
            thread const GProj& p = s.p[j];
            if (p.owner == i || cheb(p.px, p.py, f.px, f.py) > imax_(p.speed, 1) + 2) continue;
            Fl q;
            int2 way[7];
            int n = 0;
            if (!fl_of(c, W, p, q) || fl_tick(c, W, q, way, n) == 2) {
                c.flags |= F_RAY;
                return false;
            }
            uint hit = 0;
            for (int k = 0; k < n; k++) {
                int dx = way[k].x - f.px, dy = way[k].y - f.py;
                if (iabs_(dx) <= 1 && iabs_(dy) <= 1) hit |= 1u << ((dy + 1) * 3 + dx + 1);
            }
            int v = hit_damage(p.damage, c.R->armor);
            if (runs) v = powered(c, v);
            for (int k = 0; k < 9; k++) cost[k] += (hit >> k) & 1 ? v : 0;
        }
        for (int j = 0; j < c.n_ways; j++) {
            if (((c.air >> j) & 1) == 0 || c.ways[j].owner == i) continue;
            device const GWay& p = c.ways[j];
            if (p.m < 0) {
                c.flags |= F_RAY;
                return false;
            }
            uint hit = 0;
            for (int k = 0; k < p.m; k++) {
                int dx = p.then[2 * k] - f.px, dy = p.then[2 * k + 1] - f.py;
                if (iabs_(dx) <= 1 && iabs_(dy) <= 1) hit |= 1u << ((dy + 1) * 3 + dx + 1);
            }
            if (hit == 0) continue;
            int v = hit_damage(p.damage, c.R->armor);
            if (runs) v = powered(c, v);
            for (int k = 0; k < 9; k++) cost[k] += (hit >> k) & 1 ? v : 0;
        }
        for (int j = 0; j < s.n_areas; j++) {
            thread const GArea& a = s.a[j];
            if (a.owner == i || a.explodes != s.tick || cheb(a.px, a.py, f.px, f.py) > a.radius + 1) continue;
            int v = hit_damage(a.damage, c.R->armor);
            if (runs) v = powered(c, v);
            for (int k = 0; k < 9; k++) {
                if (in_blast(c, a.px, a.py, a.radius, f.px + k % 3 - 1, f.py + k / 3 - 1)) cost[k] += v;
            }
        }
        int stay = cost[4], best = stay, to = 12;
        if (stay != 0 && me.step <= 0) {
            for (int d = 0; d < 8; d++) {
                int v = cost[(DYS[d] + 1) * 3 + DXS[d] + 1];
                if (v >= best || step_blocked(c, f.px, f.py, d)) continue;
                best = v;
                to = (DYS[d] + 2) * 5 + DXS[d] + 2;
            }
        }
        on[i] = 1u << to;
        if (best < stay && l.meet) return false;
        lost[i] = best < f.hp ? best : f.hp + c.R->kill;
    }
    gain = lost[1 - x] - lost[x];
    return true;
}

// the four distances (left, right, up, down) as the picture shows them
inline int4 shown(int t, int4 q) {
    int4 out = int4(0);
    const int2 u[4] = {int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1)};
    for (int i = 0; i < 4; i++) {
        int2 v = turned(t, u[i].x, u[i].y);
        out[v.x < 0 ? 0 : (v.x > 0 ? 1 : (v.y < 0 ? 2 : 3))] = q[i];
    }
    return out;
}

struct Near {
    Sum sum;
    int most[2];
    int heals;
    bool hurt, stir;
};
inline void lose(thread const Ctx& c, thread int* most, int v, int times) {
    most[0] += v * times;
    most[1] += powered(c, v) * times;
}

// what is around fighter i
inline void gather(thread Ctx& c, thread const Win& W, thread const WLook& l, thread const int* radius, int t, int i, thread Near& a) {
    thread const TState& s = c.s;
    thread const GFighter& f = s.f[i];
    thread const WSide& me = l.s[i];
    int d = l.d, o = 1 - i;
    a.sum = Sum{0, 0};
    a.most[0] = 0;
    a.most[1] = 0;
    a.heals = 0;
    a.hurt = false;
    a.stir = false;
    for (int j = 0; j < s.n_proj; j++) {
        thread const GProj& p = s.p[j];
        if (p.owner != o || cheb(p.px, p.py, f.px, f.py) > me.hit[d] + imax_(p.speed, 1) * d + 1) continue;
        Sum on = Sum{0, 0};
        bool any = false;
        Fl q;
        if (!fl_of(c, W, p, q)) {
            c.flags |= F_RAY;
            return;
        }
        for (int k = 0; k < d; k++) {
            int2 at[7];
            int n = 0;
            int end = fl_tick(c, W, q, at, n);
            if (end == 2) {
                c.flags |= F_RAY;
                return;
            }
            for (int m = 0; m < n; m++) {
                if (cheb(at[m].x, at[m].y, f.px, f.py) > me.hit[k + 1]) continue;
                int2 v = turned(t, at[m].x - f.px, at[m].y - f.py);
                if (d == 1) {
                    sat(a.sum, W_SHOT, v, (ulong)(long)p.damage & 0xFFFF);
                } else {
                    sat(on, W_SHOT, v, (ulong)k);
                }
                any = true;
            }
            if (end == 1) break;
        }
        if (any) {
            if (d > 1) sput(a.sum, (W_GROUP << 56) ^ on.a ^ rotl(on.b, 23) ^ ((ulong)(long)p.damage * 0x9E3779B97F4A7C15UL));
            lose(c, a.most, hit_damage(p.damage, c.R->armor), 1);
            a.hurt = true;
            a.stir = true;
        }
    }
    // (those kept as `GWay`s: one tick is left)
    for (int j = 0; j < c.n_ways; j++) {
        if (((c.air >> j) & 1) == 0 || c.ways[j].owner != o) continue;
        device const GWay& p = c.ways[j];
        if (p.m < 0 || d != 1) {
            c.flags |= F_RAY;
            return;
        }
        bool any = false;
        for (int m = 0; m < p.m; m++) {
            int dx = p.then[2 * m] - f.px, dy = p.then[2 * m + 1] - f.py;
            if (imax_(iabs_(dx), iabs_(dy)) > me.hit[1]) continue;
            sat(a.sum, W_SHOT, turned(t, dx, dy), (ulong)(long)p.damage & 0xFFFF);
            any = true;
        }
        if (any) {
            lose(c, a.most, hit_damage(p.damage, c.R->armor), 1);
            a.hurt = true;
            a.stir = true;
        }
    }
    bool steps = me.step + c.R->move_cooldown < d;
    for (int j = 0; j < s.n_areas; j++) {
        thread const GArea& b = s.a[j];
        if (b.owner != o) continue;
        int left = imax_(b.explodes - s.tick, 0);
        bool blast = left < d, slow = b.slow > 0 && steps;
        int by = blast && !slow ? me.hit[left + 1] : me.far[d];
        if (!(blast || slow) || cheb(b.px, b.py, f.px, f.py) > by + b.radius) continue;
        ulong v = (ulong)imin_(left, d) | (blast ? (ulong)(long)b.damage & 0xFF : 0) << 5 | (slow ? (ulong)(long)b.slow & 15 : 0) << 13 | ((ulong)(long)b.radius & 15) << 17;
        sat(a.sum, W_FROST, turned(t, b.px - f.px, b.py - f.py), v);
        if (blast) {
            a.stir = true;
            lose(c, a.most, hit_damage(b.damage, c.R->armor), 1);
            a.hurt = true;
        }
    }
    for (int k = 0; k < c.R->n_pads; k++) {
        int far = cheb(c.R->pad_x[k], c.R->pad_y[k], f.px, f.py);
        int wait = s.pad_avail[k] ? 0 : imax_(s.pad_respawn[k] - s.tick, 1);
        if (far > me.far[d] || wait >= d) continue;
        int first = 0;
        while (first < d && me.far[first + 1] < far) first++;
        bool health = c.R->pad_kind[k] == 0;
        sat(a.sum, W_PAD, turned(t, c.R->pad_x[k] - f.px, c.R->pad_y[k] - f.py), (wait <= first ? 0 : (ulong)wait) | (ulong)health << 8);
        a.heals += health;
        a.stir = true;
    }
    int cx = c.R->cx, cy = c.R->cy;
    bool outside = false;
    for (int k = 0; k < d; k++) {
        int r = radius[k], w = me.far[k + 1];
        int4 q = int4(f.px - cx + r, cx + r - f.px, f.py - cy + r, cy + r - f.py);
        if (any(q < int4(w))) {
            q = shown(t, q);
            ulong v = 0;
            for (int m = 0; m < 4; m++) v = v << 8 | (ulong)(iclamp(q[m], -w - 1, w) + 100);
            sput(a.sum, W_ZONE << 56 | (ulong)k << 48 | v);
            outside = true;
        }
    }
    if (outside) {
        int all = 0;
        for (int k = 0; k < d; k++) {
            int v = c.R->z_dbase + c.R->z_dstep * idiv_e(f.ticks_outside + k, c.R->z_dstep_ticks);
            sput(a.sum, W_ZONE << 56 | 1UL << 55 | (ulong)k << 32 | (ulong)(long)v);
            all += v;
        }
        a.most[0] += all;
        a.most[1] += all;
        a.stir = true;
    }
}

// The key in one picture.
inline Hsh print(thread Ctx& c, thread const Win& W, int x, thread const WLook& l, int t) {
    thread const TState& s = c.s;
    constant GWin& w = *W.w;
    int d = l.d;
    Hsh h = Hsh{0x5BD1E9959D1CA3E5UL ^ w.seed, 0x27D4EB2F165667C5UL};
    int radius[WD];
    for (int k = 0; k < d; k++) radius[k] = k == 0 ? s.zone_radius : imin_(zone_radius_at(c, s.tick + k - 1), s.zone_radius);
    Near both[2];
    gather(c, W, l, radius, t, x, both[0]);
    gather(c, W, l, radius, t, 1 - x, both[1]);
    bool any_ = l.act || both[0].stir || both[1].stir;
#ifdef WAVE
    c.quiet = !any_;
    c.idle = 0;
    c.loss[0] = c.loss[1] = 0;
    c.heal[0] = c.heal[1] = 0;
#endif
    bool touch = any_ && (l.act || l.meet);
    hadd(h, (long)((ulong)d | (ulong)iclamp(c.R->max_ticks - s.tick, 0, d) << 8 | (ulong)touch << 16));
    if (touch) {
        int2 v = turned(t, s.f[1 - x].px - s.f[x].px, s.f[1 - x].py - s.f[x].py);
        hadd(h, (long)((ulong)(long)(v.x + 512) << 16 | (ulong)(long)(v.y + 512)));
    }
    bool dies = false;
    for (int z = 0; z < 2; z++) {
        int i = z == 0 ? x : 1 - x, o = 1 - i;
        thread Near& a = both[z];
        thread const GFighter& f = s.f[i];
        thread const WSide& me = l.s[i];
        thread const WSide& it = l.s[o];
        if (!(touch || a.stir)) {
#ifdef WAVE
            c.idle |= 5u << z;
#endif
            hadd(h, (long)(1UL << 63));
            continue;
        }
        int far = me.far[d];
        int wide = far + (l.s[0].can_gun || l.s[1].can_gun ? w.gun_far * d / 2 + 1 : 0);
        bool wall = true;
        if (w.walls) {
            if (l.s[0].can_frost || l.s[1].can_frost) wide = imax_(wide, far + w.frost_far / 2 + 2);
            hadd(h, (long)W.around[w.around + ((t * c.R->h + f.py) * c.R->w + f.px) * RADII + imin_(wide, RADII - 1)]);
        } else {
            int4 q = int4(f.px - w.lox, w.hix - f.px, f.py - w.loy, w.hiy - f.py);
            wall = any(q < int4(far));
            if (any(q < int4(wide))) {
                q = shown(t, q);
                ulong v = 0;
                for (int m = 0; m < 4; m++) v = v << 8 | (ulong)(long)imin_(q[m], wide);
                sput(a.sum, W_EDGE << 56 | v);
            }
        }
        if (it.can_gun) lose(c, a.most, w.gun_damage, uses(it.gun, w.gun_every, d));
        if (it.can_burst) {
            int times = uses(it.burst, w.burst_every, d);
            lose(c, a.most, w.burst_damage, times);
            if (wall) lose(c, a.most, w.slam, times);
        }
        bool frosts = it.can_frost && d - it.frost > w.fuse;
        if (frosts) lose(c, a.most, w.frost_damage, uses(it.frost, w.frost_every, d - w.fuse));
        bool hits = a.hurt || it.can_gun || it.can_burst || frosts;
        int left = s.f[o].power_until;
        int runs = hits && left != NO_BUFF ? iclamp(left - s.tick, 0, d - 1) + 1 : 0;
        bool gets = false;
        for (int k = 0; k < c.R->n_pads; k++) {
            gets = gets || (c.R->pad_kind[k] != 0 && cheb(c.R->pad_x[k], c.R->pad_y[k], s.f[o].px, s.f[o].py) <= it.far[d] && (s.pad_avail[k] || s.pad_respawn[k] - s.tick < d));
        }
        int most = runs > 0 || gets ? a.most[1] : a.most[0];
#ifdef WAVE
        if (!hits) c.idle |= 4u << z;
        c.loss[z] = most;
        c.heal[z] = a.heals;
#endif
        ulong hp = f.hp <= most || (a.heals > 0 && f.hp + w.heal * a.heals > c.R->max_hp) ? (ulong)imax_(f.hp, 0) + 1 : 0;
        ulong v = (ulong)me.step | (ulong)me.dash << 5 | (ulong)(me.can_gun ? me.gun : d) << 10 | (ulong)(me.can_burst ? me.burst : d) << 15 | (ulong)(me.can_frost ? me.frost : d) << 20;
        hadd(h, (long)(v | (ulong)runs << 25 | hp << 30 | (ulong)(long)wide << 40 | (ulong)(f.alive != 0) << 50 | (ulong)(f.invulnerable != 0) << 51));
        hadd(h, (long)a.sum.a);
        hadd(h, (long)a.sum.b);
        dies = dies || f.hp <= most;
    }
    if (dies && c.R->kill != 0) hadd(h, (long)(7UL << 56 | (ulong)(uint)c.R->kill));
    return h;
}

// `Window::key_of` (`pic`: the picture it is of)
inline Hsh win_key(thread Ctx& c, thread const Win& W, int x, thread const WLook& l, thread int& pic) {
    int rx = c.s.f[1 - x].px - c.s.f[x].px, ry = c.s.f[1 - x].py - c.s.f[x].py;
    // (which pictures there are first: the 32 plays next to each other then take their first one
    // together, whichever it is, and not one after another)
    uint are = 0;
    for (int t = 0; t < 8; t++) {
        int2 v = turned(t, rx, ry);
        are |= (uint)(v.x >= v.y && v.y >= 0) << t;
    }
    if (rx == 0 && ry == 0) are = 1;
    // (one, or two on a line or a diagonal. As a loop over them, some plays got a key with its last
    // words 0, others each time: only with this loop, on an M5, and only the second key of a play)
    pic = (int)ctz(are);
    Hsh best = print(c, W, x, l, pic);
    are &= are - 1;
    if (are != 0) {
        int t = (int)ctz(are);
        Hsh k = print(c, W, x, l, t);
        if (k.a < best.a || (k.a == best.a && k.b < best.b)) {
            best = k;
            pic = t;
        }
    }
    return best;
}
inline Hsh win_key(thread Ctx& c, thread const Win& W, int x, thread const WLook& l) {
    int pic;
    return win_key(c, W, x, l, pic);
}

// ---------------------------------------------------------------- lines
//
// One turn of one side against every turn of the other, for many positions: each pair is played,
// and what is left to win in the ticks after it looked up in the CPU's own table by the
// fingerprint of where it leads. A pair that is not there is written down as a game for the
// caller to have solved (`last_*` solve those of one tick, from the states and flights this
// leaves).

//
// Before that, turns that come to the same are found (`line_*`): a turn is a body (a move with
// the repulsor, frost or nothing) and maybe a shot, and with the other side's turn staying all
// a shot does is hit in this tick, or cross tiles the other can still be on when it gets there,
// or neither. One turn of each kind is played, and stands for the rest.

struct GNode {
    uint world_x;  // which map and rules, our seat in bit 8, the ticks left after the pair from bit 9
    uint quick;    // its shots in the air are there as `GWay`s
    uint codes[2]; // where its turns are: ours, theirs; after the codes the body of each, and
                   // after those the bodies' codes
    uint n[2];     // turns
    uint nb[2];    // bodies
};
struct GLine {
    uint node;
    uint first;    // its cells start here
    uint turn;     // the turn that stays; bit 31: it is theirs, and the cells run over ours
    uint base;     // its bodies start here
    uint slots;    // its part of the table of kinds starts here
    uint mask;     // the last slot of it
    uint pad[2];   // bit 30 of `turn`: its cells start at this turn of the list, its bodies at that one
};
static_assert(sizeof(GLine) == 32, "GLine");
// the ticks left after the pair (LEFT: a program for so many and no others)
#ifdef LEFT
#define TICKS(q) LEFT
#else
#define TICKS(q) (int)((q).world_x >> 9)
#endif
inline uint first_turn(device const GLine& l) { return (l.turn >> 30) & 1 ? l.pad[0] : 0; }
inline uint first_body(device const GLine& l) { return (l.turn >> 30) & 1 ? l.pad[1] : 0; }
// A line's turn against one body of the other side, no shot fired by it.
struct GBase {
    short mx, my;  // where its move ends: a shot is aimed from there
    short fx, fy;  // and where a push leaves it: it flies from there
    short ux, uy;  // where the other ends
    uchar what;    // 1: the other dashes (nothing hits it this tick), 2: no kinds here
    uchar hit[WN]; // how far from there it can be hit in each tick after
};
static_assert(sizeof(GBase) == 30, "GBase");
struct GCell {
    ulong v;       // the worth of what is left: an f64's bits (HIT), or a whole number (EVEN)
    short g;       // the tick's gain
    short floor[2];
    ushort what;
};
struct GMiss {
    ulong k[2];    // the key from our side
    ulong o[2];    // and from theirs
    ulong side[2]; // what the lists of turns depend on (`last::side_key`): ours, theirs (two and
                   // more ticks from the end: about what it is worth, from its next tick)
    uint cell;
    int here;      // our lead there
    uint rep;      // the miss that stands for it (`ones_same`), and what became of that one
    ushort what;
    short val;
};
static_assert(sizeof(GNode) == 32, "GNode");
static_assert(sizeof(GCell) == 16, "GCell");
static_assert(sizeof(GMiss) == 64, "GMiss");
// (the key of a position where the game is over)
constant ulong OVER = 0x4F5645524F564552;
constant ushort C_HIT = 0, C_EVEN = 1, C_MISS = 2, C_CPU = 3, C_FULL = 4;

inline ulong side_key(thread const TState& s, int seat) {
    ulong k = 0;
    for (int z = 0; z < 2; z++) {
        thread const GFighter& f = s.f[z == 0 ? seat : 1 - seat];
        k = k << 8 | (ulong)(uchar)f.px;
        k = k << 8 | (ulong)(uchar)f.py;
        k = k << 1 | (ulong)(f.alive != 0);
        k = k << 1 | (ulong)(f.state == IDLE);
        k = k << 1 | (ulong)(f.cd_move <= 0);
        k = k << 1 | (ulong)(f.cd_dash <= 0);
        for (int a = 0; a < 4; a++) k = k << 1 | (ulong)(f.cd_attack[a] <= 0);
    }
    return k;
}

// (`quick`: its shots in the air are `c.ways`)
inline void load(thread Ctx& c, device const GState& in, bool quick = false) {
    c.s.seed = 0;
    c.s.rng = 0;
    c.s.tick = in.tick;
    c.s.n_proj = quick ? 0 : in.n_proj;
    c.s.n_areas = in.n_areas;
    c.s.next_id = in.next_id;
    c.s.zone_radius = in.zone_radius;
    c.s.res_set = in.res_set;
    c.s.f[0] = in.f[0];
    c.s.f[1] = in.f[1];
    c.n_in = c.s.n_proj;
    c.n_ways = quick ? in.n_proj : 0;
    c.air = 0;
    for (int j = 0; j < c.n_in; j++) c.s.p[j] = in.p[j];
    for (int j = 0; j < in.n_areas; j++) c.s.a[j] = in.a[j];
    for (int k = 0; k < NPADS; k++) {
        c.s.pad_avail[k] = in.pad_avail[k];
        c.s.pad_respawn[k] = in.pad_respawn[k];
    }
    c.hp_lost[0] = 0;
    c.hp_lost[1] = 0;
    c.slam[0] = 0;
    c.slam[1] = 0;
    c.flags = 0;
    c.who = -1;
}

// ---------------------------------------------------------------- groups (`marshal::mill::group`)
//
// A turn with bit 31 is one move with several shots in the air at once: the move in the low 8
// bits, which turn of the list its shots start at in the next 16, how many less one in the 5
// after.
constant int MOST_WAYS = 16;
inline bool is_group(uint code) { return (code >> 31) != 0; }

// `Window::way`: the tiles of a shot's way that can matter, in one number; false: none can
inline bool way(thread Ctx& c, thread const Win& W, thread const WLook& l, thread const GProj& p, thread Sum& on) {
    int i = 1 - p.owner;
    thread const GFighter& f = c.s.f[i];
    on = Sum{0, 0};
    Fl q;
    if (!fl_of(c, W, p, q)) {
        c.flags |= F_RAY;
        return false;
    }
    bool any = false;
    for (int k = 0; k < l.d; k++) {
        int2 at[7];
        int n = 0;
        int end = fl_tick(c, W, q, at, n);
        if (end == 2) {
            c.flags |= F_RAY;
            return false;
        }
        for (int m = 0; m < n; m++) {
            if (cheb(at[m].x, at[m].y, f.px, f.py) > l.s[i].hit[k + 1]) continue;
            sat(on, W_SHOT, int2(at[m].x - f.px, at[m].y - f.py), (ulong)k);
            any = true;
        }
        if (end == 1) break;
    }
    return any;
}

// The other shots of a group are put in the air next to the one just played (`c.went`), each way
// once. False: one of them hits at once, `again`, and is to be played alone.
inline bool volley(thread Ctx& c, thread const Win& W, thread const WLook& l, device const uint* codes, uint n, thread uint& again) {
    ulong2 seen[MOST_WAYS];
    int ways = 0, i = c.who;
    // (none in the air is kept that can hit nobody any more: there is little room)
    int kept = 0;
    for (int j = 0; j < c.s.n_proj; j++) {
        Sum on;
        if (!way(c, W, l, c.s.p[j], on)) continue;
        if (c.went == 1 && j == c.put) seen[ways++] = ulong2(on.a, on.b);
        if (kept != j) c.s.p[kept] = c.s.p[j];
        kept++;
    }
    if (c.flags != 0) return true;
    c.s.n_proj = kept;
    for (uint m = 0; m < n && c.flags == 0; m++) {
        uint a = codes[m] >> 8;
        int dx = (int)((a >> 6) & 255) - 64 - c.aim[0], dy = (int)((a >> 14) & 255) - 64 - c.aim[1];
        GProj p;
        p.id = c.s.next_id;
        p.owner = i;
        p.attack = c.shot;
        p.ox = c.from[0];
        p.oy = c.from[1];
        p.tx = p.ox + dx;
        p.ty = p.oy + dy;
        p.traveled = 0;
        p.max_travel = c.R->atk_range[c.shot] < 0 ? UNLIMITED : c.R->atk_range[c.shot] * (int)SUB;
        p.px = p.ox;
        p.py = p.oy;
        p.ex = p.ox * (int)SUB;
        p.ey = p.oy * (int)SUB;
        p.speed = c.R->atk_speed[c.shot];
        p.damage = c.R->atk_damage[c.shot];
        p.bounces_left = c.R->atk_bounces[c.shot];
        int hit = -1;
        c.s.f[1 - i].invulnerable = c.safe;
        int still = fly_new(c, p, hit);
        c.s.f[1 - i].invulnerable = 0;
        if (c.flags != 0) return true;
        if (hit >= 0) {
            again = m;
            return false;
        }
        Sum on;
        if (!still || !way(c, W, l, p, on)) continue;
        bool had = false;
        for (int k = 0; k < ways; k++) had = had || (seen[k].x == on.a && seen[k].y == on.b);
        if (had) continue;
        // (`group::ROOM`: shots fired later need some too)
        if (ways == MOST_WAYS || c.s.n_proj >= TP - 2) {
            c.flags |= F_PROJ;
            return true;
        }
        seen[ways++] = ulong2(on.a, on.b);
        c.s.p[c.s.n_proj++] = p;
    }
    return true;
}

// Each line's turn against every body of the other side.
kernel void line_bodies(constant GRules* worlds [[buffer(0)]],
                        device const uchar* walls [[buffer(1)]],
                        device const uchar* blocked [[buffer(2)]],
                        device const uchar* los [[buffer(3)]],
                        device const GSweep* sweeps [[buffer(5)]],
                        device GBase* bases [[buffer(7)]],
                        device const GWay* ways [[buffer(8)]],
                        device const uint* base_line [[buffer(10)]],
                        device const GNode* nodes [[buffer(16)]],
                        device const uint* codes [[buffer(17)]],
                        device const GLine* lines [[buffer(18)]],
                        constant GWin* wins [[buffer(21)]],
                        device const ulong* around [[buffer(22)]],
                        device const uchar* reach [[buffer(23)]],
                        device const uchar* legs [[buffer(24)]],
                        device const GState* states [[buffer(28)]],
                        device const GFlight* flights [[buffer(29)]],
                        uint gid [[thread_position_in_grid]]) {
    if (base_line[gid] == 0xFFFFFFFF) return;
    device const GLine& ln = lines[base_line[gid]];
    device const GNode& q = nodes[ln.node];
    uint x = (q.world_x >> 8) & 1;
    int d = (int)(q.world_x >> 9);
    // (z: the side the cells run over, 0 ours)
    uint z = (ln.turn >> 31) != 0 ? 0 : 1, i = z == 0 ? x : 1 - x, o = 1 - i;
    CTX(c)
    c.R = &worlds[q.world_x & 127];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights + (ulong)ln.node * GP;
    c.ways = ways + (ulong)ln.node * GP;
    load(c, states[ln.node], q.quick != 0);
    uint t[2];
    t[i] = codes[q.codes[z] + 2 * q.n[z] + first_body(ln) + gid - ln.base];
    t[o] = codes[q.codes[1 - z] + (ln.turn & 0x3FFFFFFF)];
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    GBase b;
    b.what = 2;
    if (c.flags == 0) step(c, t0, t1, 0);
    if (c.flags == 0 && !c.s.res_set) {
        b.what = ((t[o] >> 4) & 15) >= 2 ? 1 : 0;
        b.fx = b.mx = (short)c.s.f[i].px;
        b.fy = b.my = (short)c.s.f[i].py;
        b.ux = (short)c.s.f[o].px;
        b.uy = (short)c.s.f[o].py;
        Win W;
        W.w = &wins[q.world_x & 127];
        W.around = around;
        W.reach = reach;
        W.legs = legs;
        WLook l;
        look(c, W, d, l);
        for (int k = 0; k <= d; k++) b.hit[k] = (uchar)imin_(l.s[o].hit[k], 255);
        // a shot is aimed from where the move ended before the other's repulsor
        uint a = t[o] >> 8;
        if ((a & 7) >= 2 && c.R->atk_kind[(a >> 3) & 3] == 2) {
            load(c, states[ln.node], q.quick != 0);
            t[o] &= 255;
            t0 = decode(c, t[0]);
            t1 = decode(c, t[1]);
            step(c, t0, t1, 0);
            b.mx = (short)c.s.f[i].px;
            b.my = (short)c.s.f[i].py;
            if (c.flags != 0) b.what = 2;
        }
    }
    bases[gid] = b;
}

// What each turn of a line comes to, in one number.
kernel void line_shots(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const GBase* bases [[buffer(7)]],
                       device ulong* kinds [[buffer(11)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const uint* codes [[buffer(17)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       constant GWin* wins [[buffer(21)]],
                       device const uchar* legs [[buffer(24)]],
                       uint gid [[thread_position_in_grid]]) {
    if (cell_line[gid] == 0xFFFFFFFF) return;
    device const GLine& ln = lines[cell_line[gid]];
    device const GNode& q = nodes[ln.node];
    int d = (int)(q.world_x >> 9);
    uint z = (ln.turn >> 31) != 0 ? 0 : 1, run = first_turn(ln) + gid - ln.first;
    uint code = codes[q.codes[z] + run], body = codes[q.codes[z] + q.n[z] + run];
    CTX(c)
    c.R = &worlds[q.world_x & 127];
    c.walls = walls;
    uint a = code >> 8;
    // (its body alone: 0)
    ulong kind = (ulong)body << 3;
    if (is_group(code)) {
        device const GBase& b = bases[ln.base + body - first_body(ln)];
        Win W;
        W.w = &wins[q.world_x & 127];
        W.legs = legs;
        kind |= 2;
        ulong seen[MOST_WAYS];
        int ways = 0;
        uint many = ((code >> 24) & 31) + 1;
        uint gun = (codes[q.codes[z] + ((code >> 8) & 0xFFFF)] >> 11) & 7;
        bool odd = b.what == 2 || c.R->atk_range[gun] >= 0, now = false;
        for (uint j = 0; j < many && !odd && !now; j++) {
            uint t = codes[q.codes[z] + ((code >> 8) & 0xFFFF) + j] >> 8;
            Fl f = Fl{b.fx, b.fy, (int)((t >> 6) & 255) - 64 - b.mx, (int)((t >> 14) & 255) - 64 - b.my, 0, c.R->atk_bounces[(t >> 3) & 7]};
            if (f.dx == 0 && f.dy == 0) continue;
            Sum on = Sum{0, 0};
            bool any = false;
            for (int k = -1; k < d && !now; k++) {
                int2 at[7];
                int n = 0;
                int end = fl_tick(c, W, f, at, n);
                if (end == 2) {
                    odd = true;
                    break;
                }
                int far = k < 0 ? 0 : b.hit[k + 1];
                if (k < 0 && b.what == 1) far = -1;
                for (int m = 0; m < n; m++) {
                    if (cheb(at[m].x, at[m].y, b.ux, b.uy) > far) continue;
                    if (k < 0) {
                        now = true;
                        break;
                    }
                    sat(on, W_SHOT, at[m], (ulong)k);
                    any = true;
                }
                if (end == 1) break;
            }
            if (!any || now) continue;
            ulong v = on.a ^ rotl(on.b, 23);
            bool had = false;
            for (int k = 0; k < ways; k++) had = had || seen[k] == v;
            if (had) continue;
            if (ways == MOST_WAYS) {
                odd = true;
            } else {
                seen[ways++] = v;
            }
        }
        if (odd) {
            kind = 1UL << 63 | run;
        } else if (now) {
            kind -= 1;
        } else if (ways > 0) {
            ulong v = seen[0];
            for (int k = 1; k < ways; k++) v = (k == 1 ? (v ^ (v >> 31)) * 0xC2B2AE3D27D4EB4FUL : v) + (seen[k] ^ (seen[k] >> 31)) * 0xC2B2AE3D27D4EB4FUL;
            kind = (v + body * 0x9E3779B97F4A7C15UL) >> 1 | 1UL << 62;
        }
    } else if ((a & 7) == 4 && c.R->atk_kind[(a >> 3) & 7] == 0) {
        device const GBase& b = bases[ln.base + body - first_body(ln)];
        Win W;
        W.w = &wins[q.world_x & 127];
        W.legs = legs;
        Fl f = Fl{b.fx, b.fy, (int)((a >> 6) & 255) - 64 - b.mx, (int)((a >> 14) & 255) - 64 - b.my, 0, c.R->atk_bounces[(a >> 3) & 7]};
        if (b.what == 2 || c.R->atk_range[(a >> 3) & 7] >= 0) {
            kind = 1UL << 63 | run;
        } else if (f.dx != 0 || f.dy != 0) {
            // 1: it hits now, 2: it does nothing more, else by the tiles
            kind |= 2;
            Sum on = Sum{0, 0};
            bool any = false;
            for (int k = -1; k < d; k++) {
                int2 at[7];
                int n = 0;
                int end = fl_tick(c, W, f, at, n);
                if (end == 2) {
                    kind = 1UL << 63 | run;
                    any = false;
                    break;
                }
                int far = k < 0 ? 0 : b.hit[k + 1];
                if (k < 0 && b.what == 1) far = -1;
                bool hit = false;
                for (int m = 0; m < n; m++) {
                    if (cheb(at[m].x, at[m].y, b.ux, b.uy) > far) continue;
                    if (k < 0) {
                        hit = true;
                        break;
                    }
                    sat(on, W_SHOT, at[m], (ulong)k);
                    any = true;
                }
                if (hit) {
                    kind += -1;
                    break;
                }
                if (end == 1) break;
            }
            if (any) kind = ((on.a ^ rotl(on.b, 23)) + body * 0x9E3779B97F4A7C15UL) >> 1 | 1UL << 62;
        }
    }
    kinds[gid] = kind;
}

kernel void line_clear(device uint* slots [[buffer(13)]], uint gid [[thread_position_in_grid]]) {
    slots[gid] = 0;
}

struct Counts {
    atomic_uint n_miss, n_play;
    uint groups[3];
};

// The first turn of each kind to get to the table stands for it.
kernel void line_same(device const ulong* kinds [[buffer(11)]],
                      device uint* stands [[buffer(12)]],
                      device atomic_uint* slots [[buffer(13)]],
                      device uint* to_play [[buffer(14)]],
                      device const GLine* lines [[buffer(18)]],
                      device const uint* cell_line [[buffer(19)]],
                      device Counts& n [[buffer(26)]],
                      uint gid [[thread_position_in_grid]]) {
    if (cell_line[gid] == 0xFFFFFFFF) return;
    device const GLine& ln = lines[cell_line[gid]];
    ulong kind = kinds[gid];
    ulong h = kind * 0x9E3779B97F4A7C15UL;
    uint at = (uint)(h >> 32);
    while (true) {
        device atomic_uint& s = slots[ln.slots + (at & ln.mask)];
        uint was = atomic_load_explicit(&s, memory_order_relaxed);
        if (was == 0) {
            if (atomic_compare_exchange_weak_explicit(&s, &was, gid + 1, memory_order_relaxed, memory_order_relaxed)) {
                stands[gid] = gid;
                to_play[atomic_fetch_add_explicit(&n.n_play, 1, memory_order_relaxed)] = gid;
                return;
            }
            if (was == 0) continue;
        }
        if (kinds[was - 1] == kind) {
            stands[gid] = was - 1;
            return;
        }
        at++;
    }
}

kernel void line_groups(device Counts& n [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    n.groups[0] = (atomic_load_explicit(&n.n_play, memory_order_relaxed) + 31) / 32;
    n.groups[1] = 1;
    n.groups[2] = 1;
}

kernel void play_lines(constant GRules* worlds [[buffer(0)]],
                  device const uchar* walls [[buffer(1)]],
                  device const uchar* blocked [[buffer(2)]],
                  device const uchar* los [[buffer(3)]],
                  device GState* miss_states [[buffer(4)]],
                  device const GSweep* sweeps [[buffer(5)]],
                  device GWay* miss_ways [[buffer(6)]],
                  device const GWay* ways [[buffer(8)]],
                  device const GNode* nodes [[buffer(16)]],
                  device const uint* codes [[buffer(17)]],
                  device const GLine* lines [[buffer(18)]],
                  device const uint* cell_line [[buffer(19)]],
                  device GCell* outs [[buffer(20)]],
                  constant GWin* wins [[buffer(21)]],
                  device const ulong* around [[buffer(22)]],
                  device const uchar* reach [[buffer(23)]],
                  device const uchar* legs [[buffer(24)]],
                  device const ulong4* last_table [[buffer(25)]],
                  device const uint* to_play [[buffer(14)]],
                  device Counts& count [[buffer(26)]],
                  device GMiss* misses [[buffer(27)]],
                  device const GState* states [[buffer(28)]],
                  device const GFlight* flights [[buffer(29)]],
                  device const ulong4* near_table [[buffer(30)]],
                  constant uint* lim [[buffer(15)]],
                  uint tid [[thread_position_in_grid]]) {
    if (tid >= atomic_load_explicit(&count.n_play, memory_order_relaxed)) return;
    uint gid = to_play[tid];
    // (lim: the last slot of the table of last ticks and of the one of longer games, the most
    // misses there is room for, and 1 to look nothing up: a check of the keys)
    device const GLine& ln = lines[cell_line[gid]];
    uint n = ln.node;
    device const GNode& q = nodes[n];
    uint x = (q.world_x >> 8) & 1;
    int d = TICKS(q);
    CTX(c)
    c.R = &worlds[q.world_x & 127];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights + (ulong)n * GP;
    c.ways = ways + (ulong)n * GP;
    load(c, states[n], q.quick != 0);
    GCell o;
    o.v = 0;
    o.floor[0] = 0;
    o.floor[1] = 0;
    o.what = C_CPU;
    int before = lead(c, x);
    uint t[2], run = first_turn(ln) + gid - ln.first, stay = ln.turn & 0x3FFFFFFF;
    bool theirs = (ln.turn >> 31) != 0;
    t[x] = codes[q.codes[0] + (theirs ? run : stay)];
    t[1 - x] = codes[q.codes[1] + (theirs ? stay : run)];
    // (a group: its first shot that can be fired, and then the others next to it)
    uint i = theirs ? x : 1 - x, many = 0, m0 = 0;
    device const uint* of = codes + q.codes[theirs ? 0 : 1];
    if (is_group(t[i])) {
        of += (t[i] >> 8) & 0xFFFF;
        many = ((t[i] >> 24) & 31) + 1;
        t[i] = of[0];
        c.who = (int)i;
        c.shot = -1;
        c.went = 0;
    }
    Turn t0 = decode(c, t[0]);
    Turn t1 = decode(c, t[1]);
    // (STOP: how long a play takes up to there, for `VLAST_TRY`)
#if STOP == 1
    outs[gid].v = (ulong)(c.s.f[t0.mv & 1].px + c.s.a[t1.mv & 3].px + c.s.pad_avail[t1.tx & 7] + t0.ty + t1.dash);
    return;
#endif
    if (c.flags == 0) step(c, t0, t1, 0);
#if STOP == 2
    outs[gid].v = (ulong)(c.s.f[0].px + c.s.f[1].px + c.s.f[0].hp + c.s.f[1].hp + c.s.n_proj + c.air + c.flags + c.s.f[0].cd_attack[1] + c.s.f[1].cd_attack[1]);
    return;
#endif
    while (many != 0 && c.shot < 0 && c.flags == 0 && m0 + 1 < many) {
        t[i] = of[++m0];
        load(c, states[n]);
        c.who = (int)i;
        t0 = decode(c, t[0]);
        t1 = decode(c, t[1]);
        step(c, t0, t1, 0);
    }
    Win W;
    W.w = &wins[q.world_x & 127];
    W.around = around;
    W.reach = reach;
    W.legs = legs;
    WLook l;
    // (one that is aimed at the tile it would leave from is no shot, and the group says nothing)
    for (uint m = 0; many != 0 && c.shot >= 0 && m < many; m++) {
        uint a = of[m] >> 8;
        if ((int)((a >> 6) & 255) - 64 == c.aim[0] && (int)((a >> 14) & 255) - 64 == c.aim[1]) c.flags |= F_PROJ;
    }
    if (many != 0 && c.shot >= 0 && c.went != 2 && c.flags == 0 && !c.s.res_set) {
        look(c, W, d, l);
        uint hits = 0;
        if (!volley(c, W, l, of + m0 + 1, many - m0 - 1, hits) && c.flags == 0) {
            t[i] = of[m0 + 1 + hits];
            load(c, states[n]);
            t0 = decode(c, t[0]);
            t1 = decode(c, t[1]);
            step(c, t0, t1, 0);
        }
    }
    int here = lead(c, x);
    o.g = (short)(here - before);
    if (c.flags != 0) {
        o.v = c.flags;
        outs[gid] = o;
        return;
    }
#ifdef LEFT
    // (instead of the floors: where the one whose line it is stands after this tick, bits 25 to 30,
    // whether a shot could hit it in it, bit 31, and the tiles its answer to the last one rests on)
    uint own = 1 - i;
    uint stands_at = ((uint)c.s.f[own].px & 7) << 25 | ((uint)c.s.f[own].py & 7) << 28 | (((t[own] >> 4) & 15) >= 2 ? 0u : 1u << 31);
    o.floor[0] = (short)(ushort)stands_at;
    o.floor[1] = (short)(ushort)(stands_at >> 16);
#endif
#ifdef LEFT
    const bool kept = false;
#else
    // (lim[4]: a longer game needs to know the positions its bare moves lead to, for what their answers
    // rest on: such a one is written down like one that is not in the table, with its worth)
    bool kept = lim[4] != 0 && d >= 2 && ln.pad[0] + gid - ln.first < q.nb[theirs ? 0 : 1];
#endif
    if (c.s.res_set) {
        o.what = C_EVEN;
        uint m = kept ? atomic_fetch_add_explicit(&count.n_miss, 1, memory_order_relaxed) : lim[2];
        if (m < lim[2]) {
            GMiss r;
            r.k[0] = r.k[1] = r.o[0] = r.o[1] = OVER;
            r.side[0] = 0;
            r.side[1] = 3;
            r.cell = gid;
            r.here = here;
            r.rep = m;
            r.what = 0;
            r.val = 0;
            misses[m] = r;
            o.v = m;
            o.what = C_MISS;
            o.floor[0] = (short)(ushort)(((uint)c.s.f[x].px & 255) | ((uint)c.s.f[x].py & 255) << 8);
            o.floor[1] = (short)(ushort)(((uint)c.s.f[1 - x].px & 255) | ((uint)c.s.f[1 - x].py & 255) << 8);
        } else if (kept) {
            o.what = C_FULL;
        }
        outs[gid] = o;
        return;
    }
    look(c, W, d, l);
#if STOP == 3
    outs[gid].v = (ulong)(l.meet + l.act + l.s[0].hit[1] + l.s[1].hit[1]);
    return;
#endif
    int gain = 0;
    uint rest[2];
#ifdef LEFT
    o.floor[0] = (short)(ushort)(stands_at | TILES_ALL);
    o.floor[1] = (short)(ushort)((stands_at | TILES_ALL) >> 16);
#endif
    if (lim[3] == 0 && settled(c, W, x, l, gain, rest)) {
        o.v = (ulong)(long)gain;
#ifdef LEFT
        stands_at |= rest[own];
        o.floor[0] = (short)(ushort)stands_at;
        o.floor[1] = (short)(ushort)(stands_at >> 16);
#else
        o.floor[0] = (short)gain;
        o.floor[1] = (short)-gain;
#endif
        o.what = c.flags == 0 ? C_EVEN : C_CPU;
        outs[gid] = o;
        return;
    }
#if STOP == 4
    outs[gid].v = (ulong)gain;
    return;
#endif
    int pic;
    Hsh k = win_key(c, W, x, l, pic);
#if STOP == 5
    outs[gid].v = k.a ^ k.b;
    return;
#endif
    if (c.flags != 0) {
        o.v = c.flags | 1024;
        outs[gid] = o;
        return;
    }
    ulong4 e = d == 1 ? last_table[k.a & (ulong)lim[0]] : near_table[k.a & (ulong)lim[1]];
#if STOP == 6
    outs[gid].v = e.x ^ e.y ^ e.z ^ e.w;
    return;
#endif
    bool known = lim[3] == 0 && (e.x ^ e.z) == k.a && (e.y ^ rotl(e.w, 17) ^ e.z) == k.b;
#ifdef LEFT
    known = known && ((uint)(e.w >> 14) & TILES_ALL) != TILES_ASK;
#endif
    if (known && !kept) {
        o.v = e.z;
#ifdef LEFT
        // (kept as `last_put` does)
        stands_at |= tiles_turned((uint)(e.w >> (own == x ? 14 : 39)) & TILES_ALL, pic, true);
        o.floor[0] = (short)(ushort)stands_at;
        o.floor[1] = (short)(ushort)(stands_at >> 16);
#else
        o.floor[0] = d == 1 ? (short)((short)((ushort)e.w << 2) >> 9) : (short)(int)(uint)(e.w >> 32);
        o.floor[1] = d == 1 ? (short)((short)((ushort)e.w << 9) >> 9) : (short)(int)(uint)e.w;
#endif
        o.what = C_HIT;
        outs[gid] = o;
        return;
    }
    if ((int)popcount(c.air) + c.s.n_proj > GP) {
        // (more shots than there is room for: the CPU works it out)
        o.v = F_PROJ;
        outs[gid] = o;
        return;
    }
    uint m = atomic_fetch_add_explicit(&count.n_miss, 1, memory_order_relaxed);
    if (m >= lim[2]) {
        o.what = C_FULL;
        outs[gid] = o;
        return;
    }
    GMiss r;
    r.k[0] = k.a;
    r.k[1] = k.b;
#ifdef LEFT
    // (not worked out in games of two ticks: it takes as long as the first key, and next to
    // nobody asks for a position from the other side)
    r.o[0] = 0;
    // (which picture its key is of, and whose line it is: `ones_put`, `cells_fill`)
    r.o[1] = (ulong)pic << 60 | (ulong)(own == x ? 0 : 1) << 63;
#else
    Hsh other = win_key(c, W, 1 - x, l);
    r.o[0] = other.a;
    r.o[1] = other.b;
#endif
    r.side[0] = side_key(c.s, x);
    r.side[1] = side_key(c.s, 1 - x);
    r.cell = gid;
    r.here = here;
    r.rep = m;
    r.what = 0;
    r.val = 0;
    misses[m] = r;
#if STOP == 7
    return;
#endif
    if (d == 1 || lim[3] != 0) {
    device GState& to = miss_states[m];
    to.seed = 0;
    to.rng = 0;
    to.tick = c.s.tick;
    to.n_areas = c.s.n_areas;
    to.next_id = c.s.next_id;
    to.zone_radius = c.s.zone_radius;
    to.res_set = 0;
    to.f[0] = c.s.f[0];
    to.f[1] = c.s.f[1];
    // (what a shot is after the tick does not matter in the last one)
    int np = 0;
    for (int j = 0; j < c.n_ways; j++) {
        if (((c.air >> j) & 1) == 0) continue;
        // (as it was before the tick, and marked: the CPU flies those it is asked about)
        to.p[np] = states[n].p[j];
        to.p[np].id |= 0x80000000;
        device GWay& w = miss_ways[m * GP + np];
        device const GWay& p = c.ways[j];
        w.n = p.m;
        w.kept = 0;
        w.owner = p.owner;
        w.m = 0;
        w.damage = p.damage;
        for (int i = 0; i < 2 * p.m; i++) w.on[i] = p.then[i];
        np++;
    }
    for (int j = 0; j < c.s.n_proj; j++) {
        to.p[np] = c.s.p[j];
        device GWay& w = miss_ways[m * GP + np];
        np++;
        w.kept = 0;
        w.owner = (char)c.s.p[j].owner;
        w.m = 0;
        w.damage = (short)c.s.p[j].damage;
        Fl f;
        int2 on[7];
        int cnt = 0;
        if (!fl_of(c, W, c.s.p[j], f) || fl_tick(c, W, f, on, cnt) == 2) {
            w.n = -1;
            continue;
        }
        w.n = (char)cnt;
        for (int i = 0; i < cnt; i++) {
            w.on[2 * i] = (char)on[i].x;
            w.on[2 * i + 1] = (char)on[i].y;
        }
    }
    to.n_proj = np;
    for (int j = 0; j < c.s.n_areas; j++) to.a[j] = c.s.a[j];
    for (int j = 0; j < NPADS; j++) {
        to.pad_avail[j] = c.s.pad_avail[j];
        to.pad_respawn[j] = c.s.pad_respawn[j];
    }
    }
    o.v = m;
    o.what = C_MISS;
    if (d >= 2) {
        // (where they stand there, ours first, and the picture its key is of)
        o.floor[0] = (short)(ushort)(((uint)c.s.f[x].px & 255) | ((uint)c.s.f[x].py & 255) << 8);
        o.floor[1] = (short)(ushort)(((uint)c.s.f[1 - x].px & 255) | ((uint)c.s.f[1 - x].py & 255) << 8);
        misses[m].val = (short)pic;
    }
    outs[gid] = o;
    if (known) {
        misses[m].side[0] = e.z;
        misses[m].side[1] = 3;
        return;
    }
    if (d == 1 || lim[3] != 0) return;
    // a first guess at its worth, from its next tick alone: `side[1]` 1, a number of hp in
    // `side[0]`; 2, an f64 there; 0, not known
    look(c, W, 1, l);
    int even = 0;
    ulong about[2] = {0, 0};
    if (settled(c, W, x, l, even, rest)) {
        about[0] = (ulong)(long)even;
        about[1] = 1;
    } else {
        Hsh one = win_key(c, W, x, l);
        ulong4 e1 = last_table[one.a & (ulong)lim[0]];
        if ((e1.x ^ e1.z) == one.a && (e1.y ^ rotl(e1.w, 17) ^ e1.z) == one.b) {
            about[0] = e1.z;
            about[1] = 2;
        }
    }
    misses[m].side[0] = about[0];
    misses[m].side[1] = c.flags == 0 ? about[1] : 0;
}
