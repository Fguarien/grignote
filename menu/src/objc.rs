#![allow(dead_code)] // copie de releve/src/objc.rs : toutes les enveloppes ne servent pas ici
#![allow(clippy::not_unsafe_ptr_arg_deref)] // Id = poignée ObjC opaque : enveloppes FFI, pas des déréférencements Rust
//! Liaison minimale au runtime Objective-C, écrite à la main (aucune crate) : libobjc, Foundation,
//! AppKit. `objc_msgSend` est transmuté vers la signature exacte de chaque appel (macro `send!`).
#![allow(non_snake_case)]
use std::ffi::{c_char, c_void, CStr, CString};

pub type Id = *mut c_void;
pub type Sel = *mut c_void;
pub const NIL: Id = std::ptr::null_mut();

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSPoint {
    pub x: f64,
    pub y: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSSize {
    pub w: f64,
    pub h: f64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NSRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect { x, y, w, h }
}

#[link(name = "objc")]
extern "C" {
    pub fn objc_getClass(n: *const c_char) -> Id;
    pub fn sel_registerName(n: *const c_char) -> Sel;
    pub fn objc_msgSend();
    fn objc_allocateClassPair(sup: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(cls: Id);
    fn class_addMethod(cls: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(p: *mut c_void);
}
#[link(name = "Foundation", kind = "framework")]
extern "C" {}
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    pub static NSApp: Id;
}
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: *const c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
}

pub fn cls(n: &str) -> Id {
    let c = CString::new(n).unwrap();
    unsafe { objc_getClass(c.as_ptr()) }
}
pub fn sel(n: &str) -> Sel {
    let c = CString::new(n).unwrap();
    unsafe { sel_registerName(c.as_ptr()) }
}

/// `send!(RetType, objet, "sélecteur:", Type: valeur, …)` : appel de méthode, signature explicite.
macro_rules! send {
    ($ret:ty, $obj:expr, $sel:expr $(, $t:ty : $a:expr)*) => {{
        let f: unsafe extern "C" fn($crate::objc::Id, $crate::objc::Sel $(, $t)*) -> $ret =
            unsafe { std::mem::transmute($crate::objc::objc_msgSend as *const ()) };
        unsafe { f($obj, $crate::objc::sel($sel) $(, $a)*) }
    }};
}
pub(crate) use send;

pub fn m0(o: Id, s: &str) -> Id {
    send!(Id, o, s)
}
pub fn m1(o: Id, s: &str, a: Id) -> Id {
    send!(Id, o, s, Id: a)
}
pub fn alloc_init(class: &str) -> Id {
    m0(m0(cls(class), "alloc"), "init")
}

/// NSString à partir d'un &str (autoreleased).
pub fn nss(t: &str) -> Id {
    let c = CString::new(t.replace('\0', "")).unwrap();
    send!(Id, cls("NSString"), "stringWithUTF8String:", *const c_char: c.as_ptr())
}

pub fn to_string(s: Id) -> String {
    if s.is_null() {
        return String::new();
    }
    let p = send!(*const c_char, s, "UTF8String");
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

pub fn is_kind(o: Id, class: &str) -> bool {
    !o.is_null() && send!(bool, o, "isKindOfClass:", Id: cls(class))
}

/// Exécute `f` dans un NSAutoreleasePool (obligatoire dans un thread qui parle à Cocoa).
pub fn with_pool<T>(f: impl FnOnce() -> T) -> T {
    let p = unsafe { objc_autoreleasePoolPush() };
    let r = f();
    unsafe { objc_autoreleasePoolPop(p) };
    r
}

/// Déclare (une fois) une sous-classe de `superclass` avec des méthodes en `extern "C"`.
/// `types` : encodage ObjC (`v@:@` = void, self, _cmd, id).
pub fn define_class(name: &str, superclass: &str, methods: &[(&str, *const c_void, &str)]) -> Id {
    let existing = cls(name);
    if !existing.is_null() {
        return existing;
    }
    let n = CString::new(name).unwrap();
    let c = unsafe { objc_allocateClassPair(cls(superclass), n.as_ptr(), 0) };
    for (s, imp, ty) in methods {
        let t = CString::new(*ty).unwrap();
        unsafe { class_addMethod(c, sel(s), *imp, t.as_ptr()) };
    }
    unsafe { objc_registerClassPair(c) };
    c
}

/// Exécute `f` sur le fil principal (file principale de GCD).
pub fn on_main(f: Box<dyn FnOnce() + Send>) {
    extern "C" fn tramp(ctx: *mut c_void) {
        let b: Box<Box<dyn FnOnce() + Send>> = unsafe { Box::from_raw(ctx as *mut _) };
        with_pool(|| (*b)());
    }
    let ctx = Box::into_raw(Box::new(f)) as *mut c_void;
    unsafe { dispatch_async_f(&_dispatch_main_q as *const u8 as *const c_void, ctx, tramp) };
}

pub fn array_count(a: Id) -> usize {
    if a.is_null() { 0 } else { send!(usize, a, "count") }
}
pub fn array_at(a: Id, i: usize) -> Id {
    send!(Id, a, "objectAtIndex:", usize: i)
}

pub fn nsurl_path(u: Id) -> String {
    if u.is_null() { String::new() } else { to_string(m0(u, "path")) }
}
pub fn file_url(p: &str) -> Id {
    send!(Id, cls("NSURL"), "fileURLWithPath:", Id: nss(p))
}

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

/// Lecture d'un NSRect rendu par valeur : `objc_msgSend_stret` sur x86_64 (structure de 32 octets
/// rendue par pointeur caché), `objc_msgSend` sur arm64.
pub fn get_rect(o: Id, s: &str) -> NSRect {
    #[cfg(target_arch = "x86_64")]
    {
        extern "C" {
            fn objc_msgSend_stret();
        }
        let f: unsafe extern "C" fn(*mut NSRect, Id, Sel) = unsafe { std::mem::transmute(objc_msgSend_stret as *const ()) };
        let mut r = NSRect::default();
        unsafe { f(&mut r, o, sel(s)) };
        r
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        send!(NSRect, o, s)
    }
}
