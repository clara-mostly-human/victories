#ifdef WAVE
// What all shots of the other side that have no cells of their own come to against a side's mix (`wave_aims`): the
// least this side has for sure against any of them (from its own side), and likely.
// WvHead.tell: shots that get cells of their own in a wave, at most, where they lead to positions with more than one tick to go
#define RATE (1u << 31)   // (in `WvJob.first`: these shots are rated for the side that has them)
struct WvJob {
    uint place, first;        // the place in `act` times 2, and the side; which 32 shots (in `wave_plan`: how far off it can be by tick, 4 bits each; `bodies`: one tick, 0: all; `none`: one more than the 32 tiles, 0: all)
    float least, likely;
    uint bites, near, bodies, none;
};
struct WvAims {
    float least;           // (before that: what the side's guess is to hold)
    float likely;             // (without those that are to get cells of their own)
    uint n;                   // how many had cells of their own
    uint told;                // and get them now
    uint bites, close;        // how many are likely to be under what is to be held, and how many not proven to be over it
    uint rated;               // this side's own shots are to be rated (by `wave_shots`: 1 and the first group for it)
    uint answers;      // (for a look: how many answers to what holds it down were found)
};

// Puts a turn into a side's guess, in place of one that was not in the mix for longest if there is no room.
inline void wv_new(device WvNode& q, int z, uint t, thread const float* mix, uint wave) {
    int at = q.n[z];
    for (int i = 0; i < at; i++) {
        if (wv_g(q).on[z][i] == t) return;
    }
    if (at == WG) {
        int old = 0;
        at = -1;
        for (int i = 0; i < WG; i++) {
            int age = (int)((wave - wv_g(q).used[z][i]) & 255);
            if (mix[i] == 0 && age > old) {
                old = age;
                at = i;
            }
        }
        if (at < 0) return;
    } else {
        q.n[z] = at + 1;
    }
    wv_g(q).on[z][at] = t;
    wv_g(q).used[z][at] = wave & 255;
    q.fresh[z] |= 1u << at;
}

// ---- where a side's plan can be found
//
// For each position and side: how likely at most, whatever the other does, the plan behind its floor (their ceiling) stands on a
// tile when the shots of the tick 1, 2 .. from there fly. For sure is ONCE, and half as much again where the other hits with power
// then; rounded up, FW x FW tiles around where it stands before, as its picture shows them. One more shot of the other side in the
// air costs that plan its damage times the sum along its path at most: against all that the other can do, so the floor less
// that much is a floor of the position with the shot.
//
// Most positions never get a plan better than what holds whatever is done: standing still. That one is told in a few words (`WvPlan`);
// room for the tiles is only given out when a better one is found (`WvTold`), and only for those within how far off it can be.
#define ONCE 43690
#define TWICE 65535   // (with power)
typedef ushort Chance;
#define FW 15
#define FT 228   // (FW * FW, and up to a whole number of words)
// What a plan comes to, followed by its chances: for each tick first how likely it dashes (of ONCE: where it is then no shot can hit it, so
// the tiles do not say that it is there), then the tiles as far off as it can be, row by row. It is written before `WvPlan.at` tells of
// it and not changed while others may read it, and it says itself what floor it is for: so whoever finds it has all of it.
struct WvTold {
    float floor;        // what is sure with it, as a worth to its side
    uint far;           // how far off it can be, 4 bits for each tick (15: anywhere; tiles more than FW / 2 off are not told of one by one)
    ushort off[8];      // where its tiles are, counted from here
    ushort cap, none;   // the room in all
};
#define TOLD 14         // (in numbers of 2 bytes)
struct WvPlan {
    uint at;            // where in `fields` the `WvTold` is (0: it stands still)
    // All positions with one key share one entry, and the key leaves out what cannot matter to its worth. It can to where a plan stands,
    // with another shot in the air: 1: neither this side's timers nor its place are in the key (nothing it does matters: then the plan is
    // to stay, which all of them can), 2: nor if the other has power
    ushort flags;
    // (standing still: the ticks in which the other may hit with power; the tiles it can be pushed to, by direction (255: none), and from
    // which tick on; and how far off that is, 4 bits for each tick)
    ushort power;
    uchar push[8], from[8];
    uint far, spare;
};
inline device WvPlan& fl_plan(device Chance* fields, uint n, int z) { return ((device WvPlan*)fields)[2 * n + z]; }
// Of a last tick: 11 x 11 tiles (in one tick it comes no farther, and nothing hits who dashes), of 255 each; how far off it can be, and the flags.
#define LW 11
#define LT 124
#define LFAR 121
#define LFLAGS 122
inline device uchar* fl_last(device Chance* fields, device const WvHead& h, uint n, int z) { return (device uchar*)(fields + h.lasts_at) + (ulong)(2 * (h.nmax - 1 - n) + z) * LT; }
inline int fl_tile(int2 v) { return any(abs(v) > FW / 2) ? -1 : (v.y + FW / 2) * FW + v.x + FW / 2; }
inline device WvTold& fl_told(device Chance* fields, uint at) { return *(device WvTold*)(fields + at); }
inline device const WvTold& fl_told(device const Chance* fields, uint at) { return *(device const WvTold*)(fields + at); }
// (`P`: where it lies, or a copy: `fl_seen`)
template <typename P> inline int fl_far(P p, device const Chance* fields, int k) {
    const uint at = p.at;
    return (int)((at != 0 ? fl_told(fields, at).far : p.far) >> (4 * k)) & 15;
}
template <typename P> inline int fl_dash(P p, device const Chance* fields, int k) {
    const uint at = p.at;
    return at != 0 ? (int)fields[at + fl_told(fields, at).off[k] - 1] : 0;
}
// how likely it is so far off (as its picture shows it) in tick `k`, from 0
template <typename P> inline int fl_on(P p, device const Chance* fields, int k, int2 v) {
    const uint at = p.at;
    const int off = max(abs(v.x), abs(v.y));
    if (at == 0) {
        const int hit = (p.power >> k) & 1 ? TWICE : ONCE;
        if (off == 0) return hit;
        if (off > ((p.far >> (4 * k)) & 15)) return 0;
        const int t = fl_tile(v);
        if (t < 0) return TWICE;
        for (int dir = 0; dir < 8; dir++) {
            if (p.push[dir] == t && p.from[dir] <= k) return hit;
        }
        return 0;
    }
    device const WvTold& of = fl_told(fields, at);
    const int far = (of.far >> (4 * k)) & 15, b = min(far, FW / 2);
    if (off > far && far != 15) return 0;
    if (off > FW / 2) return TWICE;
    return fields[at + of.off[k] + (v.y + b) * (2 * b + 1) + v.x + b];
}
// The plan of position `n`, that may get a better one at the same moment: as it is now, for all lanes the same. `floor`: what is known of that
// position, as a worth to the side; what comes back is what this plan is good for. What another group writes in the same pass is not seen in
// the order it was written in: a place can be there before the chances in it, or a better floor before its place. So nothing is taken from
// a plan that has its place since the pass began (it is looked at again in the next one), and one that stands still is good for the first floor.
inline WvPlan fl_seen(device const Chance* fields, device const WvNode& q, uint n, int z, uint fresh, thread float& floor) {
    WvPlan is = ((device const WvPlan*)fields)[2 * n + z];
    is.at = simd_broadcast_first(is.at);
    if (is.at >= fresh) {
        is.at = 0;
        floor = -INFINITY;
    } else if (is.at != 0) {
        floor = min(floor, fl_told(fields, is.at).floor);
    } else if ((is.flags & 1) == 0) {
        floor = min(floor, z == 0 ? q.first : -(q.first + q.wide));
    }
    return is;
}
// Room for a plan of `d` ticks that go so far (`far`: as `WvTold` has it), and all that is told of it but the chances. `mine`: what this
// one has is changed only here, and nobody reads it now: if it has the room that is taken. 0: there is no more. All lanes of a group come here.
inline uint fl_room(device Chance* fields, device const WvPlan& p, device WvHead& h, int d, uint far, float floor, bool mine, uint lane) {
    uint at = 0;
    if (lane == 0) {
        uint n = TOLD;
        ushort off[8];
        for (int k = 0; k < 8; k++) {
            const int b = min((int)(far >> (4 * k)) & 15, FW / 2);
            off[k] = n + 1;
            if (k < d) n += (2 * b + 1) * (2 * b + 1) + 1;
        }
        n = (n + 1) & ~1u;
        at = p.at;
        uint cap = at == 0 || !mine ? 0 : fl_told(fields, at).cap;
        if (cap < n) {
            cap = n;
            at = atomic_fetch_add_explicit(&h.heap, n, memory_order_relaxed);
            if (at + n > h.heap_max) {
                atomic_fetch_or_explicit(&h.full, 8192, memory_order_relaxed);
                at = 0;
            }
        }
        if (at != 0) {
            device WvTold& to = fl_told(fields, at);
            to.floor = floor;
            to.far = far;
            for (int k = 0; k < 8; k++) to.off[k] = off[k];
            to.cap = cap;
        }
    }
    simdgroup_barrier(mem_flags::mem_device);
    return simd_broadcast_first(at);
}
inline int2 wv_come(uint where, int z) {
    uint v = where >> (8 * z);
    return int2((int)(v & 15) - 8, (int)((v >> 4) & 15) - 8);
}
inline int with_power(int c, bool more) { return more ? min((c * 3 + 1) / 2, TWICE) : c; }
// of the position a cell leads to, with `d` ticks to go there: `v` from where side `z` stands
inline int wv_chance(WvCell o, int z, int k, int d, int2 v, device Chance* fields, device const WvHead& h) {
    if (k > d) return 0;
    const bool hurt = ((o.moved >> (17 - z)) & 1) != 0;
    if (o.child == NONE) {
        const int hit = hurt ? TWICE : ONCE;
        if ((o.where >> 25) & 1) return all(v == 0) ? hit : 0;            // (nothing can happen: it stays)
        if ((o.where >> 24) & 1) return all(abs(v) <= 1) ? hit : 0;       // (a last tick without a game: on one of these)
        return 0;
    }
    if (o.child >= LATER) return TWICE;
    v = turned((int)(o.where >> 16) & 7, v.x, v.y);
    if (d == 1) {
        if (any(abs(v) > LW / 2)) return 0;
        device const uchar* on = fl_last(fields, h, o.child, z);
        const int is = on[(v.y + LW / 2) * LW + v.x + LW / 2];
        return is == 0 ? 0 : with_power(is * 257, hurt && (on[LFLAGS] & 2) != 0);
    }
    device const WvPlan& p = fl_plan(fields, o.child, z);
    const int is = fl_on<device const WvPlan&>(p, fields, k - 1, v);
    return is == 0 ? 0 : with_power(is, hurt && (p.flags & 2) != 0);
}
// The same for one cell and many tiles: what does not hang on the tile, read once.
struct WvLooks {
    uint kind;          // 0 nowhere; 1 stays; 2 on any of the tiles around; 3 anywhere; 4 a last tick; 5 a plan that stands still; 6 one with chances
    uint at, far;       // where the numbers are, and how far off it can be
    int pic;
    bool more;          // (its hits count for one and a half)
    ushort off[8];
};
inline void wv_looks(thread WvLooks& l, WvCell o, int z, int d, device Chance* fields, device const WvHead& h) {
    const bool hurt = ((o.moved >> (17 - z)) & 1) != 0;
    l.more = hurt;
    l.at = l.far = 0;
    l.pic = (int)(o.where >> 16) & 7;
    if (o.child == NONE) {
        l.kind = (o.where >> 25) & 1 ? 1 : (o.where >> 24) & 1 ? 2 : 0;
        return;
    }
    if (o.child >= LATER) {
        l.kind = 3;
        return;
    }
    if (d == 1) {
        l.kind = 4;
        l.at = (uint)(2 * (h.nmax - 1 - o.child) + z) * LT;
        l.more = hurt && (((device const uchar*)(fields + h.lasts_at))[(ulong)l.at + LFLAGS] & 2) != 0;
        return;
    }
    device const WvPlan& p = fl_plan(fields, o.child, z);
    l.more = hurt && (p.flags & 2) != 0;
    l.at = p.at;
    if (l.at == 0) {
        l.kind = 5;
        l.at = o.child;
        l.far = p.far;
        return;
    }
    l.kind = 6;
    device const WvTold& of = fl_told(fields, l.at);
    l.far = of.far;
    for (int k = 0; k < d; k++) l.off[k] = of.off[k];
}
inline int wv_chance(thread const WvLooks& l, int z, int k, int d, int2 v, device Chance* fields, device const WvHead& h) {
    if (k > d || l.kind == 0) return 0;
    if (l.kind == 3) return TWICE;
    if (l.kind <= 2) return all(abs(v) <= (int)l.kind - 1) ? (l.more ? TWICE : ONCE) : 0;
    const int off = max(abs(v.x), abs(v.y));
    if (l.kind == 4) {
        if (off > LW / 2) return 0;
        v = turned(l.pic, v.x, v.y);
        const int is = ((device const uchar*)(fields + h.lasts_at))[(ulong)l.at + (v.y + LW / 2) * LW + v.x + LW / 2];
        return is == 0 ? 0 : with_power(is * 257, l.more);
    }
    const int far = (l.far >> (4 * (k - 1))) & 15;
    if (l.kind == 5) {
        if (off > far && off != 0) return 0;
        const int is = fl_on<device const WvPlan&>(fl_plan(fields, l.at, z), fields, k - 1, turned(l.pic, v.x, v.y));
        return is == 0 ? 0 : with_power(is, l.more);
    }
    if (off > far && far != 15) return 0;
    if (off > FW / 2) return TWICE;
    v = turned(l.pic, v.x, v.y);
    const int b = min(far, FW / 2), is = fields[l.at + l.off[k - 1] + (v.y + b) * (2 * b + 1) + v.x + b];
    return is == 0 ? 0 : with_power(is, l.more);
}
// how likely it dashes in tick `k`
inline int wv_dashes(WvCell o, int z, int k, int d, device Chance* fields, device const WvHead& h) {
    if (k > d || o.child == NONE) return 0;   // (in a last tick it leads nowhere)
    if (o.child >= LATER) return ONCE;
    return d == 1 ? 0 : fl_dash<device const WvPlan&>(fl_plan(fields, o.child, z), fields, k - 1);
}
// how far off a side can be after `k` ticks, by the plan that stands behind what is known
inline int wv_far(WvCell o, int z, int k, int d, device Chance* fields, device const WvHead& h) {
    if (k > d) return 0;
    if (o.child == NONE) return (o.where >> 25) & 1 ? 0 : 1;
    if (o.child >= LATER) return 99;
    return d == 1 ? (int)fl_last(fields, h, o.child, z)[LFAR] : fl_far<device const WvPlan&>(fl_plan(fields, o.child, z), fields, k - 1);
}
// Of a new position, with `d` ticks to go: what is known holds whatever is done there. So for standing still, say, but for one push
// of the other's repulsor (it is not ready a second time).
inline void fl_first(thread const Ctx& c, thread const WLook& l, device Chance* fields, uint n, int z, int i, int d, int pic, uint flags) {
    thread const WSide& me = l.s[i];
    thread const WSide& it = l.s[1 - i];
    const int px = c.s.f[i].px, py = c.s.f[i].py, ready = it.can_burst ? it.burst : 99;
    const int far = c.win->w->burst_at < 0 ? 0 : c.R->atk_push[c.win->w->burst_at];
    WvPlan p;
    p.at = p.power = p.far = p.spare = 0;
    p.flags = flags;
    for (int t = 1; t <= d; t++) p.power |= may_power(c, 1 - i, t, it.dash, me.can_burst ? me.burst : 99) ? 1 << (t - 1) : 0;
    for (int dir = 0; dir < 8; dir++) {
        p.push[dir] = 255;
        p.from[dir] = 99;
        // (from right behind it, if the other can be there by then; and all the way, until there is a wall)
        int t = 1;
        while (t <= d && (ready >= t || cheb(px - DXS[dir], py - DYS[dir], c.s.f[1 - i].px, c.s.f[1 - i].py) > it.far[t])) t++;
        if (t > d) continue;
        int x = px, y = py;
        for (int k = 0; k < far && !step_blocked(c, x, y, dir); k++) {
            x += DXS[dir];
            y += DYS[dir];
        }
        const int at = fl_tile(turned(pic, x - px, y - py)), off = min(max(abs(x - px), abs(y - py)), 15);
        if (at >= 0) p.push[dir] = at;
        p.from[dir] = t - 1;
        for (int k = t - 1; k < d; k++) p.far = (p.far & ~(15u << (4 * k))) | max((p.far >> (4 * k)) & 15, (uint)off) << (4 * k);
    }
    fl_plan(fields, n, z) = p;
}
// The turns a mix is made of: how likely, where their cells begin, and which of the guessed turns they are.
struct WvSup {
    float p[WG], all;
    uint strip[WG];
    uchar who[WG];
    int n;
};
inline void wv_sup(thread WvSup& u, device const float* mix, device const uint* of, device const WvStrip* strips, uint lane) {
    const float mine = mix[lane];
    const uint at = mine != 0 ? strips[of[lane]].at : 0;
    u.all = simd_sum(mine);
    u.n = 0;
    for (uint m = simd_or(mine != 0 ? 1u << lane : 0u); m != 0; m &= m - 1) {
        const ushort i = ctz(m);
        u.p[u.n] = simd_shuffle(mine, i);
        u.strip[u.n] = simd_shuffle(at, i);
        u.who[u.n++] = i;
    }
}
// A side's floor has got better (`wave_worth`): the chances of the plan behind it, from the mix over its guessed turns. A group for a
// plan, a lane every 32nd tile. In its job: how far off it can be, by tick (4 bits each).
kernel void wave_plan(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvNode* nodes [[buffer(6)]], device const WvJob* jobs [[buffer(8)]],
                      device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]], device const uint* act [[buffer(17)]],
                      device const float* mixes [[buffer(19)]], device const WvStrip* strips [[buffer(11)]], device const WvAims* aims [[buffer(27)]], device Chance* fields [[buffer(28)]],
                      device const WvState* states [[buffer(4)]], device const uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup ushort rest[WX];           // the shots whose plans the floor rests on
    threadgroup short next[WX], head[32];  // and those by body
    if (tid >= h.plans[0] || tid >= h.jmax) return;
    const WvJob job = jobs[tid];
    const uint at = job.place, place = at / 2, z = at & 1, id = act[place];
    device const WvNode& q = nodes[id];
    const int pic = states[id].pic;
    WvSup u;
    wv_sup(u, mixes + place * 2 * WG + z * WG, &wv_g(q).strip[z][0], strips, lane);
    const uint few = q.few[1 - z], n = aims[at].n;
    device const uint* list = turns + q.list[1 - z];
    device const uint* ex = extras + q.xat[1 - z];
    int many = 0;
    head[lane] = -1;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (uint j = 0; j < n; j += 32) {
        const uint c = j + lane;
        const uint is = c < n && (ex[c] & XREST) != 0 ? 1 : 0;
        const uint to = many + simd_prefix_exclusive_sum(is);
        if (is) rest[to] = c;
        many += simd_sum(is);
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    if (lane == 0) {
        for (int j = many - 1; j >= 0; j--) {
            const uint body = list[ex[rest[j]] & XSHOT] & 31;
            next[j] = head[body];
            head[body] = j;
        }
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    const float by = 1.0f / u.all;
    device Chance* all_of = fields + fl_plan(fields, id, z).at;
    device const WvTold& told = *(device const WvTold*)all_of;
    for (int k = 1; k <= (int)r; k++) {
        // (a job for one tick, and for one piece of it)
        if (job.bodies != 0 && k != (int)job.bodies) continue;
        // (only tiles where it can be, or could before; the last of them stands for the dashes: no odd square is a multiple of 32)
        const int box = min((int)(job.first >> (4 * k - 4)) & 15, FW / 2), wide = 2 * box + 1, tiles = wide * wide;
        device Chance* to = all_of + told.off[k - 1];
        const int begin = job.none == 0 ? (int)lane : 32 * (int)(job.none - 1) + (int)lane;
        const int mine = job.none == 0 ? (tiles - (int)lane + 32) / 32 : begin <= tiles ? 1 : 0;    // (this lane's: `lane`, `lane` + 32 and so on up to `tiles`)
        int2 v[8];
        float most[8];
        for (int y = 0; y < mine; y++) {
            const int t = begin + 32 * y;
            v[y] = turned_back(pic, t % wide - box, t / wide - box);
            most[y] = 0;
        }
        const int last = begin + 32 * (mine - 1) == tiles ? mine - 1 : -1;    // (the one for the dashes)
        for (uint j = 0; j < few; j++) {
            // (after a shot of a body: any plan there is for the shots of that body, for each guessed turn another maybe)
            const int first = k > 1 && ((list[j] >> 5) & 7) == 4 ? head[list[j] & 31] : -1;
            float w[8];
            for (int y = 0; y < mine; y++) w[y] = 0;
            for (int i = 0; i < u.n; i++) {
                const WvCell o = cells[u.strip[i] + j];
                const int2 come = wv_come(o.where, z);
                if (k == 1) {
                    const bool off = (o.where >> (20 + z)) & 1;
                    const float is = u.p[i] * ((o.where >> (23 - z)) & 1 ? TWICE : ONCE);
                    for (int y = 0; y < mine; y++) w[y] += y == last ? (off ? u.p[i] * ONCE : 0) : all(come == v[y]) && !off ? is : 0;
                    continue;
                }
                int c[8];
                for (int y = 0; y < mine; y++) c[y] = y == last ? wv_dashes(o, z, k - 1, r - 1, fields, h) : wv_chance(o, z, k - 1, r - 1, v[y] - come, fields, h);
                for (int x = first; x >= 0; x = next[x]) {
                    const WvCell a = cells[u.strip[i] + few + rest[x]];
                    if (a.child != NONE && a.child >= LATER) continue;
                    const int2 there = wv_come(a.where, z);
                    for (int y = 0; y < mine; y++) c[y] = max(c[y], y == last ? wv_dashes(a, z, k - 1, r - 1, fields, h) : wv_chance(a, z, k - 1, r - 1, v[y] - there, fields, h));
                }
                for (int y = 0; y < mine; y++) w[y] += u.p[i] * c[y];
            }
            for (int y = 0; y < mine; y++) most[y] = max(most[y], w[y]);
        }
        for (int y = 0; y < mine; y++) {
            const int t = begin + 32 * y;
            to[y == last ? -1 : t] = (Chance)min(ceil(most[y] * by + 0.3f), (float)TWICE);
        }
    }
}

// What a cell is worth to side `z`: for sure, what it can hope for, and likely (`wv_likely`). `goal`: what the sides hope for where nobody
// has tried; `rate`: the other side's hope counts, not what is known.
inline float3 fl_worth(WvCell o, int z, device const float2* bounds, device const float2* ests, float2 goal, bool rate) {
    if (o.child == NONE) return z == 0 ? o.gain : -o.gain;
    if (o.child >= LATER) return float3(-1000, o.gain, o.gain);
    const float2 b = bounds[o.child];
    float2 e = ests[o.child];
    const bool2 open = bool2(untried(e.x), untried(e.y));
    e = clamp(select(e, goal - (float)o.gain, open), b.x, b.y);
    if (!rate && b.y - b.x > 0.004f) {
        if (z == 0 && open.x) return float3(b.x + o.gain, e.y + o.gain, -1e12f);
        if (z == 1 && open.y) return float3(-(b.y + o.gain), -(e.x + o.gain), -1e12f);
    }
    return z == 0 ? float3(b.x, e.y, e.x) + o.gain : -(float3(b.y, e.x, e.y) + o.gain);
}

// ---- all shots at once: what those of the other side that have no cells of their own can do to a side's mix
//
// All shots a body can fire lead to the same position but for the shot itself: that position is there (kind 4), with
// its floor and its chances. A thread a shot, 32 to a group, as many groups as a position has shots for (`wave_row` puts them on the
// list); `wave_tell` has the position's result from what the groups found.
kernel void wave_zero(device WvHead& h [[buffer(26)]], uint gid [[thread_position_in_grid]]) {
    if (gid != 0) return;
    h.jobs[0] = h.plans[0] = h.lifts[0] = 0;
    h.jobs[1] = h.jobs[2] = h.plans[1] = h.plans[2] = 1;
}
kernel void wave_row(constant GWin* wins [[buffer(21)]], constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device const WvState* states [[buffer(4)]],
                     device WvNode* nodes [[buffer(6)]], device WvJob* jobs [[buffer(8)]], device const uint* act [[buffer(17)]], device WvAims* aims [[buffer(27)]],
                     device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    const uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    const int gun = wins[states[id].world].gun_at;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        device atomic_uint* ex = extras + q.xat[1 - z];
        for (uint k = lane; k < q.nx[1 - z]; k += 32) atomic_fetch_and_explicit(ex + k, ~(XNEED | XFULL | XREST | XUSED), memory_order_relaxed);
        if (lane != 0) continue;
        // (a new mix that does not do as it is: no need to know what else speaks against it)
        const bool idle = aims[place * 2 + z].least == -INFINITY;
        const uint few = q.few[1 - z], nt = q.nt[1 - z], n = gun >= 0 && nt > few && !idle ? (nt - few + 31) / 32 : 0;
        const uint at = n == 0 ? 0 : atomic_fetch_add_explicit((device atomic_uint*)&h.jobs[0], n, memory_order_relaxed);
        if (at + n > h.jmax) atomic_fetch_or_explicit(&h.full, 256, memory_order_relaxed);
        for (uint k = 0; k < n && at + k < h.jmax; k++) jobs[at + k] = WvJob{at + n > h.jmax ? 0xFFFFFFFF : place * 2 + z, k, INFINITY, INFINITY, 0, 0, 0, 0};
        aims[place * 2 + z].told = at;
        aims[place * 2 + z].n = n;
        q.full[1 - z] = 0;
    }
    // And its own shots against what holds a side down: the best of them are turns to try.
    for (int z = 0; z < 2 && lane == 0; z++) {
        if (!((q.made >> (1 + z)) & 1) || aims[place * 2 + z].rated == 0) continue;
        const uint few = q.few[z], nt = q.nt[z], n = gun >= 0 && nt > few ? (nt - few + 31) / 32 : 0;
        const uint at = n == 0 ? 0 : atomic_fetch_add_explicit((device atomic_uint*)&h.jobs[0], n, memory_order_relaxed);
        if (at + n > h.jmax) atomic_fetch_or_explicit(&h.full, 256, memory_order_relaxed);
        for (uint k = 0; k < n && at + k < h.jmax; k++) jobs[at + k] = WvJob{at + n > h.jmax ? 0xFFFFFFFF : place * 2 + 1 - z, k | RATE, INFINITY, INFINITY, 0, 0, 0, 0};
        aims[place * 2 + z].rated = n == 0 ? 0 : 1 + at;
    }
}
// The way of a shot in the ticks to come: the open tiles it crosses in each; how many ticks it is in the air, and the one whose way is not
// known (it counts as a hit).
struct Way {
    uchar n[8];
    uchar ticks, lost, none[6];
    char2 on[7][7];
};
inline void fl_way(thread const Ctx& c, thread const Win& W, Fl f, int r, thread Way& w) {
    w.ticks = w.lost = 0;
    for (int j = 0; j < r && w.ticks == j; j++) {
        int2 on[7];
        int n = 0;
        const int end = fl_tick(c, W, f, on, n);
        if (end == 2) {
            w.lost = j + 1;
            n = 0;
        }
        w.n[j] = n;
        for (int y = 0; y < n; y++) w.on[j][y] = char2(on[y]);
        w.ticks += end == 0 ? 1 : 100;
    }
    w.ticks = w.ticks >= 100 ? w.ticks - 99 : w.ticks;
}
#define WB 8    // (words for the shots of a lane: 8192 shots in all)
#define WK 64   // other shots whose plans a group looks at
kernel void wave_shots(WV_WORLD, device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]], device const float2* bounds [[buffer(7)]], device WvJob* jobs [[buffer(8)]],
                       device float* bites [[buffer(9)]], device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                       device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device const float2* ests [[buffer(18)]], device const WvAims* aims [[buffer(27)]],
                       device Chance* fields [[buffer(28)]], device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup ushort mates[WK];   // the shots with cells of their own, of the bodies here
    threadgroup Way ways[WK];
    threadgroup short own[32];
    threadgroup uchar body_of[WK];
    threadgroup ushort col_of[32];   // whose they are; where the gun used without a shot is among the other's turns, by body (0: nowhere, else one more)
    if (tid >= h.jobs[0] || tid >= h.jmax || jobs[tid].place == 0xFFFFFFFF) return;
    const uint at = jobs[tid].place, place = at / 2, z = at & 1;
    device const WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    // (`rate`: the mix is what holds the other side down, and nothing is to be done about the shots)
    const bool rate = (jobs[tid].first & RATE) != 0;
    const uint part = jobs[tid].first & ~RATE;
    const int gun = W.w->gun_at, x = s.x, nx = rate ? q.xdone[1 - z] : q.nx[1 - z];
    const float goal = rate ? INFINITY : aims[at].least;
    const uint few = q.few[1 - z], nt = q.nt[1 - z], t = few + part * 32 + lane;
    device atomic_uint* ex = extras + q.xat[1 - z];
    device const uint* list = turns + q.list[1 - z];
    const bool is_one = t < nt;
    const uint u = is_one ? list[t] : 0, body = u & 31;
    // the shots with cells of their own: this one maybe (then against some of the guessed turns), and those of the same bodies
    const uint bodies_here = simd_or(is_one ? 1u << body : 0u);
    own[lane] = -1;
    col_of[lane] = 0;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    for (uint k = lane; k < few; k += 32) {
        if (((list[k] >> 5) & 7) == 4) col_of[list[k] & 31] = k + 1;
    }
    int nm = 0;
    for (int k = lane; k - (int)lane < nx; k += 32) {
        uint take = 0, its = 0;
        if (k < nx) {
            const uint o = atomic_load_explicit(ex + k, memory_order_relaxed) & XSHOT;
            if (o - few >= part * 32 && o - few < part * 32 + 32) own[(o - few) & 31] = k;
            its = list[o] & 31;
            take = (bodies_here >> its) & 1;
        }
        const int to = nm + simd_prefix_exclusive_sum(take);
        if (take && to < WK) {
            mates[to] = k;
            body_of[to] = its;
        }
        nm = min(nm + (int)simd_sum(take), WK);
    }
    simdgroup_barrier(mem_flags::mem_threadgroup);
    const int self = is_one ? own[lane] : -1;
    WvSup u_;
    wv_sup(u_, mixes + (rate ? (h.lmax + place) * 2 * WG + (1 - z) * WG : place * 2 * WG + z * WG), &wv_g(q).strip[z][0], strips, lane);
    thread const float* p = u_.p;
    thread const uint* strip = u_.strip;
    const int n = u_.n;
    const float sum = u_.all;
    uint left = n >= 32 ? 0xFFFFFFFF : (1u << n) - 1;
    device const WvF& you = s.f[z == 0 ? 1 - x : x];
    const int plain = hit_damage(c.R->atk_damage[gun], c.R->armor), bounces = c.R->atk_bounces[gun];
    const int2 here = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py), there_at = int2(you.px, you.py);
    uint col = is_one ? col_of[body] : 0;
    const bool fine_col = col > 0;
    col = fine_col ? col - 1 : 0;
    // (of the shots of others here: the column of their body)
    uint mate_col[WK / 32];
    for (int k = 0; k < WK / 32; k++) {
        mate_col[k] = 0;
        if (k * 32 + (int)lane >= nm) continue;
        mate_col[k] = max((int)col_of[body_of[k * 32 + lane]] - 1, 0);
    }
    // What there is to spare: a plan that takes no more is good enough, and the first such one is taken, so that few serve all.
    float spare = 0;
    for (int i = 0; i < n && fine_col; i++) spare += p[i] * fl_worth(cells[strip[i] + col], z, bounds, ests, float2(q.a, q.b), rate).y;
    spare = max(spare / sum - goal, 0.0f);
    // `v`: what it comes to for sure, and likely: when all is proven that seems to be so
    float3 v = 0;
    short by[WG];
    bool there = true, plain_one = false;
    for (int i = 0; i < n; i++) by[i] = -1;
    while (left != 0) {
        // Those guessed turns after which the shots are fired from the same tiles: their ways are the same.
        const int one = ctz(left);
        uint same = 0;
        const WvCell o1 = cells[strip[one] + col];
        for (uint l = left; l != 0; l &= l - 1) {
            const int i = ctz(l);
            const WvCell o = cells[strip[i] + col];
            const bool is = !fine_col || (((o.where ^ o1.where) >> (8 * (1 - z)) & 255) == 0 && ((o.moved ^ o1.moved) >> (8 * (1 - z)) & 255) == 0);
            same |= simd_all(is) ? 1u << i : 0;
        }
        left &= ~same;
        // (aimed from where its step took it, fired from where it was pushed to)
        Way mine;
        mine.ticks = mine.lost = 0;
        if (fine_col) {
            const int2 from = there_at + wv_come(o1.where, 1 - z), aim = int2((int)((u >> 8) & 255), (int)((u >> 16) & 255)) - 64 - there_at - wv_come(o1.moved, 1 - z);
            fl_way(c, W, Fl{from.x, from.y, aim.x, aim.y, 0, bounces}, (int)r, mine);
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (int k = lane; k < nm; k += 32) {
            const uint w = list[atomic_load_explicit(ex + mates[k], memory_order_relaxed) & XSHOT];
            const WvCell m = cells[strip[one] + mate_col[k / 32]];
            const int2 from = there_at + wv_come(m.where, 1 - z), aim = int2((int)((w >> 8) & 255), (int)((w >> 16) & 255)) - 64 - there_at - wv_come(m.moved, 1 - z);
            Way of;
            fl_way(c, W, Fl{from.x, from.y, aim.x, aim.y, 0, bounces}, (int)r, of);
            ways[k] = of;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        if (!fine_col) continue;
        for (; same != 0; same &= same - 1) {
            const int i = ctz(same);
            const WvCell o = cells[strip[i] + col];
            const int2 me = here + wv_come(o.where, z);
            const bool dies = (o.where >> (26 + z)) & 1;
            float3 top = -INFINITY;
            int who = -1, tried = 0;
            float enough = INFINITY;
            // The shot is seen before the next tick: so any plan there is may answer it, the one for no shot (k = -1) or one made
            // for another shot of that body. Where that other one is too, it has been paid for.
            for (int k = -1; k < nm && tried < (r > 2 ? 32 : 8); k++) {
                WvCell a = o;
                const int e = k < 0 ? -1 : mates[k];
                if (e >= 0) {
                    if (body_of[k] != body || e == self) continue;
                    a = cells[strip[i] + few + e];
                    if (a.gain != o.gain || (a.child != NONE && a.child >= LATER)) continue;
                }
                const float3 w = fl_worth(a, z, bounds, ests, float2(q.a, q.b), rate);
                // (another shot's plan only once it is one: before that nobody knows where it leads)
                if (w.y <= top.y || (e >= 0 && w.y - w.x > wv_eps(h, r))) continue;
                tried++;
                int hurt = 0;
                WvLooks looks;
                wv_looks(looks, a, z, (int)r - 1, fields, h);
                for (int j = 0; j < mine.ticks && hurt < TWICE; j++) {
                    if (mine.lost == j + 1) hurt = TWICE;
                    const int m = e >= 0 && j < ways[k].ticks ? ways[k].n[j] : 0;
                    for (int y = 0; y < mine.n[j]; y++) {
                        const char2 on = mine.on[j][y];
                        if (j == 0) {
                            if (all(int2(on) == me) && !((o.where >> (20 + z)) & 1)) hurt = (o.where >> (23 - z)) & 1 ? TWICE : ONCE;
                            continue;
                        }
                        bool paid = false;
                        for (int y2 = 0; y2 < m; y2++) paid = paid || all(on == ways[k].on[j][y2]);
                        if (!paid) hurt += wv_chance(looks, z, j, (int)r - 1, int2(on) - me, fields, h);
                    }
                    if (j == 0 && hurt > 0) break;
                }
                const float is = min(hurt, TWICE) * (1.0f / ONCE);
                const float3 g = w - plain * is - (dies ? c.R->kill * min(is, 1.0f) : 0.0f);
                if (g.y > top.y || (g.y == top.y && g.x > top.x)) {
                    who = e;
                    top = g;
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
                    const float3 w = fl_worth(a, z, bounds, ests, float2(q.a, q.b), rate);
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
    }
    v = fine_col ? v / sum - 1e-4f : float3(-1000, INFINITY, INFINITY);
    if (rate) {
        bites[tid * 32 + lane] = is_one ? v.z : INFINITY;
        return;
    }
    // (what is after this tick is known to within its own part of what may be open)
    const bool sure = v.x >= goal - wv_eps(h, r - 1), fine = v.y >= goal;
    for (int i = 0; i < n && fine_col; i++) {
        if (by[i] >= 0) atomic_fetch_or_explicit(ex + by[i], XREST | (fine ? XUSED : 0) | (fine && !sure ? XFULL : 0), memory_order_relaxed);
    }
    if (!fine && self >= 0) atomic_fetch_or_explicit(ex + self, XUSED | (there ? 0 : XNEED), memory_order_relaxed);
    if (is_one) bites[tid * 32 + lane] = !fine && self < 0 ? v.y : INFINITY;
    const float least = simd_min(is_one ? v.x : INFINITY), likely = simd_min(is_one && (fine || self >= 0) ? v.z : INFINITY);
    const uint bad = simd_sum(is_one && !fine ? 1u : 0u), near = simd_sum(is_one && !sure ? 1u : 0u), bodies = simd_or(is_one && fine && !sure && plain_one ? 1u << body : 0u);
    if (lane == 0) {
        device WvJob& j = jobs[tid];
        j.least = least;
        j.likely = likely;
        j.bites = bad;
        j.near = near;
        j.bodies = bodies;
    }
}
kernel void wave_tell(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const WvJob* jobs [[buffer(8)]], device const float* found [[buffer(9)]],
                      device const WvStrip* strips [[buffer(11)]], device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]],
                      device const uint* act [[buffer(17)]], device const float* mixes [[buffer(19)]], device WvAims* aims [[buffer(27)]],
                      device Chance* fields [[buffer(28)]], device atomic_uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup ushort col_of[32];
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid;
    device WvNode& q = nodes[act[place]];
    device const WvState& s = states[act[place]];
    WV_CTX(c, W, s.world)
    const int gun = W.w->gun_at, x = s.x;
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        const float goal = aims[place * 2 + z].least;
        const uint few = q.few[1 - z], from_job = aims[place * 2 + z].told, n_jobs = aims[place * 2 + z].n;
        if (from_job + n_jobs > h.jmax) return;
        float least = INFINITY, bad = INFINITY, likely = INFINITY;
        uint worst = 0, bites = 0, near = 0, bodies = 0;
        // (where the gun used without a shot is among the other's turns, by body)
        col_of[lane] = 0;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        for (uint k = lane; k < few; k += 32) {
            const uint t = turns[q.list[1 - z] + k];
            if (((t >> 5) & 7) == 4) col_of[t & 31] = k + 1;
        }
        const int nx = q.nx[1 - z];
        device atomic_uint* ex = extras + q.xat[1 - z];
        uint bite[WB];        // (this lane's shots that need cells of their own, by the round they come up in)
        for (int b = 0; b < WB; b++) bite[b] = 0;
        for (uint k = lane; k < n_jobs; k += 32) {
            const WvJob j = jobs[from_job + k];
            least = min(least, j.least);
            likely = min(likely, j.likely);
            bites += j.bites;
            near += j.near;
            bodies |= j.bodies;
        }
        for (uint k = 0; k < n_jobs && few + 32 * k + lane < q.nt[1 - z]; k++) {
            const float v = found[(from_job + k) * 32 + lane];
            if (v == INFINITY || k >= 32 * WB) continue;
            if (r == 2) bite[k / 32] |= 1u << (k & 31);
            if (v < bad) {
                bad = v;
                worst = few + 32 * k + lane;
            }
        }
        simdgroup_barrier(mem_flags::mem_device | mem_flags::mem_threadgroup);
        for (int k = lane; k < nx; k += 32) {
            const uint v = atomic_load_explicit(ex + k, memory_order_relaxed);
            if (v & XUSED) atomic_store_explicit(ex + k, (v & ~(255u << XWAVE)) | (q.now & 255) << XWAVE, memory_order_relaxed);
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
        // Twice as many each time the mix still stands.
        const int some = h.tell << min((int)q.firm[z], 5);
        for (int k = 0; k < some && first >= 0 && r > 2; k++) {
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
            const uint col = col_of[list[t] & 31];
            const WvCell o = cells[strips[wv_g(q).strip[z][first]].at + col - 1];
            device const WvF& you = s.f[z == 0 ? 1 - x : x];
            const int2 there = int2(you.px, you.py), from = there + wv_come(o.where, 1 - z), before = there + wv_come(o.moved, 1 - z);
            const int2 me = int2(s.f[z == 0 ? x : 1 - x].px, s.f[z == 0 ? x : 1 - x].py) + wv_come(o.where, z);
            const int2 a = int2((int)((list[t] >> 8) & 255), (int)((list[t] >> 16) & 255)) - 64 - before, b = int2((int)((list[worst] >> 8) & 255), (int)((list[worst] >> 16) & 255)) - 64 - before;
            Fl f = Fl{from.x, from.y, a.x, a.y, 0, c.R->atk_bounces[gun]}, g = Fl{from.x, from.y, b.x, b.y, 0, c.R->atk_bounces[gun]};
            // (if the mix stands for the second time already: only what crosses all the same tiles near by)
            const bool fussy = q.firm[z] >= 2;
            bool same = false, equal = true;
            for (int j = 1; j <= (int)r && !same && equal; j++) {
                int2 on[7], of[7];
                int n1 = 0, n2 = 0, e1 = fl_tick(c, W, f, on, n1), e2 = fl_tick(c, W, g, of, n2);
                for (int y = 0; y < n1; y++) for (int y2 = 0; y2 < n2; y2++) {
                    if (all(on[y] == of[y2])) same = same || (j == 1 ? all(on[y] == me) : wv_chance(o, z, j - 1, (int)r - 1, on[y] - me, fields, h) > 0);
                }
                if (fussy) {
                    same = false;
                    int m1 = 0, m2 = 0, both = 0;
                    for (int y = 0; y < n1; y++) m1 += j > 1 && cheb(on[y].x, on[y].y, me.x, me.y) <= j;
                    for (int y2 = 0; y2 < n2; y2++) m2 += j > 1 && cheb(of[y2].x, of[y2].y, me.x, me.y) <= j;
                    for (int y = 0; y < n1; y++) for (int y2 = 0; y2 < n2; y2++) both += j > 1 && all(on[y] == of[y2]) && cheb(on[y].x, on[y].y, me.x, me.y) <= j;
                    equal = m1 == both && m2 == both;
                }
                if (e1 != 0 || e2 != 0) {
                    equal = equal && e1 == e2;
                    break;
                }
            }
            if (fussy ? equal : same) bad = INFINITY;
        }
        uint mine = 0;
        for (int b = 0; b < WB; b++) mine += popcount(bite[b]);
        const uint all_of = simd_sum(mine);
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
        for (int b = 0; b < WB; b++) for (uint v = bite[b]; v != 0 && to < most; v &= v - 1) {
            atomic_store_explicit(ex + to++, (few + lane + 32 * (32 * b + ctz(v))) | (q.now & 255) << XWAVE | XNEED, memory_order_relaxed);
        }
        likely = simd_min(likely);
        if (goal == -INFINITY && q.nt[1 - z] > few) least = -INFINITY;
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
    // Its own shots that do best against what holds a side down get into its guess.
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1) || aims[place * 2 + z].rated == 0) continue;
        const uint few = q.few[z], from = aims[place * 2 + z].rated - 1, n = (q.nt[z] - few + 31) / 32;
        if (from + n > h.jmax) return;
        float best = z == 0 ? -q.hope[0] : q.hope[1];
        best -= 0.1f * wv_eps(h, r);
        uint who = 0xFFFFFFFF;
        for (uint k = 0; k < n && few + 32 * k + lane < q.nt[z]; k++) {
            const uint t = few + 32 * k + lane;
            const float v = found[(from + k) * 32 + lane];
            if (v >= best) continue;
            bool has = false;
            for (int i = 0; i < q.n[z]; i++) has = has || wv_g(q).on[z][i] == t;
            if (has) continue;
            best = v;
            who = t;
        }
        float p[WG];
        for (int i = 0; i < WG; i++) p[i] = wv_g(q).mix[z][i];
        for (uint k = 0; k < h.shots; k++) {
            const float m = simd_min(who == 0xFFFFFFFF ? INFINITY : best);
            if (m == INFINITY) break;
            const uint l = simd_min(who != 0xFFFFFFFF && best == m ? lane : 99u), t = simd_min(lane == l ? who : 0xFFFFFFFF);
            if (lane == l) who = 0xFFFFFFFF;
            if (lane == 0) wv_new(q, z, t, p, q.now);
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
            const uint first = strips[wv_g(q).strip[z][i]].at + few;
            for (uint k = lane; k < nx; k += 32) {
                const WvCell a = cells[first + k];
                if (a.child != LATER || a.moved != 0) continue;
                cells[first + k].moved = 1;
                WvCell o = cells[first + k - a.where];
                if ((o.child != NONE && o.child >= LATER) || ((o.where >> (20 + z)) & 1) || ((o.where >> (26 + z)) & 1) || ((o.moved >> (18 + z)) & 1)) continue;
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
