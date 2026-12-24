cmake_minimum_required(VERSION 3.22)

project(freecuts_engine LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

add_library(freecuts_engine SHARED
    jni/native_gl.cpp
    gl/egl_core.cpp
    gl/gl_renderer.cpp
)

target_include_directories(freecuts_engine PRIVATE ${CMAKE_SOURCE_DIR})
target_include_directories(freecuts_engine PRIVATE ${CMAKE_SOURCE_DIR}/gl)

find_package(EGL REQUIRED)
find_package(OpenGL_ES3 REQUIRED)

include_directories(${EGL_INCLUDE_DIRS})

target_link_libraries(freecuts_engine
    android
    log
    EGL
    OpenGL::GL
)

set_target_properties(freecuts_engine PROPERTIES POSITION_INDEPENDENT_CODE ON)