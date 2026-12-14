/* Smoke test for the native named position export on little-endian hosts. */
#include "operandi_kit_v4.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit) {
    if (host->header.api_major != OP_API_MAJOR ||
        kit->header.byte_size < sizeof(OpKitV4)) {
        return OP_INCOMPATIBLE;
    }
    return OP_OK;
}

OpStatus op_mesh_positions_lift_worker(
    OpText arguments, OpByteSpan input, OpByteBuffer output) {
    enum { AXES = 3, WEIGHTED = AXES + 1 };
    const char key[] = "\"height\":";
    /* Locate the fixture's one scalar in the length-delimited JSON. */
    double height = NAN;
    for (uint64_t i = 0; i + sizeof(key) < arguments.count; ++i) {
        if (memcmp(arguments.data + i, key, sizeof(key) - 1) == 0) {
            uint64_t offset = i + sizeof(key) - 1;
            char number[64] = {0};
            uint64_t remaining = arguments.count - offset;
            size_t count = remaining < sizeof(number) - 1 ? remaining : sizeof(number) - 1;
            memcpy(number, arguments.data + offset, count);
            char *end;
            height = strtod(number, &end);
            if (end == number) {
                return OP_INVALID_INPUT;
            }
            break;
        }
    }
    if (!isfinite(height) || output.capacity % (AXES * sizeof(double))) {
        return OP_INVALID_INPUT;
    }
    uint64_t points = output.capacity / (AXES * sizeof(double));
    if (points > input.count / (WEIGHTED * sizeof(double))) {
        return OP_INVALID_INPUT;
    }
    for (uint64_t i = 0; i < points; ++i) {
        double point[WEIGHTED];
        memcpy(point, input.data + i * sizeof(point), sizeof(point));
        point[1] += height * point[AXES];
        memcpy(output.data + i * AXES * sizeof(double), point, AXES * sizeof(double));
    }
    return OP_OK;
}
