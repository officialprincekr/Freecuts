#include "gl_renderer.h"
#include <android/log.h>
#include <GLES3/gl3.h>

#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, "FreecutsEngine", __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, "FreecutsEngine", __VA_ARGS__)

namespace freecuts {
namespace engine {

GlRenderer::GlRenderer() = default;

GlRenderer::~GlRenderer() = default;

void GlRenderer::init() {
    glEnable(GL_TEXTURE_2D);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    glClearColor(0.035f, 0.035f, 0.043f, 1.0f);
    initialized_ = true;
    LOGI("GlRenderer initialized");
}

void GlRenderer::resize(int width, int height) {
    width_ = width;
    height_ = height;
    glViewport(0, 0, width, height);
}

void GlRenderer::setTransform(const float transform[16]) {
    for (int i = 0; i < 16; i++) {
        transform_[i] = transform[i];
    }
}

void GlRenderer::viewport(int out[4]) {
    GLint vp[4];
    glGetIntegerv(GL_VIEWPORT, vp);
    out[0] = vp[0];
    out[1] = vp[1];
    out[2] = vp[2];
    out[3] = vp[3];
}

void GlRenderer::draw(GLuint texture) {
    if (!initialized_) return;
    glBindTexture(GL_TEXTURE_2D, texture);
}

void GlRenderer::clear() {
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
}

void GlRenderer::setPresentationTime(khronos_stime_nanoseconds_t ns) {
    (void)ns;
}

} // namespace engine
} // namespace freecuts