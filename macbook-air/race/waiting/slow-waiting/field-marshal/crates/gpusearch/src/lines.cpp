// The search's loop (`lines.h`) for the rest of the library.
#include <cfloat>
#include <cstdlib>
#include <memory>
#include "cpu.h"
#include "lines.h"
using lines::Tree;
extern "C" {
Tree* gs_lines(const lines::Rules* rules, GPos* pos, GAct* lists) { return lines::make(*rules, pos, lists).release(); }
void gs_lines_close(Tree* t) { delete t; }
void gs_lines_plant(Tree* t) { lines::plant(*t); }
int gs_lines_walk(Tree* t, int many) { return lines::walk(*t, many); }
// the lines on their way go to their end, no new ones start
void gs_lines_finish(Tree* t) {
    uint most = t->rules.waiting;
    t->rules.waiting = 0;
    while (!t->walk.empty()) lines::walk(*t, 1);
    t->rules.waiting = most;
}
// (see `lines::drop`)
void gs_lines_drop(Tree* t) { lines::drop(*t); }
// no more than so many lines, counted from the planting
void gs_lines_goal(Tree* t, unsigned goal) { t->goal = goal; }
unsigned gs_lines_wanted(const Tree* t) { return (unsigned)t->wanted.size(); }
unsigned gs_lines_batch(Tree* t, GAsk* out, unsigned most) { return lines::batch(*t, out, most); }
void gs_lines_settle(Tree* t, const GAsk* asks, const GGot* got, unsigned n, bool values, bool lists) { lines::settle(*t, asks, got, n, values, lists); }
bool gs_lines_full(const Tree* t) { return lines::full(*t); }
void gs_lines_told(const Tree* t, lines::Told* out, unsigned* positions, unsigned* waiting) {
    *out = t->told;
    *positions = t->count;
    *waiting = t->waiting;
}
// position number `id`: its lines, their results, its value and how the game ended there
void gs_lines_at(const Tree* t, unsigned id, unsigned* n, float* w, float* v, unsigned* result, unsigned* from) {
    const lines::Block* d = lines::block(*t, lines::now_at(*t, t->home[id]));
    *n = d->n;
    *w = d->w;
    *v = d->v;
    *result = d->result;
    *from = d->up == 0 ? NONE : lines::block(*t, lines::now_at(*t, d->up))->id;
}
unsigned gs_lines_root(const Tree* t) { return lines::block(*t, t->root)->id; }
// (see `lines::advance`)
bool gs_lines_advance(Tree* t, unsigned i, unsigned j) { return lines::advance(*t, i, j); }
// (see `lines::keep`) `ends`: where the next lists of each part of the chip's store go
bool gs_lines_keep(Tree* t, unsigned most, int x, unsigned turn, unsigned* ends) {
    bool room = lines::keep(*t, most, x, turn);
    std::copy_n(t->tops, PARTS, ends);
    return room;
}
// positions there is still room for, going by the lists that those in the tree have
unsigned gs_lines_room(const Tree* t) { return lines::room_left(*t); }
unsigned gs_lines_root_list(const Tree* t, unsigned x, GAct* out) { return lines::root_list(*t, x, out); }
void gs_lines_set_root_list(Tree* t, unsigned x, const GAct* list, unsigned len) { lines::set_root_list(*t, x, list, len); }
// what each of a fighter's turns at the root costs; none: nothing
void gs_lines_price(Tree* t, unsigned x, const float* price, unsigned n) { t->price[x].assign(price, price + n); }
// how lines leave the root from now on: by the picking rule, with turn `turn` of fighter `x`, or with the given pairs until each has `floor` lines
void gs_lines_begin(Tree* t) { t->start = lines::Start::FREE; }
void gs_lines_begin_with(Tree* t, unsigned x, unsigned turn) { lines::begin_with(*t, x, turn); }
void gs_lines_begin_pairs(Tree* t, const unsigned* pairs, unsigned n, unsigned floor) {
    t->start = lines::Start::PAIRS;
    t->pairs.assign(pairs, pairs + n);
    t->floor = floor;
}
// The number of the position that a pair of the root's turns leads to. NONE: it is not there yet, or the game ends there.
unsigned gs_lines_child(const Tree* t, unsigned i, unsigned j) {
    const unsigned* k = lines::kid_of(lines::block(*t, t->root), i, j);
    return k == NULL || (*k & lines::KID_SHUT) != 0 ? NONE : lines::block(*t, *k & lines::KID_AT)->id;
}
}
