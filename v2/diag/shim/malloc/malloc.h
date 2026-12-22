/* Diagnostic only: what the kernels' drivers take from macOS, on Linux. */
#include <malloc.h>
#define malloc_size malloc_usable_size
