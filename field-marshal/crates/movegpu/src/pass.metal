// ================================================================ one pass, two numbers
//
// searcher/crossing/FORM.md, "The one pass": x what we can expect to get, y what they get from us; we have one move for both.
// They move by odds in x (from where we stand now); in y they answer: 0 the best move against ours, 1 the best move against our
// mix, which is chosen against that, 2 by the same odds. 3 and 4 are 0 and 1 with one and the same other in both numbers: a share
// of the time it takes the answer that leaves us worst off (x - y), else it moves by its odds. 5: both move by the odds, we as the
// other would. A position in which we start a setup has -1 - x in place of x.

#ifdef FINE
// In place of our move: we start a setup; they do, whatever we do.
constant uint START_IT = 255, ENDS_IT = 254;

// A game for the rows (m x n, NB_MOST apart): their mix. Values anywhere; `low` and `top` bound them.
template <uint NA_MOST, uint NB_MOST>
static inline void mix_of(thread const float* a, uint m, uint n, float low, float top, thread float* x) {
    const uint w = NB_MOST + 1;
    float t[(NA_MOST + 1) * (NB_MOST + 1)];
    uchar row[NA_MOST], col[NB_MOST];
    const float scale = 1.0f / (top - low);
    for (uint i = 0; i < m; i++) {
        for (uint j = 0; j < n; j++) t[i * w + j] = fma(a[i * NB_MOST + j] - low, scale, 1.0f);
        t[i * w + n] = 1.0f + 1e-5f * fract(i * 0.6180340f + 0.1f);
        row[i] = 128 + i;
    }
    for (uint j = 0; j < n; j++) {
        t[m * w + j] = -1.0f;
        col[j] = j;
    }
    t[m * w + n] = 0;
    for (uint step = 0; step < 60; step++) {
        int q = -1, p = -1;
        float best = -1e-6f, ratio = INFINITY;
        for (uint j = 0; j < n; j++) {
            const float v = t[m * w + j];
            if (v < best) {
                best = v;
                q = j;
            }
        }
        if (q < 0) break;
        for (uint i = 0; i < m; i++) {
            const float v = t[i * w + q];
            if (v > 1e-5f) {
                const float z = max(t[i * w + n], 0.0f) / v;
                if (z < ratio) {
                    ratio = z;
                    p = i;
                }
            }
        }
        if (p < 0) break;
        const float inv = 1.0f / t[p * w + q];
        for (uint j = 0; j <= n; j++) t[p * w + j] *= inv;
        for (uint i = 0; i <= m; i++) {
            if (int(i) == p) continue;
            const float f = t[i * w + q];
            t[i * w + q] = 0;
            for (uint j = 0; j <= n; j++) t[i * w + j] = fma(-f, t[p * w + j], t[i * w + j]);
            t[i * w + q] = -f * inv;
        }
        t[p * w + q] = inv;
        const uchar s = row[p];
        row[p] = col[q];
        col[q] = s;
    }
    float all = 0;
    for (uint i = 0; i < m; i++) x[i] = 0;
    for (uint j = 0; j < n; j++) {
        if (col[j] >= 128) all += x[col[j] - 128] = max(t[m * w + j], 0.0f);
    }
    for (uint i = 0; i < m; i++) x[i] /= all;
}

// What both numbers are once a setup is started, counted in real games (`Paid`): `net` is what each one's setup is sure of (0: none is
// on), `mean` both numbers at a place like any other. The game goes on, and whoever used his weapons is hit back.
static inline float2 played(float2 net, float2 mean, bool bare) {
    const float ours = min(OURS_BRING.x + OURS_BRING.y * net.x, OURS_BRING.z + OURS_BRING.w * net.x), theirs = THEIRS_BRING.x + THEIRS_BRING.y * net.y;
    if (net.x > 0) return float2(bare ? 0 : ours, bare ? 0 : net.y > 0 ? theirs : OURS_COST) + float2(OURS_AFTER.x, net.y > 0 ? THEIRS_AFTER.y : OURS_AFTER.y) * mean;
    return float2(bare ? 0 : THEIRS_COST, bare ? 0 : theirs) + THEIRS_AFTER * mean;
}

// Power-ups that lie on the board (`Form::pads`; bit 4 and 5 of `Which::pad[1]`: which of the two are there). `on_pads` and the
// like: which of them a move enters, as seen from the home where it ends, 1 the first and 2 the second for us, 4 and 8 for them.
// (Bits 2 to 4: when, the first tile of a dash 1 and so on, 7 a step: that comes after the dashes. Where both enter the same one it is
// the first one's.)
// `took`: the table once we have one, once they have one and with none; `left`: what one that still lies there adds, the first and
// the second.
constant bool PADS [[function_constant(3)]];
constant uint ALL = HOMES * WAITS * WAITS * PLACES;

static inline uint who_takes(uint a, uint b) {
    if ((a & b & 3) != 0) return a >> 2 < b >> 2 ? a & 3 : (b & 3) << 2;
    return (a & 3) | (b & 3) << 2;
}

static inline float2 taken(uint at, uint who, uint there, device const float2* took, device const float2* left) {
    const uint ours = who & 3, theirs = who >> 2;
    float2 v = ours != 0 ? took[at] : took[ALL + at];
    const bool on = v.x < 0;
    if (on) v.x = -1 - v.x;
    if (ours != 0 && theirs != 0) {
        const float2 u = took[ALL + at], none = took[2 * ALL + at];
        v += float2(u.x < 0 ? -1 - u.x : u.x, u.y) - float2(none.x < 0 ? -1 - none.x : none.x, none.y);
    }
    const uint rest = there & ~(ours | theirs);
    if (rest & 1) v += left[at];
    if (rest & 2) v += left[ALL + at];
    if (on) v.x = -1 - v.x;
    return v;
}

template <uint NA_MOST, uint NB_MOST, bool MIXING, bool HELD>
[[kernel]] void pass(device const float2* then [[buffer(0)]], device float2* now [[buffer(1)]], constant uint* ours [[buffer(2)]],
                 device const ushort* theirs [[buffer(3)]], constant uchar* next [[buffer(4)]], device const uint* pairs [[buffer(5)]],
                 device const uint2* rows [[buffer(6)]], device const uint* hits [[buffer(7)]], constant uint* lists [[buffer(9)]],
                 device const uint4* starts [[buffer(14)]], device const uint2* hots [[buffer(17)]], device const ushort2* many [[buffer(18)]],
                 constant uint2* feet [[buffer(19)]], device const float* odds [[buffer(20)]], constant uint* seen [[buffer(21)]],
                 device uchar* went [[buffer(22)]], device const half2* shots [[buffer(23)]], device ushort* reply [[buffer(24)]],
                 constant uchar* our_pads [[buffer(8), function_constant(PADS)]], constant uchar* their_pads [[buffer(10), function_constant(PADS)]],
                 device const uchar* hit_pads [[buffer(11), function_constant(PADS)]], device const float2* took [[buffer(12), function_constant(PADS)]],
                 device const float2* left [[buffer(13), function_constant(PADS)]], constant Which& which [[buffer(30)]],
                 uint2 id [[thread_position_in_grid]]) {
    const Row r = row_at(lists[which.waits + id.y / which.n_homes], lists[which.homes + id.y % which.n_homes], lists[which.places + id.x], next, pairs);
    if (r.pair == NONE) {
        now[r.at] = 0;
        went[r.at] = 0;
        return;
    }
    const uint answer = which.pad[0], place = seen[r.h * GOS];
    const uint there = PADS ? which.pad[1] >> 4 & 3 : 0;
    if (PADS && there != 0) {
        // (whoever stands on one as the tick begins has it, whatever it does then)
        const uint who = who_takes(our_pads[r.h * GOS], their_pads[r.b * GOS]) & (there * 5);
        if (who != 0) {
            now[r.at] = taken(r.at, who, there, took, left);
            went[r.at] = 0;
            return;
        }
    }
    // (four sets: theirs while our dash is ready, theirs while it is not, ours while theirs is ready, ours while it is not)
    const uint SET = PLACES * 4 * PLACES * GOS;
    device const float* p = odds + (CA & 2 ? 0 : SET) + ((place * 4 + CB) * PLACES + r.b) * GOS;
    device const float* own = odds + (CB & 2 ? 2 : 3) * SET + ((r.b * 4 + CA) * PLACES + place) * GOS;
    const float share = answer < 3 ? 1.0f : float(which.pad[1] >> 8) / 1024.0f;
    // (the pairs of moves are only kept to mix)
    float a[MIXING ? NA_MOST * NB_MOST : 1], b[MIXING ? NA_MOST * NB_MOST : 1], get[NA_MOST], lose[NA_MOST];
    uchar gas[NA_MOST];
    uint m = 0, n = 0;
    uchar gbs[NB_MOST];
    for (uint j = 0; j < NB; j++) {
        if (theirs[r.b * GOS + go_b(j)] != WALL) gbs[n++] = go_b(j);
    }
    float most = -INFINITY, least = INFINITY, top = -INFINITY;
    uint best = 0;
    float2 v = 0;
    // (HELD: the moves of both stay what they were, and who comes first too: only the numbers are worked out)
    float3 both = 0;
    const uint said = reply[r.at];
    uint answered = 0;
    for (uint i = 0; i < NA; i++) {
        const uint ga = go_a(i), to = ours[r.h * GOS + ga];
        if (to == NONE || (HELD && ga != (said & 31))) continue;
        const uint wa = r.wa[kind(ga)];
        const uint2 way = r.pair == 0 ? uint2(0) : rows[(r.pair - 1) * GOS + ga];
        const uint first = wa + (to & 0xFFFF) * PLACES, their = ((to >> 16) * PLACES + r.b) * GOS;
        float sum = 0, all = 0, worst = 0, mean = 0;
        float2 bad = float2(1e9f, 0);
        uint worst_go = 0;
        for (uint j = 0; j < n; j++) {
            const uint gb = gbs[j], wb = r.wb[kind(gb)];
            const uint end = way.x >> gb & 1 ? wa + wb + ends_at(ga, gb, r.h, r.b, r.pair, ours, theirs, rows, hits) : first + wb + theirs[their + gb];
            float2 after = then[end];
            if (PADS && there != 0) {
                const uint who = (way.x >> gb & 1 ? uint(hit_pads[way.y + popcount(way.x & ((1u << gb) - 1))]) : who_takes(our_pads[r.h * GOS + ga], their_pads[their + gb])) & (there * 5);
                if (who != 0) after = taken(end, who, there, took, left);
            }
            const bool on = after.x < 0;
            const float q = CB == 0 ? 1.0f : on ? p[gb] * (CB & 2 ? CLEAR : CLEAR_WAITING) : p[gb];
            const float x = on ? -1 - after.x : after.x;
            if (HELD ? gb == said >> 5 : x - after.y < bad.x - bad.y) {
                bad = float2(x, after.y);
                worst_go = gb;
            }
            if (MIXING) b[m * NB_MOST + j] = x;
            sum = fma(q, x, sum);
            all += q;
            worst = max(worst, after.y);
            mean = fma(q, after.y, mean);
            if (MIXING) a[m * NB_MOST + j] = after.y;
        }
        get[m] = all > 0 ? sum / all : 0;
        lose[m] = all > 0 ? mean / all : 0;
        gas[m] = ga;
        if (answer == 5) both += (CA == 0 ? 1.0f : own[ga]) * float3(get[m], lose[m], 1);
        const float2 is = answer >= 3 ? mix(float2(get[m], lose[m]), bad, share) : float2(get[m], answer == 2 ? lose[m] : worst);
        if (is.x - is.y > most) {
            most = is.x - is.y;
            best = m;
            answered = worst_go;
            v = is;
        }
        m++;
    }
    if (answer == 5) v = both.xy / both.z;
    uint go = gas[best];
    // (what is left of the game: what we get by each pair of moves less what they get)
    if (MIXING && m > 1 && n > 1) {
        for (uint i = 0; i < m; i++) {
            for (uint j = 0; j < n; j++) {
                const uint k = i * NB_MOST + j;
                if (answer == 1) {
                    b[k] = get[i];
                } else {
                    a[k] = mix(lose[i], a[k], share);
                    b[k] = mix(get[i], b[k], share);
                }
            }
        }
        float ceiling = INFINITY;
        for (uint j = 0; j < n; j++) {
            float up = -INFINITY;
            for (uint i = 0; i < m; i++) {
                const float d = b[i * NB_MOST + j] - a[i * NB_MOST + j];
                up = max(up, d);
                least = min(least, d);
                top = max(top, d);
            }
            ceiling = min(ceiling, up);
        }
        if (ceiling > most + 0.01f) {
            float d[NA_MOST * NB_MOST], x[NA_MOST];
            for (uint i = 0; i < m; i++) {
                for (uint j = 0; j < n; j++) d[i * NB_MOST + j] = b[i * NB_MOST + j] - a[i * NB_MOST + j];
            }
            mix_of<NA_MOST, NB_MOST>(d, m, n, least, top, x);
            float likely = 0;
            for (uint i = 0; i < m; i++) {
                if (x[i] > likely) {
                    likely = x[i];
                    go = gas[i];
                }
            }
            float2 sure = float2(1e9f, 0);
            for (uint j = 0; j < n; j++) {
                float2 is = 0;
                for (uint i = 0; i < m; i++) is += x[i] * float2(b[i * NB_MOST + j], a[i * NB_MOST + j]);
                if (is.x - is.y < sure.x - sure.y) sure = is;
            }
            // (never worse than the surest move)
            if (sure.x - sure.y > most) v = sure; else go = gas[best];
        }
    }
    v *= FADE;
    const short2 mark = marks_of(r, starts, hots, many, feet);
    const float g = mark.x, l = mark.y;
    // (each entry: hits a tick, and how often a setup is on in a tick that is not one with every weapon ready)
    const float2 our_shots = float2(shots[(place * PLACES + r.b) * WAITS + r.w % WAITS]), their_shots = float2(shots[((PLACES + r.b) * PLACES + place) * WAITS + r.w / WAITS]);
    const float s = our_shots.x * (which.pad[1] & 1 ? 18.0f : 12.0f) * SHOT, z = their_shots.x * (which.pad[1] & 2 ? 18.0f : 12.0f) * SHOT;
    // (`Which::kind` and `from`: both numbers at a place like any other; 4: what a setup brings is not counted)
    const float2 usual = mix(float2(as_type<float>(which.kind), as_type<float>(which.from)), v + float2(s, z), HERE);
    const float2 paid = played(float2(g, l), usual, which.pad[1] & 4);
    const float2 waiting = float2(our_shots.y, their_shots.y);
    const float2 on = (v + float2(s, z)) * (1 - waiting.x - waiting.y) + waiting.x * played(float2(OTHER_NET.x * (which.pad[1] & 1 ? 1.5f : 1.0f), 0), usual, which.pad[1] & 4)
                      + waiting.y * played(float2(0, OTHER_NET.y * (which.pad[1] & 2 ? 1.5f : 1.0f)), usual, which.pad[1] & 4);
    if (HELD) {
        const uint first = went[r.at];
        const bool start = first == START_IT;
        v = start || first == ENDS_IT ? mix(on, paid, start ? OURS_READY : THEIRS_READY) : on;
        now[r.at] = float2(start ? -1 - v.x : v.x, v.y);
        return;
    }
    // (the gun, push and frost beside setups count only where none is started)
    bool start = false, ends = false;
    if (g > 0 && l > 0) {
        start = true;
    } else if (l > 0) {
        ends = answer == 5 || paid.y - paid.x >= (answer >= 3 ? on.y - on.x : on.y);
    } else if (g > 0) {
        start = answer == 5 || paid.x - paid.y >= on.x - on.y;
    }
    // (it is there with every weapon ready: this often it really is, else the turn goes on as any other)
    v = start || ends ? mix(on, paid, start ? OURS_READY : THEIRS_READY) : on;
    now[r.at] = float2(start ? -1 - v.x : v.x, v.y);
    went[r.at] = start ? START_IT : ends ? ENDS_IT : go;
    if (!MIXING) reply[r.at] = go | answered << 5;
}
#define PASS(name, m, n, x, y) template [[host_name(name)]] [[kernel]] decltype(pass<m, n, x, y>) pass<m, n, x, y>
PASS("pass_1_1", 1, 1, false, false);
PASS("pass_1_9", 1, 9, false, false);
PASS("pass_1_17", 1, 17, false, false);
PASS("pass_9_1", 9, 1, false, false);
PASS("pass_9_9", 9, 9, false, false);
PASS("pass_9_17", 9, 17, false, false);
PASS("pass_17_1", 17, 1, false, false);
PASS("pass_17_9", 17, 9, false, false);
PASS("pass_17_17", 17, 17, false, false);
PASS("pass_9_9_mixing", 9, 9, true, false);
PASS("pass_9_17_mixing", 9, 17, true, false);
PASS("pass_17_9_mixing", 17, 9, true, false);
PASS("pass_17_17_mixing", 17, 17, true, false);
PASS("pass_1_1_held", 1, 1, false, true);
PASS("pass_1_9_held", 1, 9, false, true);
PASS("pass_1_17_held", 1, 17, false, true);
PASS("pass_9_1_held", 9, 1, false, true);
PASS("pass_9_9_held", 9, 9, false, true);
PASS("pass_9_17_held", 9, 17, false, true);
PASS("pass_17_1_held", 17, 1, false, true);
PASS("pass_17_9_held", 17, 9, false, true);
PASS("pass_17_17_held", 17, 17, false, true);
#endif
