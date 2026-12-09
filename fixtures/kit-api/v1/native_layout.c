#include "operandi_kit_v4.h"

#define CHECK_ID(Name) _Static_assert(sizeof(Op##Name) == sizeof(uint64_t), #Name)
CHECK_ID(Document);
CHECK_ID(ItemId);
CHECK_ID(Snapshot);
CHECK_ID(WidgetId);
_Static_assert(sizeof(OpTableHeader) == 8, "header size");
_Static_assert(offsetof(OpTableHeader, api_major) == 4, "major offset");
_Static_assert(offsetof(OpTableHeader, api_minor) == 6, "minor offset");
_Static_assert(offsetof(OpHostV4, capability) == 8, "query offset");
_Static_assert(sizeof(OpHostV4) == OP_FIELD_END(OpHostV4, capability), "host size");
_Static_assert(sizeof(OpKitV4) == sizeof(OpTableHeader), "kit prefix size");
_Static_assert(sizeof(OpStatus) == 4, "status size");
#if UINTPTR_MAX == UINT64_MAX
_Static_assert(sizeof(OpText) == 16, "text size");
_Static_assert(sizeof(OpLimit) == 24, "limit size");
_Static_assert(sizeof(OpLimitBuffer) == 16, "limit buffer size");
_Static_assert(sizeof(OpCapabilityInfo) == 8, "capability info size");
_Static_assert(offsetof(OpTaggedValue, payload) == 8, "value payload offset");
_Static_assert(sizeof(OpTaggedValue) == 24, "tagged value size");
#endif
