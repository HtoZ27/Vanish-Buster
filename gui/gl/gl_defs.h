/* Minimal GLX/EGL/OpenGL loader for the optional OpenGL backend.
 *
 * Raven has no OpenGL renderer. This backend loads GLX on X11 and EGL on
 * Wayland at run time, and takes every GL function from the loader of that
 * session, so the program keeps no link-time dependency on libGL, libEGL or
 * libX11: `--gl` simply fails with a clear message on a machine that has
 * neither. The constants below are the standard ones from glcorearb.h and
 * egl.h; no development headers are needed to build.
 */
#ifndef VANISH_GL_DEFS_H
#define VANISH_GL_DEFS_H

#include <stddef.h>
#include <stdint.h>

typedef unsigned int GLenum;
typedef unsigned int GLbitfield;
typedef unsigned int GLuint;
typedef int GLint;
typedef int GLsizei;
typedef unsigned char GLboolean;
typedef float GLfloat;
typedef ptrdiff_t GLsizeiptr;

#define GL_ARRAY_BUFFER          0x8892u
#define GL_STREAM_DRAW           0x88E0u
#define GL_TEXTURE_2D            0x0DE1u
#define GL_TEXTURE0              0x84C0u
#define GL_TEXTURE1              0x84C1u
#define GL_TEXTURE2              0x84C2u
#define GL_RGBA                  0x1908u
#define GL_RGBA8                 0x8058u
#define GL_RED                   0x1903u
#define GL_R8                    0x8229u
#define GL_UNSIGNED_BYTE         0x1401u
#define GL_UNSIGNED_INT          0x1405u
#define GL_FLOAT                 0x1406u
#define GL_FALSE                 0
#define GL_TRUE                  1
#define GL_NO_ERROR              0
#define GL_FRAGMENT_SHADER       0x8B30u
#define GL_VERTEX_SHADER         0x8B31u
#define GL_COMPILE_STATUS        0x8B81u
#define GL_LINK_STATUS           0x8B82u
#define GL_NEAREST               0x2600u
#define GL_LINEAR                0x2601u
#define GL_LINEAR_MIPMAP_LINEAR  0x2703u
#define GL_CLAMP_TO_EDGE         0x812Fu
#define GL_TEXTURE_MIN_FILTER    0x2801u
#define GL_TEXTURE_MAG_FILTER    0x2800u
#define GL_TEXTURE_WRAP_S        0x2802u
#define GL_TEXTURE_WRAP_T        0x2803u
#define GL_FRAMEBUFFER           0x8D40u
#define GL_COLOR_ATTACHMENT0     0x8CE0u
#define GL_TRIANGLES             0x0004u
#define GL_TRIANGLE_STRIP        0x0005u
#define GL_BLEND                 0x0BE2u
#define GL_FUNC_ADD              0x8006u
#define GL_ZERO                  0
#define GL_ONE                   1u
#define GL_ONE_MINUS_SRC_ALPHA   0x0303u
#define GL_DEPTH_TEST            0x0B71u
#define GL_CULL_FACE             0x0B44u
#define GL_SCISSOR_TEST          0x0C11u
#define GL_STENCIL_TEST          0x0B90u
#define GL_POLYGON_OFFSET_FILL   0x8037u
#define GL_SAMPLE_ALPHA_TO_COVERAGE 0x809Eu
#define GL_SAMPLE_COVERAGE       0x80A0u
#define GL_RASTERIZER_DISCARD    0x8C89u
#define GL_COLOR_BUFFER_BIT      0x4000u
#define GL_BACK                  0x0405u
#define GL_PIXEL_UNPACK_BUFFER   0x88ECu
#define GL_PIXEL_PACK_BUFFER     0x88EDu
#define GL_UNPACK_ALIGNMENT      0x0CF5u
#define GL_PACK_ALIGNMENT        0x0D05u
#define GL_UNPACK_ROW_LENGTH     0x0CF2u
#define GL_UNPACK_SKIP_ROWS      0x0CF3u
#define GL_UNPACK_SKIP_PIXELS    0x0CF4u
#define GL_PACK_ROW_LENGTH       0x0D02u
#define GL_PACK_SKIP_ROWS        0x0D03u
#define GL_PACK_SKIP_PIXELS      0x0D04u

typedef void* EGLDisplay;
typedef void* EGLConfig;
typedef void* EGLContext;
typedef void* EGLSurface;
typedef int EGLint;
typedef unsigned int EGLenum;

#define EGL_DEFAULT_DISPLAY       ((void*)0)
#define EGL_NO_DISPLAY            ((EGLDisplay)0)
#define EGL_NO_CONTEXT            ((EGLContext)0)
#define EGL_NO_SURFACE            ((EGLSurface)0)
#define EGL_FALSE                 0
#define EGL_TRUE                  1
#define EGL_NONE                  0x3038
#define EGL_SURFACE_TYPE          0x3033
#define EGL_WINDOW_BIT            0x0004
#define EGL_PBUFFER_BIT           0x0002
#define EGL_WIDTH                 0x3057
#define EGL_HEIGHT                0x3056
#define EGL_RENDERABLE_TYPE       0x3040
#define EGL_OPENGL_BIT            0x0008
#define EGL_RED_SIZE              0x3024
#define EGL_GREEN_SIZE            0x3023
#define EGL_BLUE_SIZE             0x3022
#define EGL_ALPHA_SIZE            0x3021
#define EGL_DEPTH_SIZE            0x3025
#define EGL_STENCIL_SIZE          0x3026
#define EGL_NATIVE_VISUAL_ID      0x3020
#define EGL_CONTEXT_MAJOR_VERSION 0x3098
#define EGL_CONTEXT_MINOR_VERSION 0x30FB
#define EGL_CONTEXT_OPENGL_PROFILE_MASK 0x30FD
#define EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT 0x00000001u
#define EGL_PLATFORM_X11_EXT      0x31D5
#define EGL_PLATFORM_WAYLAND_EXT  0x31D8
#define EGL_PLATFORM_SURFACELESS_MESA 0x31DD
#define EGL_OPENGL_API            0x30A2
#define EGL_VENDOR                0x3053
#define EGL_RENDERER              0x3054

/* EGL functions, loaded from libEGL.so.1. */
typedef EGLDisplay (*fn_eglGetPlatformDisplayEXT)(EGLenum, void*, const EGLint*);
typedef EGLint (*fn_eglInitialize)(EGLDisplay, EGLint*, EGLint*);
typedef EGLint (*fn_eglBindAPI)(EGLenum);
typedef EGLint (*fn_eglChooseConfig)(EGLDisplay, const EGLint*, EGLConfig*, EGLint, EGLint*);
typedef EGLContext (*fn_eglCreateContext)(EGLDisplay, EGLConfig, EGLContext, const EGLint*);
typedef EGLSurface (*fn_eglCreatePlatformWindowSurfaceEXT)(EGLDisplay, EGLConfig, void*, const EGLint*);
typedef EGLSurface (*fn_eglCreatePbufferSurface)(EGLDisplay, EGLConfig, const EGLint*);
typedef EGLSurface (*fn_eglCreateWindowSurface)(EGLDisplay, EGLConfig, void*, const EGLint*);
typedef EGLint (*fn_eglMakeCurrent)(EGLDisplay, EGLSurface, EGLSurface, EGLContext);
typedef EGLint (*fn_eglSwapBuffers)(EGLDisplay, EGLSurface);
typedef EGLint (*fn_eglSwapInterval)(EGLDisplay, EGLint);
typedef EGLint (*fn_eglDestroySurface)(EGLDisplay, EGLSurface);
typedef EGLint (*fn_eglDestroyContext)(EGLDisplay, EGLContext);
typedef EGLint (*fn_eglTerminate)(EGLDisplay);
typedef void* (*fn_eglGetProcAddress)(const char*);
typedef EGLint (*fn_eglGetError)(void);
typedef EGLint (*fn_eglGetConfigAttrib)(EGLDisplay, EGLConfig, EGLint, EGLint*);
typedef EGLint (*fn_eglGetConfigs)(EGLDisplay, EGLConfig*, EGLint, EGLint*);
typedef const char* (*fn_eglQueryString)(EGLDisplay, EGLint);

/* GL functions, taken from eglGetProcAddress. */
typedef GLuint (*fn_glCreateShader)(GLenum);
typedef void (*fn_glShaderSource)(GLuint, GLsizei, const char* const*, const GLint*);
typedef void (*fn_glCompileShader)(GLuint);
typedef void (*fn_glGetShaderiv)(GLuint, GLenum, GLint*);
typedef void (*fn_glGetShaderInfoLog)(GLuint, GLsizei, GLsizei*, char*);
typedef void (*fn_glDeleteShader)(GLuint);
typedef GLuint (*fn_glCreateProgram)(void);
typedef void (*fn_glAttachShader)(GLuint, GLuint);
typedef void (*fn_glLinkProgram)(GLuint);
typedef void (*fn_glGetProgramiv)(GLuint, GLenum, GLint*);
typedef void (*fn_glGetProgramInfoLog)(GLuint, GLsizei, GLsizei*, char*);
typedef void (*fn_glDeleteProgram)(GLuint);
typedef void (*fn_glUseProgram)(GLuint);
typedef GLint (*fn_glGetUniformLocation)(GLuint, const char*);
typedef void (*fn_glUniform1i)(GLint, GLint);
typedef void (*fn_glUniform2f)(GLint, GLfloat, GLfloat);
typedef void (*fn_glUniform2fv)(GLint, GLsizei, const GLfloat*);
typedef void (*fn_glGenBuffers)(GLsizei, GLuint*);
typedef void (*fn_glDeleteBuffers)(GLsizei, const GLuint*);
typedef void (*fn_glBindBuffer)(GLenum, GLuint);
typedef void (*fn_glBufferData)(GLenum, GLsizeiptr, const void*, GLenum);
typedef void (*fn_glGenVertexArrays)(GLsizei, GLuint*);
typedef void (*fn_glDeleteVertexArrays)(GLsizei, const GLuint*);
typedef void (*fn_glBindVertexArray)(GLuint);
typedef void (*fn_glEnableVertexAttribArray)(GLuint);
typedef void (*fn_glVertexAttribPointer)(GLuint, GLint, GLenum, GLboolean, GLsizei, const void*);
typedef void (*fn_glVertexAttribIPointer)(GLuint, GLint, GLenum, GLsizei, const void*);
typedef void (*fn_glVertexAttribDivisor)(GLuint, GLuint);
typedef void (*fn_glGenTextures)(GLsizei, GLuint*);
typedef void (*fn_glDeleteTextures)(GLsizei, const GLuint*);
typedef void (*fn_glBindTexture)(GLenum, GLuint);
typedef void (*fn_glActiveTexture)(GLenum);
typedef void (*fn_glTexParameteri)(GLenum, GLenum, GLint);
typedef void (*fn_glTexImage2D)(GLenum, GLint, GLint, GLsizei, GLsizei, GLint, GLenum, GLenum, const void*);
typedef void (*fn_glTexSubImage2D)(GLenum, GLint, GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, const void*);
typedef void (*fn_glGenerateMipmap)(GLenum);
typedef void (*fn_glCopyTexSubImage2D)(GLenum, GLint, GLint, GLint, GLint, GLint, GLsizei, GLsizei);
typedef void (*fn_glGenFramebuffers)(GLsizei, GLuint*);
typedef void (*fn_glDeleteFramebuffers)(GLsizei, const GLuint*);
typedef void (*fn_glBindFramebuffer)(GLenum, GLuint);
typedef void (*fn_glFramebufferTexture2D)(GLenum, GLenum, GLenum, GLuint, GLint);
typedef void (*fn_glDrawBuffers)(GLsizei, const GLenum*);
typedef void (*fn_glReadBuffer)(GLenum);
typedef void (*fn_glPixelStorei)(GLenum, GLint);
typedef void (*fn_glViewport)(GLint, GLint, GLsizei, GLsizei);
typedef void (*fn_glScissor)(GLint, GLint, GLsizei, GLsizei);
typedef void (*fn_glEnable)(GLenum);
typedef void (*fn_glDisable)(GLenum);
typedef void (*fn_glBlendEquation)(GLenum);
typedef void (*fn_glBlendFunc)(GLenum, GLenum);
typedef void (*fn_glColorMask)(GLboolean, GLboolean, GLboolean, GLboolean);
typedef void (*fn_glClearColor)(GLfloat, GLfloat, GLfloat, GLfloat);
typedef void (*fn_glClear)(GLbitfield);
typedef void (*fn_glDrawArrays)(GLenum, GLint, GLsizei);
typedef void (*fn_glDrawArraysInstanced)(GLenum, GLint, GLsizei, GLsizei);
typedef void (*fn_glFinish)(void);
typedef GLenum (*fn_glGetError)(void);
typedef void (*fn_glBindSampler)(GLuint, GLuint);
typedef void (*fn_glReadPixels)(GLint, GLint, GLsizei, GLsizei, GLenum, GLenum, void*);


/* GLX on X11: EGL cannot always match the visual Raven used for the window. */
typedef void Display;
typedef unsigned long Window;
typedef void* GLXContext;
typedef unsigned long GLXWindow;
typedef void* GLXFBConfig;
typedef unsigned long VisualID;
typedef struct {
    void* visual;
    VisualID visualid;
    int screen;
    int depth;
    int c_class;
    unsigned long red_mask, green_mask, blue_mask;
    int colormap;
    int samples;
    int sample_buffers;
} XVisualInfo;
typedef void* (*fn_glXGetProcAddress)(const char*);
typedef GLXFBConfig* (*fn_glXChooseFBConfig)(Display*, int, const int*, int*);
typedef XVisualInfo* (*fn_glXGetVisualFromFBConfig)(Display*, GLXFBConfig);
typedef GLXContext (*fn_glXCreateContext)(Display*, XVisualInfo*, GLXContext, int);
typedef GLXWindow (*fn_glXCreateWindow)(Display*, GLXFBConfig, Window, const int*);
typedef int (*fn_glXMakeCurrent)(Display*, unsigned long, GLXContext);
typedef void (*fn_glXSwapBuffers)(Display*, unsigned long);
typedef void (*fn_glXDestroyContext)(Display*, GLXContext);
typedef void (*fn_glXDestroyWindow)(Display*, GLXWindow);
typedef int (*fn_glXGetFBConfigAttrib)(Display*, GLXFBConfig, int, int*);
typedef Window (*fn_XDefaultRootWindow)(Display*);
typedef int (*fn_XDefaultScreen)(Display*);
typedef Window (*fn_XCreateSimpleWindow)(Display*, Window, int, int,
                                         unsigned int, unsigned int,
                                         unsigned int, unsigned long, unsigned long);
typedef Window (*fn_XCreateWindow)(Display*, Window, int, int,
                                   unsigned int, unsigned int, unsigned int,
                                   int, unsigned int, void*, unsigned long, void*);
typedef int (*fn_XDestroyWindow)(Display*, Window);
typedef unsigned long (*fn_XCreateColormap)(Display*, Window, void*, int);
typedef struct {
    void* background_pixmap;
    unsigned long background_pixel;
    void* border_pixmap;
    unsigned long border_pixel;
    int bit_gravity, win_gravity, backing_store;
    unsigned long backing_planes, backing_pixel;
    int save_under;
    long event_mask, do_not_propagate_mask;
    int override_redirect;
    unsigned long colormap;
    void* cursor;
} XSetWindowAttributes;
#define CWColormap (1L << 13)
typedef int (*fn_XFree)(void*);

typedef struct {
    fn_eglGetPlatformDisplayEXT eglGetPlatformDisplayEXT;
    fn_eglInitialize eglInitialize;
    fn_eglBindAPI eglBindAPI;
    fn_eglChooseConfig eglChooseConfig;
    fn_eglCreateContext eglCreateContext;
    fn_eglCreatePlatformWindowSurfaceEXT eglCreatePlatformWindowSurfaceEXT;
    fn_eglCreatePbufferSurface eglCreatePbufferSurface;
    fn_eglCreateWindowSurface eglCreateWindowSurface;
    fn_eglMakeCurrent eglMakeCurrent;
    fn_eglSwapBuffers eglSwapBuffers;
    fn_eglSwapInterval eglSwapInterval;
    fn_eglDestroySurface eglDestroySurface;
    fn_eglDestroyContext eglDestroyContext;
    fn_eglTerminate eglTerminate;
    fn_eglGetProcAddress eglGetProcAddress;
    fn_eglGetError eglGetError;
    fn_eglGetConfigAttrib eglGetConfigAttrib;
    fn_eglGetConfigs eglGetConfigs;
    fn_eglQueryString eglQueryString;

    fn_glCreateShader glCreateShader;
    fn_glShaderSource glShaderSource;
    fn_glCompileShader glCompileShader;
    fn_glGetShaderiv glGetShaderiv;
    fn_glGetShaderInfoLog glGetShaderInfoLog;
    fn_glDeleteShader glDeleteShader;
    fn_glCreateProgram glCreateProgram;
    fn_glAttachShader glAttachShader;
    fn_glLinkProgram glLinkProgram;
    fn_glGetProgramiv glGetProgramiv;
    fn_glGetProgramInfoLog glGetProgramInfoLog;
    fn_glDeleteProgram glDeleteProgram;
    fn_glUseProgram glUseProgram;
    fn_glGetUniformLocation glGetUniformLocation;
    fn_glUniform1i glUniform1i;
    fn_glUniform2f glUniform2f;
    fn_glUniform2fv glUniform2fv;
    fn_glGenBuffers glGenBuffers;
    fn_glDeleteBuffers glDeleteBuffers;
    fn_glBindBuffer glBindBuffer;
    fn_glBufferData glBufferData;
    fn_glGenVertexArrays glGenVertexArrays;
    fn_glDeleteVertexArrays glDeleteVertexArrays;
    fn_glBindVertexArray glBindVertexArray;
    fn_glEnableVertexAttribArray glEnableVertexAttribArray;
    fn_glVertexAttribPointer glVertexAttribPointer;
    fn_glVertexAttribIPointer glVertexAttribIPointer;
    fn_glVertexAttribDivisor glVertexAttribDivisor;
    fn_glGenTextures glGenTextures;
    fn_glDeleteTextures glDeleteTextures;
    fn_glBindTexture glBindTexture;
    fn_glActiveTexture glActiveTexture;
    fn_glTexParameteri glTexParameteri;
    fn_glTexImage2D glTexImage2D;
    fn_glTexSubImage2D glTexSubImage2D;
    fn_glGenerateMipmap glGenerateMipmap;
    fn_glCopyTexSubImage2D glCopyTexSubImage2D;
    fn_glGenFramebuffers glGenFramebuffers;
    fn_glDeleteFramebuffers glDeleteFramebuffers;
    fn_glBindFramebuffer glBindFramebuffer;
    fn_glFramebufferTexture2D glFramebufferTexture2D;
    fn_glDrawBuffers glDrawBuffers;
    fn_glReadBuffer glReadBuffer;
    fn_glPixelStorei glPixelStorei;
    fn_glViewport glViewport;
    fn_glScissor glScissor;
    fn_glEnable glEnable;
    fn_glDisable glDisable;
    fn_glBlendEquation glBlendEquation;
    fn_glBlendFunc glBlendFunc;
    fn_glColorMask glColorMask;
    fn_glClearColor glClearColor;
    fn_glClear glClear;
    fn_glDrawArrays glDrawArrays;
    fn_glDrawArraysInstanced glDrawArraysInstanced;
    fn_glFinish glFinish;
    fn_glGetError glGetError;
    fn_glBindSampler glBindSampler;
    fn_glReadPixels glReadPixels;

    fn_glXGetProcAddress glXGetProcAddress;
    fn_glXChooseFBConfig glXChooseFBConfig;
    fn_glXGetVisualFromFBConfig glXGetVisualFromFBConfig;
    fn_glXCreateContext glXCreateContext;
    fn_glXCreateWindow glXCreateWindow;
    fn_glXMakeCurrent glXMakeCurrent;
    fn_glXSwapBuffers glXSwapBuffers;
    fn_glXDestroyContext glXDestroyContext;
    fn_glXDestroyWindow glXDestroyWindow;
    fn_glXGetFBConfigAttrib glXGetFBConfigAttrib;
    fn_XDefaultRootWindow XDefaultRootWindow;
    fn_XDefaultScreen XDefaultScreen;
    fn_XCreateSimpleWindow XCreateSimpleWindow;
    fn_XCreateWindow XCreateWindow;
    fn_XDestroyWindow XDestroyWindow;
    fn_XCreateColormap XCreateColormap;
    fn_XFree XFree;
} VanishGl;

extern VanishGl vanish_gl;

#ifdef VANISH_GL_CALLS

#define glCreateShader        (vanish_gl.glCreateShader)
#define glShaderSource        (vanish_gl.glShaderSource)
#define glCompileShader       (vanish_gl.glCompileShader)
#define glGetShaderiv         (vanish_gl.glGetShaderiv)
#define glGetShaderInfoLog    (vanish_gl.glGetShaderInfoLog)
#define glDeleteShader        (vanish_gl.glDeleteShader)
#define glCreateProgram       (vanish_gl.glCreateProgram)
#define glAttachShader        (vanish_gl.glAttachShader)
#define glLinkProgram         (vanish_gl.glLinkProgram)
#define glGetProgramiv        (vanish_gl.glGetProgramiv)
#define glGetProgramInfoLog   (vanish_gl.glGetProgramInfoLog)
#define glDeleteProgram       (vanish_gl.glDeleteProgram)
#define glUseProgram          (vanish_gl.glUseProgram)
#define glGetUniformLocation  (vanish_gl.glGetUniformLocation)
#define glUniform1i           (vanish_gl.glUniform1i)
#define glUniform2f           (vanish_gl.glUniform2f)
#define glUniform2fv          (vanish_gl.glUniform2fv)
#define glGenBuffers          (vanish_gl.glGenBuffers)
#define glDeleteBuffers       (vanish_gl.glDeleteBuffers)
#define glBindBuffer          (vanish_gl.glBindBuffer)
#define glBufferData          (vanish_gl.glBufferData)
#define glGenVertexArrays     (vanish_gl.glGenVertexArrays)
#define glDeleteVertexArrays  (vanish_gl.glDeleteVertexArrays)
#define glBindVertexArray     (vanish_gl.glBindVertexArray)
#define glEnableVertexAttribArray (vanish_gl.glEnableVertexAttribArray)
#define glVertexAttribPointer (vanish_gl.glVertexAttribPointer)
#define glVertexAttribIPointer (vanish_gl.glVertexAttribIPointer)
#define glVertexAttribDivisor (vanish_gl.glVertexAttribDivisor)
#define glGenTextures         (vanish_gl.glGenTextures)
#define glDeleteTextures      (vanish_gl.glDeleteTextures)
#define glBindTexture         (vanish_gl.glBindTexture)
#define glActiveTexture       (vanish_gl.glActiveTexture)
#define glTexParameteri       (vanish_gl.glTexParameteri)
#define glTexImage2D          (vanish_gl.glTexImage2D)
#define glTexSubImage2D       (vanish_gl.glTexSubImage2D)
#define glGenerateMipmap      (vanish_gl.glGenerateMipmap)
#define glCopyTexSubImage2D   (vanish_gl.glCopyTexSubImage2D)
#define glGenFramebuffers     (vanish_gl.glGenFramebuffers)
#define glDeleteFramebuffers  (vanish_gl.glDeleteFramebuffers)
#define glBindFramebuffer     (vanish_gl.glBindFramebuffer)
#define glFramebufferTexture2D (vanish_gl.glFramebufferTexture2D)
#define glDrawBuffers         (vanish_gl.glDrawBuffers)
#define glReadBuffer          (vanish_gl.glReadBuffer)
#define glPixelStorei         (vanish_gl.glPixelStorei)
#define glViewport            (vanish_gl.glViewport)
#define glScissor             (vanish_gl.glScissor)
#define glEnable              (vanish_gl.glEnable)
#define glDisable             (vanish_gl.glDisable)
#define glBlendEquation       (vanish_gl.glBlendEquation)
#define glBlendFunc           (vanish_gl.glBlendFunc)
#define glColorMask           (vanish_gl.glColorMask)
#define glClearColor          (vanish_gl.glClearColor)
#define glClear               (vanish_gl.glClear)
#define glDrawArrays          (vanish_gl.glDrawArrays)
#define glDrawArraysInstanced (vanish_gl.glDrawArraysInstanced)
#define glFinish              (vanish_gl.glFinish)
#define glGetError            (vanish_gl.glGetError)
#define glBindSampler         (vanish_gl.glBindSampler)
#define glReadPixels          (vanish_gl.glReadPixels)

#endif /* VANISH_GL_CALLS */

#endif
