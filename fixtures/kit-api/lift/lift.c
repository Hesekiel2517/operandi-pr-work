/* Native Lift fixture. Standard streams carry little-endian IEEE 754 doubles.
 * The probe runs on the same little-endian targets as the SDK fixtures.
 */
#include <stdint.h>
#include <stdio.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

enum { AXES = 3, SAMPLE = AXES + 1 };

int main(void) {
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 ||
        _setmode(_fileno(stdout), _O_BINARY) == -1) {
        return 1;
    }
#endif
    _Static_assert(sizeof(double) == sizeof(uint64_t), "Expected 64-bit doubles");
    double height;
    double sample[SAMPLE];
    if (fread(&height, 1, sizeof height, stdin) != sizeof height) {
        return 1;
    }
    size_t read;
    while ((read = fread(sample, 1, sizeof sample, stdin)) == sizeof sample) {
        sample[1] += height * sample[AXES];
        if (fwrite(sample, sizeof *sample, AXES, stdout) != AXES) {
            return 1;
        }
    }
    return read != 0 || ferror(stdin) || fflush(stdout) == EOF;
}
