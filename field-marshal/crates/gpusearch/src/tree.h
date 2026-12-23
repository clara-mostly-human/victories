// The search tree as it lies in memory, for the processor and the graphics chip.

#ifdef __METAL_VERSION__
inline uint aadd(device uint* p, uint v) { return atomic_fetch_add_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
inline uint aswap(device uint* p, uint v) { return atomic_exchange_explicit((device atomic_uint*)p, v, memory_order_relaxed); }
#else
inline uint aadd(uint* p, uint v) { uint o = *p; *p += v; return o; }
#endif

#define NONE 0xffffffffu

struct GAct {
    uint code;
    float prior;
    uint n;
    float w;  // from this fighter's side
};
struct GNode {
    uint parent, pair;  // pair: fighter 0's turn << 16 | fighter 1's
    uint n;             // lines that went on from here
    float w;            // their results for fighter 0, added up
    float v;            // the network's value for fighter 0
    uint acts[2];       // where each list of turns starts
    uint len;           // fighter 0's length | fighter 1's << 16
    uint hi[2];         // no turn at or past this place has been tried
    uint q;             // N_AWAY, N_READY, N_SEEN or N_SAME (`flow.h`)
    uint place;         // the line that waits for it + 1; NONE: known from the other half of a search only, without lists (`flow_known`)
    uint weave;         // lines that wait below it
    uint result;        // as `GPos::result`
    uint same;          // with N_SAME: the place of the same position, that this way leads to; else 1 when several ways lead here
                        // (in a search that two do together, `Flow::apart`: D_SHARED, D_OWN or 0)
    uint spare;         // its place in the table of children
};
// what the lists of turns are made with
struct GCfg {
    float even;     // the part of the shares that all turns get alike
    uint max_acts;  // turns there is room for
};

inline uint mix(uint h) {
    h ^= h >> 16;
    h *= 0x7feb352du;
    h ^= h >> 15;
    h *= 0x846ca68bu;
    return h ^ (h >> 16);
}
inline uint key_of(uint node, uint pair) { return mix(node * 0x9e3779b9u ^ mix(pair)); }
inline float outcome_of(uint result) { return result == 1 ? 1.0f : (result == 2 ? -1.0f : 0.0f); }
inline void new_act(device GAct& a, uint code, float prior) {
    a.code = code;
    a.prior = prior;
    a.n = 0;
    a.w = 0.0f;
}
