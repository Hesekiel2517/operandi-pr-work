#ifndef OPERANDI_KIT_V4_HPP
#define OPERANDI_KIT_V4_HPP

#include "operandi_kit_v4.h"

namespace operandi {
inline OpQueryCapability capability_query(const OpHostV4 &host) noexcept {
    if (!op_v4_supports(host.header, OP_CAPABILITY_INTRODUCED_IN, OP_FIELD_END(OpHostV4, capability))) {
        return nullptr;
    }
    return host.capability;
}
}
#endif
