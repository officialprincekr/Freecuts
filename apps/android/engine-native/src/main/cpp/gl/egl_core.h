#ifndef FREECUTS_ENGINE_EGL_CORE_H
#define FREECUTS_ENGINE_EGL_CORE_H

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <EGL/eglplatform.h>

namespace freecuts {
namespace engine {

class EglCore {
public:
    EglCore();
    ~EglCore();

    EGLDisplay init(EGLNativeWindowType window);
    bool chooseConfig(const EGLint* attribs, EGLConfig& config, EGLint& configId);
    EGLContext createContext(EGLConfig config, EGLContext shareWith = EGL_NO_CONTEXT);
    EGLSurface createWindowSurface(EGLNativeWindowType window);
    EGLSurface createPBufferSurface(int width, int height);
    EGLSurface createEncoderSurface(int width, int height, EGLConfig config);
    EGLSurface createOffscreenSurface(int width, int height);

    void makeCurrent(EGLSurface draw, EGLSurface read, EGLContext ctx);
    EGLBoolean swapBuffers(EGLSurface surface);
    EGLBoolean setPresentationTime(EGLSurface surface, khronos_stime_nanoseconds_t ns);
    void terminate();

    EGLDisplay display() const { return display_; }
    EGLConfig config() const { return config_; }
    EGLContext context() const { return context_; }

private:
    EGLDisplay display_ = EGL_NO_DISPLAY;
    EGLConfig config_ = EGL_NO_CONFIG;
    EGLint configId_ = 0;
    EGLContext context_ = EGL_NO_CONTEXT;
    bool initialized_ = false;
};

} // namespace engine
} // namespace freecuts

#endif // FREECUTS_ENGINE_EGL_CORE_H