#ifdef WAVE
kernel void wave_born(WV_WORLD, device WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]],
                      device float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device ulong2* keys [[buffer(9)]],
                      device uint* table [[buffer(10)]], device const WvStrip* strips [[buffer(11)]], device const WvMiss* misses [[buffer(14)]],
                      device const WvCell* cells [[buffer(12)]], device const uint* turns [[buffer(13)]], device float2* ests [[buffer(18)]], device const uint* born [[buffer(15)]], device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    device WvLayer& l = h.l[r];
    if (tid >= wv_n(l.born, h.mmax)) return;
    device const WvMiss& m = misses[born[tid]];
    uint n = m.node;
    const uint from = m.cell & ~BARE;
    const bool bare = (m.cell & BARE) != 0;
    WvStrip of = strips[cells[from].child];
    uint2 two = wv_pair(nodes[of.node], turns, of.turn, cells[from].turn);
    device const WvState& s = states[of.node];
    uint world = s.world, x = s.x;
    WV_CTX(c, W, world)
    int gain;
    wv_tick(c, W, s, two.x, two.y, gain);
    if (bare) c.s.n_proj = 0;
    if (bare && (h.veils & 32) != 0) c.s.n_areas = 0;
    wv_save(c, states[n], world, x);
    states[n].pic = (cells[from].where >> 16) & 7;
    keys[n] = ulong2(m.k[0], m.k[1]);
    float2 v = float2(-1000, 1000);
    WLook k;
    look(c, W, (int)r - 1, k);
    int pic;
    win_key(c, W, x, k, pic);
    if (r > 2) {
        states[n].pic = pic;
        float loss[2], more[2];
        for (int z = 0; z < 2; z++) {
            int hp = c.s.f[z == 0 ? x : 1 - x].hp;
            int most = c.loss[z] + (k.s[0].can_burst || k.s[1].can_burst ? 2 * powered(c, c.R->fighter_collision_damage) : 0);
            loss[z] = most >= hp ? hp + c.R->kill : most;
            more[z] = c.heal[z] * W.w->heal;
        }
        v = float2(-loss[0] - more[1], loss[1] + more[0]);
        nodes[n].made = 0;
        nodes[n].wide = v.y - v.x;
        nodes[n].first = v.x;
        for (int k = 0; k < 2 * WKEPT; k++) nodes[n].odds[k / WKEPT][k % WKEPT] = 0;
        nodes[n].calls = nodes[n].many = 0;
        nodes[n].base = nodes[n].kin = NONE;
        nodes[n].kin_first = nodes[n].kin_next = 0;
        nodes[n].veil = nodes[n].opened = nodes[n].next = 0;
        for (int z = 0; z < 2; z++) fl_first(c, k, fields, h, n, z, z == 0 ? x : 1 - x, (int)r - 1, states[n].pic);
    }
    for (int z = 0; z < 2; z++) fl_side(fields, h, n, z)[FLAGS] = (c.idle >> z & 1) | (c.idle >> (1 + z) & 2);
    bounds[n] = v;
    // (nobody has tried it; as if both had done well so far: what the position before was asked for, less what came of it already)
    ests[n] = float2(-UNTRIED, UNTRIED);
    if (r > 2) asks[n].aim = 0.5f * (nodes[of.node].a + nodes[of.node].b) - (float)gain;
    table[m.slot] = n + 1;
}

// ---- positions that differ by their timers only
//
// Who can do all that he could do there, against one who can do no more than there, holds as much: a floor is one too where our timers are
// no later and theirs no sooner, and a ceiling the other way round. All positions that are the same but for the timers are on one list (by
// their key if everything were ready: all that could matter then is in it), and each asked for takes the best of what is known on it.
kernel void wave_kin(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const WvMiss* misses [[buffer(14)]],
                     device const uint* born [[buffer(15)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].born, h.mmax) || (h.veils & 4) == 0) return;
    const uint n = misses[born[tid]].node;
    device const WvState& s = states[n];
    if (s.n_proj != 0) return;
    WV_CTX(c, W, s.world)
    wv_load(c, s);
    WLook k;
    look(c, W, (int)r - 1, k);
    for (int z = 0; z < 2; z++) {
        const int i = z == 0 ? s.x : 1 - s.x;
        nodes[n].timers[z] = k.s[i].step | k.s[i].dash << 5 | k.s[i].gun << 10 | k.s[i].burst << 15 | k.s[i].frost << 20;
    }
    for (int i = 0; i < 2; i++) {
        thread GFighter& f = c.s.f[i];
        f.state = IDLE;
        f.cd_move = f.cd_dash = 0;
        for (int j = 0; j < NATK; j++) f.cd_attack[j] = 0;
    }
    look(c, W, (int)r - 1, k);
    int pic;
    const Hsh key = win_key(c, W, s.x, k, pic);
    if (c.flags != 0 || c.quiet) return;
    device WvNode& q = nodes[n];
    q.kin_key[0] = (uint)key.a;
    q.kin_key[1] = (uint)(key.a >> 32);
    q.kin_key[2] = (uint)key.b;
    q.kin_key[3] = (uint)(key.b >> 32);
    q.kin_pic = pic;
    q.kin = n;
}
kernel void wave_kin2(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]], device atomic_uint* table [[buffer(10)]],
                      device const WvMiss* misses [[buffer(14)]], device const uint* born [[buffer(15)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].born, h.mmax) || (h.veils & 4) == 0) return;
    const uint n = misses[born[tid]].node;
    device WvNode& q = nodes[n];
    if (q.kin == NONE) return;
    const uint4 key = uint4(q.kin_key[0], q.kin_key[1], q.kin_key[2], q.kin_key[3]);
    for (uint at = wv_slot((ulong)key.y << 32 | key.x);;) {
        device atomic_uint& s = table[at & h.mask];
        uint v = atomic_load_explicit(&s, memory_order_relaxed);
        if (v == 0 && !atomic_compare_exchange_weak_explicit(&s, &v, (n + 1) | KIN, memory_order_relaxed, memory_order_relaxed)) continue;
        uint head = NONE;
        if (v == 0) {
            head = n;
        } else if ((v & KIN) != 0) {
            device const WvNode& o = nodes[(v & ~KIN) - 1];
            if (all(key == uint4(o.kin_key[0], o.kin_key[1], o.kin_key[2], o.kin_key[3]))) head = (v & ~KIN) - 1;
        }
        if (head != NONE) {
            q.kin = head;
            q.kin_next = atomic_exchange_explicit((device atomic_uint*)&nodes[head].kin_first, n + 1, memory_order_relaxed);
            return;
        }
        at++;
    }
}
// (each of 5 numbers no more than the other's)
inline bool sooner(uint a, uint b) {
    const uint top = 0x1084210;
    return (((b | top) - a) & top) == top;
}

// ---- shots laid over
//
// A position with shots in the air is worth what it is worth without them, but for what they can hit: whatever a side holds without the
// other's shots it holds with them too, less their hits, as likely as its plan is on a tile when they come by; and its own can do it no harm.
// So such a position is not worked on as long as that does: the one without shots is, once for all shots there are.
kernel void wave_base(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device const ulong2* keys [[buffer(9)]],
                      device const uint* table [[buffer(10)]], device const WvMiss* misses [[buffer(14)]], device const uint* born [[buffer(15)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].born, h.mmax) || h.veils == 0) return;
    const uint n = misses[born[tid]].node;
    device const WvState& s = states[n];
    if (!wv_air(s.n_proj, s.n_areas, h)) return;
    WV_CTX(c, W, s.world)
    wv_load(c, s);
    WLook k;
    look(c, W, (int)r - 1, k);
    ulong a, b;
    int pic;
    if (!wv_bare(c, W, s.x, (int)r - 1, a, b, pic, h)) return;
    uint base = NONE;
    for (uint at = wv_slot(a);; at++) {
        const uint v = table[at & h.mask];
        if (v == 0) break;
        if ((v & KIN) == 0 && keys[v - 1].x == a && keys[v - 1].y == b) {
            base = v - 1;
            break;
        }
    }
    if (base == n) return;
    const int hit = W.w->gun_at < 0 ? 0 : powered(c, hit_damage(c.R->atk_damage[W.w->gun_at], c.R->armor)), slam = 2 * powered(c, c.R->fighter_collision_damage);
    uint veil = pic | (k.meet ? 32u : 0u);
    for (int z = 0; z < 2; z++) {
        const int i = z == 0 ? s.x : 1 - s.x;
        int many = 0;
        for (int j = 0; j < s.n_proj; j++) many += s.p[j].owner != i;
        int all = many * hit;
        for (int j = 0; j < s.n_areas; j++) all += s.a[j].owner != i ? powered(c, hit_damage(c.R->atk_damage[s.a[j].attack], c.R->armor)) : 0;
        if (c.s.f[i].hp <= all + slam + c.loss[z]) veil |= 8u << z;
    }
    nodes[n].veil = veil;
    nodes[n].base = base;
}
// What is known of its kin, put to use.
inline void kin_lift(thread const Ctx& c, uint id, int d, device const WvState* states, device const WvNode* nodes, device float2* bounds, device float2* ests, device Chance* fields, device const WvHead& h) {
    device const WvNode& q = nodes[id];
    float2 v = bounds[id], is = ests[id];
    const float least = 0.05f * wv_eps(h, d);
    float2 most = float2(-UNTRIED, UNTRIED);
    uint by[2] = {NONE, NONE};
    int seen = 0;
    for (uint p = nodes[q.kin].kin_first; p != 0 && seen < 256; p = nodes[p - 1].kin_next, seen++) {
        if (p - 1 == id) continue;
        device const WvNode& o = nodes[p - 1];
        const float2 b = bounds[p - 1], e = ests[p - 1];
        if (sooner(q.timers[0], o.timers[0]) && sooner(o.timers[1], q.timers[1])) {
            if (b.x > v.x + least) {
                v.x = b.x;
                by[0] = p - 1;
            }
            if (!untried(e.x) && !untried(is.x)) is.x = max(is.x, e.x);
            // (who has nobody tried it for can hope for no more than what was found where it is easier)
            if (!untried(e.y)) most.y = untried(most.y) ? e.y : max(most.y, e.y);
        }
        if (sooner(o.timers[0], q.timers[0]) && sooner(q.timers[1], o.timers[1])) {
            if (b.y < v.y - least) {
                v.y = b.y;
                by[1] = p - 1;
            }
            if (!untried(e.y) && !untried(is.y)) is.y = min(is.y, e.y);
            if (!untried(e.x)) most.x = untried(most.x) ? e.x : min(most.x, e.x);
        }
    }
    if ((h.veils & 16) != 0) {
        if (untried(is.x)) is.x = most.x;
        if (untried(is.y)) is.y = most.y;
    }
    for (int z = 0; z < 2; z++) {
        if (by[z] == NONE) continue;
        // (and the plan, as this one's picture has it)
        device const Chance* from = fl_side(fields, h, by[z], z);
        device Chance* on = fl_side(fields, h, id, z);
        if ((on[FLAGS] & 1) != 0) continue;
        device const WvState& s = states[id];
        const bool more = (from[FLAGS] & 2) != 0 && (on[FLAGS] & 2) == 0 && gets_power(c, s, z == 0 ? 1 - s.x : s.x, d);
        const int mine = states[id].pic, its = states[by[z]].pic, a = q.kin_pic, b = nodes[by[z]].kin_pic;
        for (int k = 0; k < d; k++) {
            for (int t = 0; t < FW * FW; t++) {
                int2 at = turned_back(mine, t % FW - FW / 2, t / FW - FW / 2);
                at = turned(a, at.x, at.y);
                at = turned_back(b, at.x, at.y);
                on[k * FT + t] = with_power(from[k * FT + fl_tile(turned(its, at.x, at.y))], more);
            }
            on[k * FT + FFAR] = from[k * FT + FFAR];
            on[k * FT + FDASH] = from[k * FT + FDASH];
        }
    }
    if (v.x > v.y) v = 0.5f * (v.x + v.y);
    if (!untried(is.x)) is.x = clamp(is.x, v.x, v.y);
    if (!untried(is.y)) is.y = clamp(is.y, v.x, v.y);
    if (!untried(is.x) && !untried(is.y) && is.x > is.y) is = 0.5f * (is.x + is.y);
    bounds[id] = v;
    ests[id] = is;
}

// A tile as one of the two positions that are the same without shots shows it, in the picture of the other's plan (`p`; the one without
// shots, or another that has its own).
inline int veil_tile(int2 v, uint veil, uint p, device const WvState* states, device const WvNode* nodes) {
    v = turned((int)(veil & 7), v.x, v.y);
    if (nodes[p].base != NONE) {
        v = turned_back((int)(nodes[p].veil & 7), v.x, v.y);
        v = turned(states[p].pic, v.x, v.y);
    }
    return fl_tile(v);
}
// What the shots of the other side can take from side `z` at most, if it does what is behind the floor of `plan`, with `d` ticks to go.
inline float veil_cost(thread const Ctx& c, thread const Win& W, device const WvState& s, device const WvNode& q, uint plan, int z, int d, device const WvState* states,
                       device const WvNode* nodes, device Chance* fields, device const WvHead& h, thread float& slowed) {
    const int i = z == 0 ? s.x : 1 - s.x;
    slowed = 0;
    const int2 me = int2(s.f[i].px, s.f[i].py);
    device const Chance* on = fl_side(fields, h, plan, z);
    const bool more = (on[FLAGS] & 2) != 0 && gets_power(c, s, 1 - i, d);
    float is = 0;
    for (int j = 0; j < s.n_proj; j++) {
        device const WvP& p = s.p[j];
        if (p.owner == i) continue;
        Fl f = Fl{p.ox, p.oy, p.dx, p.dy, p.k, p.bounces};
        int hurt = 0;
        for (int k = 1; k <= d && hurt < TWICE; k++) {
            int2 at[7];
            int n = 0;
            const int end = fl_tick(c, W, f, at, n);
            if (end == 2) hurt = TWICE;
            for (int y = 0; y < n; y++) {
                const int2 v = at[y] - me;
                const int t = veil_tile(v, q.veil, plan, states, nodes);
                hurt += t >= 0 ? with_power(on[(k - 1) * FT + t], more) : max(abs(v.x), abs(v.y)) <= on[(k - 1) * FT + FFAR] ? TWICE : 0;
            }
            if (end != 0) break;
        }
        is += min(hurt, TWICE) * (1.0f / ONCE);
    }
    float cost = is == 0 ? 0 : hit_damage(c.R->atk_damage[W.w->gun_at], c.R->armor) * is;
    // Frost: who steps from its tiles before it goes off is slower after, and then the plan may come to nothing; and who is there when it
    // does is hit.
    for (int j = 0; j < s.n_areas && (h.veils & 32) != 0; j++) {
        device const WvA& b = s.a[j];
        if (b.owner == i) continue;
        const int off = b.explodes - s.tick + 1, wide = c.R->atk_radius[b.attack];
        int slow = 0, hurt = 0;
        for (int y = -wide; y <= wide; y++) for (int x = -wide; x <= wide; x++) {
            const int2 v = int2(b.px + x, b.py + y) - me;
            const int t = veil_tile(v, q.veil, plan, states, nodes);
            for (int k = 1; k <= min(off, d); k++) {
                device const Chance* now = on + (k - 1) * FT;
                if (k == off) hurt += t >= 0 ? with_power(now[t], more) : max(abs(v.x), abs(v.y)) <= now[FFAR] ? TWICE : 0;
                // (no other step before the end: it does not matter)
                if (k + c.R->move_cooldown > d) continue;
                int there = k == 1 ? (all(v == 0) ? ONCE : 0) : t >= 0 ? (int)(now - FT)[t] : max(abs(v.x), abs(v.y)) <= (now - FT)[FFAR] ? TWICE : 0;
                if (there == 0) continue;
                // (one that is stopped by the other steps too: only where they cannot meet it is seen by where it is after)
                if ((q.veil & 32) == 0) {
                    int gone = 0;
                    for (int dir = 0; dir < 8; dir++) {
                        const int2 w = v + int2(DXS[dir], DYS[dir]);
                        const int to = veil_tile(w, q.veil, plan, states, nodes);
                        gone += to >= 0 ? (int)now[to] : max(abs(w.x), abs(w.y)) <= now[FFAR] ? TWICE : 0;
                    }
                    there = min(there, gone);
                }
                slow += there;
            }
        }
        // (it can have dashed there in the tick before, where no tile says so. Then it is next to it when it has stepped away, if it has
        // not been pushed on or stopped)
        const int2 mid = int2(b.px, b.py) - me;
        for (int k = 2; k <= min(off, d) && k + c.R->move_cooldown <= d; k++) {
            device const Chance* now = on + (k - 1) * FT;
            int there = (now - FT)[FDASH];
            if (there == 0 || max(abs(mid.x), abs(mid.y)) - wide > (int)(now - FT)[FFAR]) continue;
            if ((q.veil & 32) == 0) {
                int gone = 0;
                for (int y = -wide - 1; y <= wide + 1; y++) for (int x = -wide - 1; x <= wide + 1; x++) {
                    const int2 w = mid + int2(x, y);
                    const int to = veil_tile(w, q.veil, plan, states, nodes);
                    gone += to >= 0 ? (int)now[to] : max(abs(w.x), abs(w.y)) <= now[FFAR] ? TWICE : 0;
                }
                there = min(there, gone);
            }
            slow += there;
        }
        const float by = min(hurt, TWICE) * (1.0f / ONCE), late = min(slow * (1.0f / ONCE), 1.0f);
        is += by;
        slowed += late;
        cost += hit_damage(c.R->atk_damage[b.attack], c.R->armor) * by + q.wide * late;
    }
    if (cost == 0) return 0;
    return cost + ((q.veil >> (3 + z)) & 1 ? c.R->kill * min(is, 1.0f) : 0.0f) + 1e-4f;
}
// What is known without the shots, put to use with them.
inline void veil_lift(thread const Ctx& c, thread const Win& W, uint id, int d, device const WvState* states, device const WvNode* nodes, device float2* bounds, device float2* ests,
                      device Chance* fields, device const WvHead& h) {
    device const WvNode& q = nodes[id];
    device const WvState& s = states[id];
    const float2 b = bounds[q.base], e = ests[q.base];
    float2 v = bounds[id], is = ests[id];
    for (int z = 0; z < 2; z++) {
        float slowed;
        const float cost = veil_cost(c, W, s, q, q.base, z, d, states, nodes, fields, h, slowed);
        const float had = z == 0 ? v.x : -v.y;
        float to = (z == 0 ? b.x : -b.y) - cost;
        uint plan = q.base;
        // Or by the plan of another that has a shot in the air: against it that plan has been made. (Not if its side's own shots
        // are part of it.)
        uint p = (h.veils & 2) != 0 ? nodes[q.base].next : 0;
        const uint loose = (fl_side(fields, h, q.base, 0)[FLAGS] & 1) | (fl_side(fields, h, q.base, 1)[FLAGS] & 1) << 1;
        for (int tried = 0; p != 0 && tried < 24; p = nodes[p - 1].next) {
            const float is = z == 0 ? bounds[p - 1].x : -bounds[p - 1].y;
            if (p - 1 == id || is <= max(to, had) + 0.05f * wv_eps(h, d)) continue;
            device const WvState& o = states[p - 1];
            bool own = false;
            const int me = z == 0 ? o.x : 1 - o.x;
            // (but if this one has them too it is as good. Only where both are seen from the same side)
            const bool alike = o.x == s.x && o.f[me].px == s.f[me].px && o.f[me].py == s.f[me].py && o.f[1 - me].px == s.f[1 - me].px && o.f[1 - me].py == s.f[1 - me].py;
            // (the key of the one without shots may say nothing of a side: then here it can do what it could not there)
            for (int y = 0; y < 2 && !own; y++) {
                if ((loose >> y & 1) == 0) continue;
                device const WvF& m = s.f[y == 0 ? s.x : 1 - s.x];
                device const WvF& t = o.f[y == 0 ? o.x : 1 - o.x];
                const int push = max(W.w->burst_at, 0);
                own = !(o.x == s.x && m.px == t.px && m.py == t.py && m.step == t.step && m.dash == t.dash && m.state == t.state && m.state_end == t.state_end && m.cd[push] == t.cd[push]);
            }
            for (int j = 0; j < o.n_proj && !own; j++) {
                device const WvP& a = o.p[j];
                if (a.owner != me) continue;
                own = true;
                for (int k = 0; k < s.n_proj && alike; k++) {
                    device const WvP& b = s.p[k];
                    if (b.owner == me && a.attack == b.attack && a.dx == b.dx && a.dy == b.dy && a.ox == b.ox && a.oy == b.oy && a.k == b.k && a.bounces == b.bounces) own = false;
                }
            }
            for (int j = 0; j < o.n_areas && !own; j++) {
                device const WvA& a = o.a[j];
                if (a.owner != me) continue;
                own = true;
                for (int k = 0; k < s.n_areas && alike; k++) {
                    device const WvA& b = s.a[k];
                    if (b.owner == me && a.attack == b.attack && a.explodes == b.explodes && a.px == b.px && a.py == b.py) own = false;
                }
            }
            if (own) continue;
            tried++;
            float late;
            const float by = is - veil_cost(c, W, s, q, p - 1, z, d, states, nodes, fields, h, late);
            if (by > to) {
                to = by;
                slowed = late;
                plan = p - 1;
            }
        }
        if (to > had + 0.05f * wv_eps(h, d)) {
            if (z == 0) v.x = to; else v.y = -to;
            // (and the plan, as this one's picture has it)
            device const Chance* from = fl_side(fields, h, plan, z);
            device Chance* on = fl_side(fields, h, id, z);
            const bool stronger = (from[FLAGS] & 2) != 0 && (on[FLAGS] & 2) == 0 && gets_power(c, s, z == 0 ? 1 - s.x : s.x, d);
            // (made slower it can be anywhere that it could have got to, or where it is pushed from there)
            const int late = (int)ceil(min(slowed, 1.0f) * TWICE), push = (q.veil & 32) != 0 && W.w->burst_at >= 0 ? c.R->atk_push[W.w->burst_at] : 0;
            int far = 0;
            for (int k = 0; k < ((on[FLAGS] & 1) != 0 ? 0 : d); k++) {
                far = max(far, (int)from[k * FT + FFAR]);
                const bool more = late > 0 && k > 0;
                const int reach = more ? far + push : (int)from[k * FT + FFAR];
                for (int t = 0; t < FW * FW; t++) {
                    const int2 at = turned_back(s.pic, t % FW - FW / 2, t / FW - FW / 2);
                    const int is = with_power(from[k * FT + veil_tile(at, q.veil, plan, states, nodes)], stronger);
                    on[k * FT + t] = more && max(abs(at.x), abs(at.y)) <= reach ? min(is + late, TWICE) : is;
                }
                on[k * FT + FFAR] = reach;
                on[k * FT + FDASH] = more ? min((int)from[k * FT + FDASH] + late, ONCE) : (int)from[k * FT + FDASH];
            }
        }
        // (nobody has tried it: with the shots a side can hope for what it has without them)
        if (z == 0 && !untried(e.x)) is.x = untried(is.x) ? e.x : max(is.x, e.x - cost);
        if (z == 1 && !untried(e.y)) is.y = untried(is.y) ? e.y : min(is.y, e.y + cost);
    }
    if (v.x > v.y) v = 0.5f * (v.x + v.y);
    if (!untried(is.x)) is.x = clamp(is.x, v.x, v.y);
    if (!untried(is.y)) is.y = clamp(is.y, v.x, v.y);
    if (!untried(is.x) && !untried(is.y) && is.x > is.y) is = 0.5f * (is.x + is.y);
    bounds[id] = v;
    ests[id] = is;
}
// Of those asked for: what is known without the shots; if that does not do yet it is asked for, and if it can not this one is worked on itself.
kernel void wave_veil(WV_WORLD, device const WvState* states [[buffer(4)]], device WvNode* nodes [[buffer(6)]], device float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]],
                      device uint* asked [[buffer(16)]], device float2* ests [[buffer(18)]], device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].asked, h.lmax)) return;
    const uint id = asked[r * h.lmax + tid];
    device WvNode& q = nodes[id];
    if (q.kin == NONE && q.base == NONE) return;
    WV_CTX(c, W, states[id].world)
    if (q.kin != NONE) kin_lift(c, id, (int)r, states, nodes, bounds, ests, fields, h);
    if (q.base == NONE) return;
    const float2 had = bounds[id], hoped = ests[id];
    veil_lift(c, W, id, (int)r, states, nodes, bounds, ests, fields, h);
    if (q.opened != 0) return;
    // (something new is known of it: who asked for it is to see that first)
    if ((h.veils & 128) != 0 && (any(abs(bounds[id] - had) > 0.1f * wv_eps(h, r)) || untried(hoped.x) != untried(ests[id].x) || untried(hoped.y) != untried(ests[id].y))) return;
    const int ia = atomic_load_explicit(&asks[id].a, memory_order_relaxed), ib = atomic_load_explicit(&asks[id].b, memory_order_relaxed);
    const float a = ia == INT_MAX ? q.a : ia / 65536.0f, b = ia == INT_MAX ? q.b : ib / 65536.0f, eps = wv_eps(h, r);
    const float2 v = bounds[id], o = bounds[q.base];
    if (v.y - v.x <= eps || v.x >= b - eps || v.y <= a + eps) return;
    if (o.y - o.x <= eps || o.x >= b - eps || o.y <= a + eps) {
        // (one at a time: its plan may do for the others)
        if ((h.veils & 8) != 0) {
            device WvNode& o = nodes[q.base];
            // (twice as many each time)
            if (atomic_exchange_explicit((device atomic_uint*)&o.opened, h.turn, memory_order_relaxed) != h.turn) atomic_fetch_add_explicit((device atomic_uint*)&o.calls, 1, memory_order_relaxed);
            const uint calls = atomic_load_explicit((device atomic_uint*)&o.calls, memory_order_relaxed);
            if (atomic_fetch_add_explicit((device atomic_uint*)&o.many, 1, memory_order_relaxed) >= (1u << min(calls, 20u))) {
                atomic_fetch_sub_explicit((device atomic_uint*)&o.many, 1, memory_order_relaxed);
                return;
            }
        }
        q.opened = 1;
        q.next = atomic_exchange_explicit((device atomic_uint*)&nodes[q.base].next, id + 1, memory_order_relaxed);
        return;
    }
    device WvAsk& to = asks[q.base];
    atomic_fetch_min_explicit(&to.a, (int)floor(a * 65536), memory_order_relaxed);
    atomic_fetch_max_explicit(&to.b, (int)ceil(b * 65536), memory_order_relaxed);
    if (atomic_exchange_explicit(&to.wave, h.stamp[r], memory_order_relaxed) == h.stamp[r]) return;
    const uint i = wv_add(h.l[r].asked, 1);
    if (i < h.lmax) {
        asked[r * h.lmax + i] = q.base;
    } else {
        atomic_fetch_or_explicit(&h.full, 16, memory_order_relaxed);
    }
}
kernel void wave_lift(WV_WORLD, device const WvState* states [[buffer(4)]], device const WvNode* nodes [[buffer(6)]], device float2* bounds [[buffer(7)]],
                      device const uint* asked [[buffer(16)]], device float2* ests [[buffer(18)]], device Chance* fields [[buffer(28)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].asked, h.lmax)) return;
    const uint id = asked[r * h.lmax + tid];
    if (nodes[id].kin == NONE && nodes[id].base == NONE) return;
    WV_CTX(c, W, states[id].world)
    if (nodes[id].kin != NONE) kin_lift(c, id, (int)r, states, nodes, bounds, ests, fields, h);
    if (nodes[id].base == NONE) return;
    veil_lift(c, W, id, (int)r, states, nodes, bounds, ests, fields, h);
}

kernel void wave_link(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvCell* cells [[buffer(12)]],
                      device const WvMiss* misses [[buffer(14)]], uint tid [[thread_position_in_grid]]) {
    if (tid >= wv_n(h.l[r].miss, h.mmax)) return;
    if (misses[tid].cell & BARE) return;
    cells[misses[tid].cell].child = misses[misses[tid].rep].node;
}

inline float2 wv_cell(device const WvCell* cells, device const float2* bounds, uint strip, uint t) {
    WvCell o = cells[strip + t];
    float g = o.gain;
    if (o.child == NONE) return float2(g, g);
    if (o.child >= LATER) return float2(-1000, 1000);
    return bounds[o.child] + g;
}
// (and what it is likely to be: `ests`, what our guess there comes to as far as is known, and theirs. Ours can hope for as much as
// theirs lets it have, and theirs for as little as ours has. Where nobody has tried yet a side hopes for as much as it needs, `goal`
// (theirs, ours), and no more: so no turn is given up that nobody has tried, and none is taken for what is not known of it.)
inline float2 wv_likely(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at) {
    WvCell o = cells[at];
    if (o.child == LATER) o = cells[at - o.where];
    float g = o.gain;
    if (o.child == NONE) return g;
    if (o.child >= LATER) return g;
    float2 e = ests[o.child];
    if (untried(e.x)) e.x = goal.x - g;
    if (untried(e.y)) e.y = goal.y - g;
    return clamp(e, bounds[o.child].x, bounds[o.child].y) + g;
}
inline void wv_ask(device WvAsk* asks, device WvHead& h, device uint* asked, device const WvCell* cells, uint r, uint strip, uint t, float a, float b) {
    WvCell o = cells[strip + t];
    if (o.child >= LATER) return;
    a = clamp(a - o.gain, -FULL, FULL);
    b = clamp(b - o.gain, -FULL, FULL);
    device WvAsk& q = asks[o.child];
    atomic_fetch_min_explicit(&q.a, (int)floor(a * 65536), memory_order_relaxed);
    atomic_fetch_max_explicit(&q.b, (int)ceil(b * 65536), memory_order_relaxed);
    if (atomic_exchange_explicit(&q.wave, h.turn, memory_order_relaxed) == h.turn) return;
    uint i = wv_add(h.l[r - 1].asked, 1);
    if (i < h.lmax) {
        asked[(r - 1) * h.lmax + i] = o.child;
    } else {
        atomic_fetch_or_explicit(&h.full, 16, memory_order_relaxed);
    }
}

// ---- a side's best mix of its guess against every turn of the other
//
// A group for a position. All cells there are of the guess are used: the linear program has a row for each guessed turn and
// a column for each turn of the other side, but only those columns that a mix fails against are put in, a lane each (the
// simplex, column by column; a column comes in with the solution so far). What a mix holds is then taken over all turns.
#define WCOLS 30
struct WvMix {
    float p[WG];        // the mix, all of it 1
    float holds;        // the least it gets
    uint reply[WG];     // the turns of the other side it is held down by, and more that hold it down as much
    float weight[WG];   // and how much of each of the first `duals` the other side needs to hold it there
    int replies, duals;
};
inline float wv_est(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at, int z) {
    const float2 v = wv_likely(cells, bounds, ests, goal, at);
    return z == 0 ? v.y : v.x;
}
inline float wv_side(device const WvCell* cells, device const float2* bounds, device const float2* ests, float2 goal, uint at, float sign) {
    const float2 v = wv_likely(cells, bounds, ests, goal, at);
    return sign > 0 ? v.y : -v.x;
}
inline void wv_best(thread WvMix& out, thread const uint* strip, int n, uint many, float sign, float tol, float enough, device const WvCell* cells, device const float2* bounds,
                    device const float2* ests, float2 goal, threadgroup float* shared, uint lane, thread int& steps) {
    // the least of every row alone, and where it is
    float least[WG], low = INFINITY, top = -INFINITY;
    uint where[WG];
    for (int i = 0; i < n; i++) {
        float v = INFINITY, w = -INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float e = wv_side(cells, bounds, ests, goal, strip[i] + k, sign);
            if (e < v) {
                v = e;
                at = k;
            }
            w = max(w, e);
        }
        least[i] = simd_min(v);
        where[i] = simd_min(v == least[i] ? at : 0xFFFFFFFFu);
        low = min(low, least[i]);
        top = max(top, simd_max(w));
    }
    int best = 0;
    for (int i = 1; i < n; i++) best = least[i] > least[best] ? i : best;
    for (int i = 0; i < WG; i++) out.p[i] = 0;
    out.p[best] = 1;
    out.holds = least[best];
    out.reply[0] = where[best];
    out.replies = out.duals = 1;
    out.weight[0] = 1;
    steps = 0;
    if (n == 1 || top - low < 1e-6f) return;
    // One turn alone is better than any mix, if it does for what is asked: where it leads less has to be known, and the plan made
    // of it is in one place at a time, so that it does against more shots.
    if (out.holds >= enough) return;
    // (every number of the table 1 to 2)
    const float scale = 1.0f / (top - low);
    // each lane a column: whose (below SLACK a turn of the other side, else a row's own), and its numbers, the goal's last
    constexpr uint SLACK = 0x10000, FREE = 0xFFFFFFFF;
    float c[WG + 1];
    uint who = FREE, row[WG];
    int cols = 0;
    for (int i = 0; i < n; i++) {
        row[i] = SLACK + i;
        bool had = false;
        for (int j = 0; j < i; j++) had = had || where[j] == where[i];
        if (had) continue;
        if ((int)lane == cols) who = where[i];
        cols++;
    }
    if (who != FREE) {
        for (int i = 0; i < n; i++) c[i] = (wv_side(cells, bounds, ests, goal, strip[i] + who, sign) - low) * scale + 1.0f;
        c[n] = -1.0f;
    } else {
        for (int i = 0; i <= n; i++) c[i] = 0;
    }
    // (two for the right side: one nudged so that no two rows give way at once, and the true one)
    if (lane == 30) for (int i = 0; i < n; i++) c[i] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
    if (lane == 31) for (int i = 0; i < n; i++) c[i] = 1.0f;
    for (int round = 0; round < 24; round++) {
        for (int go = 0; go < 48; go++) {
            float mine = who != FREE && lane < 30 ? c[n] : 0.0f, m = simd_min(mine);
            if (m >= -1e-6f) break;
            uint b = simd_min(mine == m ? lane : 99u);
            if (lane == b) for (int i = 0; i <= n; i++) shared[i] = c[i];
            simdgroup_barrier(mem_flags::mem_threadgroup);
            int a = -1;
            if (lane == 30) {
                float ratio = INFINITY;
                for (int i = 0; i < n; i++) {
                    if (shared[i] <= 1e-5f) continue;
                    float k = max(c[i], 0.0f) / shared[i];
                    if (k < ratio) {
                        ratio = k;
                        a = i;
                    }
                }
            }
            a = simd_broadcast(a, 30);
            if (a < 0) break;
            steps++;
            const float inv = 1.0f / shared[a];
            uint left = row[a];
            row[a] = simd_broadcast_first(simd_max(lane == b ? who : 0u));
            if (lane == b) {
                who = left;
                for (int i = 0; i <= n; i++) c[i] = -shared[i] * inv;
                c[a] = inv;
            } else {
                const float x = c[a] * inv;
                for (int i = 0; i <= n; i++) c[i] = fma(-shared[i], x, c[i]);
                c[a] = x;
            }
            simdgroup_barrier(mem_flags::mem_threadgroup);
        }
        // the mix: what the goal's row has under the rows' own
        float p[WG], sum = 0;
        for (int i = 0; i < n; i++) {
            float v = simd_max(who == SLACK + (uint)i && lane < 30 ? c[n] : 0.0f);
            p[i] = v > 1e-6f ? v : 0.0f;
            sum += p[i];
        }
        if (!(sum > 0)) return;
        for (int i = 0; i < n; i++) p[i] /= sum;
        float worst = INFINITY;
        uint at = 0;
        for (uint k = lane; k < many; k += 32) {
            float v = 0;
            for (int i = 0; i < n; i++) {
                if (p[i] != 0) v += p[i] * wv_side(cells, bounds, ests, goal, strip[i] + k, sign);
            }
            if (v < worst) {
                worst = v;
                at = k;
            }
        }
        const float w = simd_min(worst);
        const uint add = simd_min(worst == w ? at : 0xFFFFFFFFu);
        if (w >= out.holds) {
            for (int i = 0; i < n; i++) out.p[i] = p[i];
            out.holds = w;
        }
        // (and who holds it down: of the last round, whatever the mix is taken from; with these the other side can hold as much)
        int l = 0;
        for (int i = 0; i < n; i++) {
            float q = simd_broadcast(c[i], 31);
            if (row[i] >= SLACK || q <= 1e-5f) continue;
            out.weight[l] = q;
            out.reply[l++] = row[i];
        }
        out.replies = out.duals = l;
        const float value = low + (1.0f / sum - 1.0f) / scale;
        if (w >= value - tol) return;
        // one more column
        float x[WG];
        for (int i = 0; i < n; i++) x[i] = (wv_side(cells, bounds, ests, goal, strip[i] + add, sign) - low) * scale + 1.0f;
        uint to = cols;
        if (cols < WCOLS) {
            cols++;
        } else {
            // (in place of the one that is farthest from any use)
            float use = who < SLACK && lane < 30 ? c[n] : -1.0f, most = simd_max(use);
            if (most < 0) return;
            to = simd_min(use == most ? lane : 99u);
        }
        float fresh[WG + 1];
        const bool own = who != FREE && who >= SLACK && lane < 30;
        const float f = own ? x[who - SLACK] : 0.0f;
        for (int i = 0; i <= n; i++) {
            fresh[i] = simd_sum(f * c[i]);
            if (i < n && row[i] >= SLACK) fresh[i] += x[row[i] - SLACK];
        }
        fresh[n] -= 1.0f;
        if (lane == to) {
            who = add;
            for (int i = 0; i <= n; i++) c[i] = fresh[i];
        }
    }
}

// ---- what a game asks of those after it, and the turns that hold each side's guess down
kernel void wave_ask(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                     device const float2* bounds [[buffer(7)]], device WvAsk* asks [[buffer(8)]], device WvCell* cells [[buffer(12)]],
                     device uint* asked [[buffer(16)]], device const uint* act [[buffer(17)]], device float2* ests [[buffer(18)]],
                     device float* mixes [[buffer(19)]], device const uint* turns [[buffer(13)]], device const WvStrip* strips [[buffer(11)]], device WvAims* aims [[buffer(27)]], device uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    threadgroup float shared[WG + 1];
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    const float eps = wv_eps(h, r), less = wv_eps(h, r - 1);
    const uint work = q.made;
    const float2 aims2 = float2(q.a, q.b);
    uint firm[2] = {q.firm[0], q.firm[1]};
    // Where both sides' guesses have the same pair of turns, what one has played the other knows.
    for (int z = 0; z < 2; z++) {
        const int y = 1 - z;
        const uint few = q.few[y];
        uint col[WG];          // (where our guessed turns are in their strips)
        for (int i = 0; i < q.n[z]; i++) {
            const uint t = q.on[z][i];
            uint at = t < q.few[z] ? t : 0xFFFFFFFF;
            for (uint k = lane; k < q.xdone[z] && t >= q.few[z] && at == 0xFFFFFFFF; k += 32) at = (extras[q.xat[z] + k] & XSHOT) == t ? q.few[z] + k : at;
            col[i] = (q.fresh[z] >> i) & 1 ? 0xFFFFFFFF : simd_min(at);
        }
        for (uint k = few + lane; k < few + q.xdone[y]; k += 32) {
            const uint t = extras[q.xat[y] + k - few] & XSHOT;
            int j = q.n[y] - 1;
            while (j >= 0 && (q.on[y][j] != t || ((q.fresh[y] >> j) & 1) != 0)) j--;
            for (int i = 0; i < q.n[z] && j >= 0; i++) {
                if (col[i] == 0xFFFFFFFF) continue;
                device WvCell& to = cells[strips[q.strip[z][i]].at + k];
                if (to.child != LATER) continue;
                WvCell o = cells[strips[q.strip[y][j]].at + col[i]];
                if (o.child != NONE && o.child >= LATER) continue;
                o.turn = t;
                to = o;
            }
        }
        simdgroup_barrier(mem_flags::mem_device);
    }
    // A shot in the air does its side no harm: so where the gun was used without one it is worth no more to that side than after any
    // of its shots that is known, whatever was guessed when it was met.
    for (int z = 0; z < 2; z++) {
        const uint few = q.few[1 - z];
        device const uint* list = turns + q.list[1 - z];
        for (uint k = few + lane; k < few + q.xdone[1 - z]; k += 32) {
            const uint body = list[extras[q.xat[1 - z] + k - few] & XSHOT] & 31;
            uint col = few;
            while (col > 0 && list[col - 1] != (body | 4 << 5)) col--;
            for (int i = 0; i < q.n[z] && col > 0; i++) {
                if ((q.fresh[z] >> i) & 1) continue;
                const uint at = strips[q.strip[z][i]].at;
                const WvCell g = cells[at + col - 1], o = cells[at + k];
                if (g.child >= LATER || (o.child != NONE && o.child >= LATER)) continue;     // (NONE: exactly its gain)
                const float2 v = bounds[g.child], e = ests[g.child];
                const float2 raw = o.child == NONE ? float2(0) : ests[o.child], is = wv_likely(cells, bounds, ests, aims2, at + k) - g.gain;
                float2 to = e;
                if (!untried(raw.x)) to.x = z == 0 ? max(e.x, is.x) : min(e.x, is.x);
                if (!untried(raw.y)) to.y = z == 0 ? max(e.y, is.y) : min(e.y, is.y);
                if (z == 1 && untried(e.x)) to.x = e.x;
                if (z == 0 && untried(e.y)) to.y = e.y;
                // (ours has no more than theirs lets it have)
                if (!untried(to.x) && !untried(to.y) && to.x > to.y) to = z == 0 ? to.x : to.y;
                if (!untried(to.x)) to.x = clamp(to.x, v.x, v.y);
                if (!untried(to.y)) to.y = clamp(to.y, v.x, v.y);
                if (any(to != e)) ests[g.child] = to;
            }
        }
    }
    simdgroup_barrier(mem_flags::mem_device);
    WvMix mix[2];
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < WG; i++) mix[z].p[i] = 0;
        mix[z].replies = 0;
        if (!((work >> (1 + z)) & 1)) continue;
        const float sign = z == 0 ? 1.0f : -1.0f;
        const int n = q.n[z];
        const uint few = q.few[1 - z], many = few + q.nx[1 - z];
        device uint* ex = extras + q.xat[1 - z];
        uint strip[WG];
        for (int i = 0; i < n; i++) strip[i] = strips[q.strip[z][i]].at;
        int steps = 0;
        // The mix there was stays as long as it does for what is asked, or this one does not seem better: what was proven for it is
        // not lost.
        const float cap = z == 0 ? q.b : -q.a;
        float was = INFINITY, sum = 0;
        for (int i = 0; i < n; i++) sum += q.mix[z][i];
        if (sum > 0) {
            for (uint k = lane; k < many; k += 32) {
                float v = 0;
                for (int i = 0; i < n; i++) {
                    if (q.mix[z][i] != 0) v += q.mix[z][i] * wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
                }
                was = min(was, v / sum);
            }
            was = simd_min(was);
        }
        mix[z].duals = 0;
        if (sum == 0 || was < cap - 0.125f * eps) wv_best(mix[z], strip, n, many, sign, 0.1f * h.eps, cap - 0.125f * eps, cells, bounds, ests, aims2, shared, lane, steps);
        // (turns that are hardly in it cost as much as the others: without them, if that does as well)
        float left = 0;
        for (int i = 0; i < n; i++) left += mix[z].p[i] >= 0.01f ? mix[z].p[i] : 0.0f;
        if (mix[z].duals > 0 && left < 1.0f && left > 0.5f) {
            float least = INFINITY;
            for (uint k = lane; k < many; k += 32) {
                float v = 0;
                for (int i = 0; i < n; i++) {
                    if (mix[z].p[i] >= 0.01f) v += mix[z].p[i] * wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
                }
                least = min(least, v / left);
            }
            least = simd_min(least);
            if (least >= min(mix[z].holds, cap) - 0.4f * h.eps) {
                for (int i = 0; i < n; i++) mix[z].p[i] = mix[z].p[i] >= 0.01f ? mix[z].p[i] / left : 0.0f;
                mix[z].holds = least;
            }
        }
        if (sum > 0 && (was >= cap - 0.125f * eps || was >= mix[z].holds - 0.25f * eps)) {
            for (int i = 0; i < WG; i++) mix[z].p[i] = q.mix[z][i];
            mix[z].holds = was;
            firm[z] = min(firm[z] + 1, 12u);
        } else {
            firm[z] = 0;
        }
        if (lane == 0) {
            atomic_fetch_add_explicit(&h.games, 1, memory_order_relaxed);
            atomic_fetch_add_explicit(&h.steps, steps, memory_order_relaxed);
        }
        // Of the other side's turns many can be as good as each other against the mix; which is good against all else only shows
        // when it is tried. So more than one is, those first that are good against the other guessed turns too.
        if (h.tries > 0 && mix[z].holds < (z == 0 ? q.b : -q.a) - eps) {
            float score = INFINITY;
            uint at = 0;
            for (uint k = lane; k < many; k += 32) {
                float is = 0, sum = 0;
                for (int i = 0; i < n; i++) {
                    float e = wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
                    is += mix[z].p[i] * e;
                    sum += e;
                }
                if (is > mix[z].holds + eps) continue;
                float mine = sum / n + 1e-3f * fract((k + 1) * 0.6180340f + q.now * 0.7548777f);
                if (mine < score) {
                    score = mine;
                    at = k;
                }
            }
            for (uint t = 0; t < h.tries && mix[z].replies < WG; t++) {
                float m = simd_min(score);
                if (m == INFINITY) break;
                uint l = simd_min(score == m ? lane : 99u);
                mix[z].reply[mix[z].replies++] = simd_broadcast_first(simd_max(lane == l ? at : 0u));
                if (lane == l) score = INFINITY;
            }
        }
        uint dual[WG];
        for (int i = 0; i < mix[z].duals; i++) dual[i] = mix[z].reply[i];
        // (from here on places in the list)
        for (int i = 0; i < mix[z].replies; i++) {
            uint k = mix[z].reply[i];
            if (k >= few) {
                mix[z].reply[i] = ex[k - few] & XSHOT;
            }
        }
        const float goal = min(mix[z].holds, z == 0 ? q.b : -q.a);
        // (a mix that is new and does not do for what is asked: there are better turns to come, nothing is done for this one)
        // (the least that is of use: only worths between the two matter)
        const float use = h.lazy == 2 ? min(cap, z == 0 ? q.a + 2 * eps : 2 * eps - q.b) : cap;
        const bool idle = (firm[z] == 0 || h.lazy == 2) && mix[z].holds < use - eps && h.lazy != 0;
        if (idle && h.lazy == 2 && r > 2) {
            // It does not do, as far as can be told. How far it falls short is of no use, only that it does: that no mix of these turns can
            // do against those of the other side that hold this one down, each of them to be as much better for that as all would have to be.
            const float off = sign * (use - mix[z].holds);
            for (int j = lane; j < mix[z].duals * n; j += 32) {
                const uint k = dual[j / n], at = strip[j % n];
                const float2 v = wv_cell(cells, bounds, at, k);
                if (v.y - v.x <= less) continue;
                const float need = wv_est(cells, bounds, ests, aims2, at + k, z) + off;
                if (z == 0 && v.x < need - less && v.y > need - less) wv_ask(asks, h, asked, cells, r, at, k, need - 2 * less, need);
                if (z == 1 && v.y > need + less && v.x < need + less) wv_ask(asks, h, asked, cells, r, at, k, need, need + 2 * less);
            }
        }
        if (lane == 0) aims[place * 2 + z].least = idle ? -INFINITY : goal - 0.7f * h.eps;
        if (r <= 2 || idle) continue;
        // what it seems to hold is to be proven, as far as it matters: each to be worth what it is likely to be,
        // less what there is to spare
        // The turns it has least to spare against come first, of those the ones the other side thinks of, and only a few at once: a
        // mix that fails does so against one of those, and what the others lead to need not be known then. Twice as many each time
        // it still stands.
        device const uint* list = turns + q.list[1 - z];
        float slack[(WX + 64) / 32 + 1], after[(WX + 64) / 32 + 1];
        for (uint k = lane; k < many; k += 32) {
            after[k / 32] = INFINITY;
            float lo = 0, is = 0;
            // (what is said about other shots takes more: `wave_aims`; and of the shots only those there is a use for)
            const bool full = k >= few ? (ex[k - few] & XFULL) != 0 : ((list[k] >> 5) & 7) == 4 && ((q.full[1 - z] >> (list[k] & 31)) & 1) != 0;
            if (k >= few && !full && ((q.now - (ex[k - few] >> XWAVE)) & 255) > 1) continue;
            bool there = true;
            for (int i = 0; i < n; i++) there = there && (mix[z].p[i] == 0 || cells[strip[i] + k].child != LATER);
            if (!there && !full) continue;
            for (int i = 0; i < n; i++) {
                float p = mix[z].p[i];
                if (p == 0 || cells[strip[i] + k].child == LATER) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                lo += p * (z == 0 ? v.x : -v.y);
                is += p * wv_side(cells, bounds, ests, aims2, strip[i] + k, sign);
            }
            if (lo >= (full ? is : goal) - eps) continue;
            slack[k / 32] = max(is - goal, 0.0f);
            const uint t = k < few ? k : ex[k - few] & XSHOT;
            const bool gun = k < few && ((list[k] >> 5) & 7) == 4;
            float off = 2;
            for (int j = 0; j < q.n[1 - z]; j++) {
                const uint o = q.on[1 - z][j];
                if (o == t || (gun && (list[o] & 255) == ((list[t] & 31) | 1 << 5))) off = min(off, q.mix[1 - z][j] > 0 ? 0.0f : 1.0f);
            }
            after[k / 32] = slack[k / 32] + off * eps;
        }
        const uint most = min(h.cols << firm[z], many);
        for (uint c = 0; c < most; c++) {
            float low = INFINITY;
            uint k = 0;
            for (uint j = lane; j < many; j += 32) {
                if (after[j / 32] >= low) continue;
                low = after[j / 32];
                k = j;
            }
            const float m = simd_min(low);
            if (m == INFINITY) break;
            if (lane != simd_min(low == m ? lane : 99u)) continue;
            after[k / 32] = INFINITY;
            const bool full = k >= few ? (ex[k - few] & XFULL) != 0 : ((list[k] >> 5) & 7) == 4 && ((q.full[1 - z] >> (list[k] & 31)) & 1) != 0;
            const float spare = full ? 0.0f : slack[k / 32];
            for (int i = 0; i < n; i++) {
                if (mix[z].p[i] == 0 || cells[strip[i] + k].child == LATER) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                if (v.y - v.x <= less) continue;
                float e = wv_est(cells, bounds, ests, aims2, strip[i] + k, z);
                if (z == 0) {
                    float need = max(e - spare, v.x);
                    if (v.x < need - less) wv_ask(asks, h, asked, cells, r, strip[i], k, need - 2 * less, need);
                } else {
                    float need = min(e + spare, v.y);
                    if (v.y > need + less) wv_ask(asks, h, asked, cells, r, strip[i], k, need, need + 2 * less);
                }
            }
        }
    }
    // What answers those that hold a side down: of its own turns the best against that mix of the other side's (whose own guess may
    // be content with less). All of them have to be guessed turns of the other side with their cells there.
    int answers[2] = {0, 0};
    bool rated[2] = {false, false};
    uint answer[2][3];
    for (int z = 0; z < 2; z++) {
        const int y = 1 - z;
        if (!((work >> (1 + z)) & 1) || mix[z].duals == 0 || mix[z].holds >= (z == 0 ? q.b : -q.a) - eps) continue;
        uint at[WG];
        float held[WG];       // (how much of each of the other's guessed turns holds it down)
        for (int i = 0; i < WG; i++) held[i] = 0;
        bool all_there = true;
        for (int i = 0; i < mix[z].duals && all_there; i++) {
            device const uint* list = turns + q.list[y];
            const uint t = mix[z].reply[i];
            const bool any = ((list[t] >> 5) & 7) == 4;
            int k = q.n[y] - 1;
            while (k >= 0 && (((q.fresh[y] >> k) & 1) != 0 || !(any ? (list[q.on[y][k]] & 255) == ((list[t] & 31) | 1 << 5) : q.on[y][k] == t))) k--;
            all_there = k >= 0;
            if (k >= 0) {
                at[i] = strips[q.strip[y][k]].at;
                held[k] += mix[z].weight[i];
            }
        }
        if (!all_there) continue;
        device const uint* list = turns + q.list[z];
        const uint few = q.few[z];
        // (all its shots are rated against those: `wave_shots`)
        rated[z] = q.nt[z] > few;
        for (int i = 0; i < WG && lane == 0; i++) mixes[(h.lmax + place) * 2 * WG + z * WG + i] = held[i];
        float sum = 0, best = -INFINITY;
        for (int i = 0; i < mix[z].duals; i++) sum += mix[z].weight[i];
        uint who = 0;
        for (uint k = lane; k < few + q.xdone[z]; k += 32) {
            float v = 0;
            for (int i = 0; i < mix[z].duals; i++) v += mix[z].weight[i] * wv_side(cells, bounds, ests, aims2, at[i] + k, z == 0 ? 1.0f : -1.0f);
            v /= sum;
            const uint t = k < few ? k : extras[q.xat[z] + k - few] & XSHOT;
            bool has = false;
            for (int i = 0; i < q.n[z]; i++) has = has || q.on[z][i] == t;
            if (has || v <= mix[z].holds + 0.1f * eps || v <= best) continue;
            best = v;
            who = t;
        }
        while (answers[z] < 3) {
            const float m = simd_max(best);
            if (m == -INFINITY) break;
            const uint l = simd_min(best == m ? lane : 99u);
            uint t = simd_max(lane == l ? who : 0u);
            if (lane == l) best = -INFINITY;
            if (((list[t] >> 5) & 7) == 4) {
                // (what all shots of that body do at least; is it so much?)
                for (int i = 0; i < mix[z].duals && r > 2 && lane == 0; i++) {
                    const float2 v = wv_cell(cells, bounds, at[i], t);
                    const float e = wv_est(cells, bounds, ests, aims2, at[i] + t, z);
                    if (v.y - v.x <= less) continue;
                    if (z == 0 && v.x < e - less) wv_ask(asks, h, asked, cells, r, at[i], t, e - 2 * less, e);
                    if (z == 1 && v.y > e + less) wv_ask(asks, h, asked, cells, r, at[i], t, e, e + 2 * less);
                }
                continue;
            }
            answer[z][answers[z]++] = t;
        }
        if (lane == 0) aims[place * 2 + z].answers = answers[z];
    }
    // (what all shots of a body have in common is no turn of its own: a shot of that body in its place)
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) {
            device const uint* list = turns + q.list[1 - z];
            uint t = list[mix[z].reply[i]];
            if (((t >> 5) & 7) != 4) continue;
            uint at = 0xFFFFFFFF;
            for (uint k = lane; k < q.nt[1 - z] && at == 0xFFFFFFFF; k += 32) {
                if ((list[k] & 255) == ((t & 31) | 1 << 5)) at = k;
            }
            mix[z].reply[i] = simd_min(at);
        }
    }
    if (lane != 0) return;
    for (int z = 0; z < 2; z++) {
        aims[place * 2 + z].rated = rated[z] ? 1 : 0;
        if ((work >> (1 + z)) & 1) q.hope[z] = z == 0 ? mix[z].holds : -mix[z].holds;
        q.firm[z] = firm[z];
        for (int i = 0; i < WG; i++) {
            mixes[place * 2 * WG + z * WG + i] = mix[z].p[i];
            if ((work >> (1 + z)) & 1) q.mix[z][i] = mix[z].p[i];
            if (mix[z].p[i] > 0) q.used[z][i] = q.now & 255;
        }
    }
    for (int z = 0; z < 2; z++) {
        for (int i = 0; i < mix[z].replies; i++) wv_new(q, 1 - z, mix[z].reply[i], mix[1 - z].p, q.now);
        for (int i = 0; i < answers[z]; i++) wv_new(q, z, answer[z][i], mix[z].p, q.now);
    }
}

// ---- and back up: what the mixes hold now, for sure and likely
kernel void wave_worth(constant uint& r [[buffer(25)]], device WvHead& h [[buffer(26)]], device WvNode* nodes [[buffer(6)]],
                       device float2* bounds [[buffer(7)]], device const WvCell* cells [[buffer(12)]], device const uint* act [[buffer(17)]],
                       device float2* ests [[buffer(18)]], device const float* mixes [[buffer(19)]], device const WvStrip* strips [[buffer(11)]],
                       device WvAims* aims [[buffer(27)]], device WvJob* jobs [[buffer(8)]], device Chance* fields [[buffer(28)]], device const uint* extras [[buffer(29)]], uint tid [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    if (tid >= h.l[r].each[0]) return;
    uint place = h.l[r].act_from + tid, id = act[place];
    device WvNode& q = nodes[id];
    float2 out = bounds[id];
    float2 is = ests[id];
    for (int z = 0; z < 2; z++) {
        if (!((q.made >> (1 + z)) & 1)) continue;
        float p[WG], whole = 0;
        for (int i = 0; i < WG; i++) {
            p[i] = mixes[place * 2 * WG + z * WG + i];
            whole += p[i];
        }
        float sure = INFINITY, likely = INFINITY;
        uint strip[WG];
        for (int i = 0; i < WG; i++) strip[i] = p[i] == 0 ? 0 : strips[q.strip[z][i]].at;
        // (the other's shots are all in `aims`)
        const uint few = q.few[1 - z];
        for (uint k = lane; k < few; k += 32) {
            float s = 0, size = 0, e = 0;
            for (int i = 0; i < WG; i++) {
                if (p[i] == 0) continue;
                float2 v = wv_cell(cells, bounds, strip[i], k);
                float a = z == 0 ? v.x : -v.y;
                s += p[i] * a;
                size += p[i] * abs(a);
                // (as far as is known: where nobody has tried nothing is)
                const WvCell o = cells[strip[i] + k];
                const float2 l = wv_likely(cells, bounds, ests, z == 0 ? float2(-1e7f, 0) : float2(0, 1e7f), strip[i] + k);
                const bool open = o.child < LATER && v.y - v.x > wv_eps(h, r - 1) && untried(z == 0 ? ests[o.child].x : ests[o.child].y);
                e += open ? -1e7f : p[i] * (z == 0 ? l.x : -l.y);
            }
            // (all that was rounded, taken against it)
            sure = min(sure, (s - (WG + 6) * 1.2e-7f * size) / whole);
            likely = min(likely, e / whole);
        }
        device const WvAims& all_else = aims[place * 2 + z];
        sure = min(simd_min(sure), all_else.least);
        likely = min(simd_min(likely), all_else.likely);
        // Better than what is known: then the chances are those of this mix.
        if (sure < (z == 0 ? out.x : -out.y) + 0.05f * wv_eps(h, r)) sure = -INFINITY;     // (not worth it)
        if (r < h.depth && sure > (z == 0 ? out.x : -out.y) && (fl_side(fields, h, id, z)[FLAGS] & 1) == 0) {
            // How far off it can be tick by tick, and the groups for the tiles in between.
            device const uint* ex = extras + q.xat[1 - z];
            int far[8], box[8];
            uint n = 0;
            for (int k = 1; k <= (int)r; k++) {
                int f = 0;
                for (uint j = lane; j < few + all_else.n; j += 32) {
                    if (j >= few && (ex[j - few] & XREST) == 0) continue;
                    for (int i = 0; i < WG; i++) {
                        if (p[i] == 0) continue;
                        const WvCell o = cells[strip[i] + j];
                        if (j >= few && o.child != NONE && o.child >= LATER) continue;
                        const int2 come = abs(wv_come(o.where, z));
                        f = max(f, max(come.x, come.y) + (k == 1 ? 0 : wv_far(o, z, k - 1, r - 1, fields, h)));
                    }
                }
                far[k] = simd_max(f);
                box[k] = min(max(far[k], (int)fl_side(fields, h, id, z)[(k - 1) * FT + FFAR]), FW / 2);
                n += ((2 * box[k] + 1) * (2 * box[k] + 1) + 31) / 32;
            }
            if (lane == 0) {
                uint at = atomic_fetch_add_explicit((device atomic_uint*)&h.plans[0], n, memory_order_relaxed);
                if (at + n > h.jmax) {
                    atomic_fetch_or_explicit(&h.full, 512, memory_order_relaxed);
                } else {
                    for (int k = 1; k <= (int)r; k++) for (int t = 0; t < (2 * box[k] + 1) * (2 * box[k] + 1); t += 32) {
                        jobs[at++] = WvJob{place * 2 + z, (uint)k << 8 | t / 32, 0, 0, (uint)box[k], (uint)far[k], 0, 0};
                    }
                }
            }
        }
        if (lane == 0 && sure > (z == 0 ? out.x : -out.y)) {
            for (int k = 0; k < WKEPT; k++) {
                int at = 0;
                for (int i = 1; i < WG; i++) {
                    if (p[i] > p[at]) at = i;
                }
                q.best[z][k] = q.on[z][at];
                q.odds[z][k] = p[at] > 0 ? (ushort)clamp(p[at] / whole * 65535, 1.0f, 65535.0f) : 0;
                p[at] = 0;
            }
        }
        if (z == 0) {
            out.x = max(out.x, sure);
        } else {
            out.y = min(out.y, -sure);
        }
        if (z == 0) {
            is.x = likely < -0.5f * UNTRIED ? -UNTRIED : likely;
            if (!untried(is.x)) is.y = max(is.x, is.y);
        } else {
            is.y = likely < -0.5f * UNTRIED ? UNTRIED : -likely;
            if (!untried(is.y)) is.x = min(is.x, is.y);
        }
    }
    if (lane != 0) return;
    bounds[id] = out;
    ests[id] = float2(untried(is.x) ? is.x : clamp(is.x, out.x, out.y), untried(is.y) ? is.y : clamp(is.y, out.x, out.y));
}
#endif
