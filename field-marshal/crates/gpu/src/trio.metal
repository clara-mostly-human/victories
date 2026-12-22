// ---------------------------------------------------------------- whole games of three ticks
//
// `marshal::mill::deep`'s `pass`, for games of three ticks: the lines of the turns in play are
// played part by part, a turn left out is asked about only as far as it takes, and the games of
// two ticks it leads to are started here too (`duo.metal`). A round of theirs is followed by
// one of these: the parts asked for are played (`play_lines`), each game whose answers are all
// there is looked at (`trio_pass`), and what it asks becomes a game of two ticks, or joins one on
// its way. The CPU puts a position here once and hears of it when it is done; it makes the lists
// of turns the GPU does not have.

constant int TK = DS;          // turns in play, a side
constant uint UNS = 768;      // turns left out that may do better, kept in a look
constant uint JOBS = 512;      // parts of lines asked for in a look
constant uint HELD = 64;       // bodies of a side

struct GPart3 {                // a part of a line to play: side | line << 1, from which turn, how many
    uint trio, zl, from, cells;
};
struct GParts3 {
    atomic_uint n;
    uint pad[15];
    GPart3 p[1];
};
struct GOut3 {                 // what a trip has to say
    atomic_uint n_done, n_need;
    atomic_uint parts, passes, asks, told, joined, births, no_slot, no_page, parked, odd;
    uint cells, played, misses, rounds;
    atomic_uint n_why[8];
    // where the lists made there go, and where the room for them ends
    atomic_uint codes;
    uint codes_end;
    atomic_uint n_made, no_list;
    atomic_uint later[4];     // looks that ended for want of room: no pages, no parts, no questions, or there at the end
    // questions answered from what is known of another position, those that were looked up, and with `GTHead::holds` = 2
    // those where that was wrong
    atomic_uint held, sought, wrong;
    uint pad;
};
static_assert(sizeof(GOut3) == 144 && OUT_WRONG == 34, "GOut3");
struct GNeed3 {                 // a game that waits for lists: its number, and what they go by
    uint node, missing;
    ulong key[2];
};
struct GIn3 {                  // a new trio (bit 31), or a game whose lists are there now (bit 30: the
    uint what;                 // CPU cannot give it any)
    uint codes[2], n[2], nb[2];
    uint pad;
};
struct GList3 {                // a list of turns by its key: `a` where | how many << 32, `b` bodies
    ulong key, a, b, pad;
};

inline uint claim3(device atomic_uint& n, uint most) {
    if (atomic_load_explicit(&n, memory_order_relaxed) >= most) return NONE;
    return atomic_fetch_add_explicit(&n, 1, memory_order_relaxed);
}

// What the CPU sends.
kernel void trio_in(device const GIn3* in [[buffer(8)]],
                    device GHead& head [[buffer(11)]],
                    device GFree& slots [[buffer(12)]],
                    device GNode* nodes [[buffer(16)]],
                    device const uint* codes [[buffer(17)]],
                    device GTrio* trios [[buffer(18)]],
                    device GKid* kids [[buffer(19)]],
                    device GTHead& th [[buffer(20)]],
                    device GDuo* duos [[buffer(21)]],
                    device GQueue& now [[buffer(24)]],
                    uint gid [[thread_position_in_grid]]) {
    GIn3 e = in[gid];
    uint n = e.what & 0xFFFFFF;
    if ((e.what >> 31) != 0) {
        device GTrio& t = trios[n];
        for (uint z = 0; z < 2; z++) {
            t.on[z][0] = first_on(codes, nodes[t.node], z, t.on[z][0], NO_PAGE);
            t.n_on[z] = 1;
            t.page[z][0][0] = NO_PAGE;
        }
        atomic_store_explicit(&t.wait, 0, memory_order_relaxed);
        atomic_store_explicit(&t.hard, 0, memory_order_relaxed);
        atomic_store_explicit(&t.kids, 0, memory_order_relaxed);
        t.ask = 0;
        t.tries = 0;
        t.pad = 0;
        trio_ready_now(th, n);
        return;
    }
    if ((e.what >> 30) != 0) {
        answer(kids, trios, th, atomic_load_explicit(&duos[n].chain, memory_order_relaxed), dd_of(0), dd_of(0), 0, true, uint2(NONE, NONE));
        atomic_store_explicit(&duos[n].live, 0, memory_order_relaxed);
        slots.at[atomic_fetch_add_explicit(&slots.n, 1, memory_order_relaxed)] = n;
        return;
    }
    device GNode& q = nodes[n];
    for (uint z = 0; z < 2; z++) {
        q.codes[z] = e.codes[z];
        q.n[z] = e.n[z];
        q.nb[z] = e.nb[z];
    }
    begin_duo(n, duos[n], q, codes, now, uint2(head.best[0], head.best[1]));
}

// The cells of a round: fewer than there could be, for a third of them and more lead to a
// position there has to be room for.
inline uint cells_of(device const Trip& n) { return min(n.cap_cells, 2 * n.cap_miss); }

// A round begins.
kernel void trio_round(device GOut3& out [[buffer(9)]],
                       device GParts3& now [[buffer(24)]],
                       device GParts3& next [[buffer(25)]],
                       device Trip& n [[buffer(26)]],
                       uint gid [[thread_position_in_grid]]) {
    uint k = atomic_load_explicit(&now.n, memory_order_relaxed);
    groups(n.g_lay, k);
    atomic_store_explicit(&next.n, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_miss, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_play, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_cells, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_lines, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_base, 0, memory_order_relaxed);
    atomic_store_explicit(&n.n_slots, 0, memory_order_relaxed);
    atomic_store_explicit(&n.end_cells, cells_of(n), memory_order_relaxed);
    atomic_store_explicit(&n.n_pages, 0, memory_order_relaxed);
    atomic_store_explicit(&n.end_pages, 0xFFFFFFFF, memory_order_relaxed);
}

inline void part_later(device GParts3& next, GPart3 p) { next.p[atomic_fetch_add_explicit(&next.n, 1, memory_order_relaxed)] = p; }

// A part of a line gets a place in the round, or waits for the next.
kernel void trio_lay(device uint* base_line [[buffer(10)]],
                     device uint4* of [[buffer(13)]],
                     device const GNode* nodes [[buffer(16)]],
                     device const uint* codes [[buffer(17)]],
                     device GLine* lines [[buffer(18)]],
                     device uint* cell_line [[buffer(19)]],
                     device const GTrio* trios [[buffer(21)]],
                     device const GParts3& now [[buffer(24)]],
                     device GParts3& next [[buffer(25)]],
                     device Trip& n [[buffer(26)]],
                     uint gid [[thread_position_in_grid]]) {
    uint all = atomic_load_explicit(&now.n, memory_order_relaxed);
    if (gid >= all) return;
    GPart3 p = now.p[gid];
    device const GTrio& t = trios[p.trio];
    device const GNode& q = nodes[t.node];
    uint z = p.zl & 1, l = p.zl >> 1, o = 1 - z;
    uint first = claim(n.n_cells, n.end_cells, p.cells, cells_of(n));
    if (first == NONE) return part_later(next, p);
    uint b0 = codes[q.codes[o] + q.n[o] + p.from], b1 = codes[q.codes[o] + q.n[o] + p.from + p.cells - 1], nb = b1 - b0 + 1;
    uint base = atomic_fetch_add_explicit(&n.n_base, nb, memory_order_relaxed);
    uint room = p.cells + p.cells / 2;
    room = room <= 1 ? 1 : 1u << (32 - clz(room - 1));
    GLine g;
    g.node = t.node;
    g.first = first;
    g.turn = t.on[z][l] | 1u << 30 | z << 31;
    g.base = base;
    g.slots = atomic_fetch_add_explicit(&n.n_slots, room, memory_order_relaxed);
    g.mask = room - 1;
    g.pad[0] = p.from;
    g.pad[1] = b0;
    uint at = atomic_fetch_add_explicit(&n.n_lines, 1, memory_order_relaxed);
    lines[at] = g;
    of[at] = uint4(p.trio, p.zl, 0, p.cells);
    for (uint i = 0; i < p.cells; i++) cell_line[first + i] = at;
    for (uint i = 0; i < nb; i++) base_line[base + i] = at;
}

// Each position that is not in the table becomes a kid of its trio.
kernel void trio_misses(device const uint4* of [[buffer(13)]],
                        device GTrio* trios [[buffer(18)]],
                        device const uint* cell_line [[buffer(19)]],
                        device const GCell* outs [[buffer(20)]],
                        device GKid* kids [[buffer(22)]],
                        device const GFree& spare [[buffer(23)]],
                        device const ulong4* bounds [[buffer(24)]],
                        device const GTHead& th [[buffer(25)]],
                        device const Trip& n [[buffer(26)]],
                        device const GMiss* misses [[buffer(27)]],
                        uint gid [[thread_position_in_grid]]) {
    uint had = atomic_load_explicit(&spare.n, memory_order_relaxed);
    if (gid >= min(min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss), had)) return;
    device const GMiss& r = misses[gid];
    uint k = spare.at[had - 1 - gid], id = of[cell_line[r.cell]].x;
    device GKid& q = kids[k];
    q.k[0] = r.k[0];
    q.k[1] = r.k[1];
    dd lo = dd_of(-FAR), hi = dd_of(FAR);
    ulong4 e = bounds[r.k[0] & (ulong)th.bounds_mask];
    if ((e.x ^ e.z) == r.k[0] && (e.y ^ rotl(e.w, 17) ^ e.z) == r.k[1]) {
        lo = dd_from(e.z);
        hi = dd_from(e.w);
    }
    if (r.side[1] == 3) lo = hi = dd_from(r.side[0]);
    float near = r.side[1] == 1 ? (float)(long)r.side[0] : r.side[1] >= 2 ? dd_from(r.side[0]).h : 0;
    q.lo = f2(lo);
    q.hi = f2(hi);
    q.near = clamp(near, lo.h, hi.h);
    atomic_store_explicit(&q.state, 0, memory_order_relaxed);
    q.g = outs[r.cell].g;
    q.trio = id;
    q.next = 0;
    q.at = (uint)(ushort)outs[r.cell].floor[0] | (uint)(ushort)outs[r.cell].floor[1] << 16;
    q.pic = (uint)r.val;
    q.sib = atomic_exchange_explicit(&trios[id].kids, k + 1, memory_order_relaxed);
}

inline device uint2& cell3(device const GTrio& t, device uint2* cells, uint z, uint l, uint i) {
    return cells[t.page[z][l][i / PAGE] * PAGE + i % PAGE];
}

// The cells go to their trio's pages. (`of[line].z`: 1 there was no room for some of it, 2 there
// are no kids left, 4 a pair of it is the CPU's. A group of shots that cannot be played says nothing of them: it may
// come to anything.)
kernel void trio_cells(device const uint* stands [[buffer(12)]],
                       device atomic_uint* of [[buffer(13)]],
                       device const GNode* nodes [[buffer(16)]],
                       device const uint* codes [[buffer(17)]],
                       device const GLine* lines [[buffer(18)]],
                       device const uint* cell_line [[buffer(19)]],
                       device const GCell* outs [[buffer(20)]],
                       device const GTrio* trios [[buffer(21)]],
                       device uint2* cells [[buffer(22)]],
                       device const GFree& spare [[buffer(23)]],
                       uint gid [[thread_position_in_grid]]) {
    uint at = cell_line[gid];
    if (at == 0xFFFFFFFF) return;
    device const GLine& ln = lines[at];
    uint id = atomic_load_explicit(&of[4 * at], memory_order_relaxed), zl = atomic_load_explicit(&of[4 * at + 1], memory_order_relaxed);
    device uint2& to = cell3(trios[id], cells, zl & 1, zl >> 1, ln.pad[0] + gid - ln.first);
    if (to.x != TAG || to.y != TON_WAY) return;
    GCell c = outs[stands[gid]];
    if (c.what == C_HIT || c.what == C_EVEN) {
        dd v = c.what == C_HIT ? dd_add(dd_of(c.g), dd_from(c.v)) : dd_of((float)(c.g + (int)(long)c.v));
        to = as_type<uint2>(f2(v));
        return;
    }
    if (c.what == C_CPU && is_group(codes[nodes[ln.node].codes[1 - (zl & 1)] + ln.pad[0] + gid - ln.first])) {
        to = as_type<uint2>(float2((zl & 1) != 0 ? FAR : -FAR, 0));
        return;
    }
    uint had = atomic_load_explicit(&spare.n, memory_order_relaxed);
    if (c.what == C_MISS && (uint)c.v < had) {
        to = uint2(TAG, spare.at[had - 1 - (uint)c.v]);
        return;
    }
    atomic_fetch_or_explicit(&of[4 * at + 2], c.what == C_CPU ? 4 : c.what == C_MISS ? 2 : 1, memory_order_relaxed);
}

kernel void trio_count(device const uint4* of [[buffer(13)]],
                       device const GLine* lines [[buffer(18)]],
                       device GTHead& th [[buffer(20)]],
                       device GTrio* trios [[buffer(21)]],
                       device GParts3& next [[buffer(25)]],
                       device Trip& n [[buffer(26)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&n.n_lines, memory_order_relaxed)) return;
    uint4 o = of[gid];
    device GTrio& t = trios[o.x];
    if ((o.z & 4) != 0) {
        atomic_store_explicit(&t.hard, 2, memory_order_relaxed);
    } else if ((o.z & 2) != 0) {
        // (it gives back what it has, and begins again later)
        atomic_store_explicit(&t.hard, 5, memory_order_relaxed);
    } else if ((o.z & 1) != 0) {
        // (all of it again: what is there by now stays)
        GPart3 p;
        p.trio = o.x;
        p.zl = o.y;
        p.from = lines[gid].pad[0];
        p.cells = o.w;
        return part_later(next, p);
    }
    if (atomic_fetch_sub_explicit(&t.wait, 1, memory_order_relaxed) == 1) trio_ready_now(th, o.x);
}

// The trios to look at.
kernel void trio_ready(device GOut3& out [[buffer(9)]],
                       device GTHead& th [[buffer(20)]],
                       device GFree& spare [[buffer(23)]],
                       device Trip& n [[buffer(26)]],
                       uint gid [[thread_position_in_grid]]) {
    uint had = atomic_load_explicit(&spare.n, memory_order_relaxed), miss = min(atomic_load_explicit(&n.n_miss, memory_order_relaxed), n.cap_miss);
    atomic_store_explicit(&spare.n, had - min(had, miss), memory_order_relaxed);
    uint b = th.half_r;
    th.run = b;
    th.n_run = atomic_load_explicit(&th.n_ready[b], memory_order_relaxed);
    th.half_r = 1 - b;
    atomic_store_explicit(&th.n_ready[1 - b], 0, memory_order_relaxed);
    atomic_store_explicit(&th.n_fin, 0, memory_order_relaxed);
    // (a group for each)
    groups(n.g_solve, 32 * th.n_run);
    uint cells = atomic_load_explicit(&n.n_cells, memory_order_relaxed);
    out.cells += cells;
    out.played += atomic_load_explicit(&n.n_play, memory_order_relaxed);
    out.misses += miss;
    out.rounds += cells != 0 || th.n_run != 0 ? 1 : 0;
    atomic_fetch_add_explicit(&out.parts, atomic_load_explicit(&n.n_lines, memory_order_relaxed), memory_order_relaxed);
}

struct TV {
    dd lo, hi, at;
};
// What a look at a trio works in.
constant uint WB = 18, WJ = 8;   // moves with shots, and turns of the other's mix, whose tiles are kept
struct TRoom {
    ulong on[WB][WJ][2];    // by move and turn of the other: the tiles its answer rests on
    float2 bound[WB][WJ];   // and what it comes to at most
    float2 one_more[WB][WJ];    // and with a hit more
    uint who[WB][WJ];   // `who3`
    atomic_uint want[32 * 6], want_g[32];   // shots and groups to ask for, a bit each
    uint need[1024];    // the shots of a group that touch such tiles
    uchar open[HELD];   // a body not settled yet
    uchar more[HELD];   // a body whose shots are to be looked at
    uchar gc[1024];     // a group: 1 its shots are looked at one by one, 2 some of them are not there
    float score[UNS];
    uint what[UNS];     // side | a shot can still add to it << 1 | turn << 2
    uint job[3 * JOBS]; // side | line << 1, from, how many
    atomic_uint n_uns, n_job;
    uint nm[2];
    uint mi[2][TK];
    float2 mo[2][TK];
};
// What it looks at.
constant uint PATH_BITS = 19;   // the table of the tiles that shots cross (`trio_room`)
struct TSee {
    device GTrio& t;
    device const GNode& q;
    device const uint* codes;
    device uint2* cells;
    device GKid* kids;
    device GParts3& next;
    device GTHead& th;
    device GAsk* asks;
    device GOut3& out;
    uint id;
    device const GWhy* whys;
    device const uchar* legs;
    device ulong4* paths;
    thread Ctx& c;
};

inline bool there(uint2 c) { return c.x != TAG || c.y < TON_WAY; }
// (from side z's seat)
inline TV seen(thread const TSee& w, uint2 c, uint z) {
    TV v;
    if (c.x != TAG) {
        v.at = dd2(as_type<float2>(c));
        if (z == 1) v.at = dd_neg(v.at);
        v.lo = v.at;
        v.hi = v.at;
        return v;
    }
    device const GKid& k = w.kids[c.y];
    dd g = dd_of((float)k.g), lo = dd2(k.lo), hi = dd2(k.hi);
    dd at = lo.h == hi.h && lo.l == hi.l ? lo : dd_of(clamp(k.near, lo.h, hi.h));
    v.at = dd_add(g, at);
    v.lo = dd_add(g, lo);
    v.hi = dd_add(g, hi);
    if (z == 1) {
        dd l = v.lo;
        v.lo = dd_neg(v.hi);
        v.hi = dd_neg(l);
        v.at = dd_neg(v.at);
    }
    return v;
}
// Turn `i` of side z against the other side's mix. False: not every cell is there.
inline bool tally(thread const TSee& w, threadgroup const TRoom& r, uint z, uint i, thread TV& s) {
    s.lo = s.hi = s.at = dd_of(0);
    uint o = 1 - z, n = r.nm[o];
    for (uint j = 0; j < n; j++) {
        uint2 c = cell3(w.t, w.cells, o, r.mi[o][j], i);
        if (!there(c)) return false;
        TV v = seen(w, c, z);
        dd odds = dd2(r.mo[o][j]);
        s.lo = dd_add(s.lo, dd_mul(odds, v.lo));
        s.hi = dd_add(s.hi, dd_mul(odds, v.hi));
        s.at = dd_add(s.at, dd_mul(odds, v.at));
    }
    return true;
}
inline dd dd_top(dd a) {
    float h = simd_max(a.h);
    return dd{h, simd_max(a.h == h ? a.l : -INFINITY)};
}
inline bool dd_le(dd a, dd b) { return !dd_lt(b, a); }

// The tiles the answer to move `b` of side z against line `l` of the other rests on, and what it comes
// to at most. (Not known: all of them.)
// (`shots`: for the shots fired with that move, which fly from elsewhere than they are aimed from when it
// is pushed: then all of them, too)
inline void tiles3(thread const TSee& w, uint z, uint l, uint b, bool shots, thread ulong* on, thread dd& most) {
    uint o = 1 - z;
    on[0] = on[1] = ~0UL;
    most = dd_of(FAR);
    uint2 c = cell3(w.t, w.cells, o, l, b);
    if (c.x != TAG || c.y >= TON_WAY) return;
    device const GKid& k = w.kids[c.y];
    uint a = w.codes[w.q.codes[o] + w.t.on[o][l]] >> 8;
    if (k.k[0] == OVER && k.k[1] == OVER) {
        // (the game ends there)
        on[0] = on[1] = 0;
        most = dd_of(z == 0 ? (float)k.g : -(float)k.g);
        return;
    }
    GWhy y;
    if ((shots && (a & 7) >= 2 && w.c.R->atk_kind[(a >> 3) & 3] == K_BURST) || !why_get(w.whys, k.k[0], k.k[1], y)) return;
    uint at = z == 0 ? k.at >> 16 : k.at;
    for (uint t = 0; t < 2; t++) on[t] = seen_at(y.on[z][t], (int)(at & 255), (int)((at >> 8) & 255), (int)k.pic);
    dd g = dd_of((float)k.g);
    most = z == 0 ? dd_add(g, dd2(y.hi)) : dd_neg(dd_add(g, dd2(y.lo)));
}
// The tiles a shot of side z crosses in each tick, by 8, when it is fired from `me` (x and y, a byte each). Not known:
// all of them. (Kept by where it is fired from and at, for all the games.)
inline ulong3 path3(thread const TSee& w, uint me, uint code) {
    uint a = code >> 8, gun = (a >> 3) & 7;
    int mx = (int)(me & 255), my = (int)((me >> 8) & 255);
    int dx = (int)((a >> 6) & 255) - 64 - mx, dy = (int)((a >> 14) & 255) - 64 - my;
    if (dx == 0 && dy == 0) return ulong3(0);
    if (w.c.R->atk_range[gun] >= 0) return ulong3(~0UL);
    ulong key = (ulong)a | (ulong)me << 24 | (ulong)(w.q.world_x & 127) << 40 | 1UL << 47;
    device ulong4& kept = w.paths[(key * 0x9E3779B97F4A7C15UL) >> (64 - PATH_BITS)];
    ulong4 e = kept;
    ulong3 on = e.xyz;
    if ((e.w ^ on.x ^ rotl(on.y, 21) ^ rotl(on.z, 42)) == key) return on;
    Fl f = Fl{mx, my, dx, dy, 0, w.c.R->atk_bounces[gun]};
    Win W;
    W.legs = w.legs;
    on = ulong3(0);
    for (int t = 0; t < 3; t++) {
        int2 way[7];
        int m = 0;
        int end = fl_tick(w.c, W, f, way, m);
        if (end == 2) {
            on = ulong3(~0UL);
            break;
        }
        for (int e = 0; e < m; e++) on[t] |= 1UL << tile8(way[e].x, way[e].y);
        if (end == 1) break;
    }
    kept = ulong4(on, key ^ on.x ^ rotl(on.y, 21) ^ rotl(on.z, 42));
    return on;
}
constant uint NOWHERE = 0xFFFF;
// Where move `b` of side z leaves it against line `l` of the other, and where the other is then if a shot can hit it
// (above, else NOWHERE).
inline uint who3(thread const TSee& w, uint z, uint l, uint b) {
    uint o = 1 - z;
    uint2 c = cell3(w.t, w.cells, o, l, b);
    if (c.x != TAG || c.y >= TON_WAY) return NOWHERE | NOWHERE << 16;
    uint at = w.kids[c.y].at, me = (z == 0 ? at : at >> 16) & 0xFFFF, it = (z == 0 ? at >> 16 : at) & 0xFFFF;
    bool runs = ((w.codes[w.q.codes[o] + w.t.on[o][l]] >> 4) & 15) >= 2;
    // (in its first tick a shot gets no farther than 3 tiles)
    bool far = cheb((int)(me & 255), (int)(me >> 8), (int)(it & 255), (int)(it >> 8)) > 4;
    return me | (runs || far ? NOWHERE : it) << 16;
}

// Is turn `i` of side z in play?
inline bool on_list(device const GTrio& t, uint z, uint k, uint i) {
    bool in = false;
    for (uint j = 0; j < k; j++) in = in || t.on[z][j] == i;
    return in;
}
inline void job(threadgroup TRoom& r, uint zl, uint from, uint cells) {
    uint at = atomic_fetch_add_explicit(&r.n_job, 1, memory_order_relaxed);
    if (at >= JOBS) return;
    r.job[3 * at] = zl;
    r.job[3 * at + 1] = from;
    r.job[3 * at + 2] = cells;
}
// Asks for the parts written down, those that are not there or on their way: how many; `full`:
// for some there was no room.
inline uint ask_parts(thread const TSee& w, threadgroup TRoom& r, thread bool& full, uint lane) {
    all_see();
    uint n = min(atomic_load_explicit(&r.n_job, memory_order_relaxed), JOBS), sent = 0;
    for (uint i = 0; i < n; i += 32) {
        uint k = i + lane, cells = k < n ? r.job[3 * k + 2] : 0, zl = k < n ? r.job[3 * k] : 0, from = k < n ? r.job[3 * k + 1] : 0;
        uint most = simd_max(cells);
        bool fresh = false;
        for (uint c = 0; c < most; c++) {
            if (c >= cells) continue;
            uint2 q = cell3(w.t, w.cells, zl & 1, zl >> 1, from + c);
            fresh = fresh || (q.x == TAG && q.y == TNEW);
        }
        uint at = fresh ? claim3(w.next.n, w.th.cap_part) : NONE;
        full = full || (fresh && at == NONE);
        bool go = at != NONE;
        for (uint c = 0; c < most; c++) {
            if (c >= cells || !go) continue;
            device uint2& q = cell3(w.t, w.cells, zl & 1, zl >> 1, from + c);
            if (q.x == TAG && q.y == TNEW) q.y = TON_WAY;
        }
        if (go) {
            GPart3 p;
            p.trio = w.id;
            p.zl = zl;
            p.from = from;
            p.cells = cells;
            w.next.p[at] = p;
            sent++;
        }
    }
    full = simd_any(full);
    if (lane == 0) atomic_store_explicit(&r.n_job, 0, memory_order_relaxed);
    threadgroup_barrier(mem_flags::mem_threadgroup | mem_flags::mem_device);
    return simd_sum(sent);
}

// Asks something of what a cell leads to (goal 0: its worth; 1 + side: is it more than `cap` to
// that side). 0: it is known, 1: asked, 2: it is on its way already, 3: there was no room.
inline uint ask(thread const TSee& w, uint z, uint l, uint i, uint goal, dd cap) {
    uint2 c = cell3(w.t, w.cells, z, l, i);
    if (c.x != TAG) return 0;
    device GKid& k = w.kids[c.y];
    dd lo = dd2(k.lo), hi = dd2(k.hi);
    if (goal == 0) {
        if (lo.h == hi.h && lo.l == hi.l) return 0;
    } else {
        dd t = dd_add(cap, dd_of(w.th.slack));
        if (goal == 1 ? dd_le(hi, t) || dd_lt(t, lo) : dd_le(dd_neg(lo), t) || dd_lt(t, dd_neg(hi))) return 0;
    }
    if ((atomic_fetch_or_explicit(&k.state, 1, memory_order_relaxed) & 1) != 0) return 2;
    uint b = w.th.half_w, at = claim3(w.th.n_ask[b], w.th.cap_ask);
    if (at == NONE) {
        atomic_fetch_and_explicit(&k.state, 0xFFFFFFFE, memory_order_relaxed);
        return 3;
    }
    atomic_fetch_add_explicit(&k.state, 256, memory_order_relaxed);
    device GAsk& q = w.asks[b * (w.th.cap_ask + 65536) + at];
    q.kid = c.y;
    q.trio = w.id;
    q.at = z | l << 1 | i << 8;
    q.goal = goal;
    q.cap = f2(cap);
    atomic_store_explicit(&q.chain, c.y + 1, memory_order_relaxed);
    q.slot = NONE;
    return 1;
}

// How a look ends.
constant uint T_WAIT = 0, T_AGAIN = 1, T_LATER = 2, T_DONE = 3, T_HARD = 4;
inline uint later(thread const TSee& w, uint why, uint lane) {
    if (lane == 0) atomic_fetch_add_explicit(&w.out.later[why], 1, memory_order_relaxed);
    return T_LATER;
}

// One look at a trio with nothing on its way: `Mill::pass`. (`v`, and `best`: its worth when it is done, and
// the turns played most.) Every lane returns the same.
// (`said`: the most either side was shown to get, FAR where nothing was)
inline uint look3(thread TSee& w, threadgroup TRoom& r, threadgroup Room<TK, dd>& room, device GFree& pool, device Trip& n, thread dd& v, thread uint2& best, thread uint& waits, thread dd* said, uint lane) {
    device GTrio& t = w.t;
    device const GNode& q = w.q;
    bool full = false;
    waits = 0;
    uint k[2] = {t.n_on[0], t.n_on[1]};
    if (lane == 0) {
        atomic_store_explicit(&r.n_job, 0, memory_order_relaxed);
        atomic_store_explicit(&r.n_uns, 0, memory_order_relaxed);
    }
    // new lines get pages, with nothing in them
    for (uint z = 0; z < 2; z++) {
        uint of_line = (q.n[1 - z] + PAGE - 1) / PAGE;
        for (uint l = 0; l < k[z]; l++) {
            if (simd_broadcast_first(t.page[z][l][0]) != NO_PAGE) continue;
            uint was = NONE;
            if (lane == 0) {
                uint all = atomic_load_explicit(&pool.n, memory_order_relaxed);
                was = claim(n.n_pages, n.end_pages, of_line, all);
                if (was != NONE) {
                    for (uint i = 0; i < of_line; i++) t.page[z][l][i] = pool.at[all - was - of_line + i];
                }
            }
            if (simd_broadcast_first(was) == NONE) return later(w, 0, lane);
            threadgroup_barrier(mem_flags::mem_device);
            for (uint i = lane; i < of_line * PAGE; i += 32) cell3(t, w.cells, z, l, i) = uint2(TAG, TNEW);
        }
    }
    threadgroup_barrier(mem_flags::mem_device | mem_flags::mem_threadgroup);
    uint goal = t.goal;
    dd cap = dd2(t.cap);
    // the first time: the moves of the other side against the turns in play
    if (k[0] == 1 && k[1] == 1) {
        uint2 a = cell3(t, w.cells, 0, 0, t.on[1][0]), b = cell3(t, w.cells, 1, 0, t.on[0][0]);
        if (a.x == TAG && a.y == TNEW && b.x == TAG && b.y == TNEW && lane == 0) {
            uint held = 2;
            if (goal != 0) {
                uint z = goal - 1;
                float own = z == 0 ? t.near.x : -t.near.x;
                held = own <= cap.h ? 1 - z : z;
            }
            for (uint z = 0; z < 2; z++) {
                if (held == 2 || held == z) job(r, z, 0, q.nb[1 - z]);
            }
        }
        waits += ask_parts(w, r, full, lane);
    }
    // the game between the turns in play
    for (uint c = lane; c < k[0] * k[1]; c += 32) {
        uint i = c / k[1], j = c % k[1], ti = t.on[0][i], tj = t.on[1][j];
        device uint2& c0 = cell3(t, w.cells, 0, i, tj);
        device uint2& c1 = cell3(t, w.cells, 1, j, ti);
        uint2 a = c0, b = c1;
        bool na = a.x == TAG && a.y == TNEW, nb = b.x == TAG && b.y == TNEW;
        // (a move alone is played as one, even when what the pair is worth is known: only then the position it leads
        // to is kept, `play_lines`)
        bool m0 = ti < w.q.nb[0], m1 = tj < w.q.nb[1], tiles = w.th.tiles != 0;
        if (there(a) && nb) {
            if (tiles && m0 && !m1 && a.x != TAG) job(r, 1 | j << 1, ti, 1);
            else c1 = a;
        } else if (there(b) && na) {
            if (tiles && m1 && !m0 && b.x != TAG) job(r, i << 1, tj, 1);
            else c0 = b;
        } else if (na && nb) {
            if (m0 && !m1) job(r, 1 | j << 1, ti, 1);
            else job(r, i << 1, tj, 1);
        }
    }
    waits += ask_parts(w, r, full, lane);
    if (waits > 0) return T_WAIT;
    if (full) return later(w, 1, lane);
    for (uint c = lane; c < k[0] * k[1]; c += 32) room.m[c] = seen(w, cell3(t, w.cells, 0, c / k[1], t.on[1][c % k[1]]), 0).at;
    all_see();
    dd odds[2][TK];
    if (!small_game<TK>(room, (int)k[0], (int)k[1], v, odds[0], odds[1], lane)) return T_HARD;
    if (lane == 0) {
        for (uint z = 0; z < 2; z++) {
            uint c = 0;
            for (uint j = 0; j < k[z]; j++) {
                if (odds[z][j].h <= 1e-12f) continue;
                r.mi[z][c] = j;
                r.mo[z][c++] = f2(odds[z][j]);
            }
            r.nm[z] = c;
        }
    }
    all_see();
    uint nm[2] = {r.nm[0], r.nm[1]};
    for (uint z = 0; z < 2; z++) {
        uint top = 0;
        for (uint j = 1; j < nm[z]; j++) top = r.mo[z][j].x > r.mo[z][top].x ? j : top;
        best[z] = t.on[z][r.mi[z][top]];
    }
    if (goal == 0 || nm[0] * nm[1] > 1) {
        uint sent = 0, more = 0;
        for (uint c = lane; c < nm[0] * nm[1]; c += 32) {
            uint a = ask(w, 0, r.mi[0][c / nm[1]], t.on[1][r.mi[1][c % nm[1]]], 0, cap);
            sent += a == 1 ? 1 : 0;
            more += a == 3 ? 1 : 0;
        }
        waits += simd_sum(sent);
        if (waits > 0) return T_WAIT;
        if (simd_sum(more) > 0) return later(w, 2, lane);
    }
    // sides to be held against the other's mix: they should come to no more than `limit`, and are
    // done with when it is proved that they come to no more than `good`
    float eps = 3 * w.th.slack;
    uint n_scan = 1, sz[2] = {0, 1};
    dd limit[2], good[2];
    if (goal == 0) {
        n_scan = 2;
        limit[0] = v;
        good[0] = dd_add(v, dd_of(eps));
        limit[1] = dd_neg(v);
        good[1] = dd_add(dd_neg(v), dd_of(eps));
    } else {
        uint z = goal - 1;
        dd own = z == 0 ? v : dd_neg(v), most = dd_add(cap, dd_of(eps));
        if (dd_le(own, most)) {
            sz[0] = z;
            limit[0] = cap;
            good[0] = most;
        } else {
            // (it is worth more: enough to show a little of that)
            dd over = dd_add(own, dd_neg(most));
            over = over.h * 0.5f < 0.05f ? dd{over.h * 0.5f, over.l * 0.5f} : dd_of(0.05f);
            sz[0] = 1 - z;
            limit[0] = dd_neg(dd_add(most, over));
            good[0] = dd_add(dd_neg(most), dd_of(-1e-12f));
        }
    }
    // every line held has the other side's moves, and its turns in play
    if (lane == 0) {
        for (uint s = 0; s < n_scan; s++) {
            uint z = sz[s];
            for (uint j = 0; j < nm[1 - z]; j++) {
                uint zl = (1 - z) | r.mi[1 - z][j] << 1;
                job(r, zl, 0, q.nb[z]);
                for (uint i = 0; i < k[z]; i++) {
                    if (t.on[z][i] >= q.nb[z]) job(r, zl, t.on[z][i], 1);
                }
            }
        }
    }
    all_see();
    if (atomic_load_explicit(&r.n_job, memory_order_relaxed) > JOBS) return T_HARD;
    waits += ask_parts(w, r, full, lane);
    if (waits > 0) return T_WAIT;
    if (full) return later(w, 1, lane);

    float better[2] = {-INFINITY, -INFINITY};
    uint put[2] = {NONE, NONE};
    dd caps[2] = {dd_of(-FAR), dd_of(-FAR)};
    for (uint s = 0; s < n_scan; s++) {
        uint z = sz[s];
        dd lim = limit[s], ok = good[s];
        device const uint* list = w.codes + q.codes[z];
        uint all = q.n[z], nb = q.nb[z];
        device const uint* body = list + all;
        // (after the bodies' codes: how many shots stand alone, the shots of a group, and for every body its
        // shots, groups and those shots in no group: from, how many)
        device const uint* info = body + all + nb;
        uint singles = info[0], of_group = max(info[1], 1u);
        if (all - singles > 1024 || nb > HELD) return T_HARD;
        device const uint* of_body = info + 2;
        float adds = t.worth[z].x;
        dd top = dd_of(-FAR);
        float near_best = -INFINITY;
        uint near_put = NONE;
        // (the moves that have shots, in a row)
        uchar row[HELD];
        uint rows = 0;
        for (uint b = 0; b < nb; b++) row[b] = of_body[6 * b + 1] > 0 && rows < WB ? (uchar)rows++ : 255;
        bool tiles = w.th.tiles != 0 && nm[1 - z] <= WJ;
        #define SEE(i, y, lm, gd, less) { \
            bool in = on_list(t, z, k[z], i); \
            if (dd_le(y.hi, gd)) { \
                if (dd_lt(top, y.hi)) top = y.hi; \
            } else if (dd_lt(ok, y.lo) && !in) { \
                if (y.at.h > near_best) { near_best = y.at.h; near_put = i; } \
            } else if (in && dd_add(y.hi, dd_neg(y.lo)).h < 1e-12f) { \
                if (dd_lt(top, y.hi)) top = y.hi; \
            } else { \
                uint u = atomic_fetch_add_explicit(&r.n_uns, 1, memory_order_relaxed); \
                if (u < UNS) { \
                    r.score[u] = dd_add(y.at, dd_neg(lm)).h; \
                    r.what[u] = z | (less) << 1 | (i) << 2; \
                } \
            } \
        }
        for (uint b = lane; b < HELD; b += 32) {
            r.more[b] = 0;
            r.open[b] = 0;
            if (b >= nb) continue;
            TV y;
            tally(w, r, z, b, y);
            r.open[b] = !dd_le(y.hi, ok) && !(on_list(t, z, k[z], b) && dd_add(y.hi, dd_neg(y.lo)).h < 1e-12f) ? 1 : 0;
            if (of_body[6 * b + 1] > 0) {
                dd m = dd_add(y.hi, dd_of(adds));
                if (dd_le(m, ok)) {
                    if (dd_lt(top, m)) top = m;
                    continue;
                }
                if (dd_le(dd_add(y.at, dd_of(adds)), lim) && dd_le(dd_add(y.lo, dd_of(adds)), ok)) {
                    dd lm = dd_add(lim, dd_of(-adds)), gd = dd_add(ok, dd_of(-adds));
                    SEE(b, y, lm, gd, 1u)
                    continue;
                }
                r.more[b] = 1;
            }
            SEE(b, y, lim, ok, 0u)
        }
        for (uint i = lane; i < 192; i += 32) atomic_store_explicit(&r.want[i], 0, memory_order_relaxed);
        for (uint i = lane; i < 32; i += 32) atomic_store_explicit(&r.want_g[i], 0, memory_order_relaxed);
        all_see();
        if (tiles) {
            uint mo = nm[1 - z];
            for (uint bj = lane; bj < nb * mo; bj += 32) {
                uint b = bj / mo, j = bj % mo;
                if (row[b] == 255 || r.more[b] == 0) continue;
                ulong on[2];
                dd most;
                tiles3(w, z, r.mi[1 - z][j], b, true, on, most);
                r.on[row[b]][j][0] = on[0];
                r.on[row[b]][j][1] = on[1];
                r.bound[row[b]][j] = f2(most);
                r.who[row[b]][j] = who3(w, z, r.mi[1 - z][j], b);
                r.one_more[row[b]][j] = f2(dd_add(seen(w, cell3(t, w.cells, 1 - z, r.mi[1 - z][j], b), z).hi, dd_of(adds)));
            }
            all_see();
        }
        // (0: its move's answers settle it, or will, as long as the move itself is not settled; 1: it has to be
        // asked for)
        #define NEEDED(i, b, to) { \
            to = 1; \
            if (tiles && row[b] != 255 && !is_group(list[i])) { \
                dd sum = dd_of(0); \
                uint rb = row[b], had = NOWHERE; \
                ulong3 way = ulong3(~0UL); \
                for (uint j = 0; j < nm[1 - z]; j++) { \
                    ulong on0 = r.on[rb][j][0], on1 = r.on[rb][j][1]; \
                    uint who = r.who[rb][j], me = who & 0xFFFF, it = who >> 16; \
                    if (me != had) { \
                        way = path3(w, me, list[i]); \
                        had = me; \
                    } \
                    /* (none of its tiles, nor the other fighter in this tick: no more than its move alone) */ \
                    bool miss = (on0 & on1) != ~0UL && way.x != ~0UL && (way.y & on0) == 0 && (way.z & on1) == 0 && (it == NOWHERE || (way.x >> tile8((int)(it & 255), (int)(it >> 8)) & 1) == 0); \
                    dd at; \
                    if (miss) { \
                        at = dd2(r.bound[rb][j]); \
                    } else { \
                        uint2 c = cell3(t, w.cells, 1 - z, r.mi[1 - z][j], i); \
                        at = there(c) ? seen(w, c, z).hi : dd_of(FAR); \
                        /* (nor to more than its move and one hit) */ \
                        dd one_more = dd2(r.one_more[rb][j]); \
                        if (dd_lt(one_more, at)) at = one_more; \
                    } \
                    sum = dd_add(sum, dd_mul(dd2(r.mo[1 - z][j]), at)); \
                } \
                if (dd_le(sum, ok)) { \
                    if (dd_lt(top, sum)) top = sum; \
                    to = 0; \
                } else if (r.open[b] != 0) { \
                    to = 0; \
                } \
            } \
        }
        // groups first: those that may come to more are looked at shot by shot
        for (uint g = lane; g < ((all - singles + 31) & ~31u); g += 32) {
            r.need[g] = 0;
            uint i = singles + g;
            if (i >= all) continue;
            uint b = body[i], c = list[i], from = (c >> 8) & 0xFFFF, many = ((c >> 24) & 31) + 1;
            if (r.more[b] == 0) continue;
            uint need = 0, one;
            for (uint m = 0; m < many; m++) {
                NEEDED(from + m, b, one)
                need |= one << m;
            }
            r.need[g] = need;
        }
        all_see();
        for (uint g = lane; g < ((all - singles + 31) & ~31u); g += 32) {
            r.gc[g] = 0;
            uint i = singles + g;
            if (i >= all) continue;
            uint b = body[i], c = list[i], from = (c >> 8) & 0xFFFF, many = ((c >> 24) & 31) + 1;
            if (r.more[b] == 0) continue;
            bool in = false;
            for (uint j = 0; j < k[z]; j++) in = in || (t.on[z][j] >= from && t.on[z][j] < from + many);
            if (r.need[g] == 0) continue;
            // (few are left of it: one by one)
            if (in || (tiles && popcount(r.need[g]) <= w.th.tiles)) {
                r.gc[g] = 1;
                continue;
            }
            TV y;
            if (!tally(w, r, z, i, y)) {
                atomic_fetch_or_explicit(&r.want_g[g >> 5], 1u << (g & 31), memory_order_relaxed);
            } else if (dd_le(y.hi, ok)) {
                if (dd_lt(top, y.hi)) top = y.hi;
            } else if (dd_le(y.at, dd_add(lim, dd_of(w.th.trust))) && dd_le(y.lo, ok)) {
                uint u = atomic_fetch_add_explicit(&r.n_uns, 1, memory_order_relaxed);
                if (u < UNS) {
                    r.score[u] = dd_add(y.at, dd_neg(lim)).h;
                    r.what[u] = z | i << 2;
                }
            } else {
                r.gc[g] = 1;
            }
        }
        all_see();
        for (uint i = nb + lane; i < nb + ((singles - nb + 31) & ~31u); i += 32) {
            if (i >= singles) continue;
            uint b = body[i];
            if (r.more[b] == 0) continue;
            bool alone = i >= of_body[6 * b + 4];
            uint g = alone ? 0 : of_body[6 * b + 2] - singles + (i - of_body[6 * b]) / of_group;
            if (!alone && (r.gc[g] & 1) == 0) continue;
            uint one;
            if (alone) {
                NEEDED(i, b, one)
            } else {
                one = (r.need[g] >> ((i - of_body[6 * b]) % of_group)) & 1;
            }
            if (one == 0) continue;
            TV y;
            if (!tally(w, r, z, i, y)) {
                if (i < 6144) atomic_fetch_or_explicit(&r.want[i >> 5], 1u << (i & 31), memory_order_relaxed);
                continue;
            }
            SEE(i, y, lim, ok, 0u)
        }
        all_see();
        caps[z] = dd_top(top);
        better[z] = simd_max(near_best);
        put[z] = simd_min(near_put != NONE && near_best == better[z] ? near_put : NONE);
        // what is not there: the groups of a body, the shots of a group, those in none
        for (uint j = 0; j < nm[1 - z]; j++) {
            uint zl = (1 - z) | r.mi[1 - z][j] << 1;
            // (those next to each other in one part, over small gaps too)
            for (uint i = lane; i < 192 + 32; i += 32) {
                uint m = i < 192 ? atomic_load_explicit(&r.want[i], memory_order_relaxed) : lane < 32 ? atomic_load_explicit(&r.want_g[lane], memory_order_relaxed) : 0;
                uint first = i < 192 ? i * 32 : singles + lane * 32;
                while (m != 0) {
                    uint from = ctz(m), to = from + 1;
                    while (to < 32 && ((m >> to) & 7) != 0 && body[first + to] == body[first + from]) to++;
                    // (`to`: past the last of them)
                    while (((m >> (to - 1)) & 1) == 0) to--;
                    job(r, zl, first + from, to - from);
                    m = to >= 32 ? 0 : m & ~((1u << to) - 1);
                }
            }
        }
        all_see();
    }
    if (put[0] != NONE || put[1] != NONE) {
        for (uint z = 0; z < 2; z++) {
            if (put[z] != NONE && k[z] == (uint)TK) return T_HARD;
        }
        if (lane == 0) {
            for (uint z = 0; z < 2; z++) {
                if (put[z] == NONE) continue;
                t.on[z][k[z]] = put[z];
                t.page[z][k[z]][0] = NO_PAGE;
                t.n_on[z] = k[z] + 1;
            }
            t.ask = 0;
        }
        threadgroup_barrier(mem_flags::mem_device | mem_flags::mem_threadgroup);
        return T_AGAIN;
    }
    // (parts there was no room for in the list come up again next time)
    bool cut = atomic_load_explicit(&r.n_job, memory_order_relaxed) > JOBS;
    waits += ask_parts(w, r, full, lane);
    uint unsure = atomic_load_explicit(&r.n_uns, memory_order_relaxed);
    if (unsure == 0) {
        if (waits > 0) return T_WAIT;
        if (full || cut) return later(w, 3, lane);
        said[0] = goal == 0 ? v : dd_of(FAR);
        said[1] = goal == 0 ? dd_neg(v) : dd_of(FAR);
        if (goal != 0) {
            said[sz[0]] = caps[sz[0]];
            // (a bound is all that was asked: `v` stays about what it is worth)
            if (lane == 0) {
                dd c = caps[sz[0]];
                if (sz[0] == 0) t.hi = dd_lt(c, dd2(t.hi)) ? f2(c) : t.hi;
                else t.lo = dd_lt(dd2(t.lo), dd_neg(c)) ? f2(dd_neg(c)) : t.lo;
                if (dd_lt(dd2(t.hi), dd2(t.lo))) t.lo = t.hi;
            }
            threadgroup_barrier(mem_flags::mem_device | mem_flags::mem_threadgroup);
        }
        return T_DONE;
    }
    unsure = min(unsure, UNS);
    uint many = t.ask == 0 ? w.th.first_ask : t.ask * 4;
    threadgroup_barrier(mem_flags::mem_device | mem_flags::mem_threadgroup);
    if (lane == 0) t.ask = min(many, 1u << 20);
    // those that seem to come furthest over the limit
    float least = -INFINITY;
    if (unsure > many) {
        float lo = INFINITY, hi = -INFINITY;
        for (uint i = lane; i < unsure; i += 32) {
            lo = min(lo, r.score[i]);
            hi = max(hi, r.score[i]);
        }
        lo = simd_min(lo);
        hi = simd_max(hi);
        least = hi;
        for (uint go = 0; go < 14; go++) {
            float mid = 0.5f * (lo + hi);
            uint c = 0;
            for (uint i = lane; i < unsure; i += 32) c += r.score[i] >= mid ? 1 : 0;
            if (simd_sum(c) > many) {
                lo = mid;
            } else {
                hi = mid;
                least = mid;
            }
        }
        uint c = 0;
        for (uint i = lane; i < unsure; i += 32) c += r.score[i] >= least ? 1 : 0;
        if (simd_sum(c) == 0) {
            float h = -INFINITY;
            for (uint i = lane; i < unsure; i += 32) h = max(h, r.score[i]);
            least = simd_max(h);
        }
    }
    uint sent = 0, more = 0;
    for (uint u = 0; u < unsure; u += 32) {
        uint i = u + lane;
        bool mine = i < unsure && r.score[i] >= least;
        uint what = mine ? r.what[i] : 0, z = what & 1, turn = what >> 2, o = 1 - z;
        dd lim = n_scan == 2 && z == 1 ? limit[1] : limit[0];
        if ((what & 2) != 0) lim = dd_add(lim, dd_of(-t.worth[z].x));
        // what is left up to the limit is shared out over what is not known yet
        float open = 0;
        dd sum = dd_of(0);
        uint most = simd_max(mine ? nm[o] : 0);
        for (uint j = 0; j < most; j++) {
            if (!mine || j >= nm[o]) continue;
            TV y = seen(w, cell3(t, w.cells, o, r.mi[o][j], turn), z);
            sum = dd_add(sum, dd_mul(dd2(r.mo[o][j]), y.at));
            if (dd_lt(y.lo, y.hi)) open += r.mo[o][j].x;
        }
        dd add = mine && open > 0 ? dd_div(dd_add(lim, dd_neg(sum)), dd_of(open)) : dd_of(0);
        uint got = 0;
        for (uint j = 0; j < most; j++) {
            if (!mine || j >= nm[o]) continue;
            uint2 c = cell3(t, w.cells, o, r.mi[o][j], turn);
            if (c.x != TAG) continue;
            TV y = seen(w, c, z);
            if (!dd_lt(y.lo, y.hi)) continue;
            device GKid& kid = w.kids[c.y];
            float g = z == 0 ? (float)kid.g : -(float)kid.g;
            bool twice = (atomic_load_explicit(&kid.state, memory_order_relaxed) >> 8) >= 2;
            uint a = ask(w, o, r.mi[o][j], turn, twice ? 0 : 1 + z, dd_add(dd_add(y.at, add), dd_of(-g)));
            sent += a == 1 ? 1 : 0;
            more += a == 3 ? 1 : 0;
            got += a != 0 ? 1 : 0;
        }
        bool none = mine && got == 0;
        // (all of that is known and it settles nothing)
        for (uint j = 0; j < most; j++) {
            if (!none || j >= nm[o]) continue;
            uint a = ask(w, o, r.mi[o][j], turn, 0, dd_of(0));
            sent += a == 1 ? 1 : 0;
            more += a == 3 ? 1 : 0;
        }
    }
    waits += simd_sum(sent);
    if (waits > 0) return T_WAIT;
    return full || cut || simd_sum(more) > 0 ? later(w, 3, lane) : T_AGAIN;
}

// What the answer of a trio that is done rests on, for the CPU: `duo_why` for three ticks. (Tiles as they are on
// the map, x and y by 8.)
struct GWhy3 {
    ulong on[2][3];
    float2 lo, hi;
};
static_assert(sizeof(GWhy3) == 64, "GWhy3");
inline void why3(thread const TSee& w, threadgroup TRoom& r, thread const dd* said, device GWhy3& out, uint lane) {
    ulong all[2][3];
    for (uint z = 0; z < 2; z++) {
        uint o = 1 - z, nb = w.q.nb[z], k = r.nm[o];
        ulong sum[3] = {0, 0, 0};
        dd top = dd_add(said[z], dd_of(1e-9f + 3 * w.th.slack)), need = dd_add(top, dd_of(-w.t.worth[z].y));
        for (uint b = lane; b < nb && said[z].h < FAR * 0.5f; b += 32) {
            dd cap = dd_of(0);
            for (uint j = 0; j < k; j++) cap = dd_add(cap, dd_mul(dd2(r.mo[o][j]), seen(w, cell3(w.t, w.cells, o, r.mi[o][j], b), z).hi));
            if (!dd_lt(need, cap)) continue;
            // (as in `duo_why`: what is left up to the bound covers a hit against some of the turns)
            float left = dd_add(top, dd_neg(cap)).h - 1e-5f;
            for (uint go = 0; go < 2; go++) {
                for (uint j = 0; j < k; j++) {
                    uint l = r.mi[o][j];
                    uint2 c = cell3(w.t, w.cells, o, l, b);
                    dd odds = dd2(r.mo[o][j]), most;
                    ulong then[2];
                    tiles3(w, z, l, b, false, then, most);
                    // (what its tiles are known for can be a little more than it comes to)
                    float over = odds.h * max(dd_add(most, dd_neg(seen(w, c, z).hi)).h, 0.0f);
                    if ((then[1] == ~0UL || then[0] == ~0UL || over > 1e-6f) != (go == 0)) continue;
                    float hit = odds.h * w.t.worth[z].y;
                    if (hit <= left) {
                        left -= hit;
                        continue;
                    }
                    if (then[0] == ~0UL || over > max(left, 0.0f) + 1e-6f) atomic_fetch_add_explicit(&w.th.why_not[c.x != TAG ? 0 : then[0] == ~0UL ? 1 : 2], 1, memory_order_relaxed);
                    if (over > max(left, 0.0f) + 1e-6f) then[0] = then[1] = ~0UL;
                    else left -= over;
                    if (c.x == TAG) {
                        bool runs = ((w.codes[w.q.codes[o] + w.t.on[o][l]] >> 4) & 15) >= 2;
                        uint at = w.kids[c.y].at >> (z == 0 ? 16 : 0);
                        sum[0] |= runs ? 0 : 1UL << tile8((int)(at & 255), (int)((at >> 8) & 255));
                    } else {
                        sum[0] = ~0UL;
                    }
                    sum[1] |= then[0];
                    sum[2] |= then[1];
                }
            }
        }
        for (uint t = 0; t < 3; t++) all[z][t] = (ulong)simd_or((uint)sum[t]) | (ulong)simd_or((uint)(sum[t] >> 32)) << 32;
    }
    if (lane != 0) return;
    for (uint z = 0; z < 2; z++) {
        for (uint t = 0; t < 3; t++) out.on[z][t] = all[z][t];
    }
    out.hi = f2(said[0]);
    out.lo = f2(dd_neg(said[1]));
}

kernel void trio_pass(device GOut3& out [[buffer(9)]],
                      device GDone* done [[buffer(6)]],
                      device GAsk* asks [[buffer(10)]],
                      device const uint* lim [[buffer(15)]],
                      device const GNode* nodes [[buffer(16)]],
                      device const uint* codes [[buffer(17)]],
                      device GTrio* trios [[buffer(18)]],
                      device GKid* kids [[buffer(19)]],
                      device GTHead& th [[buffer(20)]],
                      device uint2* cells [[buffer(22)]],
                      device GFree& pool [[buffer(23)]],
                      device GParts3& next [[buffer(25)]],
                      device Trip& n [[buffer(26)]],
                      device ulong4* near_table [[buffer(30)]],
                      constant GRules* worlds [[buffer(0)]],
                      device const uchar* walls [[buffer(1)]],
                      device const GWhy* whys [[buffer(13)]],
                      device const uchar* legs [[buffer(24)]],
                      device ulong4* paths [[buffer(12)]],
                      device GWhy3* whys3 [[buffer(14)]],
                      uint gid [[threadgroup_position_in_grid]],
                      uint lane [[thread_index_in_threadgroup]]) {
    threadgroup Room<TK, dd> room;
    threadgroup TRoom r;
    if (gid >= th.n_run) return;
    uint id = th.at[th.run * th.cap_ready + gid];
    device GTrio& t = trios[id];
    CTX(ctx)
    ctx.R = &worlds[nodes[t.node].world_x & 127];
    ctx.walls = walls;
    TSee w = {t, nodes[t.node], codes, cells, kids, next, th, asks, out, id, whys, legs, paths, ctx};
    uint how = T_AGAIN, waits = 0;
    uint2 best = uint2(0, 0);
    dd v = dd_of(0);
    uint why = simd_broadcast_first(atomic_load_explicit(&t.hard, memory_order_relaxed));
    if (why != 0) how = T_HARD;
    uint looks = 0;
    dd said[2] = {dd_of(FAR), dd_of(FAR)};
    for (; looks < 4 && how == T_AGAIN; looks++) how = look3(w, r, room, pool, n, v, best, waits, said, lane);
    if (how == T_DONE && th.tiles != 0) why3(w, r, said, whys3[id], lane);
    if (lane != 0) return;
    atomic_fetch_add_explicit(&out.passes, looks, memory_order_relaxed);
    t.tries += 1;
    if (how == T_LATER) {
        // (no room for what it needs: after some time it gives back what it has)
        atomic_fetch_add_explicit(&out.no_page, 1, memory_order_relaxed);
        t.pad += 1;
        if (t.pad < 200) return trio_ready_now(th, id);
        why = 5;
    }
    if (how == T_AGAIN || how == T_WAIT) t.pad = 0;
    if (how == T_AGAIN) {
        if (t.tries < 4000) return trio_ready_now(th, id);
        why = 6;
    }
    if (how == T_WAIT) {
        atomic_store_explicit(&t.wait, waits, memory_order_relaxed);
        if (t.tries < 4000) return;
        // (its answers are on their way: it is given up when they are there)
        atomic_store_explicit(&t.hard, 6, memory_order_relaxed);
        return;
    }
    if (how == T_HARD && why == 0) why = 3;
    GDone o;
    o.node = id | (why != 0 ? 0x80000000 : 0);
    device const GNode& q = nodes[t.node];
    for (uint z = 0; z < 2; z++) o.top[z] = codes[q.codes[z] + (why != 0 ? 0 : best[z])];
    o.why = why;
    o.v = 0;
    o.lo = 0;
    o.hi = 0;
    if (why == 0) {
        o.v = dd_bits(v);
        if (t.goal == 0) {
            o.lo = o.v;
            o.hi = o.v;
            table_put(near_table, lim[1], t.key[0], t.key[1], o.v, 0, 0);
            table_put(near_table, lim[1], t.other[0], t.other[1], dd_bits(dd_neg(v)), 0, 0);
        } else {
            // (`dd_bits` holds no more than 512)
            o.why = 4;
            dd lo = dd2(t.lo), hi = dd2(t.hi);
            o.lo = dd_bits(lo.h < -500 ? dd_of(-500) : lo);
            o.hi = dd_bits(hi.h > 500 ? dd_of(500) : hi);
        }
    }
    done[atomic_fetch_add_explicit(&out.n_done, 1, memory_order_relaxed)] = o;
    atomic_fetch_add_explicit(&out.n_why[min(why, 7u)], 1, memory_order_relaxed);
    th.at[th.fin + atomic_fetch_add_explicit(&th.n_fin, 1, memory_order_relaxed)] = id;
}

// What the round asks, and the trios that are done.
kernel void trio_wanted(device GTHead& th [[buffer(20)]],
                        device GFree& pool [[buffer(23)]],
                        device Trip& n [[buffer(26)]],
                        uint gid [[thread_position_in_grid]]) {
    uint pages = min(atomic_load_explicit(&n.n_pages, memory_order_relaxed), atomic_load_explicit(&n.end_pages, memory_order_relaxed));
    atomic_fetch_sub_explicit(&pool.n, pages, memory_order_relaxed);
    groups(n.g_ready, atomic_load_explicit(&th.n_fin, memory_order_relaxed));
    uint b = th.half_w;
    th.asks = b;
    th.n_asks = atomic_load_explicit(&th.n_ask[b], memory_order_relaxed);
    th.half_w = 1 - b;
    atomic_store_explicit(&th.n_ask[1 - b], 0, memory_order_relaxed);
    atomic_store_explicit(&th.n_birth, 0, memory_order_relaxed);
    groups(n.g_lay, th.n_asks);
}

// A trio that is done gives back its pages and kids.
kernel void trio_free(device const GNode* nodes [[buffer(16)]],
                      device GTrio* trios [[buffer(18)]],
                      device GKid* kids [[buffer(19)]],
                      device const GTHead& th [[buffer(20)]],
                      device GFree& pool [[buffer(23)]],
                      device GFree& spare [[buffer(24)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&th.n_fin, memory_order_relaxed)) return;
    device GTrio& t = trios[th.at[th.fin + gid]];
    device const GNode& q = nodes[t.node];
    for (uint z = 0; z < 2; z++) {
        uint of_line = (q.n[1 - z] + PAGE - 1) / PAGE;
        for (uint l = 0; l < t.n_on[z]; l++) {
            if (t.page[z][l][0] == NO_PAGE) continue;
            uint at = atomic_fetch_add_explicit(&pool.n, of_line, memory_order_relaxed);
            for (uint i = 0; i < of_line; i++) pool.at[at + i] = t.page[z][l][i];
        }
    }
    uint k = atomic_load_explicit(&t.kids, memory_order_relaxed);
    for (uint i = 0; i < 1u << 20 && k != 0; i++) {
        uint sib = kids[k - 1].sib;
        spare.at[atomic_fetch_add_explicit(&spare.n, 1, memory_order_relaxed)] = k - 1;
        k = sib;
    }
}

// The kids in `chain` go to those that wait at `to`.
inline void join(device GKid* kids, device atomic_uint& to, uint chain) {
    uint last = chain;
    for (uint k = 0; k < 65536 && kids[last - 1].next != 0; k++) last = kids[last - 1].next;
    kids[last - 1].next = atomic_exchange_explicit(&to, chain, memory_order_relaxed);
}

constant uint F_ASK = 0x80000000;   // in the table of games on their way: a question, not a game yet

// Each question is answered from the tables, joins a game that is on its way, or becomes one.
kernel void trio_asks(device GOut3& out [[buffer(9)]],
                      device GAsk* asks [[buffer(10)]],
                      device atomic_uint* flight [[buffer(14)]],
                      device const uint* lim [[buffer(15)]],
                      device GTrio* trios [[buffer(18)]],
                      device GKid* kids [[buffer(19)]],
                      device GTHead& th [[buffer(20)]],
                      device GDuo* duos [[buffer(21)]],
                      device const ulong4* bounds [[buffer(27)]],
                      device const ulong4* near_table [[buffer(30)]],
                      uint gid [[thread_position_in_grid]]) {
    if (gid >= th.n_asks) return;
    device GAsk* all = asks + th.asks * (th.cap_ask + 65536);
    device GAsk& q = all[gid];
    ulong a = kids[q.kid].k[0], b = kids[q.kid].k[1];
    uint chain = atomic_load_explicit(&q.chain, memory_order_relaxed);
    atomic_fetch_add_explicit(&out.asks, 1, memory_order_relaxed);
    ulong4 e = near_table[a & (ulong)lim[1]];
    if ((e.x ^ e.z) == a && (e.y ^ rotl(e.w, 17) ^ e.z) == b) {
        dd v = dd_from(e.z);
        atomic_fetch_add_explicit(&out.told, 1, memory_order_relaxed);
        return answer(kids, trios, th, chain, v, v, v.h, false, uint2(NONE, NONE));
    }
    e = bounds[a & (ulong)th.bounds_mask];
    if (q.goal != 0 && (e.x ^ e.z) == a && (e.y ^ rotl(e.w, 17) ^ e.z) == b) {
        dd lo = dd_from(e.z), hi = dd_from(e.w), t = dd_add(dd2(q.cap), dd_of(th.slack));
        if (q.goal == 1 ? dd_le(hi, t) || dd_lt(t, lo) : dd_le(dd_neg(lo), t) || dd_lt(t, dd_neg(hi))) {
            atomic_fetch_add_explicit(&out.told, 1, memory_order_relaxed);
            return answer(kids, trios, th, chain, lo, hi, kids[q.kid].near, false, uint2(NONE, NONE));
        }
    }
    uint h = (uint)(a >> 24);
    q.slot = NONE;
    for (uint go = 0; go < 6; go++, h++) {
        device atomic_uint& s = flight[h & th.flight_mask];
        uint was = atomic_load_explicit(&s, memory_order_relaxed);
        bool next = false;
        for (uint turn = 0; turn < 8 && !next; turn++) {
            if ((was & F_ASK) != 0) {
                uint o = was & ~F_ASK;
                if (o != gid && o < th.n_asks && kids[all[o].kid].k[0] == a && kids[all[o].kid].k[1] == b) {
                    if (q.goal == 0) all[o].goal = 0;
                    atomic_fetch_add_explicit(&out.joined, 1, memory_order_relaxed);
                    return join(kids, all[o].chain, chain);
                }
                next = true;
                break;
            }
            if (was != 0) {
                device GDuo& d = duos[was - 1];
                bool live = atomic_load_explicit(&d.live, memory_order_relaxed) != 0;
                if (live && d.key[0] == a && d.key[1] == b) {
                    if (q.goal == 0) d.goal = 0;
                    atomic_fetch_add_explicit(&out.joined, 1, memory_order_relaxed);
                    return join(kids, d.chain, chain);
                }
                if (live) {
                    next = true;
                    break;
                }
            }
            if (atomic_compare_exchange_weak_explicit(&s, &was, F_ASK | gid, memory_order_relaxed, memory_order_relaxed)) {
                q.slot = h & th.flight_mask;
                break;
            }
        }
        if (q.slot != NONE) break;
    }
    th.at[th.births + atomic_fetch_add_explicit(&th.n_birth, 1, memory_order_relaxed)] = gid;
}

kernel void trio_born(device GTHead& th [[buffer(20)]],
                      device GFree& slots [[buffer(12)]],
                      device Trip& n [[buffer(26)]],
                      uint gid [[thread_position_in_grid]]) {
    uint k = atomic_load_explicit(&th.n_birth, memory_order_relaxed), had = atomic_load_explicit(&slots.n, memory_order_relaxed);
    groups(n.g_ready, k);
    th.had_slots = had;
    th.turn++;
    atomic_store_explicit(&th.n_want, 0, memory_order_relaxed);
}

// `turns_key` (grow3.rs) of a seat's turns two ticks from the end, with the map's number: what
// its list goes by.
inline int pads_near(thread const Ctx& c, int i, int r, int kind) {
    if (!c.R->pickups_on) return 0;
    thread const GFighter& f = c.s.f[i];
    int steps = f.cd_move >= r ? 0 : 1 + (r - 1 - imax_(f.cd_move, 0)) / imax_(c.R->move_cooldown, 1);
    int dash = f.cd_dash < r ? c.R->dash_distance : 0, push = 0;
    bool pushed = false, first = true;
    for (int a = 0; a < c.R->n_attacks; a++) {
        if (c.R->atk_kind[a] != K_BURST) continue;
        if (first) push = c.R->atk_push[a];
        first = false;
        pushed = pushed || c.s.f[1 - i].cd_attack[a] < r;
    }
    int far = steps + dash + (pushed ? push : 0), many = 0;
    for (int k = 0; k < c.R->n_pads; k++) {
        if (c.R->pad_kind[k] != kind || !(c.s.pad_avail[k] != 0 || c.s.pad_respawn[k] <= c.s.tick + r)) continue;
        many += cheb(c.R->pad_x[k], c.R->pad_y[k], f.px, f.py) <= far ? 1 : 0;
    }
    return many;
}
// (`more`: with so many more hits of a shot)
inline int harm(thread const Ctx& c, int i, int r, int more = 0) {
    thread const GFighter& f = c.s.f[i];
    thread const GFighter& o = c.s.f[1 - i];
    bool runs = (f.power_until != NO_BUFF || pads_near(c, i, r, 1) > 0) && c.R->pickups_on && c.R->has_power;
    #define POWER(v) (runs ? (v) * c.R->power_num / c.R->power_den : (v))
    #define HURT(v) POWER(imax_((v) - c.R->armor, 1))
    int most = more > 0 && c.R->gun >= 0 ? more * HURT(c.R->atk_damage[c.R->gun]) : 0;
    for (int a = 0; a < c.R->n_attacks; a++) {
        int times = f.cd_attack[a] >= r ? 0 : 1 + (r - 1 - imax_(f.cd_attack[a], 0)) / imax_(c.R->atk_cooldown[a], 1);
        most += times * HURT(c.R->atk_damage[a]);
        if (c.R->atk_kind[a] == K_BURST) most += times * (POWER(c.R->wall_slam_damage) + POWER(c.R->fighter_collision_damage));
    }
    for (int j = 0; j < c.s.n_proj; j++) most += c.s.p[j].owner == i ? HURT(c.s.p[j].damage) : 0;
    for (int j = 0; j < c.s.n_areas; j++) most += c.s.a[j].owner == i ? HURT(c.s.a[j].damage) : 0;
    return most + POWER(c.R->fighter_collision_damage) + r * (c.R->z_dbase + c.R->z_dstep * ((o.ticks_outside + r) / imax_(c.R->z_dstep_ticks, 1)));
}
inline ulong list_key(thread const Ctx& c, uint w, int seat, int r) {
    thread const GFighter& f = c.s.f[seat];
    thread const GFighter& o = c.s.f[1 - seat];
    ulong k = 0;
    #define PUT(v, bits) k = k << (bits) | (ulong)(uint)(v)
    PUT(f.px, 5);
    PUT(f.py, 5);
    PUT(o.px, 5);
    PUT(o.py, 5);
    bool idle = f.state == IDLE && f.alive && o.alive;
    PUT(idle ? 1 : 0, 1);
    PUT(r, 5);
    ulong world = (ulong)(w + 1) << 56;
    if (!idle) return k | world;
    PUT(f.cd_move == 0 ? 1 : 0, 1);
    PUT(f.cd_dash == 0 ? 1 : 0, 1);
    for (int a = 0; a < 4; a++) PUT(f.cd_attack[a] == 0 ? 1 : 0, 1);
    int heals = pads_near(c, 1 - seat, r, 0);
    bool sooner = pads_near(c, seat, r, 1) == 0 && (heals == 0 || o.hp + heals * (c.R->has_health ? c.R->health_amount : 0) <= c.R->max_hp) && (pads_near(c, seat, r, 0) == 0 || o.hp > harm(c, seat, r));
    PUT(sooner ? 1 : 0, 1);
    int held = o.state == IDLE ? 0 : imax_(o.state_end - c.s.tick + 1, 1), n = -1;
    for (int a = 0; a < c.R->n_attacks && n < 0; a++) n = c.R->atk_kind[a] == K_BURST ? a : -1;
    PUT(iclamp(imax_(o.cd_move, held), 0, r), 5);
    PUT(iclamp(imax_(o.cd_dash, held), 0, r), 5);
    PUT(n < 0 ? 16 : iclamp(f.cd_attack[n], 0, r), 5);
    PUT(n < 0 ? 16 : iclamp(imax_(o.cd_attack[n], held), 0, r), 5);
    return k | world;
}
inline bool list_find(device const GList3* lists, uint mask, ulong key, thread uint3& l) {
    uint at = (uint)((key * 0x9E3779B97F4A7C15UL) >> 40);
    for (int k = 0; k < 32; k++, at++) {
        device const GList3& s = lists[at & mask];
        ulong a = s.a, b = s.b, w = s.key;
        if ((a | b | w) == 0) return false;
        if ((w ^ a ^ rotl(b, 29)) == key) {
            l = uint3((uint)a, (uint)(a >> 32), (uint)b);
            return true;
        }
    }
    return false;
}

// A position as others are held against it. (`ways`: its shots.) False: one of them is not known, or there are too many.
inline bool stand_of(thread const Ctx& c, thread const WLook& l, uint x, uint world, int d, thread const GWay* ways, thread GPlace& q) {
    q.wait[0] = q.wait[1] = 0;
    q.near = q.can = q.side = q.pad = 0;
    q.proof = float2(0, 0);
    uint n[2] = {0, 0};
    for (uint j = 0; j < SHOTS_HELD; j++) q.all[0][j] = q.all[1][j] = 0;
    for (int j = 0; j < c.s.n_proj; j++) {
        thread const GWay& w = ways[j];
        if (w.n < 0 || w.m < 0) return false;
        ulong s = shot_on<thread const GWay&>(w, ~0UL, ~0UL);
        if (s == 0) continue;
        uint z = (uint)w.owner == x ? 0 : 1;
        if (n[z] == SHOTS_HELD) return false;
        int you = 1 - (int)w.owner, px = c.s.f[you].px, py = c.s.f[you].py;
        bool near = false;
        for (int e = 0; e < w.n; e++) near = near || cheb(w.on[2 * e], w.on[2 * e + 1], px, py) <= l.s[you].hit[1];
        for (int e = 0; e < w.m && w.kept != 0; e++) near = near || cheb(w.then[2 * e], w.then[2 * e + 1], px, py) <= l.s[you].hit[2];
        q.near |= near ? 1u << (8 * z + n[z]) : 0;
        q.all[z][n[z]++] = s;
    }
    ulong h = 0x243F6A8885A308D3UL;
    stir(h, (ulong)world | (ulong)x << 8 | (ulong)(uint)c.s.tick << 16);
    stir(h, (ulong)(uint)c.s.zone_radius);
    for (uint z = 0; z < 2; z++) {
        int i = (int)(z == 0 ? x : 1 - x);
        thread const GFighter& f = c.s.f[i];
        int pads = pads_near(c, i, d, 0);
        bool dies = f.hp <= harm(c, 1 - i, d, c.R->hits), fires = false;
        q.can |= (dies ? 1u << z : 0) | (pads > 0 ? 4u << z : 0);
        int hp = dies || (pads > 0 && f.hp + pads * (c.R->has_health ? c.R->health_amount : 0) > c.R->max_hp) ? f.hp + 1 : 0;
        int power = f.power_until == NO_BUFF ? 0 : iclamp(f.power_until - c.s.tick, -1, d) + 2;
        stir(h, (ulong)(uint)f.px | (ulong)(uint)f.py << 8 | (ulong)(uint)hp << 16 | (ulong)(uint)power << 32 | (ulong)(f.alive != 0) << 48 | (ulong)(f.invulnerable != 0) << 49);
        stir(h, f.state == IDLE ? 0 : (ulong)(uint)(f.state + 1) << 32 | (ulong)(uint)(f.state_end - c.s.tick + 1));
        stir(h, (ulong)(uint)f.ticks_outside);
        for (int a = -2; a < c.R->n_attacks; a++) {
            int cd = iclamp(a == -2 ? f.cd_move : a == -1 ? f.cd_dash : f.cd_attack[a], 0, d);
            q.wait[z] |= (ulong)(uint)(d - cd) << (4 * (a + 2));
            q.wait[1 - z] |= (ulong)(uint)cd << (4 * (a + 8));
            fires = fires || (a >= 0 && c.R->atk_kind[a] == K_PROJ && f.cd_attack[a] < d);
        }
        q.can |= fires ? 16u << z : 0;
    }
    for (int k = 0; k < c.R->n_pads; k++) stir(h, c.s.pad_avail[k] != 0 ? 0 : (ulong)(uint)iclamp(c.s.pad_respawn[k] - c.s.tick, 0, d + 1) + 1);
    // (frost has to be the same)
    for (int k = 0; k < c.s.n_areas; k++) {
        thread const GArea& a = c.s.a[k];
        stir(h, (ulong)(uint)a.owner | (ulong)(uint)a.px << 8 | (ulong)(uint)a.py << 16 | (ulong)(uint)a.radius << 24 | (ulong)(uint)a.slow << 32 | (ulong)(uint)a.damage << 40);
        stir(h, (ulong)(uint)iclamp(a.explodes - c.s.tick, 0, d));
    }
    for (uint z = 0; z < 2; z++) {
        q.id[z] = h;
        stir(q.id[z], z + 1);
        q.id[z] |= 1;
    }
    return true;
}

// A question becomes a game of two ticks: its pair of turns is played once more. (If what is known of another
// position answers it, there is no game.)
kernel void trio_birth(constant GRules* worlds [[buffer(0)]],
                       device const uchar* walls [[buffer(1)]],
                       device const uchar* blocked [[buffer(2)]],
                       device const uchar* los [[buffer(3)]],
                       device GDuo* duos [[buffer(4)]],
                       device const GSweep* sweeps [[buffer(5)]],
                       device GTrio* trios [[buffer(6)]],
                       device GKid* kids [[buffer(7)]],
                       device GWay* ways [[buffer(8)]],
                       device GOut3& out [[buffer(9)]],
                       device GAsk* asks [[buffer(10)]],
                       device GHead& head [[buffer(11)]],
                       device GFree& slots [[buffer(12)]],
                       device GNeed3* wants [[buffer(13)]],
                       device atomic_uint* flight [[buffer(14)]],
                       device const GList3* lists [[buffer(15)]],
                       device GNode* nodes [[buffer(16)]],
                       device const uint* codes [[buffer(17)]],
                       device GWhy* whys [[buffer(18)]],
                       device GHold* holds [[buffer(19)]],
                       device GTHead& th [[buffer(20)]],
                       constant GWin* wins [[buffer(21)]],
                       device const ulong* around [[buffer(22)]],
                       device const uchar* reach [[buffer(23)]],
                       device const uchar* legs [[buffer(24)]],
                       device GQueue& next [[buffer(25)]],
                       device ulong4* bounds [[buffer(27)]],
                       device GState* states [[buffer(28)]],
                       device const GFlight* flights [[buffer(29)]],
                       uint gid [[thread_position_in_grid]]) {
    if (gid >= atomic_load_explicit(&th.n_birth, memory_order_relaxed)) return;
    device GAsk& q = asks[th.asks * (th.cap_ask + 65536) + th.at[th.births + gid]];
    uint chain = atomic_load_explicit(&q.chain, memory_order_relaxed);
    device GTrio& t = trios[q.trio];
    device const GNode& p = nodes[t.node];
    uint x = (p.world_x >> 8) & 1, world = p.world_x & 127;
    const int d = 2;
    CTX(c)
    c.R = &worlds[world];
    c.walls = walls;
    c.blocked = blocked;
    c.los = los;
    c.sweeps = sweeps;
    c.flights = flights + (ulong)t.node * GP;
    c.ways = ways + (ulong)t.node * GP;
    load(c, states[t.node]);
    uint z = q.at & 1, stay = t.on[z][(q.at >> 1) & 31], run = q.at >> 8, u[2];
    u[x] = codes[p.codes[0] + (z == 1 ? run : stay)];
    u[1 - x] = codes[p.codes[1] + (z == 1 ? stay : run)];
    // (as `play_lines` does it)
    uint i = z == 1 ? x : 1 - x, many = 0, m0 = 0;
    device const uint* of = codes + p.codes[1 - z];
    if (is_group(u[i])) {
        of += (u[i] >> 8) & 0xFFFF;
        many = ((u[i] >> 24) & 31) + 1;
        u[i] = of[0];
        c.who = (int)i;
        c.shot = -1;
        c.went = 0;
    }
    Turn t0 = decode(c, u[0]);
    Turn t1 = decode(c, u[1]);
    if (c.flags == 0) step(c, t0, t1, 0);
    while (many != 0 && c.shot < 0 && c.flags == 0 && m0 + 1 < many) {
        u[i] = of[++m0];
        load(c, states[t.node]);
        c.who = (int)i;
        t0 = decode(c, u[0]);
        t1 = decode(c, u[1]);
        step(c, t0, t1, 0);
    }
    Win W;
    W.w = &wins[world];
    W.around = around;
    W.reach = reach;
    W.legs = legs;
    WLook l;
    if (many != 0 && c.shot >= 0 && c.went != 2 && c.flags == 0 && !c.s.res_set) {
        look(c, W, d, l);
        uint hits = 0;
        if (!volley(c, W, l, of + m0 + 1, many - m0 - 1, hits) && c.flags == 0) {
            u[i] = of[m0 + 1 + hits];
            load(c, states[t.node]);
            t0 = decode(c, u[0]);
            t1 = decode(c, u[1]);
            step(c, t0, t1, 0);
        }
    }
    bool odd = c.flags != 0 || c.s.res_set || c.s.n_proj > GP;
    Hsh key = Hsh{0, 0}, other = Hsh{0, 0};
    int pic = 0;
    if (!odd) {
        look(c, W, d, l);
        key = win_key(c, W, (int)x, l, pic);
        other = win_key(c, W, 1 - (int)x, l);
        odd = c.flags != 0 || key.a != kids[q.kid].k[0] || key.b != kids[q.kid].k[1];
    }
    if (odd) {
        // (not the position it was: the CPU's)
        atomic_fetch_add_explicit(&out.odd, 1, memory_order_relaxed);
        if (q.slot != NONE) atomic_store_explicit(&flight[q.slot], 0, memory_order_relaxed);
        return answer(kids, trios, th, chain, dd_of(0), dd_of(0), 0, true, uint2(NONE, NONE));
    }
    GWay fly[GP];
    for (int j = 0; j < c.s.n_proj; j++) way_of(c, W, c.s.p[j], fly[j]);
    GPlace st;
    bool stands = th.holds != 0 && th.tiles != 0 && stand_of(c, l, x, world, d, fly, st);
    if (stands && q.goal != 0) {
        atomic_fetch_add_explicit(&out.sought, 1, memory_order_relaxed);
        // (as in `duo_go`: no more than that to the side it is asked for, or no more to the other than leaves more)
        dd cap = dd2(q.cap), got[2] = {dd_of(FAR), dd_of(FAR)};
        GWhy y;
        for (uint s = 0; s < 2; s++) y.on[s][0] = y.on[s][1] = ~0UL;
        bool done = false;
        for (uint s = 0; s < 2; s++) {
            dd least = dd_add(s == q.goal - 1 ? cap : dd_neg(cap), dd_of((s == q.goal - 1 ? 0.5f : -1.5f) * th.slack));
            ulong on[2];
            if (!held_to(holds, st, fly, (uint)c.s.n_proj, s == 0 ? x : 1 - x, s, (uint)c.R->hits, least, on)) continue;
            got[s] = least;
            done = true;
            thread const GFighter& f = c.s.f[s == 0 ? 1 - x : x];
            for (uint k = 0; k < 2; k++) y.on[s][k] = seen_from(on[k], f.px, f.py, pic);
        }
        if (done) atomic_fetch_add_explicit(&out.held, 1, memory_order_relaxed);
        if (done && th.holds == 2) {
            st.side = got[0].h < FAR ? 1 : 2;
            st.proof = f2(got[st.side - 1]);
            q.goal = 0;
        } else if (done) {
            y.hi = f2(got[0]);
            y.lo = f2(dd_neg(got[1]));
            why_put(whys, key.a, key.b, y);
            // (`dd_bits` holds no more than 512)
            ulong lo = dd_bits(got[1].h > 500 ? dd_of(-500) : dd_neg(got[1])), hi = dd_bits(got[0].h > 500 ? dd_of(500) : got[0]);
            ulong4 e = bounds[key.a & (ulong)th.bounds_mask];
            if ((e.x ^ e.z) == key.a && (e.y ^ rotl(e.w, 17) ^ e.z) == key.b) {
                if (dd_lt(dd_from(lo), dd_from(e.z))) lo = e.z;
                if (dd_lt(dd_from(e.w), dd_from(hi))) hi = e.w;
            }
            bounds_put(bounds, th.bounds_mask, key.a, key.b, lo, hi);
            if (q.slot != NONE) atomic_store_explicit(&flight[q.slot], 0, memory_order_relaxed);
            return answer(kids, trios, th, chain, dd_neg(got[1]), got[0], kids[q.kid].near, false, uint2(NONE, NONE));
        }
    }
    uint left = atomic_fetch_sub_explicit(&slots.n, 1, memory_order_relaxed);
    if (left == 0 || left > 1u << 30) {
        atomic_fetch_add_explicit(&slots.n, 1, memory_order_relaxed);
        // (no room for one more game: it is asked again)
        atomic_fetch_add_explicit(&out.no_slot, 1, memory_order_relaxed);
        if (q.slot != NONE) atomic_store_explicit(&flight[q.slot], 0, memory_order_relaxed);
        uint b = th.half_w;
        device GAsk& to = asks[b * (th.cap_ask + 65536) + atomic_fetch_add_explicit(&th.n_ask[b], 1, memory_order_relaxed)];
        to.kid = q.kid;
        to.trio = q.trio;
        to.at = q.at;
        to.goal = q.goal;
        to.cap = q.cap;
        atomic_store_explicit(&to.chain, chain, memory_order_relaxed);
        to.slot = NONE;
        return;
    }
    uint n = slots.at[left - 1];
    device GState& to = states[n];
    to.seed = 0;
    to.rng = 0;
    to.tick = c.s.tick;
    to.n_proj = c.s.n_proj;
    to.n_areas = c.s.n_areas;
    to.next_id = c.s.next_id;
    to.zone_radius = c.s.zone_radius;
    to.res_set = 0;
    to.res_winner = 0;
    to.res_reason = 0;
    to.res_final = 0;
    to.pad0 = 0;
    to.f[0] = c.s.f[0];
    to.f[1] = c.s.f[1];
    for (int j = 0; j < c.s.n_proj; j++) {
        GProj s = c.s.p[j];
        to.p[j] = s;
        ways[n * GP + j] = fly[j];
    }
    for (int j = 0; j < c.s.n_areas; j++) to.a[j] = c.s.a[j];
    for (int j = 0; j < NPADS; j++) {
        to.pad_avail[j] = c.s.pad_avail[j];
        to.pad_respawn[j] = c.s.pad_respawn[j];
    }
    device GNode& g = nodes[n];
    g.world_x = world | x << 8 | 1 << 9;
    g.quick = 1;
    device GDuo& o = duos[n];
    o.key[0] = key.a;
    o.key[1] = key.b;
    o.other[0] = other.a;
    o.other[1] = other.b;
    o.goal = q.goal;
    o.cap = q.cap;
    o.pic = th.tiles != 0 ? (uint)pic + 1 + (stands ? 512 : 0) : 0;
    if (stands) ((device GPlace*)(holds + (1u << HOLD_BITS)))[n] = st;
    o.on[0][0] = t.under[0];
    o.on[1][0] = t.under[1];
    atomic_store_explicit(&o.chain, chain, memory_order_relaxed);
    atomic_store_explicit(&o.live, 1, memory_order_relaxed);
    if (q.slot != NONE) atomic_store_explicit(&flight[q.slot], n + 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&out.births, 1, memory_order_relaxed);
    uint missing = 0;
    ulong lk[2];
    for (uint s = 0; s < 2; s++) {
        lk[s] = list_key(c, world, (int)(s == 0 ? x : 1 - x), d);
        uint3 a = uint3(0, 0, 0);
        if (!list_find(lists, th.lists_mask, lk[s], a) || a.y > (uint)DP * PAGE) missing |= 1u << s;
        g.codes[s] = a.x;
        g.n[s] = a.y;
        g.nb[s] = a.z;
    }
    if (missing != 0) {
        device GNeed3& w = wants[atomic_fetch_add_explicit(&th.n_want, 1, memory_order_relaxed)];
        w.node = n;
        w.missing = missing;
        w.key[0] = lk[0];
        w.key[1] = lk[1];
        return;
    }
    begin_duo(n, o, g, codes, next, uint2(head.best[0], head.best[1]));
}
