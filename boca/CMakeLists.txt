# boca.exe: la voz natural de flexDive (Supertonic 3 con sherpa-onnx 2.0.4, licencia Apache-2.0).
# sherpa/c-api.h y sherpa/lib/sherpa-onnx-c-api.lib vienen de la versión v2.0.4 (win-x64-shared-MT-Release).
# Compilar (con el CMake de Visual Studio Build Tools):
#   cmake -S boca -B boca/compilado -A x64
#   cmake --build boca/compilado --config Release --target boca
# Al lado de boca.exe van sherpa-onnx-c-api.dll, onnxruntime.dll y onnxruntime_providers_shared.dll.
cmake_minimum_required(VERSION 3.16)
project(boca CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

if(WIN32)
    add_executable(boca boca.cpp altavoz_windows.cpp)
    target_compile_definitions(boca PRIVATE UNICODE _UNICODE NOMINMAX)
    target_compile_options(boca PRIVATE /utf-8 /W3)
    target_link_libraries(boca PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/sherpa/lib/sherpa-onnx-c-api.lib winmm)
else()
    # En Linux, las .so de sherpa/linux-x64 (versión v2.0.4, linux-x64-shared-lib) van al lado del programa.
    find_package(Threads REQUIRED)
    add_executable(boca boca.cpp altavoz_otros.cpp ../sonido/sonido.cpp)
    target_compile_options(boca PRIVATE -Wall)
    set_source_files_properties(../sonido/sonido.cpp PROPERTIES COMPILE_OPTIONS -w)
    target_link_directories(boca PRIVATE sherpa/linux-x64)
    target_link_libraries(boca PRIVATE sherpa-onnx-c-api onnxruntime Threads::Threads ${CMAKE_DL_LIBS} m)
    set_target_properties(boca PROPERTIES BUILD_RPATH "$ORIGIN" INSTALL_RPATH "$ORIGIN" BUILD_WITH_INSTALL_RPATH ON)
endif()
target_include_directories(boca PRIVATE sherpa)
