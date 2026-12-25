#include <jni.h>
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <EGL/eglplatform.h>
#include <GLES3/gl3.h>
#include <android/log.h>
#include <android/native_window.h>
#include <android/native_window_jni.h>

#include "gl/egl_core.h"
#include "gl/gl_renderer.h"

#define LOG_TAG "FreeCutsEgl"
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)

namespace {

using PresentationTimeFn = void (*)(EGLDisplay dpy, EGLSurface surface, khronos_stime_nanoseconds_t ns);
PresentationTimeFn presentationTime = nullptr;

struct Engine {
    EglCore egl;
    GlRenderer renderer;
};

Engine* fromHandle(jlong handle) { return reinterpret_cast<Engine*>(handle); }

}  // namespace

extern "C" {

JNIEXPORT jlong JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_init(JNIEnv* env, jclass, jobject jsurface) {
    ANativeWindow* window = ANativeWindow_fromSurface(env, jsurface);
    if (window == nullptr) return 0;
    auto* engine = new Engine();
    bool ok = engine->egl.init() && engine->egl.createWindowSurface(window) &&
        engine->egl.makeCurrent() && engine->renderer.init();
    ANativeWindow_release(window);
    if (!ok) {
        delete engine;
        return 0;
    }
    presentationTime = reinterpret_cast<PresentationTimeFn>(
        eglGetProcAddress("eglPresentationTimeANDROID"));
    if (!presentationTime) {
        LOGE("eglPresentationTimeANDROID unavailable");
    }
    return reinterpret_cast<jlong>(engine);
}

JNIEXPORT jint JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_createTexture(JNIEnv*, jclass, jlong handle) {
    if (fromHandle(handle) == nullptr) return 0;
    GLuint texture = 0;
    glGenTextures(1, &texture);
    glBindTexture(GL_TEXTURE_EXTERNAL_OES, texture);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glBindTexture(GL_TEXTURE_EXTERNAL_OES, 0);
    return static_cast<jint>(texture);
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_resize(
    JNIEnv*, jclass, jlong handle, jint videoWidth, jint videoHeight, jint surfaceWidth,
    jint surfaceHeight) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.setSizes(videoWidth, videoHeight, surfaceWidth, surfaceHeight);
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_setTransform(
    JNIEnv* env, jclass, jlong handle, jfloatArray matrix) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr || matrix == nullptr) return;
    jsize len = env->GetArrayLength(matrix);
    if (len < 16) return;
    float values[16];
    env->GetFloatArrayRegion(matrix, 0, 16, values);
    engine->renderer.setTransform(values);
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_setAdjustments(
    JNIEnv*, jclass, jlong handle, jfloat brightness, jfloat contrast, jfloat saturation,
    jint rotationDeg) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.setAdjustments(brightness, contrast, saturation, rotationDeg);
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_setEffects(
    JNIEnv*, jclass, jlong handle, jint chromaEnabled, jfloat keyR, jfloat keyG, jfloat keyB,
    jfloat tolerance, jint filter, jint stabilize) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.setEffects(chromaEnabled, keyR, keyG, keyB, tolerance, filter, stabilize);
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_draw(JNIEnv*, jclass, jlong handle, jint texture) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.draw(static_cast<GLuint>(texture));
    engine->egl.swapBuffers();
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_drawToEncoder(
    JNIEnv*, jclass, jlong handle, jint texture, jlong ptsNanos) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.draw(static_cast<GLuint>(texture));
    if (presentationTime) {
        presentationTime(
            engine->egl.display(), eglGetCurrentSurface(EGL_DRAW),
            static_cast<khronos_stime_nanoseconds_t>(ptsNanos));
    }
    engine->egl.swapBuffers();
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_clearToEncoder(
    JNIEnv*, jclass, jlong handle, jlong ptsNanos) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    int viewport[4];
    engine->renderer.viewport(viewport);
    glViewport(viewport[0], viewport[1], viewport[2], viewport[3]);
    glClearColor(0.f, 0.f, 0.f, 1.f);
    glClear(GL_COLOR_BUFFER_BIT);
    if (presentationTime) {
        presentationTime(
            engine->egl.display(), eglGetCurrentSurface(EGL_DRAW),
            static_cast<khronos_stime_nanoseconds_t>(ptsNanos));
    }
    engine->egl.swapBuffers();
}

JNIEXPORT void JNICALL
Java_com_freecuts_app_nle_engine_NativeGl_release(JNIEnv*, jclass, jlong handle) {
    Engine* engine = fromHandle(handle);
    if (engine == nullptr) return;
    engine->renderer.release();
    engine->egl.release();
    delete engine;
}

}  // extern "C"
