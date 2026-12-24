#include "egl_core.h"
#include <android/log.h>

#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, "FreecutsEngine", __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, "FreecutsEngine", __VA_ARGS__)

namespace freecuts {
namespace engine {

EglCore::EglCore() = default;

EglCore::~EglCore() {
    terminate();
}

EGLDisplay EglCore::init(EGLNativeWindowType window) {
    if (display_ != EGL_NO_DISPLAY) {
        LOGE("EGL already initialized");
        return display_;
    }

    display_ = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if (display_ == EGL_NO_DISPLAY) {
        LOGE("Unable to get EGL display");
        return EGL_NO_DISPLAY;
    }

    EGLint major, minor;
    if (!eglInitialize(display_, &major, &minor)) {
        LOGE("Unable to initialize EGL");
        eglTerminate(display_);
        display_ = EGL_NO_DISPLAY;
        return EGL_NO_DISPLAY;
    }

    LOGI("EGL %d.%d initialized", major, minor);

    eglPresentationTimeANDROID =
        (eglPresentationTimeANDROID_proc)eglGetProcAddress("eglPresentationTimeANDROID");

    initialized_ = true;
    return display_;
}

bool EglCore::chooseConfig(const EGLint* attribs, EGLConfig& config, EGLint& configId) {
    EGLint numConfigs;
    if (!eglChooseConfig(display_, attribs, &config, 1, &numConfigs) || numConfigs < 1) {
        return false;
    }

    EGLint renderableType;
    eglGetConfigAttrib(display_, config, EGL_RENDERABLE_TYPE, &renderableType);
    if (!(renderableType & EGL_OPENGL_ES3_BIT)) {
        LOGE("Config does not support GLES3");
        return false;
    }

    if (attribs) {
        bool foundRecordable = false;
        for (int i = 0; attribs[i] != EGL_NONE; i += 2) {
            if (attribs[i] == EGL_RECORDABLE_ANDROID) {
                foundRecordable = true;
                break;
            }
        }
        if (foundRecordable) {
            EGLint recordable;
            eglGetConfigAttrib(display_, config, EGL_RECORDABLE_ANDROID, &recordable);
            if (!recordable) {
                LOGE("Config is not recordable");
                return false;
            }
        }
    }

    configId_ = configId;
    return true;
}

EGLContext EglCore::createContext(EGLConfig config, EGLContext shareWith) {
    const EGLint attribList[] = {
        EGL_CONTEXT_CLIENT_VERSION, 3,
        EGL_NONE
    };

    context_ = eglCreateContext(display_, config, shareWith, attribList);
    if (context_ == EGL_NO_CONTEXT) {
        LOGE("Failed to create EGL context");
    }
    return context_;
}

EGLSurface EglCore::createWindowSurface(EGLNativeWindowType window) {
    return eglCreateWindowSurface(display_, config_, window, nullptr);
}

EGLSurface EglCore::createPBufferSurface(int width, int height) {
    const EGLint attribList[] = {
        EGL_WIDTH, width,
        EGL_HEIGHT, height,
        EGL_NONE
    };
    return eglCreatePbufferSurface(display_, config_, attribList);
}

EGLSurface EglCore::createEncoderSurface(int width, int height, EGLConfig config) {
    const EGLint attribList[] = {
        EGL_WIDTH, width,
        EGL_HEIGHT, height,
        EGL_RECORDABLE_ANDROID, EGL_TRUE,
        EGL_NONE
    };
    return eglCreateWindowSurface(display_, config, nullptr, attribList);
}

EGLSurface EglCore::createOffscreenSurface(int width, int height) {
    return createPBufferSurface(width, height);
}

void EglCore::makeCurrent(EGLSurface draw, EGLSurface read, EGLContext ctx) {
    eglMakeCurrent(display_, draw, read, ctx);
}

EGLBoolean EglCore::swapBuffers(EGLSurface surface) {
    return eglSwapBuffers(display_, surface);
}

EGLBoolean EglCore::setPresentationTime(EGLSurface surface, khronos_stime_nanoseconds_t ns) {
    if (eglPresentationTimeANDROID) {
        return eglPresentationTimeANDROID(display_, surface, ns);
    }
    return EGL_FALSE;
}

void EglCore::terminate() {
    if (context_ != EGL_NO_CONTEXT) {
        eglDestroyContext(display_, context_);
        context_ = EGL_NO_CONTEXT;
    }
    if (display_ != EGL_NO_DISPLAY) {
        eglTerminate(display_);
        display_ = EGL_NO_DISPLAY;
    }
    initialized_ = false;
}

} // namespace engine
} // namespace freecuts