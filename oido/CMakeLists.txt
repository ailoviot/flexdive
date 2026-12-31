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
set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
if(NOT APPLE)
    # Para cualquier PC de 64 bits con SSE4.2 (todos desde 2010 más o menos), también los Celeron y Pentium sin AVX.
    foreach(i AVX AVX2 FMA F16C BMI2)
        set(GGML_${i} OFF CACHE BOOL "" FORCE)
    endforeach()
    set(GGML_SSE42 ON CACHE BOOL "" FORCE)
    if(MSVC)
        # Visual Studio no avisa de estas a ggml, y sin ellas calcula de uno en uno.
        add_compile_definitions(__SSE__ __SSE2__ __SSE3__ __SSSE3__)
    endif()
endif()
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
