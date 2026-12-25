#include <jni.h>
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <EGL/eglplatform.h>
#include <GLES3/gl3.h>
#include <android/log.h>

#include "gl/egl_core.h"
#include "gl/gl_renderer.h"

#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, "FreecutsEngine", __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, "FreecutsEngine", __VA_ARGS__)

typedef void (*eglPresentationTimeANDROID_proc)(
    EGLDisplay dpy, EGLSurface surface, khronos_stime_nanoseconds_t ns);

namespace freecuts {
namespace engine {

struct EngineHandle {
    EglCore* eglCore = nullptr;
    GlRenderer* renderer = nullptr;
    EGLSurface surface = EGL_NO_SURFACE;
    EGLContext context = EGL_NO_CONTEXT;
    int width = 0;
    int height = 0;
};

EngineHandle* fromHandle(jlong handle) {
    return reinterpret_cast<EngineHandle*>(handle);
}

} // namespace engine
} // namespace freecuts

extern "C" {

JNIEXPORT jlong JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_init(JNIEnv* env, jclass clazz, jlong surface) {
    using namespace freecuts::engine;

    EGLSurface eglSurface = reinterpret_cast<EGLSurface>(surface);
    auto* handle = new EngineHandle();

    handle->eglCore = new EglCore();
    handle->renderer = new GlRenderer();

    if (!handle->eglCore->init(EGL_DEFAULT_DISPLAY)) {
        LOGE("Failed to init EGL");
    }

    EGLint configId = 0;
    EGLConfig config = nullptr;
    const EGLint attribs[] = {
        EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT,
        EGL_RECORDABLE_ANDROID, EGL_TRUE,
        EGL_NONE
    };

    if (!handle->eglCore->chooseConfig(attribs, config, configId)) {
        LOGE("Failed to choose EGL config");
    }

    handle->eglCore->createContext(config);
    handle->eglCore->makeCurrent(eglSurface, eglSurface, handle->eglCore->context());

    handle->renderer->init();
    handle->surface = eglSurface;

    LOGI("NativeGl initialized");
    return reinterpret_cast<jlong>(handle);
}

JNIEXPORT void JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_resize(JNIEnv* env, jclass clazz,
                                                jlong handle, jint width, jint height) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return;

    h->width = width;
    h->height = height;
    h->eglCore->makeCurrent(h->surface, h->surface, h->eglCore->context());
    h->renderer->resize(width, height);
}

JNIEXPORT void JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_setTransform(JNIEnv* env, jclass clazz,
                                                      jlong handle, jfloatArray st, jint stLen) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h || !st || stLen != 16) return;

    float stArr[16];
    env->GetFloatArrayRegion(st, 0, 16, stArr);
    h->renderer->setTransform(stArr);
}

JNIEXPORT jintArray JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_viewport(JNIEnv* env, jclass clazz, jlong handle) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return nullptr;

    int out[4];
    h->renderer->viewport(out);

    jintArray result = env->NewIntArray(4);
    env->SetIntArrayRegion(result, 0, 4, out);
    return result;
}

JNIEXPORT void JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_draw(JNIEnv* env, jclass clazz,
                                              jlong handle, jint texture) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return;

    h->renderer->draw(static_cast<GLuint>(texture));
}

JNIEXPORT jboolean JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_swapBuffers(JNIEnv* env, jclass clazz, jlong handle) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return JNI_FALSE;

    h->eglCore->makeCurrent(h->surface, h->surface, h->eglCore->context());
    h->renderer->clear();
    h->eglCore->swapBuffers(h->surface);
    return JNI_TRUE;
}

JNIEXPORT jboolean JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_setPresentationTime(JNIEnv* env, jclass clazz,
                                                             jlong handle, jlong ns) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return JNI_FALSE;

    return h->eglCore->setPresentationTime(h->surface,
        static_cast<khronos_stime_nanoseconds_t>(ns));
}

JNIEXPORT void JNICALL
Java_com_freecuts_engine_native_1lib_NativeGl_release(JNIEnv* env, jclass clazz, jlong handle) {
    using namespace freecuts::engine;
    auto* h = fromHandle(handle);
    if (!h) return;

    h->eglCore->makeCurrent(EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    h->eglCore->terminate();

    delete h->renderer;
    delete h->eglCore;
    delete h;
}

} // extern "C"