#include <stddef.h>
#include "frozen_v4_0.h"

#ifdef _WIN32
__declspec(dllexport)
#endif
OpStatus op_kit_open(const OpHostV4 *host, OpKitV4 *kit) {
    if (host->header.api_major != 4 || kit->header.api_major != 4 ||
        host->header.byte_size < offsetof(OpHostV4, capability) + sizeof(host->capability) ||
        kit->header.byte_size < sizeof(*kit) || !host->capability) {
        return 1;
    }
    const uint8_t name[] = "fixture.echo";
    OpText key = { name, sizeof(name) - 1 };
    OpLimitBuffer limits = { NULL, 0 };
    OpCapabilityInfo info = { 0, 0 };
    OpStatus status = host->capability(key, 1, limits, &info);
    if (status != 0) {
        return status;
    }
    kit->header.byte_size = sizeof(*kit);
    kit->header.api_minor = 0;
    return 0;
}
