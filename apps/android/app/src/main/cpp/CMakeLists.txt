cmake_minimum_required(VERSION 3.22.1)
project(freecuts_engine CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(freecuts_engine SHARED
    jni/native_gl.cpp
    gl/egl_core.cpp
    gl/gl_renderer.cpp
)

target_include_directories(freecuts_engine PRIVATE ${CMAKE_SOURCE_DIR})

target_link_libraries(freecuts_engine
    android
    log
    EGL
    GLESv3
)
