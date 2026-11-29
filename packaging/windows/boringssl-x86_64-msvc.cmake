# CMake toolchain file for BoringSSL (btls-sys) on Windows x64.
#
# btls-sys skips its own CRT selection when a toolchain file is given; set it
# explicitly so debug Rust binaries link the same CRT (MultiThreadedDLL) that
# BoringSSL is built with, avoiding LNK4098/LNK2001 on _CrtDbgReport.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreadedDLL")
