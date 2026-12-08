// The exact Metal device selected by Cycles, including on multi-GPU Macs.
// Its display description includes Cycles' benchmark suffix.
#include <cstdint>
#include "device/metal/util.h"

uint64_t operandi_metal_registry_id(int device_index)
{
#ifdef WITH_METAL
  const auto &devices = ccl::MetalInfo::get_usable_devices();
  if (device_index >= 0 && size_t(device_index) < devices.size()) {
    return devices[device_index].registryID;
  }
#endif
  return 0;
}
