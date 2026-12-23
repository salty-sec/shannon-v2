//! Glass all the way through: asking the desktop to blur what is behind Shannon's window.
//!
//! The window itself is see-through (tauri.conf.json), so the interface decides how much of the desktop comes through.
//! Text over a sharp desktop is hard to read, so where the desktop can blur what's behind a window, Shannon asks for it:
//!
//! - KDE Plasma on Wayland, through its `org_kde_kwin_blur_manager` protocol;
//! - KDE Plasma (and other compositors that read the same hint) on X11, through a property on the window.
//!
//! Elsewhere `behind` answers false, and the interface keeps its ground nearly solid instead.
//!
//! The Wayland part talks to libwayland-client directly (GTK has it loaded already), on an event queue of its own, so
//! it doesn't disturb GTK's. The protocol is two small interfaces, described at the end of this file.

/// Blur (or stop blurring) what is behind the window. `radius` is the rounding of the window's corners, so the blur
/// doesn't show outside them. Call it on the main thread. From then on the blur follows the window's size by itself.
/// Says whether the desktop does it.
#[cfg(target_os = "linux")]
pub fn behind(window: &tauri::WebviewWindow, on: bool, radius: i32) -> bool {
    use gtk::prelude::*;
    use std::cell::Cell;
    thread_local! {
        /// What was asked for last, for when the size changes; None before the first time.
        static ASKED: Cell<Option<(bool, i32)>> = const { Cell::new(None) };
    }
    let Ok(gtk_window) = window.gtk_window() else {
        return false;
    };
    if ASKED.replace(Some((on, radius))).is_none() {
        gtk_window.connect_size_allocate(|w, _| {
            // Once GTK is done with the new size.
            let w = w.clone();
            gtk::glib::idle_add_local_once(move || {
                if let Some((true, radius)) = ASKED.get() {
                    apply(&w, true, radius);
                }
            });
        });
    }
    apply(&gtk_window, on, radius)
}

#[cfg(target_os = "linux")]
fn apply(gtk_window: &gtk::ApplicationWindow, on: bool, radius: i32) -> bool {
    use gtk::prelude::*;
    let radius = if gtk_window.is_maximized() { 0 } else { radius };
    let Some(gdk_window) = gtk_window.window() else {
        return false;
    };
    let (w, h) = (gdk_window.width(), gdk_window.height());
    let display = gdk_window.display();
    if display.type_().name() == "GdkWaylandDisplay" {
        // SAFETY: the display and window are GDK's own Wayland objects, alive for the length of the call, and this
        // runs on the main thread, as GDK asks.
        let done = unsafe { wayland::behind(&display, &gdk_window, on, w, h, radius) };
        // The new state is taken with the window's next frame.
        gtk_window.queue_draw();
        return done;
    }
    x11(&gdk_window, on, w, h, radius)
}

#[cfg(not(target_os = "linux"))]
pub fn behind(_window: &tauri::WebviewWindow, _on: bool, _radius: i32) -> bool {
    false
}

/// A `w` by `h` area with rounded corners, as rectangles (x, y, width, height): one per row at the corners, and one
/// for everything between.
pub fn rounded(w: i32, h: i32, radius: i32) -> Vec<(i32, i32, i32, i32)> {
    let r = radius.clamp(0, w.min(h) / 2);
    let mut rects = Vec::with_capacity(2 * r as usize + 1);
    for y in 0..r {
        // How far in from the side the corner's circle is, halfway down this row of pixels.
        let up = r as f64 - y as f64 - 0.5;
        let inset = (r as f64 - ((r * r) as f64 - up * up).max(0.0).sqrt()).ceil() as i32;
        rects.push((inset, y, w - 2 * inset, 1));
        rects.push((inset, h - 1 - y, w - 2 * inset, 1));
    }
    rects.push((0, r, w, h - 2 * r));
    rects
}

/// On X11 the hint is a property holding the area's rectangles.
#[cfg(target_os = "linux")]
fn x11(window: &gtk::gdk::Window, on: bool, w: i32, h: i32, radius: i32) -> bool {
    use gtk::gdk;
    let hint = gdk::Atom::intern("_KDE_NET_WM_BLUR_BEHIND_REGION");
    if !on {
        gdk::property_delete(window, &hint);
        return true;
    }
    let area: Vec<u64> = rounded(w, h, radius)
        .into_iter()
        .flat_map(|(x, y, w, h)| [x as u64, y as u64, w as u64, h as u64])
        .collect();
    gdk::property_change(
        window,
        &hint,
        &gdk::Atom::intern("CARDINAL"),
        32,
        gdk::PropMode::Replace,
        gdk::ChangeData::ULongs(&area),
    );
    // Whether a compositor reads it can't be asked here; Plasma's does.
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("KDE"))
}

#[cfg(target_os = "linux")]
mod wayland {
    use gtk::glib::translate::ToGlibPtr;
    use std::{
        cell::RefCell,
        ffi::{CStr, c_char, c_int, c_void},
        ptr::{null, null_mut},
    };

    #[repr(C)]
    pub struct Interface {
        name: *const c_char,
        version: c_int,
        method_count: c_int,
        methods: *const Message,
        event_count: c_int,
        events: *const Message,
    }
    #[repr(C)]
    pub struct Message {
        name: *const c_char,
        signature: *const c_char,
        types: *const *const Interface,
    }
    // SAFETY: these are constant descriptions, never written to.
    unsafe impl Sync for Interface {}
    unsafe impl Sync for Message {}
    struct Types<const N: usize>([*const Interface; N]);
    unsafe impl<const N: usize> Sync for Types<N> {}

    #[link(name = "wayland-client")]
    unsafe extern "C" {
        static wl_registry_interface: Interface;
        static wl_surface_interface: Interface;
        static wl_region_interface: Interface;
        fn wl_display_create_queue(display: *mut c_void) -> *mut c_void;
        fn wl_display_roundtrip_queue(display: *mut c_void, queue: *mut c_void) -> c_int;
        fn wl_display_flush(display: *mut c_void) -> c_int;
        fn wl_proxy_create_wrapper(proxy: *mut c_void) -> *mut c_void;
        fn wl_proxy_wrapper_destroy(wrapper: *mut c_void);
        fn wl_proxy_set_queue(proxy: *mut c_void, queue: *mut c_void);
        fn wl_proxy_get_version(proxy: *mut c_void) -> u32;
        fn wl_proxy_add_listener(
            proxy: *mut c_void,
            listener: *const c_void,
            data: *mut c_void,
        ) -> c_int;
        fn wl_proxy_marshal_flags(
            proxy: *mut c_void,
            opcode: u32,
            interface: *const Interface,
            version: u32,
            flags: u32,
            ...
        ) -> *mut c_void;
    }

    // Request numbers, in the order each interface lists them.
    const DISPLAY_GET_REGISTRY: u32 = 1;
    const REGISTRY_BIND: u32 = 0;
    const COMPOSITOR_CREATE_REGION: u32 = 1;
    const REGION_DESTROY: u32 = 0;
    const REGION_ADD: u32 = 1;
    const MANAGER_CREATE: u32 = 0;
    const MANAGER_UNSET: u32 = 1;
    const BLUR_COMMIT: u32 = 0;
    const BLUR_SET_REGION: u32 = 1;
    const BLUR_RELEASE: u32 = 2;
    /// The request is the object's last: free it with it.
    const DESTROY: u32 = 1;

    #[repr(C)]
    struct RegistryListener {
        global: extern "C" fn(*mut c_void, *mut c_void, u32, *const c_char, u32),
        remove: extern "C" fn(*mut c_void, *mut c_void, u32),
    }
    static LISTENER: RegistryListener = RegistryListener {
        global: on_global,
        remove: on_remove,
    };
    /// The blur manager's number in the registry, noted by the listener.
    extern "C" fn on_global(
        data: *mut c_void,
        _registry: *mut c_void,
        name: u32,
        interface: *const c_char,
        _version: u32,
    ) {
        // SAFETY: `data` is the `found` in `manager`, which outlives the round trip that calls this.
        unsafe {
            if CStr::from_ptr(interface) == c"org_kde_kwin_blur_manager" {
                *(data as *mut Option<u32>) = Some(name);
            }
        }
    }
    extern "C" fn on_remove(_: *mut c_void, _: *mut c_void, _: u32) {}

    struct Kept {
        /// The desktop's blur manager; null when it has none.
        manager: *mut c_void,
        /// The surface now blurred behind, and its blur object.
        surface: *mut c_void,
        blur: *mut c_void,
    }
    thread_local! {
        static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
    }

    /// Find the desktop's blur manager.
    unsafe fn manager(display: *mut c_void) -> *mut c_void {
        unsafe {
            let queue = wl_display_create_queue(display);
            let wrapper = wl_proxy_create_wrapper(display);
            if queue.is_null() || wrapper.is_null() {
                return null_mut();
            }
            wl_proxy_set_queue(wrapper, queue);
            let registry = wl_proxy_marshal_flags(
                wrapper,
                DISPLAY_GET_REGISTRY,
                &raw const wl_registry_interface,
                1,
                0,
                null::<c_void>(),
            );
            wl_proxy_wrapper_destroy(wrapper);
            if registry.is_null() {
                return null_mut();
            }
            // The registry (and this queue) live as long as the program, so a later change of the desktop's globals
            // still has somewhere to go; `found` only has to live through the round trip, since nothing dispatches
            // the queue after it.
            let mut found: Option<u32> = None;
            wl_proxy_add_listener(
                registry,
                (&raw const LISTENER).cast(),
                (&raw mut found).cast(),
            );
            if wl_display_roundtrip_queue(display, queue) < 0 {
                return null_mut();
            }
            let Some(name) = found else {
                return null_mut();
            };
            wl_proxy_marshal_flags(
                registry,
                REGISTRY_BIND,
                &raw const BLUR_MANAGER,
                1,
                0,
                name,
                BLUR_MANAGER.name,
                1u32,
                null::<c_void>(),
            )
        }
    }

    pub unsafe fn behind(
        display: &gtk::gdk::Display,
        window: &gtk::gdk::Window,
        on: bool,
        w: i32,
        h: i32,
        radius: i32,
    ) -> bool {
        unsafe {
            let gdk_display: *mut gtk::gdk::ffi::GdkDisplay = display.to_glib_none().0;
            let gdk_window: *mut gtk::gdk::ffi::GdkWindow = window.to_glib_none().0;
            let wl_display: *mut c_void =
                gdk_wayland_sys::gdk_wayland_display_get_wl_display(gdk_display.cast()).cast();
            let compositor: *mut c_void =
                gdk_wayland_sys::gdk_wayland_display_get_wl_compositor(gdk_display.cast()).cast();
            let surface: *mut c_void =
                gdk_wayland_sys::gdk_wayland_window_get_wl_surface(gdk_window.cast()).cast();
            if wl_display.is_null() || compositor.is_null() || surface.is_null() {
                return false;
            }
            KEPT.with_borrow_mut(|kept| {
                let k = kept.get_or_insert_with(|| Kept {
                    manager: manager(wl_display),
                    surface: null_mut(),
                    blur: null_mut(),
                });
                if k.manager.is_null() {
                    return false;
                }
                let version = wl_proxy_get_version(k.manager);
                // KWin looks at a blur's area when the surface gets a blur object, not when an object it already has
                // changes: every change needs a new one, and then the old one goes.
                let old = std::mem::replace(&mut k.blur, null_mut());
                let old_surface = std::mem::replace(&mut k.surface, null_mut());
                if !on && !old.is_null() && old_surface == surface {
                    wl_proxy_marshal_flags(k.manager, MANAGER_UNSET, null(), version, 0, surface);
                }
                if on {
                    k.blur = wl_proxy_marshal_flags(
                        k.manager,
                        MANAGER_CREATE,
                        &raw const BLUR,
                        version,
                        0,
                        null::<c_void>(),
                        surface,
                    );
                    k.surface = surface;
                    if k.blur.is_null() {
                        return false;
                    }
                    let region = wl_proxy_marshal_flags(
                        compositor,
                        COMPOSITOR_CREATE_REGION,
                        &raw const wl_region_interface,
                        wl_proxy_get_version(compositor),
                        0,
                        null::<c_void>(),
                    );
                    if region.is_null() {
                        return false;
                    }
                    let rv = wl_proxy_get_version(region);
                    // An empty region stands for the whole window, whatever its size: square corners need no more.
                    if radius > 0 {
                        for (x, y, w, h) in super::rounded(w, h, radius) {
                            wl_proxy_marshal_flags(region, REGION_ADD, null(), rv, 0, x, y, w, h);
                        }
                    }
                    wl_proxy_marshal_flags(k.blur, BLUR_SET_REGION, null(), version, 0, region);
                    wl_proxy_marshal_flags(k.blur, BLUR_COMMIT, null(), version, 0);
                    wl_proxy_marshal_flags(region, REGION_DESTROY, null(), rv, DESTROY);
                }
                if !old.is_null() {
                    wl_proxy_marshal_flags(old, BLUR_RELEASE, null(), version, DESTROY);
                }
                wl_display_flush(wl_display);
                true
            })
        }
    }

    // ── The protocol (KDE's blur.xml, version 1) ────────────────────────────────────────────────────────────────
    static CREATE_TYPES: Types<2> = Types([&raw const BLUR, &raw const wl_surface_interface]);
    static UNSET_TYPES: Types<1> = Types([&raw const wl_surface_interface]);
    static REGION_TYPES: Types<1> = Types([&raw const wl_region_interface]);
    static NO_TYPES: Types<1> = Types([null()]);

    static MANAGER_REQUESTS: [Message; 2] = [
        Message {
            name: c"create".as_ptr(),
            signature: c"no".as_ptr(),
            types: CREATE_TYPES.0.as_ptr(),
        },
        Message {
            name: c"unset".as_ptr(),
            signature: c"o".as_ptr(),
            types: UNSET_TYPES.0.as_ptr(),
        },
    ];
    static BLUR_REQUESTS: [Message; 3] = [
        Message {
            name: c"commit".as_ptr(),
            signature: c"".as_ptr(),
            types: NO_TYPES.0.as_ptr(),
        },
        Message {
            name: c"set_region".as_ptr(),
            signature: c"?o".as_ptr(),
            types: REGION_TYPES.0.as_ptr(),
        },
        Message {
            name: c"release".as_ptr(),
            signature: c"".as_ptr(),
            types: NO_TYPES.0.as_ptr(),
        },
    ];
    static BLUR_MANAGER: Interface = Interface {
        name: c"org_kde_kwin_blur_manager".as_ptr(),
        version: 1,
        method_count: 2,
        methods: MANAGER_REQUESTS.as_ptr(),
        event_count: 0,
        events: null(),
    };
    static BLUR: Interface = Interface {
        name: c"org_kde_kwin_blur".as_ptr(),
        version: 1,
        method_count: 3,
        methods: BLUR_REQUESTS.as_ptr(),
        event_count: 0,
        events: null(),
    };
}

#[cfg(test)]
mod tests {
    use super::rounded;

    #[test]
    fn corners_are_cut_and_the_middle_is_whole() {
        let rects = rounded(100, 60, 10);
        assert_eq!(rects.last(), Some(&(0, 10, 100, 40)));
        // The first row is the most cut, both ends of a row the same, and rows widen towards the middle.
        assert!(rects[0].0 > rects[2].0);
        assert!(
            rects
                .iter()
                .all(|(x, y, w, h)| *x >= 0 && *y >= 0 && x * 2 + w == 100 && y + h <= 60)
        );
        let covered: i32 = rects.iter().map(|r| r.3).sum();
        assert_eq!(covered, 60);
    }

    #[test]
    fn no_radius_is_one_rectangle() {
        assert_eq!(rounded(80, 40, 0), vec![(0, 0, 80, 40)]);
    }
}
