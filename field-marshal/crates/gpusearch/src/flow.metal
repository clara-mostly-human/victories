// The graphics chip's part of the steady flow (`flow.h`): a batch of positions, `value` = where it starts in the lists of
// asks and answers | how many << 16.
#define ASKS device const GAsk* asks [[buffer(18)]], constant uint& value [[buffer(30)]]
// The position that an ask is for, in registers: worked out from the one it comes from, or the root as it stands in the store.
// `writes`: this thread puts it in the store and tells the core how it is.
inline void position(thread const World& c, device const GAsk& ask, device GPos* pos, device GGot& got, bool writes, thread GNow& s) {
    GAsk a = ask;
    bool root = a.from == NONE;
    read_down(pos[root ? a.id : a.from], s);
    if (!root) {
        step(c, s, a.code[0], a.code[1]);
        if (writes) write_down(s, pos[a.id]);
    }
    if (!writes) return;
    got.result = outcome(s);
#if NAMES
    GPos p = pos[a.id];
    got.name = name_of(p);
#endif
}
// Two batches side by side may write to one board's place at once, or one while the other reads it. So the last two of a board's
// numbers, which mean nothing, hold a sum over the others and its name: a board that is half one and half another does not count.
inline uint kept_word(uint i, uint w) {
    w = (w ^ (i + 1) * 0x9e3779b1u) * 0x85ebca77u;
    return (w ^ w >> 15) * 0xc2b2ae35u;
}
inline uint kept_sum(uint sum, uint a, uint b, float v) { return kept_word(a, sum) ^ kept_word(b, as_type<uint>(v)); }
// The positions of a batch and the network's inputs of both views. Each view has a thread, which works the position out for itself:
// it is a short piece of work, and waiting for another thread to do it and reading it back takes longer.
kernel void f_read(TABLES, ASKS, NETIN, FRESH, device const GKnown* known [[buffer(16)]], device const half* kept [[buffer(17)]], device float* out [[buffer(29)]], device GPos* pos [[buffer(14)]], device GGot* got [[buffer(19)]],
                   uint v [[thread_position_in_grid]]) {
    if (v / 2 >= value >> 16) return;
    WORLD;
    uint ask = (value & 0xffff) + v / 2;
    GNow s;
    position(c, asks[ask], pos, got[ask], (v & 1) == 0, s);
    device GFresh& f = fresh[PLACE];
    bool named = f.now != 0;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, named);
    o.name.a += SALT;
    cnt[v] = (ushort)encode(c, s, (int)(v & 1), o);
    uint row = v;
    if (named) {
        GName k = o.name;
        seen[v].a = k.a;
        seen[v].b = k.b;
        uint at = k.a & (KNOWN - 1);
        GKnown e = known[at];
        ushort4 from[OUT / 4];
        EACH for (uint i = 0; i < OUT / 4; i++) from[i] = ushort4(((device const packed_ushort4*)(kept + at * OUT))[i]);
        bool there = e.a == k.a && e.b == k.b && e.now != 0;
#if SIDE
        uint sum = 0;
        EACH for (uint i = 0; i < OUT / 4; i++) {
            uint2 w = as_type<uint2>(from[i]);
            sum += kept_word(2 * i, w.x) + (i + 1 < OUT / 4 ? kept_word(2 * i + 1, w.y) : 0);
        }
        there = there && as_type<uint2>(from[OUT / 4 - 1]).y == kept_sum(sum, e.a, e.b, e.v);
#endif
        if (there) {
            // (`third` writes whole tiles, which end before the last rows)
            row = NV + TILE - 1 - aadd(&f.had, 1);
            seen[v].row = row;
            EACH for (uint i = 0; i < OUT / 4; i++) ((device packed_float4*)(out + row * OUT))[i] = packed_float4(float4(as_type<half4>(from[i])));
            out[row * OUT] = e.v;
            return;
        }
        row = aadd(&f.n, 1);
    }
    seen[v].row = row;
    seen[row].view = v;
}
// next to nothing: see `gm_beat`
kernel void f_beat(device uint* out [[buffer(0)]], uint i [[thread_position_in_grid]]) { out[i] = i; }
// a SIMD group a view
kernel void f_learn(TABLES, constant GAims& aim [[buffer(9)]], constant GCfg& cfg [[buffer(10)]], device uint* n_acts [[buffer(11)]], ASKS, device const GPos* pos [[buffer(14)]], device GAct* acts [[buffer(15)]], device GGot* got [[buffer(19)]],
                    device const float* out [[buffer(29)]], FRESH, device GKnown* known [[buffer(16)]], device half* kept [[buffer(17)]], uint v [[threadgroup_position_in_grid]], uint m [[thread_index_in_simdgroup]]) {
    if (v / 2 >= value >> 16) return;
    threadgroup uint codes[TURNS_MAX];
    threadgroup float4 pool[TURNS_MAX / 4];
    threadgroup float* shares = (threadgroup float*)pool;
    WORLD;
    uint at = (value & 0xffff) + v / 2, id = asks[at].id, x = v & 1;
    device GGot& g = got[at];
    uint row = seen[v].row;
    if (x == 0 && m == 31) g.v = tanh((out[row * OUT] - out[seen[v + 1].row * OUT]) * 0.5f);
    GF f = pos[id].f[x], o = pos[id].f[1 - x];
    uint total = listed(c, f, o, (int)x, aim, out + row * OUT + 1, cfg.even, m, codes, shares);
    uint part = (value & 0xffff) / (NV / 2);
    uint from = simd_broadcast_first(m == 0 ? aadd(n_acts + part, (total + LIST_STEP - 1) / LIST_STEP * LIST_STEP) : 0u);
    if (m == 0) {
        g.acts[x] = from;
        g.len[x] = total;
    }
    device GFresh& fr = fresh[PLACE];
    if (fr.now != 0 && row < fr.n) {
        // new: it is known from now on. (One view of a batch at most writes to a place, the first that comes there.)
        uint at = seen[v].a & (KNOWN - 1);
        if (simd_broadcast_first(m == 0 && aswap(&known[at].now, fr.now) != fr.now ? 1u : 0u) != 0) {
            GName k = {seen[v].a, seen[v].b};
            float score = out[row * OUT];
            uint sum = 0;
            for (uint i = m; i < OUT / 2 - 1; i += 32) {
                uint w = as_type<uint>(half2(half(out[row * OUT + 2 * i]), half(out[row * OUT + 2 * i + 1])));
                ((device uint*)(kept + at * OUT))[i] = w;
                sum += kept_word(i, w);
            }
            sum = simd_sum(sum);
            if (m == 0) {
                known[at].a = k.a;
                known[at].b = k.b;
                known[at].v = score;
                ((device uint*)(kept + at * OUT))[OUT / 2 - 1] = kept_sum(sum, k.a, k.b, score);
            }
        }
    }
    if (from + TURNS_MAX > (part + 1) * PART_LEN(cfg.max_acts)) return;
    // (every thread takes every 32nd turn: the ways of moving have from none to nine)
    for (uint i = m; i < total; i += 32) new_act(acts[from + place_of(pool, total, i)], codes[i], shares[i]);
}
