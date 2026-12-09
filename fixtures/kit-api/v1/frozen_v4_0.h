/* Frozen bootstrap header used to build the older binary independently. */
#ifndef FIXTURE_FROZEN_V4_0_H
#define FIXTURE_FROZEN_V4_0_H
#include <stdint.h>
typedef uint32_t OpStatus;
typedef struct {
    uint32_t byte_size;
    uint16_t api_major;
    uint16_t api_minor;
} OpTableHeader;
typedef struct { const uint8_t *data; uint64_t count; } OpText;
typedef struct { OpText name; uint64_t value; } OpLimit;
typedef struct { OpLimit *data; uint64_t capacity; } OpLimitBuffer;
typedef struct { uint32_t minor; uint32_t limit_count; } OpCapabilityInfo;
typedef struct {
    OpTableHeader header;
    OpStatus (*capability)(OpText, uint32_t, OpLimitBuffer, OpCapabilityInfo *);
} OpHostV4;
typedef struct { OpTableHeader header; } OpKitV4;
#endif
