/* Embedded by the HOLO program C backend. */
#include <errno.h>
#include <fenv.h>
#include <float.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef char holo_requires_binary64[
    FLT_RADIX == 2 && DBL_MANT_DIG == 53 && DBL_MAX_EXP == 1024 && sizeof(double) == 8 ? 1 : -1];

enum HoloFault { HOLO_OK, HOLO_MEMORY = 2, HOLO_ADDRESS, HOLO_BUDGET, HOLO_FLOAT };

typedef struct {
    uint64_t r[32], f[32], lr, ctr, steps;
    unsigned nzcv, cr;
    unsigned char stack[HOLO_STACK_BYTES];
} HoloGuest;

typedef struct {
    uint64_t value, pc, steps;
    int fault;
} HoloResult;

static int holo_stack_offset(uint64_t address, unsigned size, unsigned count, size_t *offset)
{
    const uint64_t len = (uint64_t)size * count;
    if (address % size || address < HOLO_STACK_BASE
            || address - HOLO_STACK_BASE > HOLO_STACK_BYTES - len)
        return 0;
    *offset = (size_t)(address - HOLO_STACK_BASE);
    return 1;
}

static uint64_t holo_load(const HoloGuest *g, size_t offset, unsigned size)
{
    uint64_t value = 0;
    for (unsigned i = 0; i < size; ++i) {
        unsigned shift = 8 * (HOLO_BIG_ENDIAN ? size - i - 1 : i);
        value |= (uint64_t)g->stack[offset + i] << shift;
    }
    return value;
}

static void holo_store(HoloGuest *g, size_t offset, unsigned size, uint64_t value)
{
    for (unsigned i = 0; i < size; ++i) {
        unsigned shift = 8 * (HOLO_BIG_ENDIAN ? size - i - 1 : i);
        g->stack[offset + i] = (unsigned char)(value >> shift);
    }
}

static unsigned holo_nzcv(uint64_t a, uint64_t b, uint64_t r, uint64_t sign, int sub)
{
    int carry = sub ? a >= b : r < a;
    int overflow = ((sub ? (a ^ b) : ~(a ^ b)) & (a ^ r) & sign) != 0;
    return (unsigned)(((r & sign) != 0) * 8 + (r == 0) * 4 + carry * 2 + overflow);
}

static int holo_arm_cond(unsigned flags, unsigned cond)
{
    int n = (flags & 8) != 0, z = (flags & 4) != 0;
    int c = (flags & 2) != 0, v = (flags & 1) != 0;
    int test;
    switch (cond >> 1) {
    case 0: test = z; break;
    case 1: test = c; break;
    case 2: test = n; break;
    case 3: test = v; break;
    case 4: test = c && !z; break;
    case 5: test = n == v; break;
    default: test = !z && n == v; break;
    }
    return test != (cond & 1);
}

static int holo_finite(uint64_t bits)
{
    return ((bits >> 52) & UINT64_C(0x7ff)) != UINT64_C(0x7ff);
}

static int holo_float(uint64_t a_bits, uint64_t b_bits, unsigned op, uint64_t *result)
{
    double a, b, r;
    if (!holo_finite(a_bits) || !holo_finite(b_bits) || fegetround() != FE_TONEAREST)
        return 0;
    memcpy(&a, &a_bits, sizeof(a));
    memcpy(&b, &b_bits, sizeof(b));
    r = op == 0 ? a + b : op == 1 ? a - b : a * b;
    memcpy(result, &r, sizeof(r));
    return holo_finite(*result);
}

static int holo_parse(const char *text, uint64_t *value)
{
    char *end;
    if (text[0] < '0' || text[0] > '9') return 0;
    errno = 0;
    int base = text[0] == '0' && (text[1] == 'x' || text[1] == 'X') ? 16 : 10;
    unsigned long long parsed = strtoull(text, &end, base);
    if (end == text || *end != '\0' || errno) return 0;
    *value = (uint64_t)parsed;
    return 1;
}

static int holo_print(HoloResult result)
{
    if (result.fault == HOLO_OK) {
        printf("result=%" PRIu64 " steps=%" PRIu64 "\n", result.value, result.steps);
        return 0;
    }
    const char *reason = result.fault == HOLO_MEMORY ? "memory range or alignment"
        : result.fault == HOLO_ADDRESS ? "untranslated branch target"
        : result.fault == HOLO_BUDGET ? "instruction budget"
        : "unsupported floating-point state";
    fprintf(stderr, "guest stopped at 0x%" PRIx64 " after %" PRIu64 " instructions (%s)\n",
            result.pc, result.steps, reason);
    return result.fault;
}
