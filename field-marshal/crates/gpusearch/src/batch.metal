// The graphics chip works out a batch of positions (`batch.h`): `value` = where it starts in the lists of asks and answers | how many << 16.
// First each position's turns are played (`f_step`), then the network's inputs written down (`f_read`). After the network (`net.metal`) come the lists (`f_learn`).
#define ASKS device const GAsk* asks [[buffer(18)]], constant uint& value [[buffer(30)]]
kernel void f_step(TABLES, ASKS, device GPos* pos [[buffer(14)]], device GGot* got [[buffer(19)]], uint i [[thread_position_in_grid]]) {
    if (i >= value >> 16) return;
    WORLD;
    uint at = (value & 0xffff) + i;
    GAsk a = asks[at];
    if (a.from == NONE) {
        got[at].result = pos[a.id].result;
        return;
    }
    got[at].result = step(c, pos[a.from], pos[a.id], a.code[0], a.code[1]);
}
#define READING TABLES, ASKS, NETIN, FRESH, device const GKnown* known [[buffer(16)]], device const half* kept [[buffer(17)]], device float* out [[buffer(29)]], device const GPos* pos [[buffer(14)]], uint v [[thread_position_in_grid]]
// A view whose numbers are kept skips the network: they go to the last rows of `out`, and the view has no row in the layers between.
kernel void f_read(READING) {
    if (v / 2 >= value >> 16) return;
    WORLD;
    device GFresh& f = fresh[PLACE];
    bool named = f.now != 0;
    Out o = inputs_at(idx + v * CAPIN, val + v * CAPIN, named);
    o.name.a += SALT;
    cnt[v] = (ushort)encode(c, pos[asks[(value & 0xffff) + v / 2].id], (int)(v & 1), o);
    uint row = v;
    if (named) {
        GName k = o.name;
        seen[v].a = k.a;
        seen[v].b = k.b;
        uint at = k.a & (KNOWN - 1);
        GKnown e = known[at];
        if (e.a == k.a && e.b == k.b && e.now != 0) {
            // (`third` writes whole tiles, which end before the last rows)
            row = NV + TILE - 1 - aadd(&f.had, 1);
            seen[v].row = row;
            EACH for (uint i = 0; i < OUT / 4; i++) ((device packed_float4*)(out + row * OUT))[i] = packed_float4(float4(as_type<half4>(ushort4(((device const packed_ushort4*)(kept + at * OUT))[i]))));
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
    uint total = listed(c, pos[id], f, o, (int)x, aim, float4(((device const packed_float4*)(out + row * OUT + 1))[way_of(m)]), cfg.even, m, codes, shares);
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
            for (uint i = m; i < OUT / 2; i += 32) ((device uint*)(kept + at * OUT))[i] = as_type<uint>(half2(half(out[row * OUT + 2 * i]), half(out[row * OUT + 2 * i + 1])));
            if (m == 0) {
                known[at].a = k.a;
                known[at].b = k.b;
                known[at].v = out[row * OUT];
            }
        }
    }
    // (every thread takes every 32nd turn: the ways of moving have from none to nine)
    if (from + TURNS_MAX <= (part + 1) * PART_LEN(cfg.max_acts))
        for (uint i = m; i < total; i += 32) {
            uint k = place_of(pool, total, i);
            new_act(acts[from + k], codes[i], shares[i]);
            if (k < FIRST_TURNS) g.first[x][k] = as_type<ushort>(half(shares[i]));
        }
    if (m >= total && m < FIRST_TURNS) g.first[x][m] = as_type<ushort>(half(NO_TURN));
    if (m == 0) aadd(&fr.lists, 1);
}
