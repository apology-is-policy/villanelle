/* A C caller of `cells/to_a_caller.rails`: it lends cells to defined
   controls as the addresses of the values they hold, and reads there what
   the openings of the controls wrote. */
#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>

int main(void) {
    /* A cell of an integer is the integer, lent by its address. */
    uint64_t balance = 40;
    uint64_t *again = &balance;
    assert(vn2_call_add(&balance, 2) == VN2_ADD_DONE);
    assert(balance == 42);
    /* Two borrows of one cell are one address. */
    assert(vn2_call_add(again, 8) == VN2_ADD_DONE);
    assert(balance == 50);

    /* A struct is given back with its cells where its fields are. */
    vn2_struct_account a;
    assert(vn2_call_made(7, 3, &a) == VN2_MADE_MADE);
    assert(a.balance == 7 && a.live == 1 && a.owner == 3);
    assert(a.moves.len == 1 && ((const uint32_t *)a.moves.data)[0] == 7);

    /* A control that is lent the struct opens three of its cells: it reads
       one, appends to the vector of the second, and lends the third on. */
    uint64_t count = 0;
    assert(vn2_call_record(&a, 5, &count) == VN2_RECORD_DONE);
    assert(count == 2 && a.balance == 12 && a.owner == 3);
    assert(a.moves.len == 2 && ((const uint32_t *)a.moves.data)[1] == 5);
    assert(vn2_call_record(&a, 30, &count) == VN2_RECORD_DONE);
    assert(count == 3 && a.balance == 42 && a.moves.len == 3);

    /* What one call wrote in a cell, the next reads. */
    assert(vn2_call_close(&a) == VN2_CLOSE_DONE);
    assert(a.live == 0);
    count = 99;
    assert(vn2_call_record(&a, 9, &count) == VN2_RECORD_CLOSED);
    assert(count == 99 && a.balance == 42 && a.moves.len == 3);

    /* The struct is consumed for the contents of its cells. */
    uint64_t left = 0;
    vn2_vec moves;
    assert(vn2_call_spent(&a, &left, &moves) == VN2_SPENT_LEFT);
    assert(left == 42 && moves.len == 3);
    assert(((const uint32_t *)moves.data)[2] == 30);
    free(vn2_vec_storage(&moves, sizeof(uint32_t)));

    /* A struct in a cell is where the field is, a map in a cell is the map,
       and the value of a map that is a cell is read as what it holds. */
    vn2_struct_vault v;
    uint32_t inside = 0, n = 0;
    uint64_t entries = 0;
    assert(vn2_call_vaulted(4, &v) == VN2_VAULTED_MADE);
    assert(v.inside.n == 0 && v.index.len == 0 && v.held.len == 1);
    assert(vn2_call_kept(&v, 4, 11, &inside, &entries) == VN2_KEPT_OK);
    assert(inside == 11 && entries == 1 && v.inside.n == 11);
    assert(vn2_map_u32_u32_entry_at(&v.index, 0)->key == 4);
    assert(vn2_map_u32_u32_entry_at(&v.index, 0)->value == 11);
    assert(vn2_map_u32_cell_u64_entry_at(&v.held, 0)->key == 4);
    assert(vn2_map_u32_cell_u64_entry_at(&v.held, 0)->value == 111);
    /* The openings before the key is missed have written. */
    assert(vn2_call_kept(&v, 5, 1, &inside, &entries) == VN2_KEPT_ABSENT);
    assert(v.inside.n == 1 && v.index.len == 2 && v.held.len == 1);
    assert(vn2_call_emptied(&v, &n) == VN2_EMPTIED_LEFT);
    assert(n == 1);

    /* A cell that is given by value is given by the address of its value,
       as every value that is no scalar, and given back in a slot. */
    uint32_t c = 9, next = 0;
    uint8_t flag = 1, was = 0;
    assert(vn2_call_both(&c, &flag, &next, &was) == VN2_BOTH_OK);
    assert(next == 10 && was == 1 && c == 9);
    return 0;
}
