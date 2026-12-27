//! Tells the desktop which application the window belongs to, so that Hyprland rules, the launcher
//! and its icon find it. raylib has no option for this and resets every hint right before it creates
//! the window. So `build.rs` has the linker send that one call through here.

use std::ffi::{c_char, c_int};

/// Also the name of the launcher entry and of the icon.
const NAME: &std::ffi::CStr = c"omarcity";
const X11_CLASS_NAME: c_int = 0x0002_4001;
const X11_INSTANCE_NAME: c_int = 0x0002_4002;
const WAYLAND_APP_ID: c_int = 0x0002_6001;

unsafe extern "C" {
    fn __real_glfwDefaultWindowHints();
    fn glfwWindowHintString(hint: c_int, value: *const c_char);
}

#[unsafe(no_mangle)]
extern "C" fn __wrap_glfwDefaultWindowHints() {
    // SAFETY: raylib calls this on its main thread after starting GLFW, which is all that both
    // functions ask for. GLFW copies the text.
    unsafe {
        __real_glfwDefaultWindowHints();
        for hint in [X11_CLASS_NAME, X11_INSTANCE_NAME, WAYLAND_APP_ID] {
            glfwWindowHintString(hint, NAME.as_ptr());
        }
    }
}
