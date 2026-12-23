#pragma once

#include <EGL/egl.h>
#include <android/native_window.h>

/// Owns one EGL display/context and a window surface (or, later, an encoder
/// input surface). Strict lifetime: release() tears everything down.
class EglCore {
public:
    EglCore();
    ~EglCore();
    EglCore(const EglCore&) = delete;
    EglCore& operator=(const EglCore&) = delete;

    /// Creates the display, config and a GLES 3 context.
    bool init();
    /// Attaches a window surface created from `window`.
    bool createWindowSurface(ANativeWindow* window);
    bool makeCurrent();
    bool swapBuffers();

    EGLDisplay display() const { return display_; }
    EGLContext context() const { return context_; }

    void release();

private:
    EGLDisplay display_ = EGL_NO_DISPLAY;
    EGLConfig config_ = nullptr;
    EGLContext context_ = EGL_NO_CONTEXT;
    EGLSurface surface_ = EGL_NO_SURFACE;
};
