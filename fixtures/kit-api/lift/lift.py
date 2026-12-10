"""API 4 version of the API 2 Toy Ops Lift callback."""

from struct import Struct

POINT_AND_WEIGHT = Struct("<dddd")
POSITION = Struct("<ddd")


def lift(height, batch):
    positions = bytearray(len(batch) // POINT_AND_WEIGHT.size * POSITION.size)
    for index, (x, y, z, weight) in enumerate(POINT_AND_WEIGHT.iter_unpack(batch)):
        POSITION.pack_into(positions, index * POSITION.size, x, y + height * weight, z)
    return bytes(positions)
