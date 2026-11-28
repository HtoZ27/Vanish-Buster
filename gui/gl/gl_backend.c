/* Optional OpenGL backend for VanishBuster.
 *
 * Raven itself ships Vulkan, WebGL (Emscripten) and Metal renderers. This is a
 * custom backend registered from the application with Rbackend_register; the
 * drawing code follows Raven's WebGL renderer, with an EGL context per window
 * (X11 or Wayland) and GLSL 3.3 shaders generated from the same GLSL ES
 * sources. It is selected only by `--gl`; Vulkan stays the default.
 *
 * Effects given as SPIR-V are not compiled here: with no CreateShader the
 * library draws them as plain coloured rectangles (documented behaviour).
 * The themes of this application use textures and backdrop blur, both of
 * which are implemented below, so their look is kept.
 */
#define VANISH_GL_CALLS
#include "gl_defs.h"

#include <raven/raven_backend.h>
#include <raven/raven_draw.h>
#include <raven/raven_window.h>
#include <raven/raven_viewport.h>

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "shaders.h"
#include "effects.h"
#include "render/renderer.h"

typedef struct gl_surface {
    Rid window;
    int transparent;
    EGLDisplay display;
    EGLContext context;
    EGLSurface surface;
    struct gl_surface* next;
} gl_surface;

typedef struct {
    GLuint name;
    GLenum format;
    RFilterType filter;
} gl_texture;

static struct {
    int ready;
    int glx;
    Display* x11;
    GLXFBConfig* fbconfigs;
    int fbcount;
    Window dummy;
    EGLDisplay display;
    EGLConfig config;
    EGLContext context;
    EGLSurface pbuffer;
    GLuint program, vao, buffer, white;
    GLuint scene_copy, backdrop, blur[2], blur_fbo, blur_program;
    uint32_t width, height;
    uint64_t backdrop_frame;
    gl_texture* textures;
    uint32_t capacity;
    GLuint* shaders;
    uint32_t shader_capacity;
    gl_surface* surfaces;
} g;

int vanish_gl_load(int x11);

static void fail(const char* what, const char* detail) {
    fprintf(stderr, "OpenGL: %s%s%s\n", what, detail ? ": " : "", detail ? detail : "");
}

static GLuint compile(GLenum type, const char* source) {
    GLuint shader = glCreateShader(type);
    GLint ok = GL_FALSE;
    char log[2048];
    glShaderSource(shader, 1, &source, NULL);
    glCompileShader(shader);
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (ok) return shader;
    {
        GLint length = 0;
        glGetShaderiv(shader, 0x8B84 /* GL_INFO_LOG_LENGTH */, &length);
        if (length > (GLint)sizeof(log)) length = (GLint)sizeof(log) - 1;
        if (length > 0) glGetShaderInfoLog(shader, length, NULL, log);
        else log[0] = '\0';
        log[sizeof(log) - 1] = '\0';
    }
    fprintf(stderr, "OpenGL: shader %u status %d: %s\n", shader, (int)ok, log);
    glDeleteShader(shader);
    return 0;
}

static gl_surface* surface_for(Rid window) {
    gl_surface* surface;
    for (surface = g.surfaces; surface; surface = surface->next)
        if (surface->window == window) return surface;
    return NULL;
}

static int make_current(Rid window) {
    gl_surface* surface = surface_for(window);
    if (!surface) return 0;
    if (g.glx)
        return vanish_gl.glXMakeCurrent(g.x11, (unsigned long)(uintptr_t)surface->surface,
                                        (GLXContext)surface->context) != 0;
    return vanish_gl.eglMakeCurrent(surface->display, surface->surface,
                                    surface->surface, surface->context) == EGL_TRUE;
}

static int gl_init(const RBackendInitInfo* info) {
    GLuint vert, frag, a, b;
    GLint ok = GL_FALSE;
    uint32_t white = 0xffffffffu;
    const char* vs =
        "#version 330 core\n"
        "out vec2 uv; void main() {"
        "vec2 p = vec2(float((gl_VertexID << 1) & 2),"
        "float(gl_VertexID & 2)); uv=p;"
        "gl_Position=vec4(p*2.0-1.0,0,1);}";
    const char* fs =
        "#version 330 core\n"
        "in vec2 uv; uniform sampler2D image; uniform vec2 step_size;"
        "out vec4 color; void main() {"
        "color=texture(image,uv)*0.227027;"
        "color+=(texture(image,uv+step_size*1.384615)"
        "+texture(image,uv-step_size*1.384615))*0.316216;"
        "color+=(texture(image,uv+step_size*3.230769)"
        "+texture(image,uv-step_size*3.230769))*0.070270;}";
    if (!vanish_gl_load(info->window_system == R_WINDOW_SYSTEM_X11)) return 0;
    memset(&g, 0, sizeof(g));
    if (info->window_system == R_WINDOW_SYSTEM_X11) {
        Display* dpy = (Display*)info->native_display;
        XVisualInfo* visual;
        if (!dpy || !vanish_gl.glXChooseFBConfig || !vanish_gl.XDefaultScreen) {
            fail("GLX is not available for this X11 display", NULL);
            return 0;
        }
        g.x11 = dpy;
        g.fbconfigs = vanish_gl.glXChooseFBConfig(dpy, vanish_gl.XDefaultScreen(dpy), NULL, &g.fbcount);
        if (!g.fbconfigs || !g.fbcount) {
            fail("GLX has no framebuffer configuration", NULL);
            return 0;
        }
        visual = vanish_gl.glXGetVisualFromFBConfig(dpy, g.fbconfigs[0]);
        g.context = vanish_gl.glXCreateContext(dpy, visual, NULL, 1);
        {
            XSetWindowAttributes attrs;
            Window root = vanish_gl.XDefaultRootWindow(dpy);
            memset(&attrs, 0, sizeof(attrs));
            attrs.colormap = vanish_gl.XCreateColormap(dpy, root, visual->visual, 0);
            g.dummy = vanish_gl.XCreateWindow(dpy, root, 0, 0, 1, 1, 0,
                visual->depth, 1, visual->visual, CWColormap, &attrs);
            vanish_gl.XFree(visual);
            g.pbuffer = (EGLSurface)(uintptr_t)vanish_gl.glXCreateWindow(
                dpy, g.fbconfigs[0], g.dummy, NULL);
        }
        if (g.context == EGL_NO_CONTEXT || g.pbuffer == EGL_NO_SURFACE ||
            !vanish_gl.glXMakeCurrent(dpy, (unsigned long)(uintptr_t)g.pbuffer, g.context)) {
            fail("GLX cannot make a drawing context", NULL);
            return 0;
        }
        g.glx = 1;
    } else {
        EGLint platform, major, minor, count;
        const EGLint config_attr[] = {
            EGL_SURFACE_TYPE, EGL_WINDOW_BIT | EGL_PBUFFER_BIT,
            EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
            EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8,
            EGL_ALPHA_SIZE, 0, EGL_DEPTH_SIZE, 0, EGL_STENCIL_SIZE, 0,
            EGL_NONE
        };
        const EGLint context_attr[] = { EGL_CONTEXT_MAJOR_VERSION, 3, EGL_NONE };
        const EGLint pbuffer_attr[] = { EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE };
        platform = info->window_system == R_WINDOW_SYSTEM_WAYLAND
                       ? EGL_PLATFORM_WAYLAND_EXT
                       : EGL_PLATFORM_SURFACELESS_MESA;
        g.display = vanish_gl.eglGetPlatformDisplayEXT(platform, EGL_DEFAULT_DISPLAY, NULL);
        if (g.display == EGL_NO_DISPLAY ||
            !vanish_gl.eglInitialize(g.display, &major, &minor) ||
            !vanish_gl.eglChooseConfig(g.display, config_attr, &g.config, 1, &count) ||
            !count) {
            fail("EGL cannot start for this display", NULL);
            return 0;
        }
        vanish_gl.eglBindAPI(EGL_OPENGL_API);
        g.context = vanish_gl.eglCreateContext(g.display, g.config, EGL_NO_CONTEXT, context_attr);
        g.pbuffer = vanish_gl.eglCreatePbufferSurface(g.display, g.config, pbuffer_attr);
        if (g.context == EGL_NO_CONTEXT || g.pbuffer == EGL_NO_SURFACE ||
            !vanish_gl.eglMakeCurrent(g.display, g.pbuffer, g.pbuffer, g.context)) {
            fail("EGL cannot make a drawing context", NULL);
            return 0;
        }
    }

    vert = compile(GL_VERTEX_SHADER, rvn_webgl_vert);
    frag = compile(GL_FRAGMENT_SHADER, rvn_webgl_frag);
    if (!vert || !frag) {
        glDeleteShader(vert); glDeleteShader(frag);
        return 0;
    }
    g.program = glCreateProgram();
    glAttachShader(g.program, vert);
    glAttachShader(g.program, frag);
    glLinkProgram(g.program);
    glDeleteShader(vert); glDeleteShader(frag);
    glGetProgramiv(g.program, GL_LINK_STATUS, &ok);
    if (!ok) {
        char log[2048];
        glGetProgramInfoLog(g.program, sizeof(log), NULL, log);
        fail("link", log);
        return 0;
    }

    a = compile(GL_VERTEX_SHADER, vs);
    b = compile(GL_FRAGMENT_SHADER, fs);
    g.blur_program = glCreateProgram();
    glAttachShader(g.blur_program, a);
    glAttachShader(g.blur_program, b);
    glLinkProgram(g.blur_program);
    glDeleteShader(a); glDeleteShader(b);
    glGetProgramiv(g.blur_program, GL_LINK_STATUS, &ok);
    if (!ok) { fail("blur link", NULL); return 0; }

    glGenTextures(1, &g.scene_copy);
    glGenTextures(1, &g.backdrop);
    glGenTextures(2, g.blur);
    glGenFramebuffers(1, &g.blur_fbo);
    glGenVertexArrays(1, &g.vao);
    glGenBuffers(1, &g.buffer);
    glGenTextures(1, &g.white);
    glBindTexture(GL_TEXTURE_2D, g.white);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, 1, 1, 0,
                 GL_RGBA, GL_UNSIGNED_BYTE, &white);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    g.ready = 1;
    return 1;
}

static void release_objects(void) {
    uint32_t i;
    if (!g.ready) return;
    for (i = 0; i < g.capacity; i++) {
        if (g.textures[i].name) glDeleteTextures(1, &g.textures[i].name);
        g.textures[i].name = 0;
    }
    for (i = 0; i < g.shader_capacity; i++) {
        if (g.shaders[i]) glDeleteProgram(g.shaders[i]);
        g.shaders[i] = 0;
    }
    glDeleteTextures(1, &g.scene_copy);
    glDeleteTextures(1, &g.backdrop);
    glDeleteTextures(2, g.blur);
    glDeleteFramebuffers(1, &g.blur_fbo);
    glDeleteProgram(g.blur_program);
    glDeleteTextures(1, &g.white);
    glDeleteBuffers(1, &g.buffer);
    glDeleteVertexArrays(1, &g.vao);
    glDeleteProgram(g.program);
    g.scene_copy = g.backdrop = g.blur[0] = g.blur[1] = g.blur_fbo = 0;
    g.blur_program = g.white = g.buffer = g.vao = g.program = 0;
    g.ready = 0;
}

static void gl_shutdown(void) {
    gl_surface* surface;
    release_objects();
    /* A context must be current to release names; the last window's is. */
    for (surface = g.surfaces; surface; surface = surface->next) {
        if (g.glx) {
            vanish_gl.glXDestroyWindow(g.x11, (GLXWindow)(uintptr_t)surface->surface);
            vanish_gl.glXDestroyContext(g.x11, (GLXContext)surface->context);
        } else {
            vanish_gl.eglDestroySurface(surface->display, surface->surface);
            vanish_gl.eglDestroyContext(surface->display, surface->context);
        }
    }
    if (!g.glx && g.display != EGL_NO_DISPLAY) {
        vanish_gl.eglMakeCurrent(g.display, EGL_NO_SURFACE,
                                 EGL_NO_SURFACE, EGL_NO_CONTEXT);
        if (g.pbuffer != EGL_NO_SURFACE)
            vanish_gl.eglDestroySurface(g.display, g.pbuffer);
        if (g.context != EGL_NO_CONTEXT)
            vanish_gl.eglDestroyContext(g.display, g.context);
        vanish_gl.eglTerminate(g.display);
    }
    while (g.surfaces) {
        surface = g.surfaces;
        g.surfaces = surface->next;
        free(surface);
    }
    if (g.glx) {
        vanish_gl.glXDestroyWindow(g.x11, (GLXWindow)(uintptr_t)g.pbuffer);
        vanish_gl.glXDestroyContext(g.x11, (GLXContext)g.context);
        vanish_gl.XDestroyWindow(g.x11, g.dummy);
        free(g.fbconfigs);
    }
    free(g.textures);
    free(g.shaders);
    memset(&g, 0, sizeof(g));
}

static int gl_create_surface(Rid window, const RNativeWindow* native,
                             Ruint width, Ruint height) {
    const EGLint context_attr[] = {
        EGL_CONTEXT_MAJOR_VERSION, 3,
        EGL_NONE
    };
    EGLContext context;
    EGLSurface surface;
    gl_surface* item;
    (void)width; (void)height;
    if (surface_for(window)) return 1;
    if (g.glx && native->system == R_WINDOW_SYSTEM_X11) {
        GLXFBConfig config = g.fbconfigs[0];
        XVisualInfo* visual;
        int i;
        for (i = 0; i < g.fbcount; i++) {
            visual = vanish_gl.glXGetVisualFromFBConfig(g.x11, g.fbconfigs[i]);
            if (visual) {
                if (visual->visualid == native->visual) {
                    vanish_gl.XFree(visual);
                    config = g.fbconfigs[i];
                    break;
                }
                vanish_gl.XFree(visual);
            }
        }
        visual = vanish_gl.glXGetVisualFromFBConfig(g.x11, config);
        context = vanish_gl.glXCreateContext(g.x11, visual, g.context, 1);
        vanish_gl.XFree(visual);
        surface = (EGLSurface)(uintptr_t)vanish_gl.glXCreateWindow(
            g.x11, config, (Window)native->window, NULL);
        if (context == EGL_NO_CONTEXT || surface == EGL_NO_SURFACE ||
            !vanish_gl.glXMakeCurrent(g.x11, (unsigned long)(uintptr_t)surface,
                                      (GLXContext)context)) {
            fail("GLX cannot create the window surface", NULL);
            if (surface) vanish_gl.glXDestroyWindow(g.x11, (GLXWindow)(uintptr_t)surface);
            if (context) vanish_gl.glXDestroyContext(g.x11, (GLXContext)context);
            return 0;
        }
    } else if (!g.glx && native->system == R_WINDOW_SYSTEM_WAYLAND) {
        context = vanish_gl.eglCreateContext(g.display, g.config, g.context, context_attr);
        surface = vanish_gl.eglCreatePlatformWindowSurfaceEXT(
            g.display, g.config, (void*)(uintptr_t)native->window, NULL);
        if (context == EGL_NO_CONTEXT || surface == EGL_NO_SURFACE ||
            !vanish_gl.eglMakeCurrent(g.display, surface, surface, context)) {
            fail("EGL cannot create the window surface", NULL);
            if (surface) vanish_gl.eglDestroySurface(g.display, surface);
            if (context) vanish_gl.eglDestroyContext(g.display, context);
            return 0;
        }
    } else {
        return 0;
    }
    item = (gl_surface*)calloc(1, sizeof(*item));
    item->window = window;
    item->transparent = native->transparent;
    item->display = g.display;
    item->context = context;
    item->surface = surface;
    item->next = g.surfaces;
    g.surfaces = item;
    return 1;
}

static void gl_destroy_surface(Rid window) {
    gl_surface** link = &g.surfaces;
    while (*link && (*link)->window != window) link = &(*link)->next;
    if (*link) {
        gl_surface* surface = *link;
        *link = surface->next;
        if (g.glx) {
            vanish_gl.glXDestroyWindow(g.x11, (GLXWindow)(uintptr_t)surface->surface);
            vanish_gl.glXDestroyContext(g.x11, (GLXContext)surface->context);
        } else {
            vanish_gl.eglDestroySurface(surface->display, surface->surface);
            vanish_gl.eglDestroyContext(surface->display, surface->context);
        }
        free(surface);
    }
}

static gl_texture* texture_for(Rid id) {
    uint32_t index = R_ID_INDEX(id);
    return index < g.capacity ? &g.textures[index] : NULL;
}

static void set_filter(Rid id, RFilterType filter) {
    gl_texture* texture = texture_for(id);
    GLint value = filter == R_FILTER_NEAREST ? GL_NEAREST : GL_LINEAR;
    if (!texture || !texture->name) return;
    texture->filter = filter;
    glBindTexture(GL_TEXTURE_2D, texture->name);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER,
                    filter == R_FILTER_MIPMAP ? GL_LINEAR_MIPMAP_LINEAR : value);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, value);
    if (filter == R_FILTER_MIPMAP) glGenerateMipmap(GL_TEXTURE_2D);
}

static int create_texture(Rid id, const RTextureDesc* desc, const void* pixels) {
    uint32_t index = R_ID_INDEX(id);
    gl_texture* texture;
    if (index >= g.capacity) {
        uint32_t capacity = index + 64;
        gl_texture* items = (gl_texture*)calloc(capacity, sizeof(*items));
        if (!items) return 0;
        if (g.capacity) memcpy(items, g.textures, g.capacity * sizeof(*items));
        free(g.textures);
        g.textures = items;
        g.capacity = capacity;
    }
    texture = &g.textures[index];
    if (texture->name) glDeleteTextures(1, &texture->name);
    glGenTextures(1, &texture->name);
    texture->format = desc->format == R_TEXTURE_ALPHA8 ? GL_RED : GL_RGBA;
    glBindTexture(GL_TEXTURE_2D, texture->name);
    glBindBuffer(GL_PIXEL_UNPACK_BUFFER, 0);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage2D(GL_TEXTURE_2D, 0,
                 texture->format == GL_RED ? GL_R8 : GL_RGBA8,
                 (GLsizei)desc->width, (GLsizei)desc->height, 0,
                 texture->format, GL_UNSIGNED_BYTE, pixels);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    set_filter(id, desc->filter);
    return glGetError() == GL_NO_ERROR;
}

static void update_texture(Rid id, Ruint x, Ruint y, Ruint width, Ruint height,
                           const void* pixels) {
    gl_texture* texture = texture_for(id);
    if (!texture || !texture->name) return;
    glBindTexture(GL_TEXTURE_2D, texture->name);
    glBindBuffer(GL_PIXEL_UNPACK_BUFFER, 0);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexSubImage2D(GL_TEXTURE_2D, 0, (GLint)x, (GLint)y,
                    (GLsizei)width, (GLsizei)height,
                    texture->format, GL_UNSIGNED_BYTE, pixels);
    if (texture->filter == R_FILTER_MIPMAP) glGenerateMipmap(GL_TEXTURE_2D);
}

static void destroy_texture(Rid id) {
    gl_texture* texture = texture_for(id);
    if (!texture) return;
    glDeleteTextures(1, &texture->name);
    memset(texture, 0, sizeof(*texture));
}

static void attributes(uint32_t first) {
    static const size_t offsets[] = {
        offsetof(RDrawInstance, rect), offsetof(RDrawInstance, uv),
        offsetof(RDrawInstance, clip), offsetof(RDrawInstance, radii),
        offsetof(RDrawInstance, color), offsetof(RDrawInstance, border_color),
        offsetof(RDrawInstance, border_width), offsetof(RDrawInstance, flags)
    };
    GLuint i;
    for (i = 0; i < 8; i++) {
        const void* offset = (const void*)((size_t)first * sizeof(RDrawInstance)
                                           + offsets[i]);
        glEnableVertexAttribArray(i);
        if (i == 7)
            glVertexAttribIPointer(i, 1, GL_UNSIGNED_INT,
                                   sizeof(RDrawInstance), offset);
        else
            glVertexAttribPointer(i, i == 6 ? 1 : 4,
                                  (i == 4 || i == 5) ? GL_UNSIGNED_BYTE : GL_FLOAT,
                                  (i == 4 || i == 5) ? GL_TRUE : GL_FALSE,
                                  sizeof(RDrawInstance), offset);
        glVertexAttribDivisor(i, 1);
    }
}

static void state(const RDrawData* data, GLuint program) {
    const GLenum back = GL_BACK;
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDrawBuffers(1, &back);
    glReadBuffer(GL_BACK);
    glBindBuffer(GL_PIXEL_UNPACK_BUFFER, 0);
    glBindBuffer(GL_PIXEL_PACK_BUFFER, 0);
    glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
    glPixelStorei(GL_UNPACK_SKIP_ROWS, 0);
    glPixelStorei(GL_UNPACK_SKIP_PIXELS, 0);
    glPixelStorei(GL_PACK_ROW_LENGTH, 0);
    glPixelStorei(GL_PACK_SKIP_ROWS, 0);
    glPixelStorei(GL_PACK_SKIP_PIXELS, 0);
    glViewport(0, 0, (GLsizei)data->framebuffer_width,
               (GLsizei)data->framebuffer_height);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_CULL_FACE);
    glDisable(GL_SCISSOR_TEST);
    glDisable(GL_STENCIL_TEST);
    glDisable(GL_POLYGON_OFFSET_FILL);
    glDisable(GL_SAMPLE_ALPHA_TO_COVERAGE);
    glDisable(GL_SAMPLE_COVERAGE);
    glDisable(GL_RASTERIZER_DISCARD);
    glEnable(GL_BLEND);
    glBlendEquation(GL_FUNC_ADD);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
    glUseProgram(program);
    glUniform2f(glGetUniformLocation(program, "pc.scale"),
                2.0f / data->framebuffer_width,
                -2.0f / data->framebuffer_height);
    glUniform2f(glGetUniformLocation(program, "pc.translate"), -1, 1);
    glUniform2fv(glGetUniformLocation(program, "pc.pointer"), 1, data->pointer);
    glUniform1i(glGetUniformLocation(program, "u_texture"), 0);
    glUniform1i(glGetUniformLocation(program, "u_backdrop"), 1);
    glUniform1i(glGetUniformLocation(program, "u_backdrop_blur"), 2);
    glBindSampler(0, 0); glBindSampler(1, 0); glBindSampler(2, 0);
    glActiveTexture(GL_TEXTURE1);
    glBindTexture(GL_TEXTURE_2D, g.backdrop);
    glActiveTexture(GL_TEXTURE2);
    glBindTexture(GL_TEXTURE_2D, g.blur[1]);
    glBindVertexArray(g.vao);
    glBindBuffer(GL_ARRAY_BUFFER, g.buffer);
    glActiveTexture(GL_TEXTURE0);
}

static void backdrop(const RDrawData* data) {
    unsigned i;
    GLuint full[] = {g.scene_copy};
    GLuint half[] = {g.backdrop, g.blur[0], g.blur[1]};
    uint32_t hw, hh;
    if (g.width != data->framebuffer_width || g.height != data->framebuffer_height) {
        g.width = data->framebuffer_width;
        g.height = data->framebuffer_height;
        hw = g.width > 1 ? g.width / 2 : 1;
        hh = g.height > 1 ? g.height / 2 : 1;
        for (i = 0; i < 1; i++) {
            glBindTexture(GL_TEXTURE_2D, full[i]);
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, (GLsizei)g.width,
                         (GLsizei)g.height, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        }
        for (i = 0; i < 3; i++) {
            glBindTexture(GL_TEXTURE_2D, half[i]);
            /* Raven's Vulkan renderer keeps the glass backdrop at half size:
             * fine text behind a card is filtered away instead of showing
             * through as noise. Do the same here. */
            glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, (GLsizei)hw,
                         (GLsizei)hh, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
        }
        glBindFramebuffer(GL_FRAMEBUFFER, g.blur_fbo);
        glDisable(GL_BLEND);
        glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
        for (i = 0; i < 3; i++) {
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                                   GL_TEXTURE_2D, half[i], 0);
            glClear(GL_COLOR_BUFFER_BIT);
        }
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
    }
    /* Several glass widgets ask for a backdrop in one frame. Capturing again
     * after drawing glass would blur the already blurred result; do it once. */
    if (g.backdrop_frame == data->frame_index) {
        state(data, g.program);
        return;
    }
    g.backdrop_frame = data->frame_index;
    hw = g.width > 1 ? g.width / 2 : 1;
    hh = g.height > 1 ? g.height / 2 : 1;

    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, g.scene_copy);
    glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 0, 0,
                        (GLsizei)g.width, (GLsizei)g.height);

    glBindFramebuffer(GL_FRAMEBUFFER, g.blur_fbo);
    glDisable(GL_BLEND);
    glViewport(0, 0, (GLsizei)hw, (GLsizei)hh);
    glUseProgram(g.blur_program);
    glUniform1i(glGetUniformLocation(g.blur_program, "image"), 0);
    /* downsample: a five tap pass into a half size texture */
    glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                           GL_TEXTURE_2D, g.backdrop, 0);
    glBindTexture(GL_TEXTURE_2D, g.scene_copy);
    glUniform2f(glGetUniformLocation(g.blur_program, "step_size"),
                0.75f / g.width, 0.75f / g.height);
    glDrawArrays(GL_TRIANGLES, 0, 3);
    /* wide blur: horizontal, then vertical */
    for (i = 0; i < 2; i++) {
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                               GL_TEXTURE_2D, g.blur[i], 0);
        glBindTexture(GL_TEXTURE_2D, i ? g.blur[0] : g.backdrop);
        glUniform2f(glGetUniformLocation(g.blur_program, "step_size"),
                    i ? 0 : 1.5f / hw,
                    i ? 1.5f / hh : 0);
        glDrawArrays(GL_TRIANGLES, 0, 3);
    }
    state(data, g.program);
}

static void frame(const RDrawData* data, RCapture* capture) {
    uint32_t i;
    if (!g.ready || !data->framebuffer_width || !data->framebuffer_height) return;
    if (!make_current(data->window)) return;
    state(data, g.program);
    {
        gl_surface* surface = surface_for(data->window);
        /* A window without an alpha channel must present opaque pixels: a
         * glass look tints the window, it does not make it see-through. */
        /* A window of this application is always presented opaque: the glass
         * look tints and blurs what is behind a card, it is not a hole through
         * the desktop. A see-through framebuffer made the whole window look
         * washed out on some drivers. */
        (void)surface;
        glClearColor(data->clear_color[0], data->clear_color[1],
                     data->clear_color[2], 1.0f);
    }
    glClear(GL_COLOR_BUFFER_BIT);
    glBufferData(GL_ARRAY_BUFFER,
                 (GLsizeiptr)data->instance_count * sizeof(RDrawInstance),
                 data->instances, GL_STREAM_DRAW);
    for (i = 0; i < data->command_count; i++) {
        const RDrawCommand* command = &data->commands[i];
        gl_texture* texture;
        GLuint program = g.program;
        if (command->type == R_DRAW_SHADER &&
            R_ID_INDEX(command->shader) < g.shader_capacity &&
            g.shaders[R_ID_INDEX(command->shader)])
            program = g.shaders[R_ID_INDEX(command->shader)];
        if (command->type == R_DRAW_CALLBACK) {
            RViewportDrawInfo info;
            if (!command->callback || command->rect[2] <= 0 ||
                command->rect[3] <= 0 || command->clip[2] <= 0 ||
                command->clip[3] <= 0) continue;
            memset(&info, 0, sizeof(info));
            info.backend = R_BACKEND_CUSTOM;
            info.viewport = command->viewport;
            info.window = data->window;
            info.x = command->rect[0];
            info.y = command->rect[1];
            info.width = command->rect[2];
            info.height = command->rect[3];
            info.clip_x = command->clip[0] > 0 ? command->clip[0] : 0;
            info.clip_y = command->clip[1] > 0 ? command->clip[1] : 0;
            info.clip_width = command->clip[0] + command->clip[2]
                              < (int)data->framebuffer_width
                                  ? command->clip[0] + command->clip[2]
                                  : (int)data->framebuffer_width;
            info.clip_width -= info.clip_x;
            info.clip_height = command->clip[1] + command->clip[3]
                               < (int)data->framebuffer_height
                                   ? command->clip[1] + command->clip[3]
                                   : (int)data->framebuffer_height;
            info.clip_height -= info.clip_y;
            if (info.clip_width <= 0 || info.clip_height <= 0) continue;
            info.framebuffer_width = (int)data->framebuffer_width;
            info.framebuffer_height = (int)data->framebuffer_height;
            info.frame_index = data->frame_index;
            glViewport((GLint)info.x,
                       info.framebuffer_height - (GLint)info.y - (GLint)info.height,
                       (GLsizei)info.width, (GLsizei)info.height);
            glEnable(GL_SCISSOR_TEST);
            glScissor(info.clip_x,
                      info.framebuffer_height - info.clip_y - info.clip_height,
                      info.clip_width, info.clip_height);
            command->callback(&info, command->user_data);
            state(data, g.program);
            continue;
        }
        if (command->type == R_DRAW_BACKDROP) {
            backdrop(data);
            continue;
        }
        state(data, program);
        if (command->first_instance > data->instance_count ||
            command->instance_count > data->instance_count - command->first_instance)
            continue;
        texture = texture_for(command->texture);
        glBindTexture(GL_TEXTURE_2D,
                      texture && texture->name ? texture->name : g.white);
        glUniform1i(glGetUniformLocation(program, "u_alpha_only"),
                    texture && texture->format == GL_RED);
        glBlendFunc(command->type == R_DRAW_ERASE ? GL_ZERO : GL_ONE,
                    GL_ONE_MINUS_SRC_ALPHA);
        attributes(command->first_instance);
        glDrawArraysInstanced(GL_TRIANGLE_STRIP, 0, 4,
                              (GLsizei)command->instance_count);
    }
    /* Force every pixel of the presented frame to alpha = 1. Glass, ERASE
     * commands and premultiplied colours can otherwise leave holes in the
     * framebuffer, and a window with an alpha channel then shows the desktop
     * through it. This writes alpha only; the colours are untouched. */
    glDisable(GL_BLEND);
    glColorMask(GL_FALSE, GL_FALSE, GL_FALSE, GL_TRUE);
    glClearColor(0.0f, 0.0f, 0.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);

    if (capture) {
        size_t row = (size_t)data->framebuffer_width * 4;
        uint32_t y;
        uint8_t* temp = (uint8_t*)malloc(row);
        capture->width = (int)data->framebuffer_width;
        capture->height = (int)data->framebuffer_height;
        capture->pixels = Rpixels_alloc(row * data->framebuffer_height);
        glBindBuffer(GL_PIXEL_PACK_BUFFER, 0);
        glPixelStorei(GL_PACK_ALIGNMENT, 1);
        glReadPixels(0, 0, capture->width, capture->height,
                     GL_RGBA, GL_UNSIGNED_BYTE, capture->pixels);
        for (y = 0; y < data->framebuffer_height / 2; y++) {
            uint8_t* a = capture->pixels + y * row;
            uint8_t* b = capture->pixels
                         + (data->framebuffer_height - y - 1) * row;
            memcpy(temp, a, row);
            memcpy(a, b, row);
            memcpy(b, temp, row);
        }
        free(temp);
    }
    {
        gl_surface* surface = surface_for(data->window);
        if (surface) {
            if (g.glx)
                vanish_gl.glXSwapBuffers(g.x11, (unsigned long)(uintptr_t)surface->surface);
            else
                vanish_gl.eglSwapBuffers(surface->display, surface->surface);
        }
    }
}

static void idle(void) {
    gl_surface* surface = g.surfaces;
    if (surface && g.ready) {
        if (g.glx)
            vanish_gl.glXMakeCurrent(g.x11, (unsigned long)(uintptr_t)surface->surface,
                                     (GLXContext)surface->context);
        else
            vanish_gl.eglMakeCurrent(surface->display, surface->surface,
                                     surface->surface, surface->context);
        glFinish();
    }
}

static int create_shader(Rid id, const uint32_t* spirv, size_t size) {
    rvn_shader_t* shader = rvn_shader_get(id);
    const char* source = NULL;
    GLuint vert, frag, program;
    GLint ok = GL_FALSE;
    uint32_t index = R_ID_INDEX(id);
    char* combined;
    size_t common_size, source_size;
    (void)spirv; (void)size;
    if (!shader) return 0;
    if (shader->source_glsl) source = shader->source_glsl;
    else if (shader->effect >= 0 &&
             (unsigned)shader->effect < sizeof(rvn_webgl_effects) / sizeof(rvn_webgl_effects[0]))
        source = rvn_webgl_effects[shader->effect];
    if (!source) return 0;
    common_size = strlen(rvn_webgl_effect_common);
    source_size = strlen(source);
    combined = (char*)malloc(common_size + source_size + 1);
    if (!combined) return 0;
    memcpy(combined, rvn_webgl_effect_common, common_size);
    memcpy(combined + common_size, source, source_size + 1);
    vert = compile(GL_VERTEX_SHADER, rvn_webgl_vert);
    frag = compile(GL_FRAGMENT_SHADER, combined);
    free(combined);
    if (!vert || !frag) {
        glDeleteShader(vert); glDeleteShader(frag);
        return 0;
    }
    program = glCreateProgram();
    glAttachShader(program, vert);
    glAttachShader(program, frag);
    glLinkProgram(program);
    glDeleteShader(vert); glDeleteShader(frag);
    glGetProgramiv(program, GL_LINK_STATUS, &ok);
    if (!ok) { glDeleteProgram(program); return 0; }
    if (index >= g.shader_capacity) {
        uint32_t capacity = index + 32;
        GLuint* programs = (GLuint*)calloc(capacity, sizeof(*programs));
        if (!programs) { glDeleteProgram(program); return 0; }
        if (g.shader_capacity)
            memcpy(programs, g.shaders, g.shader_capacity * sizeof(*programs));
        free(g.shaders);
        g.shaders = programs;
        g.shader_capacity = capacity;
    }
    if (g.shaders[index]) glDeleteProgram(g.shaders[index]);
    g.shaders[index] = program;
    return 1;
}

static void destroy_shader(Rid id) {
    uint32_t index = R_ID_INDEX(id);
    if (index >= g.shader_capacity) return;
    glDeleteProgram(g.shaders[index]);
    g.shaders[index] = 0;
}

static const RBackendVTable table = {
    "OpenGL 3.3",
    gl_init,
    gl_shutdown,
    gl_create_surface,
    gl_destroy_surface,
    create_texture,
    update_texture,
    set_filter,
    destroy_texture,
    frame,
    idle,
    create_shader,
    destroy_shader,
    1 /* supports_mipmaps: set_filter and create_texture build the chain */
};

int vanish_gl_register(void) {
    /* The window system is not known until Raven calls gl_init; the loader
     * chooses GLX or EGL there and reports a clear error if it cannot. */
    Rbackend_register(&table);
    return 1;
}
