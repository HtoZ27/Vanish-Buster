//! Renderer choice: what the user asked for, what is running, and the message
//! printed when neither renderer can start.
//!
//! The two states are separate on purpose. The settings popup changes the
//! renderer remembered for the next start, while the running Raven library
//! keeps the renderer it started with: transparency and the desktop backdrop
//! read the active one, never the requested one.

use std::sync::atomic::{AtomicBool, Ordering};

/// The renderer remembered for the next start (settings or flags).
static REQUESTED_GL: AtomicBool = AtomicBool::new(false);
/// The renderer the running window actually uses.
static ACTIVE_GL: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renderer {
    Vulkan,
    Gl,
}

impl Renderer {
    pub fn is_gl(self) -> bool {
        self == Renderer::Gl
    }
}

/// What the command line and the saved settings ask for: `--gl` wins, then
/// `--vulkan`, then the saved choice, then the Vulkan default.
pub fn requested(force_gl: bool, force_vulkan: bool, saved: Option<&str>) -> Renderer {
    if force_gl {
        Renderer::Gl
    } else if force_vulkan {
        Renderer::Vulkan
    } else if saved == Some("gl") {
        Renderer::Gl
    } else {
        Renderer::Vulkan
    }
}

pub fn set_requested(renderer: Renderer) {
    REQUESTED_GL.store(renderer.is_gl(), Ordering::Relaxed);
}

pub fn requested_gl() -> bool {
    REQUESTED_GL.load(Ordering::Relaxed)
}

pub fn set_active(renderer: Renderer) {
    ACTIVE_GL.store(renderer.is_gl(), Ordering::Relaxed);
}

pub fn active_gl() -> bool {
    ACTIVE_GL.load(Ordering::Relaxed)
}

/// A failed Vulkan start may retry with OpenGL unless this is a headless run,
/// OpenGL was asked for, or `--vulkan` forced Vulkan.
pub fn may_fall_back(headless: bool, requested: Renderer, force_vulkan: bool) -> bool {
    !headless && requested == Renderer::Vulkan && !force_vulkan
}

/// The renderer the window runs with after the start attempts, and whether a
/// fallback that started should be remembered for the next start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Started {
    pub active: Renderer,
    pub remember_gl: bool,
}

pub fn started(requested: Renderer, fell_back: bool) -> Started {
    Started {
        active: if requested.is_gl() || fell_back {
            Renderer::Gl
        } else {
            Renderer::Vulkan
        },
        remember_gl: fell_back,
    }
}

/// The message printed when the library did not start. It names what was
/// tried, so a missing display or a forced `--gl` is not reported as a
/// missing Vulkan driver.
pub fn failure_message(headless: bool, requested: Renderer, tried_fallback: bool) -> String {
    let start = "vanish-buster-gui: the graphical library could not start";
    if headless {
        return format!("{start} in headless mode");
    }
    match requested {
        Renderer::Gl => format!(
            "{start} with OpenGL (an X11 or Wayland display and libGL/libEGL are needed)"
        ),
        Renderer::Vulkan if tried_fallback => format!(
            "{start} with Vulkan or the OpenGL fallback (an X11 or Wayland display, a Vulkan driver such as mesa-vulkan-drivers, and libGL/libEGL are needed)"
        ),
        Renderer::Vulkan => format!(
            "{start} with Vulkan (an X11 or Wayland display and a Vulkan driver such as mesa-vulkan-drivers are needed; --gl tries OpenGL)"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_override_the_saved_renderer() {
        assert_eq!(requested(true, false, Some("vulkan")), Renderer::Gl);
        assert_eq!(requested(false, true, Some("gl")), Renderer::Vulkan);
        assert_eq!(requested(false, false, Some("gl")), Renderer::Gl);
        assert_eq!(requested(false, false, Some("vulkan")), Renderer::Vulkan);
        assert_eq!(requested(false, false, None), Renderer::Vulkan);
    }

    #[test]
    fn the_fallback_runs_only_for_the_default_vulkan_window() {
        assert!(may_fall_back(false, Renderer::Vulkan, false));
        assert!(!may_fall_back(true, Renderer::Vulkan, false));
        assert!(!may_fall_back(false, Renderer::Vulkan, true));
        assert!(!may_fall_back(false, Renderer::Gl, false));
    }

    #[test]
    fn the_failure_message_names_what_was_tried() {
        let headless = failure_message(true, Renderer::Vulkan, false);
        assert!(headless.contains("headless"));

        let gl = failure_message(false, Renderer::Gl, false);
        assert!(gl.contains("OpenGL"));
        assert!(!gl.contains("Vulkan"));

        let vulkan = failure_message(false, Renderer::Vulkan, false);
        assert!(vulkan.contains("Vulkan"));
        assert!(vulkan.contains("--gl"));
        assert!(!vulkan.contains("fallback"));

        let both = failure_message(false, Renderer::Vulkan, true);
        assert!(both.contains("Vulkan"));
        assert!(both.contains("OpenGL"));
        assert!(both.contains("fallback"));
        assert!(both.contains("display"));
    }

    #[test]
    fn a_started_fallback_becomes_the_active_and_remembered_renderer() {
        let normal = started(Renderer::Vulkan, false);
        assert_eq!(normal.active, Renderer::Vulkan);
        assert!(!normal.remember_gl);

        let requested_gl = started(Renderer::Gl, false);
        assert_eq!(requested_gl.active, Renderer::Gl);
        assert!(!requested_gl.remember_gl);

        let fallback = started(Renderer::Vulkan, true);
        assert_eq!(fallback.active, Renderer::Gl);
        assert!(fallback.remember_gl);
    }
}
