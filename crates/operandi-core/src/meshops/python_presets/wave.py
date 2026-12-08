# python
# Wave: an animated sine wave along X that moves points up and down. It
# reads scene_time, so it plays with the timeline.
# channels:
#   amplitude: distance = 0.1  "Amplitude"
#   wavelength: distance = 1.0  "Wavelength"
#   speed: float = 1.0  "Waves per Second"
import math


def run(mesh, channels):
    k = 2 * math.pi / max(1e-6, channels["wavelength"])
    phase = 2 * math.pi * channels["speed"] * scene_time
    amp = channels["amplitude"]
    mesh.points = [(x, y + amp * math.sin(k * x - phase), z) for (x, y, z) in mesh.points]
