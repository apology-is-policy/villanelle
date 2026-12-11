#ifndef TEXT_CLONE_STUDY_H
#define TEXT_CLONE_STUDY_H
#include "module.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#if STUDY_BITS == 32
typedef uint32_t word;
#else
typedef uint64_t word;
#endif

enum { SAFE_COPY, LITERAL_REGION, PRIVATE_PROVENANCE };
/* Private storage across a real C translation-unit boundary. Public C input
   and output descriptors below are always those emitted by the compiler. */
typedef struct {
    const char *data;
    word len;
#if STRATEGY == 2
    bool immortal;
#endif
} loan;

extern const char *const study_literals[];
extern const char *const study_duplicate;
extern const uint64_t study_literal_count, study_literal_length;
#if STRATEGY == 1
extern const char study_pool[];
extern const uint64_t study_pool_size;
#endif

loan study_known(size_t index);
loan study_foreign(const vn2_string *source);
loan study_slice(loan input, word start, word end);
loan study_return(loan first, loan second, bool choose_second, word start, word end);
vn2_text_span study_host_choose(const vn2_string *first, const vn2_string *second,
                                bool choose_second, word start, word end);
vn2_string study_clone(loan input);
uint64_t study_read(const loan *inputs, size_t count);
#endif
