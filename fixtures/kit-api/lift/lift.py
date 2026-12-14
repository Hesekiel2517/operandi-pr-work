"""API 4 version of the API 2 Toy Ops Lift callback."""

from struct import Struct

POINT_AND_WEIGHT = Struct("<dddd")
POSITION = Struct("<ddd")


def lift(height, batch):
    positions = bytearray(len(batch) // POINT_AND_WEIGHT.size * POSITION.size)
    for index, (x, y, z, weight) in enumerate(POINT_AND_WEIGHT.iter_unpack(batch)):
        POSITION.pack_into(positions, index * POSITION.size, x, y + height * weight, z)
    return bytes(positions)


def lift_worker(arguments, packet):
    """Named entry for the installed worker, including the upstream mesh."""
    count = arguments["mesh"]["points"]
    samples = memoryview(packet)[:count * POINT_AND_WEIGHT.size]
    return [], lift(arguments["values"]["height"], samples)
