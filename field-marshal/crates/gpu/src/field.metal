#ifdef WAVE
// What all shots of the other side that have no cells of their own come to against a side's mix (`wave_aims`): the
// least this side has for sure against any of them (from its own side), and likely.
// WvHead.tell: shots that get cells of their own in a wave, at most, where they lead to positions with more than one tick to go
struct WvAims {
    float least;           // (before that: what the side's guess is to hold)
    float likely;             // (without those that are to get cells of their own)
    uint n;                   // how many had cells of their own
    uint told;                // and get them now
    uint bites, close;        // how many are likely to be under what is to be held, and how many not proven to be over it
    uint duals, answers;      // (for a look: how many turns hold it down, bit 16: all are guessed ones; and how many answers to them were found)
};

// ---- where a side's plan can be found
//
// For each position and side: how likely at most, whatever the other does, the plan behind its floor (their ceiling) stands on a
// tile when the shots of the tick 1, 2 .. from there fly. For sure is ONCE, and half as much again where the other hits with power
// then; rounded up, FW x FW tiles around where it stands before, as its picture shows them. One more shot of the other side in the
// air costs that plan its damage times the sum along its path at most: against all that the other can do, so the floor less
// that much is a floor of the position with the shot.
#define FFAR 225   // (in a tick's 228 the place that says how far off it can be)
#define ONCE 43690
#define TWICE 65535   // (with power)
typedef ushort Chance;
#define FW 15
#define FT 228   // (FW * FW, and up to a whole number of words)
inline device Chance* fl_side(device Chance* fields, device const WvHead& h, uint n, int z) {
    if (n < h.nmid) return fields + (ulong)(2 * n + z) * h.fs;
    return fields + (ulong)2 * h.nmid * h.fs + (ulong)(2 * (h.nmax - 1 - n) + z) * FT;
}
inline int fl_tile(int2 v) { return any(abs(v) > FW / 2) ? -1 : (v.y + FW / 2) * FW + v.x + FW / 2; }
inline int2 wv_come(uint where, int z) {
    uint v = where >> (8 * z);
    return int2((int)(v & 15) - 8, (int)((v >> 4) & 15) - 8);
}
// of the position a cell leads to, with `d` ticks to go there: `v` from where side `z` stands
inline int wv_chance(WvCell o, int z, int k, int d, int2 v, device Chance* fields, device const WvHead& h) {
    if (k > d) return 0;
    if (o.child == NONE) {
        const int hit = (o.moved >> (17 - z)) & 1 ? TWICE : ONCE;
        if ((o.where >> 25) & 1) return all(v == 0) ? hit : 0;            // (nothing can happen: it stays)
        if ((o.where >> 24) & 1) return all(abs(v) <= 1) ? hit : 0;       // (a last tick without a game: on one of these)
        return 0;
    }
    if (o.child >= LATER) return TWICE;
    const int t = fl_tile(turned((int)(o.where >> 16) & 7, v.x, v.y));
    device const Chance* on = fl_side(fields, h, o.child, z) + (k - 1) * FT;
    // (so far off it is only if it can come there at all: in one tick it can not)
    if (t < 0) return d > 1 && max(abs(v.x), abs(v.y)) <= on[FFAR] ? TWICE : 0;
    return on[t];
}
// how far off a side can be after `k` ticks, by the plan that stands behind what is known
inline int wv_far(WvCell o, int z, int k, int d, device Chance* fields, device const WvHead& h) {
    if (k > d) return 0;
    if (o.child == NONE) return (o.where >> 25) & 1 ? 0 : 1;
    if (o.child >= LATER) return 99;
    return d == 1 ? FW / 2 : (int)fl_side(fields, h, o.child, z)[(k - 1) * FT + FFAR];
}
// Of a new position, with `d` ticks to go: what is known holds whatever is done there. So for standing still, say, but for one push
// of the other's repulsor (it is not ready a second time).
inline void fl_first(thread const Ctx& c, thread const WLook& l, device Chance* fields, device const WvHead& h, uint n, int z, int i, int d, int pic) {
    device Chance* to = fl_side(fields, h, n, z);
    for (uint k = 0; k < h.fs / 2; k++) ((device uint*)to)[k] = 0;
    thread const WSide& me = l.s[z];
    thread const WSide& it = l.s[1 - z];
    const int px = c.s.f[i].px, py = c.s.f[i].py, ready = it.can_burst ? it.burst : 99;
    const int far = c.win->w->burst_at < 0 ? 0 : c.R->atk_push[c.win->w->burst_at];
    for (int t = 1; t <= d; t++, to += FT) {
        const Chance hit = may_power(c, 1 - i, t, it.dash, me.can_burst ? me.burst : 99) ? TWICE : ONCE;
        to[fl_tile(int2(0))] = hit;
        if (ready >= t) continue;
        for (int dir = 0; dir < 8; dir++) {
            // (from right behind it, if the other can be there by then; and all the way, until there is a wall)
            if (cheb(px - DXS[dir], py - DYS[dir], c.s.f[1 - i].px, c.s.f[1 - i].py) > it.far[t]) continue;
            int x = px, y = py;
            for (int k = 0; k < far && !step_blocked(c, x, y, dir); k++) {
                x += DXS[dir];
                y += DYS[dir];
            }
            const int at = fl_tile(turned(pic, x - px, y - py));
            if (at >= 0) to[at] = hit;
            to[FFAR] = max((int)to[FFAR], max(abs(x - px), abs(y - py)));
        }
    }
}
// A side's floor has got better: the chances of the plan behind it, from the mix `p` (`whole` in all) over its guessed turns.
// 32 lanes together, `r` ticks to go here.
inline void fl_plan(device Chance* fields, device const WvHead& h, uint id, int z, int pic, int r, thread const float* p, float whole, thread const uint* strip, uint few, threadgroup const ushort* rest, uint many,
                    device const uint* list, device const WvCell* cells, uint lane) {
    device Chance* to = fl_side(fields, h, id, z);
    for (int k = 1; k <= r; k++) {
        int far = 0;
        for (uint j = lane; j < few + many; j += 32) {
            for (int i = 0; i < WG; i++) {
                if (p[i] == 0) continue;
                const WvCell o = cells[strip[i] + (j < few ? j : few + rest[j - few])];
                if (j >= few && o.child != NONE && o.child >= LATER) continue;
                const int2 come = abs(wv_come(o.where, z));
                far = max(far, max(come.x, come.y) + (k == 1 ? 0 : wv_far(o, z, k - 1, r - 1, fields, h)));
            }
        }
        far = simd_max(far);
        if (lane == 0) to[(k - 1) * FT + FFAR] = far;
        for (uint t = lane; t < FW * FW; t += 32) {
            int2 v = int2((int)(t % FW) - FW / 2, (int)(t / FW) - FW / 2);
            v = turned_back(pic, v.x, v.y);
            float most = 0;
            for (uint j = 0; j < few; j++) {
                // (after a shot of a body: any plan there is for the shots of that body, for each guessed turn another maybe)
                const uint body = ((list[j] >> 5) & 7) == 4 ? list[j] & 31 : 99;
                float w = 0;
                for (int i = 0; i < WG; i++) {
                    if (p[i] == 0) continue;
                    WvCell o = cells[strip[i] + j];
                    int2 come = wv_come(o.where, z);
                    if (k == 1) {
                        w += all(come == v) && !((o.where >> (20 + z)) & 1) ? p[i] * ((o.where >> (23 - z)) & 1 ? TWICE : ONCE) : 0;
                        continue;
                    }
                    int c = wv_chance(o, z, k - 1, r - 1, v - come, fields, h);
                    for (uint x = 0; x < many && body != 99; x++) {
                        WvCell a = cells[strip[i] + few + rest[x]];
                        if ((a.child != NONE && a.child >= LATER) || (list[a.turn] & 31) != body) continue;
                        c = max(c, wv_chance(a, z, k - 1, r - 1, v - wv_come(a.where, z), fields, h));
                    }
                    w += p[i] * c;
                }
                most = max(most, w);
            }
            to[(k - 1) * FT + t] = (Chance)min(ceil(most / whole + 0.3f), (float)TWICE);
        }
    }
}

// What a cell is worth to side `z`: for sure, and likely.
inline float2 fl_worth(WvCell o, int z, device const float2* bounds, device const float* ests) {
    if (o.child == NONE) return z == 0 ? o.gain : -o.gain;
    if (o.child >= LATER) return float2(-1000, o.gain);
    const float2 b = bounds[o.child];
    const float e = clamp(ests[o.child], b.x, b.y);
    return z == 0 ? float2(b.x, e) + o.gain : -(float2(b.y, e) + o.gain);
}

// ---- all shots at once: what those of the other side that have no cells of their own can do to a side's mix
//
// All shots a body can fire lead to the same position but for the shot itself: that position is there (kind 4), with
// its floor and its chances. A lane a shot.
kernel void wave_aims(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]],
                      device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device const float* ests [[buffer(18)]], device WvAims* aims [[buffer(27)]],
                      device Chance* fields [[buffer(28)]], device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup short next[WX], head[32];   // (the shots with cells of their own, by body)
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid;
    device WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const float goal = aims[place * 2 + z].least;
        const uint few = q.few[1 - z], nt = q.nt[1 - z];
        float least = INFINITY, bad = INFINITY, likely = INFINITY;
        uint worst = 0, bites = 0, near = 0, bodies = 0;
        const int nx = q.nx[1 - z];
        device atomic_uint* ex = extras + q.xat[1 - z];
        for (int k = lane; k < nx; k += 32) atomic_fetch_and_explicit(ex + k, ~(XNEED | XFULL | XREST | XUSED), memory_order_relaxed);
        simdgroup_barrier(mem_flags::mem_device);
        uint4 bite = 0;       // (this lane's shots that need cells of their own, by the round they come up in)
        if (gun >= 0 && nt > few) {
            float p[WG], sum = 0;
            uint strip[WG];
            for (int i = 0; i < WG; i++) {
                p[i] = mixes[place * 2 * WG + z * WG + i];
                sum += p[i];
                strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
            }
            device const WvF& you = s.f[z == 0 ? 1 - x : x];
            device const uint* list = turns + q.list[1 - z];
            const int plain = hit_damage(c.R->atk_damage[gun], c.R->armor), bounces = c.R->atk_bounces[gun];
            const int2 here = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py), there_at = int2(you.px, you.py);
            // (this lane's shots that have cells of their own)
            short own[128];
            for (int k = 0; k < 128; k++) own[k] = -1;
            for (int k = 0; k < nx; k++) {
                const uint t = (atomic_load_explicit(ex + k, memory_order_relaxed) & XSHOT) - few;
                if ((t & 31) == lane && t / 32 < 128) own[t / 32] = k;
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
            if (lane == 0) {
                for (int k = 0; k < 32; k++) head[k] = -1;
                for (int k = nx - 1; k >= 0; k--) {
                    const uint body = list[atomic_load_explicit(ex + k, memory_order_relaxed) & XSHOT] & 31;
                    next[k] = head[body];
                    head[body] = k;
                }
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
            for (uint t = few + lane; t < nt; t += 32) {
                // (`self`: it has cells of its own, against some of the guessed turns)
                const int self = (t - few) / 32 < 128 ? own[(t - few) / 32] : -1;
                const uint u = list[t], body = u & 31;
                uint col = few;
                while (col > 0 && list[col - 1] != (body | 4 << 5)) col--;
                if (col == 0) {
                    least = -1000;
                    continue;
                }
                col--;
                // What there is to spare: a plan that takes no more is good enough, and the first such one is taken, so that few serve all.
                float spare = 0;
                for (int i = 0; i < WG; i++) {
                    if (p[i] != 0) spare += p[i] * fl_worth(cells[strip[i] + col], z, bounds, ests).y;
                }
                spare = max(spare / sum - goal, 0.0f);
                // `v`: what it comes to for sure, and likely: when all is proven that seems to be so
                float2 v = 0;
                short by[WG];
                bool there = true, plain_one = false;
                for (int i = 0; i < WG; i++) {
                    by[i] = -1;
                    if (p[i] == 0) continue;
                    const WvCell o = cells[strip[i] + col];
                    // (aimed from where its step took it, fired from where it was pushed to)
                    const int2 from = there_at + wv_come(o.where, 1 - z), me = here + wv_come(o.where, z), before = there_at + wv_come(o.moved, 1 - z);
                    const int2 aim = int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - before;
                    const bool dies = (o.where >> (26 + z)) & 1;
                    float2 top = -INFINITY;
                    int who = -1, tried = 0;
                    float enough = INFINITY;
                    // The shot is seen before the next tick: so any plan there is may answer it, the one for no shot (k = -1) or one made
                    // for another shot of that body. Where that other one is too, it has been paid for.
                    for (int k = -1, seen = 0; seen == 0 || k >= 0; k = seen++ == 0 ? head[body] : next[k]) {
                        if (tried >= (r > 2 ? 32 : 8) || seen > 64) break;
                        WvCell a = o;
                        int2 other = 0;
                        if (k == self && k >= 0) continue;
                        if (k >= 0) {
                            const uint w = list[atomic_load_explicit(ex + k, memory_order_relaxed) & XSHOT];
                            a = cells[strip[i] + few + k];
                            if (a.gain != o.gain || (a.child != NONE && a.child >= LATER)) continue;
                            other = int2((int)((w >> 8) & 255), (int)((w >> 16) & 255)) - 64 - before;
                        }
                        const float2 w = fl_worth(a, z, bounds, ests);
                        // (another shot's plan only once it is one: before that nobody knows where it leads)
                        if (w.y <= top.y || (k >= 0 && w.y - w.x > wv_eps(h, r))) continue;
                        tried++;
                        Fl f = Fl{from.x, from.y, aim.x, aim.y, 0, bounces}, g = Fl{from.x, from.y, other.x, other.y, 0, bounces};
                        bool more = k >= 0;
                        int hurt = 0;
                        for (int j = 1; j <= (int)r && hurt < TWICE; j++) {
                            int2 on[7], of[7];
                            int n = 0, m = 0, end = fl_tick(c, W, f, on, n);
                            if (end == 2) hurt = TWICE;
                            if (more) {
                                int e = fl_tick(c, W, g, of, m);
                                more = e == 0;
                                if (e == 2) m = 0;
                            }
                            for (int y = 0; y < n; y++) {
                                if (j == 1) {
                                    if (all(on[y] == me) && !((o.where >> (20 + z)) & 1)) hurt = (o.where >> (23 - z)) & 1 ? TWICE : ONCE;
                                } else {
                                    bool paid = false;
                                    for (int y2 = 0; y2 < m; y2++) paid = paid || all(on[y] == of[y2]);
                                    if (!paid) hurt += wv_chance(a, z, j - 1, (int)r - 1, on[y] - me, fields, h);
                                }
                            }
                            if (end != 0 || (j == 1 && hurt > 0)) break;
                        }
                        const float is = min(hurt, TWICE) * (1.0f / ONCE);
                        const float2 e = w - plain * is - (dies ? c.R->kill * min(is, 1.0f) : 0.0f);
                        if (e.y > top.y || (e.y == top.y && e.x > top.x)) {
                            who = k;
                            top = e;
                        }
                        if (k < 0) enough = w.y - spare;
                        if (top.y >= enough) break;
                    }
                    // (its own cell, if the plans there are do not do)
                    if (self >= 0) {
                        const WvCell a = cells[strip[i] + few + self];
                        if (a.child == LATER) {
                            there = false;
                        } else if (a.child == NONE || a.child < LATER) {
                            const float2 w = fl_worth(a, z, bounds, ests);
                            if (w.y > top.y || (w.y == top.y && w.x > top.x)) {
                                who = self;
                                top = w;
                            }
                        }
                    }
                    v += p[i] * top;
                    by[i] = who;
                    plain_one = plain_one || who < 0;
                }
                v = v / sum - 1e-4f;
                const bool sure = v.x >= goal, fine = v.y >= goal;
                for (int i = 0; i < WG; i++) {
                    if (by[i] >= 0) atomic_fetch_or_explicit(ex + by[i], XREST | (fine ? XUSED : 0) | (fine && !sure ? XFULL : 0), memory_order_relaxed);
                }
                if (fine && !sure && plain_one) bodies |= 1u << body;
                if (!fine && self >= 0) atomic_fetch_or_explicit(ex + self, XUSED | (there ? 0 : XNEED), memory_order_relaxed);
                if (fine || self >= 0) likely = min(likely, v.y);
                least = min(least, v.x);
                bites += !fine;
                near += !sure;
                const uint at = (t - few) / 32;
                if (!fine && self < 0 && at < 128) {
                    if (r == 2) bite[at / 32] |= 1u << (at & 31);
                    if (v.y < bad) {
                        bad = v.y;
                        worst = t;
                    }
                }
            }
        }
        simdgroup_barrier(mem_flags::mem_device);
        for (int k = lane; k < nx; k += 32) {
            const uint v = atomic_load_explicit(ex + k, memory_order_relaxed);
            if (v & XUSED) atomic_store_explicit(ex + k, (v & ~(255u << XWAVE)) | (h.wave & 255) << XWAVE, memory_order_relaxed);
        }
        bodies = simd_or(bodies);
        if (lane == 0) q.full[1 - z] = bodies;
        least = simd_min(least);
        bites = simd_sum(bites);
        near = simd_sum(near);
        // Which get cells of their own: where they lead to a last tick, all (many of those are the same). Else the worst, but of those
        // that cross the same tile in the same tick, where the plan can be, only one: the same dodge does for them.
        int first = -1;
        for (int i = WG - 1; i >= 0; i--) first = mixes[place * 2 * WG + z * WG + i] > 0 ? i : first;
        for (int k = 0; k < (int)h.tell && first >= 0 && r > 2; k++) {
            float m = simd_min(bad < goal ? bad : INFINITY);
            if (m == INFINITY) break;
            const uint l = simd_min(bad < goal && bad == m ? lane : 99u), t = simd_max(lane == l ? worst : 0u);
            if (lane == l) {
                const uint at = (t - few) / 32;
                bite[at / 32] |= 1u << (at & 31);
                bad = INFINITY;
            }
            if (bad >= goal) continue;
            device const uint* list = turns + q.list[1 - z];
            if (((list[t] ^ list[worst]) & 31) != 0) continue;
            uint col = few;
            while (col > 0 && list[col - 1] != ((list[t] & 31) | 4 << 5)) col--;
            const WvCell o = cells[strips[q.strip[z][first]].at + col - 1];
            device const WvF& you = s.f[z == 0 ? 1 - x : x];
            const int2 there = int2(you.px, you.py), from = there + wv_come(o.where, 1 - z), before = there + wv_come(o.moved, 1 - z);
            const int2 me = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py) + wv_come(o.where, z);
            const int2 a = int2((int)((list[t] >> 8) & 255), (int)((list[t] >> 16) & 255)) - 64 - before, b = int2((int)((list[worst] >> 8) & 255), (int)((list[worst] >> 16) & 255)) - 64 - before;
            Fl f = Fl{from.x, from.y, a.x, a.y, 0, c.R->atk_bounces[gun]}, g = Fl{from.x, from.y, b.x, b.y, 0, c.R->atk_bounces[gun]};
            bool same = false;
            for (int j = 1; j <= (int)r && !same; j++) {
                int2 on[7], of[7];
                int n1 = 0, n2 = 0, e1 = fl_tick(c, W, f, on, n1), e2 = fl_tick(c, W, g, of, n2);
                for (int y = 0; y < n1; y++) for (int y2 = 0; y2 < n2; y2++) {
                    if (all(on[y] == of[y2])) same = same || (j == 1 ? all(on[y] == me) : wv_chance(o, z, j - 1, (int)r - 1, on[y] - me, fields, h) > 0);
                }
                if (e1 != 0 || e2 != 0) break;
            }
            if (same) bad = INFINITY;
        }
        const uint mine = popcount(bite[0]) + popcount(bite[1]) + popcount(bite[2]) + popcount(bite[3]), all_of = simd_sum(mine);
        const uint most = min((uint)nx + all_of, (uint)WX);
        uint cap = q.xcap[1 - z];
        if (most > cap) {
            // (more room, and what there was goes along)
            while (cap < most) cap = cap == 0 ? 16 : min(4 * cap, (uint)WX);
            uint at = lane == 0 ? atomic_fetch_add_explicit(&h.xgiven, cap, memory_order_relaxed) : 0;
            at = simd_broadcast_first(at);
            if (at + cap > h.xmax) {
                atomic_fetch_or_explicit(&h.full, 128, memory_order_relaxed);
                return;
            }
            device atomic_uint* to = extras + at;
            for (int k = lane; k < nx; k += 32) atomic_store_explicit(to + k, atomic_load_explicit(ex + k, memory_order_relaxed), memory_order_relaxed);
            ex = to;
            if (lane == 0) {
                q.xat[1 - z] = at;
                q.xcap[1 - z] = cap;
            }
        }
        uint to = nx + simd_prefix_exclusive_sum(mine);
        for (int b = 0; b < 4; b++) for (uint v = bite[b]; v != 0 && to < most; v &= v - 1) {
            atomic_store_explicit(ex + to++, (few + lane + 32 * (32 * b + ctz(v))) | (h.wave & 255) << XWAVE | XNEED, memory_order_relaxed);
        }
        likely = simd_min(likely);
        if (lane == 0) {
            q.nx[1 - z] = most;
            device WvAims& a = aims[place * 2 + z];
            a.least = least;
            a.likely = likely;
            a.n = nx;
            a.told = most - nx;
            a.bites = bites;
            a.close = near;
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
}

// ---- shots that hit in the tick they are fired
//
// Such a shot is gone: the position is that of the body with the gun used, the worth less by what the hit takes. So a cell that waits
// for its turn is worked out without a play.
kernel void wave_hits(WV_WORLD, device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]],
                      device const WvStrip* strips [[buffer(11)]], device WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const uint* act [[buffer(17)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    const uint id = act[h.l[r].act_from + tid];
    device const WvNode& q = nodes[id];
    device const WvState& s = states[id];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x;
    if (gun < 0) return;
    const int plain = hit_damage(c.R->atk_damage[gun], c.R->armor);
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const uint few = q.few[1 - z], nx = q.xdone[1 - z];
        device const uint* list = turns + q.list[1 - z];
        const int2 here = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py), there = int2(s.f[z == 0 ? 1 - x : x].px, s.f[z == 0 ? 1 - x : x].py);
        for (int i = 0; i < q.n[z]; i++) {
            const uint first = strips[q.strip[z][i]].at + few;
            for (uint k = lane; k < nx; k += 32) {
                const WvCell a = cells[first + k];
                if (a.child != LATER || a.moved != 0) continue;
                cells[first + k].moved = 1;
                WvCell o = cells[first + k - a.where];
                if ((o.child != NONE && o.child >= LATER) || ((o.where >> (20 + z)) & 1) || ((o.where >> (26 + z)) & 1)) continue;
                const uint u = list[a.turn];
                const int2 from = there + wv_come(o.where, 1 - z), me = here + wv_come(o.where, z), before = there + wv_come(o.moved, 1 - z);
                const int2 aim = int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - before;
                Fl f = Fl{from.x, from.y, aim.x, aim.y, 0, c.R->atk_bounces[gun]};
                int2 on[7];
                int n = 0, end = fl_tick(c, W, f, on, n);
                if (end == 2) continue;
                bool hit = false;
                for (int y = 0; y < n; y++) hit = hit || all(on[y] == me);
                if (!hit) continue;
                const int lost = (o.where >> (23 - z)) & 1 ? powered(c, plain) : plain;
                o.gain += z == 0 ? -lost : lost;
                o.turn = a.turn;
                cells[first + k] = o;
            }
        }
    }
}

#endif
