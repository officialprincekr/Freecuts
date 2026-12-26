#include "gl/gl_renderer.h"

#include <android/log.h>
#include <cstring>

#define LOG_TAG "FreeCutsGL"
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)

namespace {

const char* kVertex = R"(#version 300 es
uniform mat4 uMvp;
uniform mat4 uSt;
in vec2 aPos;
in vec2 aTex;
out vec2 vTex;
void main() {
    gl_Position = uMvp * vec4(aPos, 0.0, 1.0);
    vTex = (uSt * vec4(aTex, 0.0, 1.0)).xy;
}
)";

const char* kFragment = R"(#version 300 es
#extension GL_OES_EGL_image_external_essl3 : require
precision mediump float;
uniform samplerExternalOES uTex;
uniform float uBrightness;
uniform float uContrast;
uniform float uSaturation;
uniform int uRotation;
uniform int uChromaEnabled;
uniform vec3 uKeyColor;
uniform float uTolerance;
uniform int uFilter;
uniform int uStabilize;
uniform float uVibrance;
uniform float uTemperature;
uniform float uLift;
uniform float uGammaW;
uniform float uGainW;
uniform float uCurve;
in vec2 vTex;
out vec4 fragColor;
void main() {
    vec2 uv = vTex;
    if (uStabilize == 1) {
        uv = (uv - 0.5) / 1.10 + 0.5;
    }
    if (uRotation == 90) {
        uv = vec2(uv.y, 1.0 - uv.x);
    } else if (uRotation == 180) {
        uv = 1.0 - uv;
    } else if (uRotation == 270) {
        uv = vec2(1.0 - uv.y, uv.x);
    }
    vec3 c = texture(uTex, uv).rgb;
    c = (c - 0.5) * uContrast + 0.5 + uBrightness;
    c *= vec3(1.0 + 0.10 * uTemperature, 1.0, 1.0 - 0.10 * uTemperature);
    c = clamp(c, 0.0, 1.0);
    float luma = dot(c, vec3(0.2126, 0.7152, 0.0722));
    c = mix(vec3(luma), c, uSaturation);
    c = mix(vec3(luma), c, 1.0 + uVibrance * 0.5);
    c = clamp(c + uLift * 0.22, 0.0, 1.0);
    c = pow(clamp(c, 0.0, 1.0), vec3(1.0 / (1.0 + clamp(uGammaW, -0.85, 1.5))));
    c = clamp(c * (1.0 + uGainW * 0.25), 0.0, 1.0);
    c = pow(clamp(c, 0.0, 1.0), vec3(1.0 - uCurve * 0.6));
    if (uFilter == 1) {
        c = clamp(c * vec3(1.10, 1.0, 0.90) + vec3(0.03, 0.0, 0.0), 0.0, 1.0);
    } else if (uFilter == 2) {
        c = clamp(c * vec3(0.90, 1.0, 1.12) + vec3(0.0, 0.0, 0.03), 0.0, 1.0);
    } else if (uFilter == 3) {
        float v = dot(c, vec3(0.393, 0.769, 0.189));
        c = mix(c, vec3(v * 0.95, v * 0.78, v * 0.55), 0.55);
    } else if (uFilter == 4) {
        c = vec3(luma);
    } else if (uFilter == 5) {
        vec3 vivid = mix(vec3(luma), c, 1.4);
        vivid = (vivid - 0.5) * 1.15 + 0.5;
        c = vivid;
    }
    float alpha = 1.0;
    if (uChromaEnabled == 1) {
        float d = distance(c, uKeyColor);
        alpha = smoothstep(uTolerance * 0.4, uTolerance, d);
        vec3 despill = c;
        despill.g = min(c.g, (c.r + c.b) * 0.5 + 0.05);
        c = mix(despill, c, alpha);
        // Opaque surfaces (encoder/preview) ignore alpha: keyed-out pixels
        // must go black there. Overlay blending multiplies by alpha anyway.
        c = mix(vec3(0.0), c, step(0.5, alpha));
    }
    fragColor = vec4(clamp(c, 0.0, 1.0), alpha);
}
)";

const char* kOverlayVertex = R"(#version 300 es
uniform mat4 uSt;
uniform vec2 uCenter;
uniform vec2 uScale;
in vec2 aPos;
in vec2 aTex;
out vec2 vTex;
void main() {
    vTex = (uSt * vec4(aTex, 0.0, 1.0)).xy;
    gl_Position = vec4(uCenter + aPos * uScale, 0.0, 1.0);
}
)";

const char* kOverlayFragExt = R"(#version 300 es
#extension GL_OES_EGL_image_external_essl3 : require
precision mediump float;
uniform samplerExternalOES uTex;
uniform float uAlpha;
in vec2 vTex;
out vec4 fragColor;
void main() {
    vec4 c = texture(uTex, vTex);
    fragColor = vec4(c.rgb, c.a * uAlpha);
}
)";

const char* kOverlayFrag2d = R"(#version 300 es
precision mediump float;
uniform sampler2D uTex;
uniform float uAlpha;
in vec2 vTex;
out vec4 fragColor;
void main() {
    vec4 c = texture(uTex, vTex);
    fragColor = vec4(c.rgb, c.a * uAlpha);
}
)";

GLuint compile(GLenum type, const char* src) {
    GLuint shader = glCreateShader(type);
    glShaderSource(shader, 1, &src, nullptr);
    glCompileShader(shader);
    GLint ok = GL_FALSE;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (ok != GL_TRUE) {
        char log[1024];
        glGetShaderInfoLog(shader, sizeof(log), nullptr, log);
        LOGE("shader compile failed: %s", log);
        glDeleteShader(shader);
        return 0;
    }
    return shader;
}

}  // namespace

GlRenderer::~GlRenderer() { release(); }

bool GlRenderer::init() {
    GLuint vs = compile(GL_VERTEX_SHADER, kVertex);
    GLuint fs = compile(GL_FRAGMENT_SHADER, kFragment);
    if (vs == 0 || fs == 0) return false;
    program_ = glCreateProgram();
    glAttachShader(program_, vs);
    glAttachShader(program_, fs);
    glLinkProgram(program_);
    glDeleteShader(vs);
    glDeleteShader(fs);
    GLint ok = GL_FALSE;
    glGetProgramiv(program_, GL_LINK_STATUS, &ok);
    if (ok != GL_TRUE) {
        char log[1024];
        glGetProgramInfoLog(program_, sizeof(log), nullptr, log);
        LOGE("program link failed: %s", log);
        return false;
    }
    aPos_ = glGetAttribLocation(program_, "aPos");
    aTex_ = glGetAttribLocation(program_, "aTex");
    uMvp_ = glGetUniformLocation(program_, "uMvp");
    uSt_ = glGetUniformLocation(program_, "uSt");
    uTex_ = glGetUniformLocation(program_, "uTex");
    uBrightness_ = glGetUniformLocation(program_, "uBrightness");
    uContrast_ = glGetUniformLocation(program_, "uContrast");
    uSaturation_ = glGetUniformLocation(program_, "uSaturation");
    uRotation_ = glGetUniformLocation(program_, "uRotation");
    uChromaEnabled_ = glGetUniformLocation(program_, "uChromaEnabled");
    uKeyColor_ = glGetUniformLocation(program_, "uKeyColor");
    uTolerance_ = glGetUniformLocation(program_, "uTolerance");
    uFilter_ = glGetUniformLocation(program_, "uFilter");
    uStabilize_ = glGetUniformLocation(program_, "uStabilize");
    uVibrance_ = glGetUniformLocation(program_, "uVibrance");
    uTemperature_ = glGetUniformLocation(program_, "uTemperature");
    uLift_ = glGetUniformLocation(program_, "uLift");
    uGammaW_ = glGetUniformLocation(program_, "uGammaW");
    uGainW_ = glGetUniformLocation(program_, "uGainW");
    uCurve_ = glGetUniformLocation(program_, "uCurve");

    // Overlay programs (PiP external + uploaded RGBA bitmaps).
    {
        GLuint ovs = compile(GL_VERTEX_SHADER, kOverlayVertex);
        GLuint oef = compile(GL_FRAGMENT_SHADER, kOverlayFragExt);
        GLuint o2f = compile(GL_FRAGMENT_SHADER, kOverlayFrag2d);
        if (ovs != 0 && oef != 0) {
            overlayExt_ = glCreateProgram();
            glAttachShader(overlayExt_, ovs);
            glAttachShader(overlayExt_, oef);
            glLinkProgram(overlayExt_);
            ovExtPos_ = glGetAttribLocation(overlayExt_, "aPos");
            ovExtTex_ = glGetAttribLocation(overlayExt_, "aTex");
            ovExtCenter_ = glGetUniformLocation(overlayExt_, "uCenter");
            ovExtScale_ = glGetUniformLocation(overlayExt_, "uScale");
            ovExtAlpha_ = glGetUniformLocation(overlayExt_, "uAlpha");
            ovExtSt_ = glGetUniformLocation(overlayExt_, "uSt");
            ovExtSampler_ = glGetUniformLocation(overlayExt_, "uTex");
        }
        if (ovs != 0 && o2f != 0) {
            overlay2d_ = glCreateProgram();
            glAttachShader(overlay2d_, ovs);
            glAttachShader(overlay2d_, o2f);
            glLinkProgram(overlay2d_);
            ov2dPos_ = glGetAttribLocation(overlay2d_, "aPos");
            ov2dTex_ = glGetAttribLocation(overlay2d_, "aTex");
            ov2dCenter_ = glGetUniformLocation(overlay2d_, "uCenter");
            ov2dScale_ = glGetUniformLocation(overlay2d_, "uScale");
            ov2dAlpha_ = glGetUniformLocation(overlay2d_, "uAlpha");
            ov2dSt_ = glGetUniformLocation(overlay2d_, "uSt");
            ov2dSampler_ = glGetUniformLocation(overlay2d_, "uTex");
        }
        if (ovs != 0) glDeleteShader(ovs);
        if (oef != 0) glDeleteShader(oef);
        if (o2f != 0) glDeleteShader(o2f);
    }

    // Full-screen triangle strip; tex Y is flipped for SurfaceTexture.
    const float quad[] = {
        -1.f, -1.f, 0.f, 1.f,
         1.f, -1.f, 1.f, 1.f,
        -1.f,  1.f, 0.f, 0.f,
         1.f,  1.f, 1.f, 0.f,
    };
    glGenBuffers(1, &vbo_);
    glBindBuffer(GL_ARRAY_BUFFER, vbo_);
    glBufferData(GL_ARRAY_BUFFER, sizeof(quad), quad, GL_STATIC_DRAW);
    glBindBuffer(GL_ARRAY_BUFFER, 0);
    return true;
}

void GlRenderer::setSizes(int videoW, int videoH, int surfaceW, int surfaceH) {
    surfaceW_ = surfaceW;
    surfaceH_ = surfaceH;
    if (videoW <= 0 || videoH <= 0 || surfaceW <= 0 || surfaceH <= 0) {
        viewport_[0] = 0;
        viewport_[1] = 0;
        viewport_[2] = surfaceW;
        viewport_[3] = surfaceH;
        return;
    }
    const float videoAspect = static_cast<float>(videoW) / static_cast<float>(videoH);
    const float surfaceAspect = static_cast<float>(surfaceW) / static_cast<float>(surfaceH);
    int w = surfaceW;
    int h = surfaceH;
    if (videoAspect > surfaceAspect) {
        h = static_cast<int>(surfaceW / videoAspect);
    } else {
        w = static_cast<int>(surfaceH * videoAspect);
    }
    viewport_[0] = (surfaceW - w) / 2;
    viewport_[1] = (surfaceH - h) / 2;
    viewport_[2] = w;
    viewport_[3] = h;
}

void GlRenderer::setTransform(const float st[16]) { std::memcpy(st_, st, sizeof(st_)); }

void GlRenderer::viewport(int out[4]) const {
    for (int i = 0; i < 4; ++i) out[i] = viewport_[i];
}

void GlRenderer::setAdjustments(float brightness, float contrast, float saturation, int rotationDeg) {
    brightness_ = brightness;
    contrast_ = contrast;
    saturation_ = saturation;
    rotation_ = ((rotationDeg % 360) + 360) % 360;
}

void GlRenderer::setWheels(float lift, float gamma, float gain, float curve) {
    lift_ = lift;
    gammaW_ = gamma;
    gainW_ = gain;
    curve_ = curve;
}

void GlRenderer::setEffects(int chromaEnabled, float keyR, float keyG, float keyB,
                            float tolerance, int filter, int stabilize,
                            float vibrance, float temperature) {
    chromaEnabled_ = chromaEnabled;
    keyR_ = keyR;
    keyG_ = keyG;
    keyB_ = keyB;
    tolerance_ = tolerance;
    filter_ = filter;
    stabilize_ = stabilize;
    vibrance_ = vibrance;
    temperature_ = temperature;
}

void GlRenderer::draw(GLuint texture) {
    glViewport(viewport_[0], viewport_[1], viewport_[2], viewport_[3]);
    glClearColor(0.f, 0.f, 0.f, 1.f);
    glClear(GL_COLOR_BUFFER_BIT);
    if (program_ == 0) return;
    glUseProgram(program_);
    const float mvp[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    glUniformMatrix4fv(uMvp_, 1, GL_FALSE, mvp);
    glUniformMatrix4fv(uSt_, 1, GL_FALSE, st_);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_EXTERNAL_OES, texture);
    glUniform1i(uTex_, 0);
    glUniform1f(uBrightness_, brightness_);
    glUniform1f(uContrast_, contrast_);
    glUniform1f(uSaturation_, saturation_);
    glUniform1i(uRotation_, rotation_);
    glUniform1i(uChromaEnabled_, chromaEnabled_);
    glUniform3f(uKeyColor_, keyR_, keyG_, keyB_);
    glUniform1f(uTolerance_, tolerance_);
    glUniform1i(uFilter_, filter_);
    glUniform1i(uStabilize_, stabilize_);
    glUniform1f(uVibrance_, vibrance_);
    glUniform1f(uTemperature_, temperature_);
    glUniform1f(uLift_, lift_);
    glUniform1f(uGammaW_, gammaW_);
    glUniform1f(uGainW_, gainW_);
    glUniform1f(uCurve_, curve_);
    glBindBuffer(GL_ARRAY_BUFFER, vbo_);
    glEnableVertexAttribArray(static_cast<GLuint>(aPos_));
    glVertexAttribPointer(static_cast<GLuint>(aPos_), 2, GL_FLOAT, GL_FALSE, 16, nullptr);
    glEnableVertexAttribArray(static_cast<GLuint>(aTex_));
    glVertexAttribPointer(
        static_cast<GLuint>(aTex_), 2, GL_FLOAT, GL_FALSE, 16, reinterpret_cast<void*>(8));
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    glDisableVertexAttribArray(static_cast<GLuint>(aPos_));
    glDisableVertexAttribArray(static_cast<GLuint>(aTex_));
    glBindBuffer(GL_ARRAY_BUFFER, 0);
}

void GlRenderer::drawOverlay(GLuint texture, float cx, float cy, float sx, float sy,
                             float alpha, bool external) {
    GLuint program = external ? overlayExt_ : overlay2d_;
    if (program == 0 || texture == 0) return;
    GLint posLoc = external ? ovExtPos_ : ov2dPos_;
    GLint texLoc = external ? ovExtTex_ : ov2dTex_;
    GLint centerLoc = external ? ovExtCenter_ : ov2dCenter_;
    GLint scaleLoc = external ? ovExtScale_ : ov2dScale_;
    GLint alphaLoc = external ? ovExtAlpha_ : ov2dAlpha_;
    GLint stLoc = external ? ovExtSt_ : ov2dSt_;
    GLint samplerLoc = external ? ovExtSampler_ : ov2dSampler_;
    if (surfaceW_ > 0 && surfaceH_ > 0) glViewport(0, 0, surfaceW_, surfaceH_);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glUseProgram(program);
    glUniform2f(centerLoc, cx, cy);
    glUniform2f(scaleLoc, sx, sy);
    glUniform1f(alphaLoc, alpha);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(external ? GL_TEXTURE_EXTERNAL_OES : GL_TEXTURE_2D, texture);
    glUniform1i(samplerLoc, 0);
    if (external) {
        glUniformMatrix4fv(stLoc, 1, GL_FALSE, st_);
    } else {
        const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
        // 2D bitmaps: flip Y so bitmap rows read top-down.
        const float flipY[16] = {1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1};
        (void)identity;
        // aTex Y already runs 0 at first vertex; use flip matrix.
        glUniformMatrix4fv(stLoc, 1, GL_FALSE, flipY);
    }
    glBindBuffer(GL_ARRAY_BUFFER, vbo_);
    glEnableVertexAttribArray(posLoc);
    glVertexAttribPointer(posLoc, 2, GL_FLOAT, GL_FALSE, 16, nullptr);
    glEnableVertexAttribArray(texLoc);
    glVertexAttribPointer(texLoc, 2, GL_FLOAT, GL_FALSE, 16, reinterpret_cast<void*>(8));
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    glDisableVertexAttribArray(posLoc);
    glDisableVertexAttribArray(texLoc);
    glDisable(GL_BLEND);
}

GLuint GlRenderer::uploadRgba(int width, int height, const unsigned char* pixels) {
    if (width <= 0 || height <= 0 || pixels == nullptr) return 0;
    GLuint tex = 0;
    glGenTextures(1, &tex);
    if (tex == 0) return 0;
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, width, height, 0, GL_RGBA,
                 GL_UNSIGNED_BYTE, pixels);
    glBindTexture(GL_TEXTURE_2D, 0);
    return tex;
}

void GlRenderer::deleteTexture(GLuint texture) {
    if (texture != 0) glDeleteTextures(1, &texture);
}

void GlRenderer::release() {
    if (vbo_ != 0) {
        glDeleteBuffers(1, &vbo_);
        vbo_ = 0;
    }
    if (program_ != 0) {
        glDeleteProgram(program_);
        program_ = 0;
    }
}
