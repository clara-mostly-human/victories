// The search's loop on the processor. Lines go down a tree, the positions they come to first go to the chip in batches, and
// what the chip says of them comes back. One processor core does all of it.
//
// Every position is one block of memory. A new one is 128 bytes, a line of memory on Apple's processors: its counts, the first
// four turns of both fighters and what the first eight pairs of turns lead to. That is all that nineteen positions in twenty
// ever need, so a step down the tree reads memory once. A position that outgrows its block moves to a larger one, where a turn
// is found by its number and a child by its pair of numbers. Nothing is searched for and there is no table beside the tree.
//
// The picking rule is `flow.h`'s, whose comments say why it is as it is, and the lines are the same ones, one for one
// (`tests/lines.rs`): each fighter by itself takes the turn with the best result so far plus a pull towards turns that the
// network likes and that few lines took. Lines that wait for an answer count as the average of what they went through. A
// line that finds no room, where half of a position's lines wait or an answer is still out, waits there and goes on after the
// next answers. None is given up for that. Up to `TOGETHER` lines go down as one, one for every `HEAVY` that a position and
// both turns have had.
#pragma once
#include <algorithm>
#include <cfloat>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <memory>
#include <vector>
#if defined(__ARM_NEON)
#include <arm_neon.h>
#elif defined(__AVX2__) && defined(__F16C__)
#include <immintrin.h>
#endif

namespace lines {

constexpr uint UNIT = 128;         // bytes; blocks lie at multiples of it and are counted in it
constexpr uint TOGETHER = 8;
constexpr uint HEAVY = 128;
constexpr uint DEPTH = 80;         // turns; a line ends there
constexpr uint WALKERS = 6;        // lines on their way down at once: while one waits for memory the others go on
constexpr uint TIRED = 256;        // lines in a row that find no room until none begins any more before the next answers
constexpr uint MOST_HELD = 4;      // no line begins while this many times `Rules::waiting` wait for room. In forced turns nearly all do, and batches live from new ones
constexpr uint FIRST_TURNS = 4;    // of each fighter in a small block
constexpr uint FIRST_KIDS = 8;
constexpr uint MOST_SIZE = 6;      // a block of size s has room for FIRST_TURNS << s turns a side, 256 at most
constexpr uint SMALL_LINES = 65000;  // (a small block counts in 16 bits)
constexpr float COARSE = 1024.0f;  // sums of results as large as this are rounded up or down by chance (`add`)
constexpr float NO_TURN = -65504.0f; // the share where a list has ended: the least number half a float can say

// A place in the tree: what a pair of turns leads to. 0: nothing yet.
constexpr uint KID_AT = (1u << 27) - 1;
constexpr uint KID_SHUT = 1u << 27;  // no line can go on from there: its lists of turns are not here, or the game is over
constexpr uint KID_TOP = 28;         // above this bit: the pair (turn of fighter 0 | turn of fighter 1 << 2) in a small block, the child's size in a larger one

enum State : unsigned char { AWAY, HERE, MOVED };
struct Block {
    uint n;                // lines that went on from here
    float w;               // their results for fighter 0, added up
    float v;               // the network's value for fighter 0, or how the game ended
    ushort weave;          // lines that wait below it, for an answer or for room
    unsigned char state : 4, result : 4;   // result: as `GPos::result`, 0 while the game goes on
    unsigned char size : 4, kids : 4;      // kids: how many a small block has
    unsigned char tried[2];                // no turn at or past this place has been taken
    unsigned char len[2];                  // turns in each list
    uint id;               // its number for the chip
    uint up;               // the block of the position before it, or where that was once
    uint tag;              // AWAY: the line that waits for it + 1. HERE: the pair that leads here, fighter 0's turn | fighter 1's << 16. MOVED: its block now
    // (a small block's own; a larger one has the same for more turns, see `Turns`)
    ushort share[2][FIRST_TURNS];          // the network's shares, half floats
    ushort lines[2][FIRST_TURNS];
    float sum[2][FIRST_TURNS];             // their results from that fighter's side
    uint kid[FIRST_KIDS];
};
static_assert(sizeof(Block) == UNIT, "a small position is one line of memory");
constexpr uint HEAD = 32;

// The parts of a block of size 1 and more.
struct Turns {
    ushort* share;  // room for `room` turns of fighter 0, then as many of fighter 1; the others alike
    uint* lines;
    float* sum;
    uint* kid;      // [turn of fighter 0 * room + turn of fighter 1]
    uint room;
};
static inline uint room_of(uint size) { return FIRST_TURNS << size; }
static inline uint kids_from(uint room) { return (HEAD + 20 * room + 63) / 64 * 64; }
static inline uint units_of(uint size) { return size == 0 ? 1 : (uint)((kids_from(room_of(size)) + 4 * room_of(size) * room_of(size) + UNIT - 1) / UNIT); }
static inline Turns turns_of(Block* d) {
    char* p = (char*)d;
    uint r = room_of(d->size);
    return {(ushort*)(p + HEAD), (uint*)(p + HEAD + 4 * r), (float*)(p + HEAD + 12 * r), (uint*)(p + kids_from(r)), r};
}

struct Step {
    uint at;               // the block
    ushort turn[2];
    float a, b;            // what the line counts as there now, for fighter 0 and for fighter 1
};
struct Line {
    uint len, at, many;    // turns behind it; the block it stands at; how many lines it stands for
    uint woven;            // so many of its steps count it as one that waits (`Block::weave`)
    bool held;             // it had to wait for room
    Step step[DEPTH];
};
struct Wanted {            // a position for the next batch
    uint id, from;
    ushort turn[2];
};
struct Told {
    uint lines, at_once, walks, held, asked, deep, bad;
};
struct Rules {
    float pull;            // how strongly shares pull lines before results come in
    float unseen;          // how much less than its position a turn is worth before a line took it
    uint waiting;          // lines waiting at once, at most
    uint positions, turns; // room in the chip's stores
};
// How the lines leave the root. FREE: as everywhere. TURN: with one given turn of one fighter, and the other's turns as often as `odds` say.
// PAIRS: with one of the given pairs, the one with the fewest lines first, until each has `floor`.
enum class Start { FREE, TURN, PAIRS };
// A line that waits for room. There was none at block `at`, as many lines wait `below` it as may or its answer is out; NONE: for another reason.
struct Held {
    uint line, at;
    bool below;
};

struct Tree {
    Rules rules;
    uint walkers;
    bool alone;                          // one line at a time: nobody sees it before it ends
    GPos* pos;                           // the chip's stores: the positions
    GAct* lists;                         // and their lists of turns
    std::unique_ptr<char, void (*)(void*)> memory{nullptr, std::free};
    uint top, room;                      // blocks in use and room for them, in units
    uint root;
    std::vector<uint> home;              // by a position's number: its first block
    std::vector<std::array<uint, 2>> list; // and where its lists of turns begin
    uint count, answered;                // positions there are; whose answers came
    uint part, tops[PARTS];              // the length of a part of the chip's store of lists; where the last list in each ends
    uint waiting, walking, tired, goal;
    std::vector<Line> line;
    std::vector<uint> idle, walk;        // lines not in use; on their way down
    // Lines that wait for room. They keep their visits, and go on from where they are when the next answers are in, the first to come first. `again`: so many
    // of them may. `on_hold`: lines, where some go together. `no_room`: the one that has just found none.
    std::deque<Held> held;
    Held no_room;
    uint again, on_hold;
    std::vector<Wanted> wanted;
    Start start;
    uint given_by, given;                // TURN: the fighter and its turn
    uint begun;
    std::vector<double> odds;
    std::vector<uint> sent;              // how many lines began with each of the other fighter's turns
    std::vector<uint> pairs;             // PAIRS: fighter 0's turn << 16 | fighter 1's
    uint floor;
    std::vector<float> price[2];         // what each of a fighter's turns at the root costs; empty: nothing
    uint dice;
    Told told;
};

static inline Block* block(const Tree& t, uint at) { return (Block*)(t.memory.get() + (size_t)at * UNIT); }
// where the block that was once at `at` is now
static inline uint now_at(const Tree& t, uint at) {
    while (block(t, at)->state == MOVED) at = block(t, at)->tag;
    return at;
}
// (a list begins at a multiple of `LIST_STEP`)
static inline uint list_room(uint len) { return (len + LIST_STEP - 1) / LIST_STEP * LIST_STEP; }
static inline void ask_for(const void* p) { __builtin_prefetch(p, 1, 3); }
static inline void ask_for_unit(const void* p) {
    ask_for(p);
#ifndef __APPLE__
    ask_for((const char*)p + 64);  // (lines of 64 bytes)
#endif
}
static inline bool full(const Tree& t) {
    uint most = 0;
    for (uint p = 0; p < PARTS; p++) most = std::max(most, t.tops[p] - p * t.part);
    // (lists of positions that are still away need room too, and every block may have to grow once more)
    return t.count >= t.rules.positions || most + (size_t)(t.count - t.answered + 1) * 2 * TURNS_MAX > t.part || t.top + 4 * units_of(MOST_SIZE) > t.room;
}

// Positions there is still room for, going by the lists that those in the tree have.
static uint room_left(const Tree& t) {
    size_t most = 0;
    for (uint p = 0; p < PARTS; p++) most = std::max(most, (size_t)(t.tops[p] - (p == 0 ? LIST0 : p * t.part)));
    size_t each = std::max(most * PARTS / std::max(t.count, 1u), (size_t)1);
    return (uint)std::min((size_t)(t.rules.positions - t.count), (t.part - most) * PARTS / each);
}

static inline ushort to_half(float x) {
#if defined(__ARM_NEON)
    return vget_lane_u16(vreinterpret_u16_f16(vcvt_f16_f32(vdupq_n_f32(std::max(x, NO_TURN)))), 0);
#elif defined(__F16C__)
    return (ushort)_cvtss_sh(std::max(x, NO_TURN), 0);
#else
#error "half floats: NEON or F16C"
#endif
}
// the shares of the first turns of a list
static inline void first_shares(const GAct* list, uint len, ushort* share) {
    float p[FIRST_TURNS];
    for (uint k = 0; k < FIRST_TURNS; k++) p[k] = k < len ? std::max(list[k].prior, NO_TURN) : NO_TURN;
#if defined(__ARM_NEON)
    vst1_u16(share, vreinterpret_u16_f16(vcvt_f16_f32(vld1q_f32(p))));
#else
    _mm_storel_epi64((__m128i*)share, _mm_cvtps_ph(_mm_loadu_ps(p), 0));
#endif
}
static inline float from_half(ushort x) {
#if defined(__ARM_NEON)
    return vgetq_lane_f32(vcvt_f32_f16(vreinterpret_f16_u16(vdup_n_u16(x))), 0);
#else
    return _cvtsh_ss(x);
#endif
}

// `v` more for a sum of results. A large sum in 32 bits is coarser than the last digits of what comes to it, line after line in
// the same direction, so it is rounded up or down by chance, as often as is right on average.
static inline void add(Tree& t, float& sum, float v) {
    if (fabsf(sum) < COARSE) {
        sum += v;
        return;
    }
    uint b;
    float step;
    memcpy(&b, &sum, 4);
    b &= 0x7f800000;
    memcpy(&step, &b, 4);
    t.dice = t.dice * 1664525 + 1013904223;
    sum = (float)((double)sum + v + ((double)t.dice * 0x1p-32 - 0.5) * (step * 0x1p-23f));
}
// the line counts as (a, b) at step `s` of its way, which is in block `d`, from now on, and so do as many as go with it
static inline void count_as(Tree& t, Block* d, Step& s, float a, float b, float many) {
    float *x, *y;
    if (d->size == 0) {
        x = &d->sum[0][s.turn[0]];
        y = &d->sum[1][s.turn[1]];
    } else {
        Turns l = turns_of(d);
        x = l.sum + s.turn[0];
        y = l.sum + l.room + s.turn[1];
    }
    add(t, d->w, (a - s.a) * many);
    add(t, *x, (a - s.a) * many);
    add(t, *y, (b - s.b) * many);
    s.a = a;
    s.b = b;
}

// The best turn of each fighter in a small block. (Turns stand by their share, so of those that no line took the first is the best.)
static inline void pick_small(const Block* d, float pull, float unseen0, float unseen1, uint& i, uint& j) {
#if defined(__ARM_NEON)
    const float32x4_t one = vdupq_n_f32(1.0f), none = vdupq_n_f32(0.0f);
    const float16x8_t shares = vreinterpretq_f16_u16(vld1q_u16(d->share[0]));
    const uint16x8_t lines = vld1q_u16(d->lines[0]);
    const float32x4_t share[2] = {vcvt_f32_f16(vget_low_f16(shares)), vcvt_f32_f16(vget_high_f16(shares))};
    const float32x4_t n[2] = {vcvtq_f32_u32(vmovl_u16(vget_low_u16(lines))), vcvtq_f32_u32(vmovl_u16(vget_high_u16(lines)))};
    const float unseen[2] = {unseen0, unseen1};
    uint16x4_t is[2];
    for (uint x = 0; x < 2; x++) {
        float32x4_t q = vbslq_f32(vcgtq_f32(n[x], none), vdivq_f32(vld1q_f32(d->sum[x]), n[x]), vdupq_n_f32(unseen[x]));
        float32x4_t u = vaddq_f32(q, vdivq_f32(vmulq_n_f32(share[x], pull), vaddq_f32(one, n[x])));
        is[x] = vmovn_u32(vceqq_f32(u, vdupq_n_f32(vmaxvq_f32(u))));
    }
    uint64_t at = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vcombine_u16(is[0], is[1]))), 0);
    i = (uint)__builtin_ctzll(at) / 8;
    j = (uint)__builtin_ctzll(at >> 32) / 8;
#else
    const __m256 share = _mm256_cvtph_ps(_mm_loadu_si128((const __m128i*)d->share[0]));
    const __m256 n = _mm256_cvtepi32_ps(_mm256_cvtepu16_epi32(_mm_loadu_si128((const __m128i*)d->lines[0])));
    const __m256 unseen = _mm256_set_m128(_mm_set1_ps(unseen1), _mm_set1_ps(unseen0));
    const __m256 q = _mm256_blendv_ps(unseen, _mm256_div_ps(_mm256_loadu_ps(d->sum[0]), n), _mm256_cmp_ps(n, _mm256_setzero_ps(), _CMP_GT_OQ));
    const __m256 u = _mm256_add_ps(q, _mm256_div_ps(_mm256_mul_ps(share, _mm256_set1_ps(pull)), _mm256_add_ps(_mm256_set1_ps(1.0f), n)));
    __m256 top = _mm256_max_ps(u, _mm256_permute_ps(u, 0xb1));
    top = _mm256_max_ps(top, _mm256_permute_ps(top, 0x4e));
    uint at = (uint)_mm256_movemask_ps(_mm256_cmp_ps(u, top, _CMP_EQ_OQ));
    i = (uint)__builtin_ctz(at);
    j = (uint)__builtin_ctz(at >> 4);
#endif
}
// The best of a fighter's first `most` turns in a larger block. Eight at a time: a jump whose way nobody can guess costs as much as another eight.
static inline uint pick_large(const ushort* share, const uint* lines, const float* sum, uint most, float pull, float unseen) {
    float best = -FLT_MAX;
    uint at = 0;
    for (uint k = 0; k < most; k += 8) {
#if defined(__ARM_NEON)
        const float32x4_t one = vdupq_n_f32(1.0f), none = vdupq_n_f32(0.0f);
        const float16x8_t s = vreinterpretq_f16_u16(vld1q_u16(share + k));
        const float32x4_t p[2] = {vcvt_f32_f16(vget_low_f16(s)), vcvt_f32_f16(vget_high_f16(s))};
        float32x4_t u[2];
        for (uint h = 0; h < 2; h++) {
            float32x4_t n = vcvtq_f32_u32(vld1q_u32(lines + k + 4 * h));
            float32x4_t q = vbslq_f32(vcgtq_f32(n, none), vdivq_f32(vld1q_f32(sum + k + 4 * h), n), vdupq_n_f32(unseen));
            u[h] = vaddq_f32(q, vdivq_f32(vmulq_n_f32(p[h], pull), vaddq_f32(one, n)));
        }
        float top = vmaxvq_f32(vmaxq_f32(u[0], u[1]));
        float32x4_t all = vdupq_n_f32(top);
        uint8x8_t is = vmovn_u16(vcombine_u16(vmovn_u32(vceqq_f32(u[0], all)), vmovn_u32(vceqq_f32(u[1], all))));
        uint first = k + (uint)__builtin_ctzll(vget_lane_u64(vreinterpret_u64_u8(is), 0)) / 8;
#else
        const __m256 p = _mm256_cvtph_ps(_mm_loadu_si128((const __m128i*)(share + k)));
        const __m256 n = _mm256_cvtepi32_ps(_mm256_loadu_si256((const __m256i*)(lines + k)));
        const __m256 q = _mm256_blendv_ps(_mm256_set1_ps(unseen), _mm256_div_ps(_mm256_loadu_ps(sum + k), n), _mm256_cmp_ps(n, _mm256_setzero_ps(), _CMP_GT_OQ));
        const __m256 u = _mm256_add_ps(q, _mm256_div_ps(_mm256_mul_ps(p, _mm256_set1_ps(pull)), _mm256_add_ps(_mm256_set1_ps(1.0f), n)));
        __m256 m = _mm256_max_ps(u, _mm256_permute_ps(u, 0xb1));
        m = _mm256_max_ps(m, _mm256_permute_ps(m, 0x4e));
        m = _mm256_max_ps(m, _mm256_permute2f128_ps(m, m, 1));
        float top = _mm256_cvtss_f32(m);
        uint first = k + (uint)__builtin_ctz((uint)_mm256_movemask_ps(_mm256_cmp_ps(u, m, _CMP_EQ_OQ)));
#endif
        at = top > best ? first : at;
        best = top > best ? top : best;
    }
    return at;
}
// the same where turns have prices: one by one, at the root only
static uint pick_priced(const ushort* share, const uint* lines, const float* sum, uint most, const std::vector<float>& price, float pull, float unseen) {
    float best = -FLT_MAX;
    uint at = 0;
    for (uint k = 0; k < most; k++) {
        float n = (float)lines[k], u = (lines[k] > 0 ? sum[k] / n : unseen) - (k < price.size() ? price[k] : 0.0f) + pull * from_half(share[k]) / (1.0f + n);
        if (u > best) {
            best = u;
            at = k;
        }
    }
    return at;
}

// what a pair of turns leads to, NULL: nothing yet
static inline uint* kid_of(Block* d, uint i, uint j) {
    if (d->size != 0) {
        Turns l = turns_of(d);
        uint* k = l.kid + i * l.room + j;
        return *k != 0 ? k : NULL;
    }
    if (i >= FIRST_TURNS || j >= FIRST_TURNS) return NULL;
    uint pair = (i | j << 2) << KID_TOP;
#if defined(__ARM_NEON)
    const uint32x4_t top = vdupq_n_u32(~0u << KID_TOP), is = vdupq_n_u32(pair);
    uint16x4_t lo = vmovn_u32(vceqq_u32(vandq_u32(vld1q_u32(d->kid), top), is)), hi = vmovn_u32(vceqq_u32(vandq_u32(vld1q_u32(d->kid + 4), top), is));
    uint64_t at = vget_lane_u64(vreinterpret_u64_u8(vmovn_u16(vcombine_u16(lo, hi))), 0);
    uint k = at != 0 ? (uint)__builtin_ctzll(at) / 8 : FIRST_KIDS;
#else
    const __m256i top = _mm256_set1_epi32((int)(~0u << KID_TOP));
    uint at = (uint)_mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpeq_epi32(_mm256_and_si256(_mm256_loadu_si256((const __m256i*)d->kid), top), _mm256_set1_epi32((int)pair))));
    uint k = at != 0 ? (uint)__builtin_ctz(at) : FIRST_KIDS;
#endif
    // (places not in use yet stand behind the others, whatever is in them)
    return k < d->kids ? d->kid + k : NULL;
}

// Position `at` moves to a block of size `size`. Lines on their way down follow it at once, the ones that wait when they end.
static uint grow(Tree& t, uint at, uint size) {
    Block* d = block(t, at);
    uint to = t.top, was = d->size, had = room_of(was);
    t.top += units_of(size);
    Block* e = block(t, to);
    memcpy((void*)e, (const void*)d, HEAD);
    e->size = size & 15;
    e->kids = 0;
    Turns l = turns_of(e);
    memset((void*)l.lines, 0, (char*)(l.kid + (size_t)l.room * l.room) - (char*)l.lines);
    for (uint x = 0; x < 2; x++) {
        ushort* share = l.share + x * l.room;
        uint len = d->len[x], have = std::min(had, len);
        if (was == 0) {
            for (uint k = 0; k < have; k++) {
                share[k] = d->share[x][k];
                l.lines[x * l.room + k] = d->lines[x][k];
                l.sum[x * l.room + k] = d->sum[x][k];
            }
        } else {
            Turns o = turns_of(d);
            memcpy(share, o.share + x * o.room, have * sizeof *share);
            memcpy(l.lines + x * l.room, o.lines + x * o.room, have * sizeof *l.lines);
            memcpy(l.sum + x * l.room, o.sum + x * o.room, have * sizeof *l.sum);
        }
        const GAct* rest = t.lists + t.list[d->id][x];
        for (uint k = have; k < l.room; k++) share[k] = to_half(k < len ? rest[k].prior : NO_TURN);
    }
    if (was == 0) {
        for (uint k = 0; k < d->kids; k++) {
            uint pair = d->kid[k] >> KID_TOP;
            l.kid[(pair & 3) * l.room + (pair >> 2)] = d->kid[k] & (KID_AT | KID_SHUT);
        }
    } else {
        Turns o = turns_of(d);
        for (uint i = 0; i < o.room; i++) memcpy(l.kid + i * l.room, o.kid + i * o.room, o.room * sizeof *l.kid);
    }
    if (at == t.root) {
        t.root = to;
    } else {
        Block* u = block(t, now_at(t, d->up));
        uint* k = kid_of(u, d->tag & 0xffff, d->tag >> 16);
        *k = (*k & ~KID_AT & (u->size == 0 ? ~0u : KID_SHUT)) | to | (u->size == 0 ? 0 : size << KID_TOP);
    }
    d->state = MOVED;
    d->tag = to;
    for (uint slot : t.walk) {
        Line& l = t.line[slot];
        if (l.at == at) l.at = to;
        for (uint k = 0; k < l.len; k++)
            if (l.step[k].at == at) l.step[k].at = to;
    }
    return to;
}
// Whether a block has to grow before the next pick: the next turn of a list has to be in it.
static inline bool outgrown(const Block* d) {
    uint room = room_of(d->size);
    return (d->tried[0] >= room && d->len[0] > room) || (d->tried[1] >= room && d->len[1] > room) || (d->size == 0 && d->n >= SMALL_LINES);
}
// A new position, which a pair of turns leads to from block `up` (0: the first one). `line`: who waits for it. Returns its block. (`up` may have to grow for it.)
static uint add_position(Tree& t, uint up, uint i, uint j, uint line) {
    uint id = t.count++;
    if (up != 0) {
        Block* u = block(t, up);
        if (u->size == 0 && u->kids == FIRST_KIDS) u = block(t, up = grow(t, up, 1));
        uint at = t.top;
        if (u->size == 0) {
            u->kid[u->kids] = at | KID_SHUT | (i | j << 2) << KID_TOP;
            u->kids++;
        } else {
            Turns l = turns_of(u);
            l.kid[i * l.room + j] = at | KID_SHUT;
        }
        t.wanted.push_back({id, u->id, {(ushort)i, (ushort)j}});
    } else {
        t.wanted.push_back({id, NONE, {0, 0}});
    }
    uint at = t.top++;
    Block* d = block(t, at);
    memset((void*)d, 0, HEAD);
    d->id = id;
    d->up = up;
    d->tag = line + 1;
    t.home[id] = at;
    t.told.asked++;
    return at;
}
static inline void enter(Tree& t, Line& l, uint at, uint size) {
    l.at = at;
    const char* p = (const char*)block(t, at);
    ask_for_unit(p);
    if (size != 0)
        for (uint k = 1; k < 4; k++) ask_for_unit(p + k * UNIT);
}

// a position that no more lines may wait below, as half of its lines do
static inline bool crowded(const Block* d) { return d->weave >= 1 + (d->n - d->weave); }

// With Start::PAIRS: the pair for the next line. Those whose position is away or crowded are passed over until the next answers. NONE: there is none for now.
static uint next_pair(const Tree& t) {
    uint at = NONE, fewest = t.floor;
    Block* r = block(t, t.root);
    for (uint pair : t.pairs) {
        const uint* k = kid_of(r, pair >> 16, pair & 0xffff);
        uint n = 0;
        if (k != NULL) {
            const Block* d = block(t, *k & KID_AT);
            if ((*k & KID_SHUT) != 0 || crowded(d)) continue;
            n = 1 + d->n;
        }
        if (n < fewest) {
            fewest = n;
            at = pair;
        }
    }
    return at;
}
// With Start::TURN: the other fighter's turn for the next lines, the one furthest behind its share.
static uint next_reply(Tree& t, uint many) {
    double best = -DBL_MAX;
    uint at = 0;
    t.begun += many;
    for (uint i = 0; i < t.odds.size(); i++) {
        double behind = t.odds[i] * (double)t.begun - (double)t.sent[i];
        if (t.odds[i] > 0.0 && behind > best) {
            best = behind;
            at = i;
        }
    }
    t.sent[at] += many;
    return at;
}
// a line leaves the root, if one may
static bool begin(Tree& t) {
    // (those that wait for room end as well: no more begin than there are to be)
    uint many = t.alone ? 1 : std::max(std::min(TOGETHER, block(t, t.root)->n / HEAVY), 1u), on = t.waiting + t.walking, all = t.told.lines + on + t.on_hold;
    size_t kept = t.walking - t.walk.size();  // (room for the lines that go down as part of another one)
    if (t.start == Start::PAIRS) {
        // (one at a time from the root on, so that each knows which pair the one before it took)
        for (uint slot : t.walk)
            if (t.line[slot].len == 0) return false;
        if (next_pair(t) == NONE) return false;
        many = 1;
    }
    if (on + many > t.rules.waiting || all + many > t.goal || t.idle.size() < kept + many) many = 1;
    if (on >= t.rules.waiting || t.tired >= TIRED || t.on_hold >= MOST_HELD * t.rules.waiting || t.idle.size() <= kept || all >= t.goal) return false;
    uint slot = t.idle.back();
    t.idle.pop_back();
    Line& l = t.line[slot];
    l.len = l.woven = 0;
    l.many = many;
    l.held = false;
    enter(t, l, t.root, 1);
    t.walk.push_back(slot);
    t.walking += many;
    t.told.walks += many;
    return true;
}
// whether there may be room now where a line found none
static inline bool has_room(const Tree& t, const Held& h) {
    if (h.at == NONE) return true;
    const Block* d = block(t, now_at(t, h.at));
    return h.below ? !crowded(d) : (d->result | d->len[0]) != 0;
}
// The line that has waited the longest of those that have room now goes on, when answers have come since it last tried.
static bool go_on(Tree& t) {
    if (t.waiting + t.walking >= t.rules.waiting) return false;
    for (; t.again > 0; t.again--) {
        Held h = t.held.front();
        if (t.held.size() > 8 && t.held[8].at != NONE) ask_for_unit(block(t, t.held[8].at));
        if (!has_room(t, h)) {
            t.held.pop_front();
            t.held.push_back(h);
            continue;
        }
        Line& l = t.line[h.line];
        if (t.idle.size() + t.walk.size() + 1 < t.walking + l.many) return false;
        t.held.pop_front();
        t.again--;
        t.on_hold -= l.many;
        // (the blocks may have moved while it waited)
        if (l.len > 0) l.step[l.len - 1].at = now_at(t, l.step[l.len - 1].at);
        l.at = now_at(t, l.at);
        enter(t, l, l.at, block(t, l.at)->size);
        t.walk.push_back(h.line);
        t.walking += l.many;
        return true;
    }
    return false;
}
// Half of the lines that go down as one stay where they are, and pick after the others.
static void split(Tree& t, Line& l) {
    uint slot = t.idle.back();
    t.idle.pop_back();
    Line& o = t.line[slot];
    o.len = l.len;
    o.at = l.at;
    o.many = l.many / 2;
    o.woven = l.woven;
    o.held = l.held;
    l.many -= o.many;
    std::copy(l.step, l.step + l.len, o.step);
    t.walk.push_back(slot);
}

enum End { ON, DONE, WAITS, NO_ROOM };
// On to where the last pair of turns of the line leads from block `at`. `to`: what is there, 0 nothing yet.
static inline End there(Tree& t, uint slot, uint at, uint to, uint size, float& v) {
    Line& l = t.line[slot];
    t.no_room = {slot, to != 0 ? to & KID_AT : NONE, false};
    if (to == 0) {
        if (full(t)) return NO_ROOM;
        const Step& s = l.step[l.len - 1];
        add_position(t, at, s.turn[0], s.turn[1], slot);
        return WAITS;
    }
    if ((to & KID_SHUT) != 0) {
        // its answer is not there, or the game is over there
        const Block* k = block(t, to & KID_AT);
        if (k->result == 0) return NO_ROOM;
        v = k->v;
        return DONE;
    }
    enter(t, l, to & KID_AT, size);
    return ON;
}
// The turns are picked: the line counts there, and goes where they lead. `LARGE`: whether the block is.
template <bool LARGE> static inline End take(Tree& t, uint slot, Block* d, uint i, uint j, float unseen0, float unseen1, float& v) {
    Line& l = t.line[slot];
    uint len = l.len, room = 0;
    uint *n0 = NULL, *n1 = NULL;
    float *w0, *w1;
    uint a, b;  // lines that took these turns before
    if constexpr (LARGE) {
        Turns s = turns_of(d);
        room = s.room;
        n0 = s.lines + i;
        n1 = s.lines + room + j;
        w0 = s.sum + i;
        w1 = s.sum + room + j;
        a = *n0;
        b = *n1;
    } else {
        w0 = &d->sum[0][i];
        w1 = &d->sum[1][j];
        a = d->lines[0][i];
        b = d->lines[1][j];
    }
    const uint* kid = kid_of(d, i, j);
    uint to = kid != NULL ? *kid : 0;
    bool leads = kid != NULL && (to & KID_SHUT) == 0;
    while (l.many > 1 && !(leads && std::min(a, b) >= HEAVY * l.many && len + 1 < DEPTH)) {
        if (t.start == Start::TURN && l.at == t.root) {
            // (the others ask again)
            t.sent[t.given_by == 0 ? j : i] -= l.many / 2;
            t.begun -= l.many / 2;
        }
        split(t, l);
    }
    uint many = l.many;
    // the line counts with its turns' averages until it knows more
    float qa = t.alone ? 0.0f : (a > 0 ? *w0 / (float)a : unseen0), qb = t.alone ? 0.0f : (b > 0 ? *w1 / (float)b : unseen1);
    l.step[len] = {l.at, {(ushort)i, (ushort)j}, qa, qb};
    l.len = len + 1;
    d->n += many;
    if constexpr (LARGE) {
        *n0 += many;
        *n1 += many;
    } else {
        d->lines[0][i] += (ushort)many;
        d->lines[1][j] += (ushort)many;
    }
    add(t, d->w, qa * (float)many);
    add(t, *w0, qa * (float)many);
    add(t, *w1, qb * (float)many);
    d->tried[0] = (unsigned char)std::max((uint)d->tried[0], i + 1);
    d->tried[1] = (unsigned char)std::max((uint)d->tried[1], j + 1);
    // (without room for a larger block its further turns wait until the store was moved together)
    if (outgrown(d) && t.top + units_of(d->size + 1u) <= t.room) grow(t, l.at, d->size + 1u);
    return there(t, slot, l.step[len].at, to, LARGE ? to >> KID_TOP : 0, v);
}
// One position on. `v`: the result, when the line is done.
static inline End step_on(Tree& t, uint slot, float& v) {
    Line& l = t.line[slot];
    Block* d = block(t, l.at);
    if (l.len > 0 && l.step[l.len - 1].at == l.at) {
        // (it waited here after it had picked its turns)
        const Step& s = l.step[l.len - 1];
        const uint* kid = kid_of(d, s.turn[0], s.turn[1]);
        return there(t, slot, l.at, kid != NULL ? *kid : 0, kid != NULL && d->size != 0 ? *kid >> KID_TOP : 0, v);
    }
    while (l.many > 1 && d->n < HEAVY * l.many) split(t, l);
    if (l.len > 0) {
        if (l.len >= DEPTH) {
            v = d->v;
            return DONE;
        }
        // (now it knows what the pair of turns it took is worth, not only each of them)
        if (!t.alone) {
            float m = (d->v + d->w) / (float)(1 + d->n);
            Step& s = l.step[l.len - 1];
            count_as(t, block(t, s.at), s, m, -m, (float)l.many);
        }
        if (crowded(d)) {
            t.no_room = {slot, l.at, true};
            return NO_ROOM;
        }
    }
    float pull = t.rules.pull * sqrtf((float)(d->n > 0 ? d->n : 1)), unseen0 = d->v - t.rules.unseen, unseen1 = -d->v - t.rules.unseen;
    uint i, j;
    if (d->size == 0) {
        pick_small(d, pull, unseen0, unseen1, i, j);
        return take<false>(t, slot, d, i, j, unseen0, unseen1, v);
    }
    bool root = l.at == t.root;
    if (root && t.start == Start::PAIRS) {
        uint pair = next_pair(t);
        if (pair == NONE) {
            t.no_room = {slot, NONE, false};
            return NO_ROOM;
        }
        i = pair >> 16;
        j = pair & 0xffff;
    } else if (root && t.start == Start::TURN) {
        i = t.given_by == 0 ? t.given : next_reply(t, l.many);
        j = t.given_by == 0 ? next_reply(t, l.many) : t.given;
    } else {
        Turns s = turns_of(d);
        uint turn[2];
        for (uint x = 0; x < 2; x++) {
            uint from = x * s.room, most = std::min({d->tried[x] + 1u, (uint)d->len[x], s.room});
            float unseen = x == 0 ? unseen0 : unseen1;
            turn[x] = root && !t.price[x].empty() ? pick_priced(s.share + from, s.lines + from, s.sum + from, d->len[x], t.price[x], pull, unseen)
                                                  : pick_large(s.share + from, s.lines + from, s.sum + from, most, pull, unseen);
        }
        i = turn[0];
        j = turn[1];
    }
    return take<true>(t, slot, d, i, j, unseen0, unseen1, v);
}
// a line has its result `v`: every position on its way counts it. `waited`: 1 when it waited for an answer, else 0
static inline void count(Tree& t, Line& l, float v, uint waited) {
    for (uint k = l.len; k-- > 0;) {
        Step& s = l.step[k];
        Block* d = block(t, s.at = now_at(t, s.at));
        count_as(t, d, s, v, -v, 1.0f);
        d->weave -= (ushort)waited;
    }
    t.told.lines++;
    t.told.deep = std::max(t.told.deep, l.len);
}
static void end(Tree& t, uint slot, End how, float v) {
    Line& l = t.line[slot];
    if (how == DONE) {
        for (uint k = 0; k < l.woven; k++) block(t, now_at(t, l.step[k].at))->weave -= (ushort)l.many;
    } else {
        for (; l.woven < l.len; l.woven++) block(t, now_at(t, l.step[l.woven].at))->weave += (ushort)l.many;
    }
    if (how == NO_ROOM) {
        t.told.held += !l.held;
        t.tired += !l.held;
        l.held = true;
        t.held.push_back(t.no_room);
        t.on_hold += l.many;
        return;
    }
    t.tired = 0;
    if (how == DONE) {
        count(t, l, v, 0);
        t.told.at_once++;
        t.idle.push_back(slot);
        return;
    }
    t.waiting++;
}
// Lines go down until `lines` have ended or waiting, or nothing can be done before the next answers. Returns how many did.
static int walk(Tree& t, int lines) {
    int ended = 0;
    while (ended < lines) {
        while (t.walk.size() < t.walkers && (go_on(t) || begin(t))) {}
        if (t.walk.empty()) break;
        for (size_t k = 0; k < t.walk.size();) {
            uint slot = t.walk[k];
            float v = 0.0f;
            End how = step_on(t, slot, v);
            if (how == ON) {
                k++;
                continue;
            }
            t.walking -= t.line[slot].many;
            end(t, slot, how, v);
            ended++;
            // the next line takes its place, and goes on when the others have
            t.walk[k] = t.walk.back();
            t.walk.pop_back();
            if (t.walk.size() < t.walkers && (go_on(t) || begin(t))) std::swap(t.walk[k++], t.walk.back());
        }
    }
    return ended;
}
// The lines that wait for room are given up and take their visits back: at the end of a search, and before the tree is moved together or its root moves on.
static void drop(Tree& t) {
    for (const Held& h : t.held) {
        uint slot = h.line;
        Line& l = t.line[slot];
        for (uint k = 0; k < l.len; k++) {
            Step& s = l.step[k];
            Block* d = block(t, s.at = now_at(t, s.at));
            count_as(t, d, s, 0.0f, 0.0f, (float)l.many);
            d->n -= l.many;
            d->weave -= (ushort)l.many;
            if (d->size == 0) {
                d->lines[0][s.turn[0]] -= (ushort)l.many;
                d->lines[1][s.turn[1]] -= (ushort)l.many;
            } else {
                Turns o = turns_of(d);
                o.lines[s.turn[0]] -= l.many;
                o.lines[o.room + s.turn[1]] -= l.many;
            }
        }
        t.idle.push_back(slot);
    }
    t.held.clear();
    t.again = t.on_hold = t.tired = 0;
}

// The root always has a larger block, with room for all of its turns, and its lists are its own (`ROOT_LIST`), so that turns can be added and shares changed.
static void make_root(Tree& t, uint at) {
    Block* d = block(t, at);
    for (uint x = 0; x < 2; x++) {
        uint from = t.list[d->id][x];
        if (from != ROOT_LIST(x)) memmove((void*)(t.lists + ROOT_LIST(x)), (const void*)(t.lists + from), d->len[x] * sizeof(GAct));
        t.list[d->id][x] = ROOT_LIST(x);
    }
    uint most = std::max(d->len[0], d->len[1]), size = std::max((uint)d->size, 1u);
    while (room_of(size) < most) size++;
    t.root = at;
    if (size != d->size) grow(t, at, size);
}

// The position that a pair of the root's turns leads to is the root from now on. false, and nothing changed: it is not in the tree, or the game ends there.
static bool advance(Tree& t, uint i, uint j) {
    const uint* k = kid_of(block(t, t.root), i, j);
    if (k == NULL || (*k & KID_SHUT) != 0) return false;
    make_root(t, *k & KID_AT);
    for (uint x = 0; x < 2; x++) t.price[x].clear();
    return true;
}
// One of the root's lists, with the lines and results of each turn. Returns its length.
static uint root_list(const Tree& t, uint x, GAct* out) {
    Block* d = block(t, t.root);
    Turns l = turns_of(d);
    for (uint k = 0; k < d->len[x]; k++) {
        const GAct& a = t.lists[ROOT_LIST(x) + k];
        out[k] = {a.code, a.prior, l.lines[x * l.room + k], l.sum[x * l.room + k]};
    }
    return d->len[x];
}
// The same list with other shares, and with more turns at its end if it is longer. No line may be on its way.
static void set_root_list(Tree& t, uint x, const GAct* list, uint len) {
    Block* d = block(t, t.root);
    bool all = len > d->len[x];  // (added turns do not stand by their share, nor do those of a list with some ruled out: every one is looked at)
    uint size = d->size;
    while (room_of(size) < len) size++;
    if (size != d->size) d = block(t, grow(t, t.root, size));
    Turns l = turns_of(d);
    for (uint k = 0; k < len; k++) {
        t.lists[ROOT_LIST(x) + k] = {list[k].code, list[k].prior, 0, 0.0f};
        l.share[x * l.room + k] = to_half(list[k].prior);
        l.lines[x * l.room + k] = list[k].n;
        l.sum[x * l.room + k] = list[k].w;
        all |= list[k].prior < 0.0f;
    }
    d->len[x] = (unsigned char)len;
    if (all) d->tried[x] = (unsigned char)len;
}
// Every line from now on begins with turn `turn` of fighter `x`, and the other's turns come in the shares they have at the root now.
static void begin_with(Tree& t, uint x, uint turn) {
    Block* d = block(t, t.root);
    Turns l = turns_of(d);
    t.start = Start::TURN;
    t.given_by = x;
    t.given = turn;
    t.begun = 0;
    t.odds.resize(d->len[1 - x]);
    t.sent.assign(d->len[1 - x], 0);
    for (uint k = 0; k < t.odds.size(); k++) t.odds[k] = (double)l.lines[(1 - x) * l.room + k] / (double)std::max(d->n, 1u);
}

// The tree moves together at the front of the stores. What stays is the root and those positions under it that the most lines went on from, no more than
// `most`; with `x` 0 or 1 only what lies under that fighter's turn `turn`. The turns that led to a position that goes keep its lines and results.
// Nothing may be out and no line on its way. false: there is no room for them.
static bool keep(Tree& t, uint most, int x, uint turn) {
    struct Stays { uint at, up, pair; };  // its block; the place of the position before it on the list; the pair of turns between them
    std::vector<Stays> stay{{t.root, 0, 0}};
    std::vector<uint> with(1 << 12);      // how many positions have so many lines, or more at the last place
    const uint many = (uint)with.size() - 1;
    for (uint k = 0; k < stay.size(); k++) {
        if (k + 8 < stay.size()) __builtin_prefetch(block(t, stay[k + 8].at), 0, 3);
        const Block* d = block(t, stay[k].at);
        with[std::min(d->n, many)]++;
        auto add = [&](uint kid, uint i, uint j) {
            if (k > 0 || x < 0 || (x == 0 ? i : j) == turn) stay.push_back({kid & KID_AT, k, i | j << 16});
        };
        if (d->size == 0) {
            for (uint c = 0; c < d->kids; c++) add(d->kid[c], d->kid[c] >> KID_TOP & 3, d->kid[c] >> (KID_TOP + 2));
        } else {
            Turns l = turns_of((Block*)d);
            for (uint i = 0; i < std::min((uint)d->len[0], l.room); i++)
                for (uint j = 0; j < std::min((uint)d->len[1], l.room); j++)
                    if (l.kid[i * l.room + j] != 0) add(l.kid[i * l.room + j], i, j);
        }
    }
    // (a position has at least as many lines as the ones after it, so the way to one that stays, stays)
    uint least = many + 1;
    for (uint sum = 0; least > 0 && (sum += with[least - 1]) <= most; least--) {}
    std::vector<uint> place(stay.size());
    uint n = 0;
    for (uint k = 0; k < stay.size(); k++) {
        if (k > 0 && block(t, stay[k].at)->n < least) continue;
        place[k] = n;
        stay[n++] = {stay[k].at, place[stay[k].up], stay[k].pair};
    }
    // They are put together elsewhere first, so that it does not matter where they lay and where they go.
    std::vector<uint> at(n);
    uint units = 1, turns = 0;
    for (uint k = 0; k < n; k++) {
        const Block* d = block(t, stay[k].at);
        at[k] = units;
        units += units_of(d->size);
        if (k > 0) turns += list_room(d->len[0]) + list_room(d->len[1]);
    }
    std::unique_ptr<char, void (*)(void*)> blocks{(char*)aligned_alloc(UNIT, (size_t)units * UNIT), std::free};
    std::vector<GPos> positions(n);
    std::vector<GAct> lists(turns);
    std::vector<uint> id(n);
    auto moved = [&](uint k) { return (Block*)(blocks.get() + (size_t)at[k] * UNIT); };
    uint end = 0;
    for (uint k = 0; k < n; k++) {
        if (k + 8 < n) {
            const Block* d = block(t, stay[k + 8].at);
            __builtin_prefetch(t.pos + d->id, 0, 3);
            for (uint y = 0; y < 2; y++)
                for (uint b = 0; b < d->len[y]; b += UNIT / sizeof(GAct)) __builtin_prefetch(t.lists + t.list[d->id][y] + b, 0, 3);
        }
        const Block* d = block(t, stay[k].at);
        Block* e = moved(k);
        memcpy((void*)e, (const void*)d, (size_t)units_of(d->size) * UNIT);
        id[k] = d->id;
        positions[k] = t.pos[d->id];
        for (uint y = 0; y < 2 && k > 0; y++) {
            std::copy_n(t.lists + t.list[d->id][y], d->len[y], lists.data() + end);
            end += list_room(d->len[y]);
        }
        // (it is written anew what each leads to)
        e->id = k;
        e->up = 0;
        if (e->size == 0) {
            e->kids = 0;
        } else {
            Turns l = turns_of(e);
            memset((void*)l.kid, 0, (size_t)l.room * l.room * sizeof *l.kid);
        }
        if (k == 0) continue;
        uint i = stay[k].pair & 0xffff, j = stay[k].pair >> 16, shut = e->result != 0 ? KID_SHUT : 0;
        Block* u = moved(stay[k].up);
        e->up = at[stay[k].up];
        e->tag = stay[k].pair;
        if (u->size == 0) {
            u->kid[u->kids] = at[k] | shut | (i | j << 2) << KID_TOP;
            u->kids++;
        } else {
            Turns l = turns_of(u);
            l.kid[i * l.room + j] = at[k] | shut | (uint)e->size << KID_TOP;
        }
    }
    memcpy(t.memory.get() + UNIT, blocks.get() + UNIT, (size_t)(units - 1) * UNIT);
    std::copy(positions.begin(), positions.end(), t.pos);
    // (every part of the store of lists gets as much)
    for (uint p = 0; p < PARTS; p++) t.tops[p] = p == 0 ? LIST0 : p * t.part;
    end = 0;
    for (uint k = 0; k < n; k++) {
        const Block* d = block(t, at[k]);
        t.home[k] = at[k];
        for (uint y = 0; y < 2; y++) {
            if (k == 0) {
                t.list[k][y] = ROOT_LIST(y);
                continue;
            }
            uint p = std::min(end / (turns / PARTS + 1), (uint)PARTS - 1);
            std::copy_n(lists.data() + end, d->len[y], t.lists + t.tops[p]);
            t.list[k][y] = t.tops[p];
            t.tops[p] += list_room(d->len[y]);
            end += list_room(d->len[y]);
        }
    }
    t.root = at[0];
    t.top = units;
    t.count = t.answered = n;
    return !full(t);
}

// The answers of a batch, `wanted` as it was handed over. They may come in two parts: first the values, which is all that the waiting lines need, then the
// lists of turns. Between the two no line goes on from there.
static void settle(Tree& t, const GAsk* asks, const GGot* got, uint n, bool values, bool lists) {
    t.again = (uint)t.held.size();
    t.tired = 0;
    if (lists) t.answered += n;
    for (uint i = 0; i < n; i++) {
        // (which lines end here and where they went is known: their memory is asked for a few answers ahead)
        if (i + 12 < n) {
            ask_for_unit(block(t, t.home[asks[i + 12].id]));
            ask_for(got + i + 12);
        }
        if (i + 8 < n && values) {
            const Block* d = block(t, t.home[asks[i + 8].id]);
            if (d->tag != 0) {
                ask_for_unit(t.line.data() + d->tag - 1);
                ask_for_unit((const char*)(t.line.data() + d->tag - 1) + UNIT);
            }
        }
        if (i + 6 < n && lists) {
            ask_for(t.lists + got[i + 6].acts[0]);
            ask_for(t.lists + got[i + 6].acts[1]);
        }
        if (i + 4 < n && values) {
            const Block* d = block(t, t.home[asks[i + 4].id]);
            if (d->tag != 0) {
                const Line& l = t.line[d->tag - 1];
                for (uint k = 1; k < l.len; k++) ask_for_unit(block(t, l.step[k].at));
            }
        }
        uint at = t.home[asks[i].id];
        Block* d = block(t, at);
        const GGot& g = got[i];
        uint line = d->state == AWAY ? d->tag : 0;
        if (values) {
            if (g.result & 256) t.told.bad++;
            d->result = g.result & 3;
            d->v = d->result != 0 ? outcome_of(d->result) : g.v;
            d->state = HERE;
            d->tag = 0;
            if (line != 0) {
                Line& l = t.line[line - 1];
                const Step& s = l.step[l.len - 1];
                d->tag = s.turn[0] | (uint)s.turn[1] << 16;
                count(t, l, d->v, 1);
                t.waiting--;
                t.idle.push_back(line - 1);
            }
        }
        if (!lists || d->result != 0) continue;
        for (uint x = 0; x < 2; x++) {
            uint p = std::min(g.acts[x] / t.part, (uint)PARTS - 1);
            t.tops[p] = std::max(t.tops[p], g.acts[x] + g.len[x]);
            t.list[d->id][x] = g.acts[x];
            d->len[x] = (unsigned char)std::min(g.len[x], 255u);
            first_shares(t.lists + g.acts[x], d->len[x], d->share[x]);
        }
        memset((void*)d->lines, 0, sizeof d->lines + sizeof d->sum);
        if (d->up == 0) {
            make_root(t, at);
        } else {
            *kid_of(block(t, d->up = now_at(t, d->up)), d->tag & 0xffff, d->tag >> 16) &= ~KID_SHUT;
        }
    }
}
// The next batch, at most `most` positions. Returns how many.
static uint batch(Tree& t, GAsk* out, uint most) {
    uint n = std::min((uint)t.wanted.size(), most);
    for (uint i = 0; i < n; i++) {
        if (i + 16 < n) ask_for(t.list.data() + t.wanted[i + 16].from);
        if (i + 8 < n && t.wanted[i + 8].from != NONE)
            for (uint x = 0; x < 2; x++) __builtin_prefetch(t.lists + t.list[t.wanted[i + 8].from][x] + t.wanted[i + 8].turn[x], 0, 3);
        const Wanted& w = t.wanted[i];
        out[i] = {w.id, w.from, {0, 0}};
        for (uint x = 0; x < 2 && w.from != NONE; x++) out[i].code[x] = t.lists[t.list[w.from][x] + w.turn[x]].code;
    }
    t.wanted.erase(t.wanted.begin(), t.wanted.begin() + n);
    return n;
}
// A new tree: the first position is the chip's number 0, and its answer is the first thing wanted.
static void plant(Tree& t) {
    t.top = 1;  // (0 says "nothing")
    t.count = t.answered = t.waiting = t.walking = t.tired = t.again = t.on_hold = 0;
    for (uint p = 0; p < PARTS; p++) t.tops[p] = p == 0 ? LIST0 : p * t.part;
    t.walk.clear();
    t.held.clear();
    t.wanted.clear();
    t.idle.clear();
    for (uint i = 0; i < t.line.size(); i++) t.idle.push_back(i);
    t.start = Start::FREE;
    t.told = Told{};
    t.root = add_position(t, 0, 0, 0, NONE);
    t.told.asked = 0;
}
static std::unique_ptr<Tree> make(const Rules& rules, GPos* pos, GAct* lists) {
    std::unique_ptr<Tree> t(new Tree());
    t->rules = rules;
    t->alone = rules.waiting == 1;
    t->walkers = t->alone ? 1 : WALKERS;
    t->pos = pos;
    t->lists = lists;
    // (memory that is never touched costs nothing: the larger blocks take a fifth of a unit a position as a rule)
    t->room = std::min(2 * rules.positions + 8 * units_of(MOST_SIZE), KID_AT);
    void* p = NULL;
    if (posix_memalign(&p, 1 << 14, (size_t)t->room * UNIT) != 0) return NULL;
    t->memory.reset((char*)p);
    t->home.resize(rules.positions);
    t->list.resize(rules.positions);
    t->part = PART_LEN(rules.turns);
    t->line.resize((1 + MOST_HELD) * rules.waiting + TIRED + 64 + t->walkers);
    t->goal = ~0u;
    t->dice = 1;
    plant(*t);
    return t;
}
}  // namespace lines
