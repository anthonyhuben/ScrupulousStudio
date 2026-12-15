include("${CMAKE_CURRENT_LIST_DIR}/static-crt.cmake")

# cmake-rs does not pass its selected compiler when a toolchain file is set.
# Match the clang-cl compilers selected through cc-rs for the Windows ARM64
# target so llama.cpp can build its portable ARM CPU backend.
if ("$ENV{CC_aarch64_pc_windows_msvc}" STREQUAL "" OR "$ENV{CXX_aarch64_pc_windows_msvc}" STREQUAL "")
    message(FATAL_ERROR "Windows ARM64 requires CC_aarch64_pc_windows_msvc and CXX_aarch64_pc_windows_msvc.")
endif()

set(CMAKE_C_COMPILER "$ENV{CC_aarch64_pc_windows_msvc}" CACHE FILEPATH "" FORCE)
set(CMAKE_CXX_COMPILER "$ENV{CXX_aarch64_pc_windows_msvc}" CACHE FILEPATH "" FORCE)
