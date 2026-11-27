/* Loads EGL and OpenGL at run time. No development headers or link-time
 * libraries: the optional backend degrades to a clear error when EGL is not
 * installed, and the Vulkan build stays untouched. */
#include "gl_defs.h"

#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

VanishGl vanish_gl;

static void* egl_lib = NULL;
static void* gl_lib = NULL;
static void* x11_lib = NULL;

static void* load_egl(const char* name) {
    if (!egl_lib) return NULL;
    return dlsym(egl_lib, name);
}

#define LOAD_EGL(member, name) \
    vanish_gl.member = (fn_##member)load_egl(name); \
    if (!vanish_gl.member) fail = #name

#define LOAD_GL(member, name) \
    vanish_gl.member = (fn_##member)vanish_gl.eglGetProcAddress(name); \
    if (!vanish_gl.member) fail = name

int vanish_gl_load(void) {
    const char* fail = NULL;
    if (egl_lib) return 1;
    /* GLX and Xlib stay optional: a Wayland session needs only EGL. */
    x11_lib = dlopen("libX11.so.6", RTLD_NOW | RTLD_LOCAL);
    if (x11_lib) {
        vanish_gl.XDefaultRootWindow = (fn_XDefaultRootWindow)dlsym(x11_lib, "XDefaultRootWindow");
        vanish_gl.XDefaultScreen = (fn_XDefaultScreen)dlsym(x11_lib, "XDefaultScreen");
        vanish_gl.XCreateWindow = (fn_XCreateWindow)dlsym(x11_lib, "XCreateWindow");
        vanish_gl.XDestroyWindow = (fn_XDestroyWindow)dlsym(x11_lib, "XDestroyWindow");
        vanish_gl.XCreateColormap = (fn_XCreateColormap)dlsym(x11_lib, "XCreateColormap");
        vanish_gl.XFree = (fn_XFree)dlsym(x11_lib, "XFree");
    }
    gl_lib = dlopen("libGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (gl_lib) {
        vanish_gl.glXGetProcAddress =
            (fn_glXGetProcAddress)dlsym(gl_lib, "glXGetProcAddressARB");
        if (!vanish_gl.glXGetProcAddress)
            vanish_gl.glXGetProcAddress =
                (fn_glXGetProcAddress)dlsym(gl_lib, "glXGetProcAddress");
        vanish_gl.glXChooseFBConfig =
            (fn_glXChooseFBConfig)dlsym(gl_lib, "glXChooseFBConfig");
        vanish_gl.glXGetVisualFromFBConfig =
            (fn_glXGetVisualFromFBConfig)dlsym(gl_lib, "glXGetVisualFromFBConfig");
        vanish_gl.glXCreateContext =
            (fn_glXCreateContext)dlsym(gl_lib, "glXCreateContext");
        vanish_gl.glXCreateWindow =
            (fn_glXCreateWindow)dlsym(gl_lib, "glXCreateWindow");
        vanish_gl.glXMakeCurrent =
            (fn_glXMakeCurrent)dlsym(gl_lib, "glXMakeCurrent");
        vanish_gl.glXSwapBuffers =
            (fn_glXSwapBuffers)dlsym(gl_lib, "glXSwapBuffers");
        vanish_gl.glXDestroyContext =
            (fn_glXDestroyContext)dlsym(gl_lib, "glXDestroyContext");
        vanish_gl.glXDestroyWindow =
            (fn_glXDestroyWindow)dlsym(gl_lib, "glXDestroyWindow");
        vanish_gl.glXGetFBConfigAttrib =
            (fn_glXGetFBConfigAttrib)dlsym(gl_lib, "glXGetFBConfigAttrib");
        vanish_gl.XDefaultRootWindow =
            (fn_XDefaultRootWindow)dlsym(gl_lib, "XDefaultRootWindow");
        vanish_gl.XDefaultScreen =
            (fn_XDefaultScreen)dlsym(gl_lib, "XDefaultScreen");
        vanish_gl.XCreateSimpleWindow =
            (fn_XCreateSimpleWindow)dlsym(gl_lib, "XCreateSimpleWindow");
        vanish_gl.XCreateWindow =
            (fn_XCreateWindow)dlsym(gl_lib, "XCreateWindow");
        vanish_gl.XDestroyWindow =
            (fn_XDestroyWindow)dlsym(gl_lib, "XDestroyWindow");
        vanish_gl.XFree = (fn_XFree)dlsym(gl_lib, "XFree");
    }
    egl_lib = dlopen("libEGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!egl_lib) egl_lib = dlopen("libEGL.so", RTLD_NOW | RTLD_LOCAL);
    if (!egl_lib) {
        fprintf(stderr, "OpenGL: libEGL is not available: %s\n", dlerror());
        return 0;
    }

    LOAD_EGL(eglInitialize, "eglInitialize");
    LOAD_EGL(eglBindAPI, "eglBindAPI");
    LOAD_EGL(eglChooseConfig, "eglChooseConfig");
    LOAD_EGL(eglCreateContext, "eglCreateContext");
    LOAD_EGL(eglCreatePbufferSurface, "eglCreatePbufferSurface");
    LOAD_EGL(eglCreateWindowSurface, "eglCreateWindowSurface");
    LOAD_EGL(eglMakeCurrent, "eglMakeCurrent");
    LOAD_EGL(eglSwapBuffers, "eglSwapBuffers");
    LOAD_EGL(eglSwapInterval, "eglSwapInterval");
    LOAD_EGL(eglDestroySurface, "eglDestroySurface");
    LOAD_EGL(eglDestroyContext, "eglDestroyContext");
    LOAD_EGL(eglTerminate, "eglTerminate");
    LOAD_EGL(eglGetProcAddress, "eglGetProcAddress");
    LOAD_EGL(eglGetError, "eglGetError");
    LOAD_EGL(eglGetConfigAttrib, "eglGetConfigAttrib");
    LOAD_EGL(eglGetConfigs, "eglGetConfigs");
    LOAD_EGL(eglQueryString, "eglQueryString");
    /* Mesa exports the EGL 1.5 core names; older drivers only the EXT ones. */
    vanish_gl.eglGetPlatformDisplayEXT =
        (fn_eglGetPlatformDisplayEXT)vanish_gl.eglGetProcAddress("eglGetPlatformDisplayEXT");
    if (!vanish_gl.eglGetPlatformDisplayEXT)
        vanish_gl.eglGetPlatformDisplayEXT =
            (fn_eglGetPlatformDisplayEXT)load_egl("eglGetPlatformDisplayEXT");
    if (!vanish_gl.eglGetPlatformDisplayEXT)
        vanish_gl.eglGetPlatformDisplayEXT =
            (fn_eglGetPlatformDisplayEXT)load_egl("eglGetPlatformDisplay");
    vanish_gl.eglCreatePlatformWindowSurfaceEXT =
        (fn_eglCreatePlatformWindowSurfaceEXT)vanish_gl.eglGetProcAddress("eglCreatePlatformWindowSurfaceEXT");
    if (!vanish_gl.eglCreatePlatformWindowSurfaceEXT)
        vanish_gl.eglCreatePlatformWindowSurfaceEXT =
            (fn_eglCreatePlatformWindowSurfaceEXT)load_egl("eglCreatePlatformWindowSurfaceEXT");
    if (!vanish_gl.eglCreatePlatformWindowSurfaceEXT)
        vanish_gl.eglCreatePlatformWindowSurfaceEXT =
            (fn_eglCreatePlatformWindowSurfaceEXT)load_egl("eglCreatePlatformWindowSurface");
    if (!vanish_gl.eglGetPlatformDisplayEXT || !vanish_gl.eglCreatePlatformWindowSurfaceEXT) {
        fprintf(stderr, "OpenGL: EGL has no platform window support\n");
        dlclose(egl_lib); egl_lib = NULL;
        memset(&vanish_gl, 0, sizeof(vanish_gl));
        return 0;
    }
    if (fail) {
        fprintf(stderr, "OpenGL: EGL is missing %s\n", fail);
        dlclose(egl_lib); egl_lib = NULL;
        memset(&vanish_gl, 0, sizeof(vanish_gl));
        return 0;
    }
    if (!vanish_gl.eglBindAPI(EGL_OPENGL_API)) {
        fprintf(stderr, "OpenGL: EGL cannot bind the OpenGL API\n");
        dlclose(egl_lib); egl_lib = NULL;
        memset(&vanish_gl, 0, sizeof(vanish_gl));
        return 0;
    }

    LOAD_GL(glCreateShader, "glCreateShader");
    LOAD_GL(glShaderSource, "glShaderSource");
    LOAD_GL(glCompileShader, "glCompileShader");
    LOAD_GL(glGetShaderiv, "glGetShaderiv");
    LOAD_GL(glGetShaderInfoLog, "glGetShaderInfoLog");
    LOAD_GL(glDeleteShader, "glDeleteShader");
    LOAD_GL(glCreateProgram, "glCreateProgram");
    LOAD_GL(glAttachShader, "glAttachShader");
    LOAD_GL(glLinkProgram, "glLinkProgram");
    LOAD_GL(glGetProgramiv, "glGetProgramiv");
    LOAD_GL(glGetProgramInfoLog, "glGetProgramInfoLog");
    LOAD_GL(glDeleteProgram, "glDeleteProgram");
    LOAD_GL(glUseProgram, "glUseProgram");
    LOAD_GL(glGetUniformLocation, "glGetUniformLocation");
    LOAD_GL(glUniform1i, "glUniform1i");
    LOAD_GL(glUniform2f, "glUniform2f");
    LOAD_GL(glUniform2fv, "glUniform2fv");
    LOAD_GL(glGenBuffers, "glGenBuffers");
    LOAD_GL(glDeleteBuffers, "glDeleteBuffers");
    LOAD_GL(glBindBuffer, "glBindBuffer");
    LOAD_GL(glBufferData, "glBufferData");
    LOAD_GL(glGenVertexArrays, "glGenVertexArrays");
    LOAD_GL(glDeleteVertexArrays, "glDeleteVertexArrays");
    LOAD_GL(glBindVertexArray, "glBindVertexArray");
    LOAD_GL(glEnableVertexAttribArray, "glEnableVertexAttribArray");
    LOAD_GL(glVertexAttribPointer, "glVertexAttribPointer");
    LOAD_GL(glVertexAttribIPointer, "glVertexAttribIPointer");
    LOAD_GL(glVertexAttribDivisor, "glVertexAttribDivisor");
    LOAD_GL(glGenTextures, "glGenTextures");
    LOAD_GL(glDeleteTextures, "glDeleteTextures");
    LOAD_GL(glBindTexture, "glBindTexture");
    LOAD_GL(glActiveTexture, "glActiveTexture");
    LOAD_GL(glTexParameteri, "glTexParameteri");
    LOAD_GL(glTexImage2D, "glTexImage2D");
    LOAD_GL(glTexSubImage2D, "glTexSubImage2D");
    LOAD_GL(glGenerateMipmap, "glGenerateMipmap");
    LOAD_GL(glCopyTexSubImage2D, "glCopyTexSubImage2D");
    LOAD_GL(glGenFramebuffers, "glGenFramebuffers");
    LOAD_GL(glDeleteFramebuffers, "glDeleteFramebuffers");
    LOAD_GL(glBindFramebuffer, "glBindFramebuffer");
    LOAD_GL(glFramebufferTexture2D, "glFramebufferTexture2D");
    LOAD_GL(glDrawBuffers, "glDrawBuffers");
    LOAD_GL(glReadBuffer, "glReadBuffer");
    LOAD_GL(glPixelStorei, "glPixelStorei");
    LOAD_GL(glViewport, "glViewport");
    LOAD_GL(glScissor, "glScissor");
    LOAD_GL(glEnable, "glEnable");
    LOAD_GL(glDisable, "glDisable");
    LOAD_GL(glBlendEquation, "glBlendEquation");
    LOAD_GL(glBlendFunc, "glBlendFunc");
    LOAD_GL(glColorMask, "glColorMask");
    LOAD_GL(glClearColor, "glClearColor");
    LOAD_GL(glClear, "glClear");
    LOAD_GL(glDrawArrays, "glDrawArrays");
    LOAD_GL(glDrawArraysInstanced, "glDrawArraysInstanced");
    LOAD_GL(glFinish, "glFinish");
    LOAD_GL(glGetError, "glGetError");
    LOAD_GL(glBindSampler, "glBindSampler");
    LOAD_GL(glReadPixels, "glReadPixels");
    if (fail) {
        fprintf(stderr, "OpenGL: the driver has no %s\n", fail);
        dlclose(egl_lib); egl_lib = NULL;
        memset(&vanish_gl, 0, sizeof(vanish_gl));
        return 0;
    }
    return 1;
}
