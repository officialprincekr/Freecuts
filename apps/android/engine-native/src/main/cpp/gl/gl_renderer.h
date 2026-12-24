#ifndef FREECUTS_ENGINE_GL_RENDERER_H
#define FREECUTS_ENGINE_GL_RENDERER_H

#include <GLES3/gl3.h>
#include <array>

namespace freecuts {
namespace engine {

class GlRenderer {
public:
    GlRenderer();
    ~GlRenderer();

    void init();
    void resize(int width, int height);
    void setTransform(const float transform[16]);
    void viewport(int out[4]);
    void draw(GLuint texture);
    void clear();
    void setPresentationTime(khronos_stime_nanoseconds_t ns);

private:
    bool initialized_ = false;
    int width_ = 0;
    int height_ = 0;
    std::array<float, 16> transform_{
        1.0f, 0.0f, 0.0f, 0.0f,
        0.0f, 1.0f, 0.0f, 0.0f,
        0.0f, 0.0f, 1.0f, 0.0f,
        0.0f, 0.0f, 0.0f, 1.0f
    };
};

} // namespace engine
} // namespace freecuts

#endif // FREECUTS_ENGINE_GL_RENDERER_H