# oido.exe: whisper.cpp (copiado de whisper-rs-sys 0.15, versión 1.8.3, licencia MIT) + un programa mínimo.
# Compilar (con el CMake de Visual Studio Build Tools):
#   cmake -S oido -B oido/compilado -A x64
#   cmake --build oido/compilado --config Release --target oido
cmake_minimum_required(VERSION 3.16)
project(oido C CXX)

set(CMAKE_CXX_STANDARD 17)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(WHISPER_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(WHISPER_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(WHISPER_BUILD_SERVER OFF CACHE BOOL "" FORCE)
# Para cualquier PC con AVX2 (Intel desde 2013, AMD desde 2015), no solo para el que compila.
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
set(GGML_OPENMP OFF CACHE BOOL "" FORCE)
if(APPLE)
    # Todos los Mac con chip de Apple (M1 en adelante). En el procesador, como en los demás sistemas.
    set(GGML_METAL OFF CACHE BOOL "" FORCE)
    set(GGML_CPU_ARM_ARCH "armv8.2-a+dotprod+fp16" CACHE STRING "" FORCE)
endif()
# Sin la consola de MSVC aparte: runtime estático.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

add_subdirectory(whisper.cpp)

add_executable(oido oido.cpp)
target_link_libraries(oido PRIVATE whisper)
