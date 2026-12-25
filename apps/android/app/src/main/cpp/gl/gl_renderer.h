#pragma once

#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <cstdint>

/// Draws an external (SurfaceTexture/OES) texture full-screen with a
/// letterboxed fit. One instance per GL context.
class GlRenderer {
public:
    GlRenderer() = default;
    ~GlRenderer();
    GlRenderer(const GlRenderer&) = delete;
    GlRenderer& operator=(const GlRenderer&) = delete;

    bool init();
    /// Recomputes the letterboxed viewport for a frame of `videoW`x`videoH`
    /// inside a surface of `surfaceW`x`surfaceH`.
    void setSizes(int videoW, int videoH, int surfaceW, int surfaceH);
    void setTransform(const float st[16]);
    /// Current letterboxed viewport as {x, y, w, h}.
    void viewport(int out[4]) const;
    /// Color / rotation adjustments applied when drawing.
    void setAdjustments(float brightness, float contrast, float saturation, int rotationDeg);
    /// Chroma key + LUT look + stabilization crop applied when drawing.
    void setEffects(int chromaEnabled, float keyR, float keyG, float keyB,
                    float tolerance, int filter, int stabilize);
    /// `texture` must be a bound GL_TEXTURE_EXTERNAL_OES texture.
    void draw(GLuint texture);
    void release();

private:
    GLuint program_ = 0;
    GLuint vbo_ = 0;
    GLint aPos_ = -1;
    GLint aTex_ = -1;
    GLint uMvp_ = -1;
    GLint uSt_ = -1;
    GLint uTex_ = -1;
    GLint uBrightness_ = -1;
    GLint uContrast_ = -1;
    GLint uSaturation_ = -1;
    GLint uRotation_ = -1;
    GLint uChromaEnabled_ = -1;
    GLint uKeyColor_ = -1;
    GLint uTolerance_ = -1;
    GLint uFilter_ = -1;
    GLint uStabilize_ = -1;
    int viewport_[4] = {0, 0, 0, 0};
    float st_[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    float brightness_ = 0.f;
    float contrast_ = 1.f;
    float saturation_ = 1.f;
    int rotation_ = 0;
    int chromaEnabled_ = 0;
    float keyR_ = 0.f;
    float keyG_ = 1.f;
    float keyB_ = 0.f;
    float tolerance_ = 0.35f;
    int filter_ = 0;
    int stabilize_ = 0;
};
