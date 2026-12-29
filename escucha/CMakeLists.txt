# escucha.exe: el oído rápido en CPU (sherpa-onnx 2.0.4, licencia Apache-2.0), con el mismo protocolo que oido.exe.
# Usa la cabecera y la biblioteca de sherpa-onnx que ya trae boca (boca/sherpa).
# Compilar (con el CMake de Visual Studio Build Tools):
#   cmake -S escucha -B escucha/compilado -A x64
#   cmake --build escucha/compilado --config Release --target escucha
# Al lado de escucha.exe van sherpa-onnx-c-api.dll, onnxruntime.dll y onnxruntime_providers_shared.dll (los de boca).
cmake_minimum_required(VERSION 3.16)
project(escucha CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

set(SHERPA ${CMAKE_CURRENT_SOURCE_DIR}/../boca/sherpa)
add_executable(escucha escucha.cpp)
target_include_directories(escucha PRIVATE ${SHERPA})
if(WIN32)
    target_compile_definitions(escucha PRIVATE NOMINMAX)
    target_compile_options(escucha PRIVATE /utf-8 /W3)
    target_link_libraries(escucha PRIVATE ${SHERPA}/lib/sherpa-onnx-c-api.lib)
else()
    target_link_directories(escucha PRIVATE ${SHERPA}/linux-x64)
    target_link_libraries(escucha PRIVATE sherpa-onnx-c-api onnxruntime)
    set_target_properties(escucha PROPERTIES BUILD_RPATH "$ORIGIN" INSTALL_RPATH "$ORIGIN" BUILD_WITH_INSTALL_RPATH ON)
endif()
