// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The Operandi contributors
//
// The helper talks to Operandi in lines on stdout. Some render delegates
// write their own log there too (Arnold prints its whole log to the
// console), which would break those lines. So the helper keeps stdout's
// file for itself and points the process's stdout at stderr: std::cout
// still reaches Operandi, and anything a library prints goes to the log.

#include "helper.h"

#include <cstdio>
#include <iostream>
#include <streambuf>

#if defined(_WIN32)
#include <fcntl.h>
#include <io.h>
#define dup _dup
#define dup2 _dup2
#define write_fd _write
#define fileno _fileno
#else
#include <unistd.h>
#define write_fd ::write
#endif

namespace operandi_hydra {
namespace {

// A std::cout buffer that writes straight to one file descriptor, with
// no buffering of its own: nothing is left behind at exit, and each line
// reaches Operandi when it's written (protocol lines end in std::endl).
class FdBuffer : public std::streambuf {
  public:
    explicit FdBuffer(int fd) : fd_(fd) {}

  protected:
    int_type overflow(int_type c) override {
        if (traits_type::eq_int_type(c, traits_type::eof())) return traits_type::not_eof(c);
        const char ch = traits_type::to_char_type(c);
        return xsputn(&ch, 1) == 1 ? c : traits_type::eof();
    }
    std::streamsize xsputn(const char* s, std::streamsize n) override {
        std::streamsize done = 0;
        while (done < n) {
            const auto wrote = write_fd(fd_, s + done, static_cast<unsigned>(n - done));
            if (wrote <= 0) break;
            done += wrote;
        }
        return done;
    }

  private:
    int fd_;
};

}  // namespace

void protect_protocol_stdout() {
    std::fflush(stdout);
    const int protocol = dup(fileno(stdout));
    if (protocol < 0) return;
#if defined(_WIN32)
    // Lines end in \n, as on the other platforms (Operandi reads them;
    // a \r would end up in the `frames:` path).
    _setmode(protocol, _O_BINARY);
#endif
    if (dup2(fileno(stderr), fileno(stdout)) < 0) return;
    static FdBuffer buffer(protocol);
    std::cout.rdbuf(&buffer);
}

}  // namespace operandi_hydra
