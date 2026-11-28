/* Loads GLX or EGL and OpenGL at run time. No development headers or
 * link-time libraries: the optional backend degrades to a clear error when
 * the session's libraries are not installed, and the Vulkan build stays
 * untouched.
 *
 * X11 uses GLX and libGL. EGL belongs to Wayland and is not opened on X11:
 * Mesa's EGL vendor would pull libgallium and LLVM (about 45 MB) into a
 * process that never calls EGL. Wayland uses EGL alone. */
#include "gl_defs.h"

#include <dlfcn.h>
#include <stdio.h>
#include <string.h>

VanishGl vanish_gl;

static void* egl_lib = NULL;
static void* gl_lib = NULL;
static void* x11_lib = NULL;
static int loaded_x11 = 0;
static int loaded_egl = 0;

static void* load_egl(const char* name) {
    if (!egl_lib) return NULL;
    return dlsym(egl_lib, name);
}

static void* get_gl_proc(const char* name) {
    void* proc = NULL;
    if (vanish_gl.glXGetProcAddress) proc = vanish_gl.glXGetProcAddress(name);
    if (!proc && vanish_gl.eglGetProcAddress)
        proc = vanish_gl.eglGetProcAddress(name);
    if (!proc && gl_lib) proc = dlsym(gl_lib, name);
    return proc;
}

#define LOAD_EGL(member, name) \
    vanish_gl.member = (fn_##member)load_egl(name); \
    if (!vanish_gl.member) fail = #name

#define LOAD_GL(member, name) \
    vanish_gl.member = (fn_##member)get_gl_proc(name); \
    if (!vanish_gl.member) gl_fail = name

static const char* gl_fail = NULL;

static void reset_loader(void) {
    if (egl_lib) {
        dlclose(egl_lib);
        egl_lib = NULL;
    }
    if (gl_lib) {
        dlclose(gl_lib);
        gl_lib = NULL;
    }
    if (x11_lib) {
        dlclose(x11_lib);
        x11_lib = NULL;
    }
    memset(&vanish_gl, 0, sizeof(vanish_gl));
    loaded_x11 = 0;
    loaded_egl = 0;
}

static int load_x11(void) {
    const char* missing = NULL;

    x11_lib = dlopen("libX11.so.6", RTLD_NOW | RTLD_LOCAL);
    if (!x11_lib) x11_lib = dlopen("libX11.so", RTLD_NOW | RTLD_LOCAL);
    if (x11_lib) {
        vanish_gl.XDefaultRootWindow = (fn_XDefaultRootWindow)dlsym(x11_lib, "XDefaultRootWindow");
        vanish_gl.XDefaultScreen = (fn_XDefaultScreen)dlsym(x11_lib, "XDefaultScreen");
        vanish_gl.XCreateWindow = (fn_XCreateWindow)dlsym(x11_lib, "XCreateWindow");
        vanish_gl.XDestroyWindow = (fn_XDestroyWindow)dlsym(x11_lib, "XDestroyWindow");
        vanish_gl.XCreateColormap = (fn_XCreateColormap)dlsym(x11_lib, "XCreateColormap");
        vanish_gl.XFree = (fn_XFree)dlsym(x11_lib, "XFree");
    }

    gl_lib = dlopen("libGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!gl_lib) gl_lib = dlopen("libGL.so", RTLD_NOW | RTLD_LOCAL);
    if (!gl_lib) {
        fprintf(stderr, "OpenGL: libGL is not available: %s\n", dlerror());
        reset_loader();
        return 0;
    }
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

    /* libGL exports the few Xlib names it needs; they are a fallback for a
     * session where libX11 itself is not visible under its usual name. */
    if (!vanish_gl.XDefaultRootWindow)
        vanish_gl.XDefaultRootWindow =
            (fn_XDefaultRootWindow)dlsym(gl_lib, "XDefaultRootWindow");
    if (!vanish_gl.XDefaultScreen)
        vanish_gl.XDefaultScreen = (fn_XDefaultScreen)dlsym(gl_lib, "XDefaultScreen");
    if (!vanish_gl.XCreateSimpleWindow)
        vanish_gl.XCreateSimpleWindow =
            (fn_XCreateSimpleWindow)dlsym(gl_lib, "XCreateSimpleWindow");
    if (!vanish_gl.XCreateWindow)
        vanish_gl.XCreateWindow = (fn_XCreateWindow)dlsym(gl_lib, "XCreateWindow");
    if (!vanish_gl.XDestroyWindow)
        vanish_gl.XDestroyWindow = (fn_XDestroyWindow)dlsym(gl_lib, "XDestroyWindow");
    if (!vanish_gl.XFree) vanish_gl.XFree = (fn_XFree)dlsym(gl_lib, "XFree");

    if (!vanish_gl.glXGetProcAddress) missing = "glXGetProcAddress";
    else if (!vanish_gl.glXChooseFBConfig) missing = "glXChooseFBConfig";
    else if (!vanish_gl.glXGetVisualFromFBConfig) missing = "glXGetVisualFromFBConfig";
    else if (!vanish_gl.glXCreateContext) missing = "glXCreateContext";
    else if (!vanish_gl.glXCreateWindow) missing = "glXCreateWindow";
    else if (!vanish_gl.glXMakeCurrent) missing = "glXMakeCurrent";
    else if (!vanish_gl.glXSwapBuffers) missing = "glXSwapBuffers";
    else if (!vanish_gl.glXDestroyContext) missing = "glXDestroyContext";
    else if (!vanish_gl.glXDestroyWindow) missing = "glXDestroyWindow";
    else if (!vanish_gl.glXGetFBConfigAttrib) missing = "glXGetFBConfigAttrib";
    else if (!vanish_gl.XDefaultRootWindow) missing = "XDefaultRootWindow";
    else if (!vanish_gl.XDefaultScreen) missing = "XDefaultScreen";
    else if (!vanish_gl.XCreateWindow) missing = "XCreateWindow";
    else if (!vanish_gl.XDestroyWindow) missing = "XDestroyWindow";
    else if (!vanish_gl.XCreateColormap) missing = "XCreateColormap";
    else if (!vanish_gl.XFree) missing = "XFree";
    if (missing) {
        fprintf(stderr, "OpenGL: GLX is missing %s\n", missing);
        reset_loader();
        return 0;
    }
    return 1;
}

static int load_egl_library(void) {
    const char* fail = NULL;

    egl_lib = dlopen("libEGL.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!egl_lib) egl_lib = dlopen("libEGL.so", RTLD_NOW | RTLD_LOCAL);
    if (!egl_lib) {
        fprintf(stderr, "OpenGL: libEGL is not available: %s\n", dlerror());
        reset_loader();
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
        reset_loader();
        return 0;
    }
    if (fail) {
        fprintf(stderr, "OpenGL: EGL is missing %s\n", fail);
        reset_loader();
        return 0;
    }
    if (!vanish_gl.eglBindAPI(EGL_OPENGL_API)) {
        fprintf(stderr, "OpenGL: EGL cannot bind the OpenGL API\n");
        reset_loader();
        return 0;
    }
    return 1;
}

static int load_gl_functions(void) {
    gl_fail = NULL;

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
    if (gl_fail) {
        fprintf(stderr, "OpenGL: the driver has no %s\n", gl_fail);
        return 0;
    }
    return 1;
}

int vanish_gl_load(int x11) {
    if (x11 ? loaded_x11 : loaded_egl) return 1;
    /* One process draws on one window system; mixing the two loaders would
     * leave the struct with one half missing. */
    if (loaded_x11 || loaded_egl) return 0;
    if (x11) {
        if (!load_x11()) return 0;
    } else {
        if (!load_egl_library()) return 0;
    }
    if (!load_gl_functions()) {
        reset_loader();
        return 0;
    }
    if (x11) loaded_x11 = 1;
    else loaded_egl = 1;
    return 1;
}
