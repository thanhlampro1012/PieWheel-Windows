//! FFI tối thiểu tới Objective-C runtime, AppKit, CoreFoundation, CoreGraphics, CoreText,
//! ImageIO, Carbon (phím nóng) và Accessibility — không cần crate ngoài.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]

use std::ffi::{c_char, c_void, CStr, CString};

pub type Id = *mut c_void;
pub type Sel = *mut c_void;
pub type Class = *mut c_void;
pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CGContextRef = *mut c_void;
pub type CGColorRef = *mut c_void;
pub type CGColorSpaceRef = *mut c_void;
pub type CGImageRef = *mut c_void;
pub type CTFontRef = *const c_void;
pub type CTLineRef = *const c_void;
pub type AXUIElementRef = *const c_void;
pub type CGFloat = f64;
/// BOOL của Objective-C (1 byte trên cả arm64 lẫn x86_64).
pub type Bool = u8;
pub const YES: Bool = 1;
pub const NO: Bool = 0;
pub const NIL: Id = std::ptr::null_mut();

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize {
    pub width: CGFloat,
    pub height: CGFloat,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}
impl CGRect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        CGRect {
            origin: CGPoint { x, y },
            size: CGSize {
                width: w,
                height: h,
            },
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CGAffineTransform {
    pub a: CGFloat,
    pub b: CGFloat,
    pub c: CGFloat,
    pub d: CGFloat,
    pub tx: CGFloat,
    pub ty: CGFloat,
}
#[repr(C)]
pub struct CFRange {
    pub location: isize,
    pub length: isize,
}

#[link(name = "objc")]
extern "C" {
    pub fn objc_getClass(name: *const c_char) -> Class;
    pub fn sel_registerName(name: *const c_char) -> Sel;
    pub fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    pub fn objc_msgSend_stret();
    pub fn objc_allocateClassPair(sup: Class, name: *const c_char, extra: usize) -> Class;
    pub fn objc_registerClassPair(cls: Class);
    pub fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char)
        -> Bool;
}

#[link(name = "AppKit", kind = "framework")]
extern "C" {}
#[link(name = "Foundation", kind = "framework")]
extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub static kCFTypeDictionaryKeyCallBacks: c_void;
    pub static kCFTypeDictionaryValueCallBacks: c_void;
    pub static kCFRunLoopCommonModes: CFStringRef;
    pub static kCFBooleanTrue: CFTypeRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: Bool,
    ) -> CFStringRef;
    pub fn CFStringGetLength(s: CFStringRef) -> isize;
    pub fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: isize, enc: u32) -> Bool;
    pub fn CFStringGetMaximumSizeForEncoding(len: isize, enc: u32) -> isize;
    pub fn CFDictionaryCreate(
        alloc: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        n: isize,
        kcb: *const c_void,
        vcb: *const c_void,
    ) -> CFTypeRef;
    pub fn CFAttributedStringCreate(
        alloc: CFTypeRef,
        s: CFStringRef,
        attrs: CFTypeRef,
    ) -> CFTypeRef;
    pub fn CFURLCreateFromFileSystemRepresentation(
        alloc: CFTypeRef,
        buf: *const u8,
        len: isize,
        is_dir: Bool,
    ) -> CFTypeRef;
    pub fn CFAbsoluteTimeGetCurrent() -> f64;
    pub fn CFRunLoopGetMain() -> *mut c_void;
    pub fn CFRunLoopTimerCreate(
        alloc: CFTypeRef,
        fire: f64,
        interval: f64,
        flags: u64,
        order: isize,
        cb: extern "C" fn(*mut c_void, *mut c_void),
        ctx: *mut c_void,
    ) -> *mut c_void;
    pub fn CFRunLoopAddTimer(rl: *mut c_void, t: *mut c_void, mode: CFStringRef);
    pub fn CFRunLoopTimerInvalidate(t: *mut c_void);
    pub fn CFGetTypeID(cf: CFTypeRef) -> usize;
    pub fn CFStringGetTypeID() -> usize;
    pub fn CFArrayGetCount(a: CFTypeRef) -> isize;
    pub fn CFArrayGetValueAtIndex(a: CFTypeRef, i: isize) -> CFTypeRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub fn CGMainDisplayID() -> u32;
    pub fn CGDisplayBounds(d: u32) -> CGRect;
    pub fn CGEventCreate(src: CFTypeRef) -> CFTypeRef;
    pub fn CGEventGetLocation(e: CFTypeRef) -> CGPoint;
    pub fn CGEventCreateKeyboardEvent(src: CFTypeRef, key: u16, down: bool) -> CFTypeRef;
    pub fn CGEventSetFlags(e: CFTypeRef, flags: u64);
    pub fn CGEventPost(tap: u32, e: CFTypeRef);
    /// Phím đang được giữ? (`state` 1 = HID system state)
    pub fn CGEventSourceKeyState(state: u32, key: u16) -> bool;
    pub fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    pub fn CGColorSpaceRelease(cs: CGColorSpaceRef);
    pub fn CGColorCreate(cs: CGColorSpaceRef, comps: *const CGFloat) -> CGColorRef;
    pub fn CGColorRelease(c: CGColorRef);
    pub fn CGBitmapContextCreate(
        data: *mut c_void,
        w: usize,
        h: usize,
        bpc: usize,
        bpr: usize,
        cs: CGColorSpaceRef,
        info: u32,
    ) -> CGContextRef;
    pub fn CGBitmapContextCreateImage(ctx: CGContextRef) -> CGImageRef;
    pub fn CGContextRelease(ctx: CGContextRef);
    pub fn CGImageRelease(img: CGImageRef);
    pub fn CGImageGetWidth(img: CGImageRef) -> usize;
    pub fn CGImageGetHeight(img: CGImageRef) -> usize;
    pub fn CGContextDrawImage(ctx: CGContextRef, r: CGRect, img: CGImageRef);
    pub fn CGContextSaveGState(ctx: CGContextRef);
    pub fn CGContextRestoreGState(ctx: CGContextRef);
    pub fn CGContextTranslateCTM(ctx: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextScaleCTM(ctx: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextClearRect(ctx: CGContextRef, r: CGRect);
    pub fn CGContextSetRGBFillColor(
        ctx: CGContextRef,
        r: CGFloat,
        g: CGFloat,
        b: CGFloat,
        a: CGFloat,
    );
    pub fn CGContextSetRGBStrokeColor(
        ctx: CGContextRef,
        r: CGFloat,
        g: CGFloat,
        b: CGFloat,
        a: CGFloat,
    );
    pub fn CGContextSetLineWidth(ctx: CGContextRef, w: CGFloat);
    pub fn CGContextBeginPath(ctx: CGContextRef);
    pub fn CGContextClosePath(ctx: CGContextRef);
    pub fn CGContextMoveToPoint(ctx: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextAddLineToPoint(ctx: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGContextAddArc(
        ctx: CGContextRef,
        x: CGFloat,
        y: CGFloat,
        r: CGFloat,
        a0: CGFloat,
        a1: CGFloat,
        clockwise: i32,
    );
    pub fn CGContextAddEllipseInRect(ctx: CGContextRef, r: CGRect);
    pub fn CGContextAddArcToPoint(
        ctx: CGContextRef,
        x1: CGFloat,
        y1: CGFloat,
        x2: CGFloat,
        y2: CGFloat,
        r: CGFloat,
    );
    /// mode: 0 fill, 2 stroke, 3 fill + stroke.
    pub fn CGContextDrawPath(ctx: CGContextRef, mode: i32);
    pub fn CGContextSetShadowWithColor(
        ctx: CGContextRef,
        off: CGSize,
        blur: CGFloat,
        c: CGColorRef,
    );
    pub fn CGContextSetTextMatrix(ctx: CGContextRef, t: CGAffineTransform);
    pub fn CGContextSetTextPosition(ctx: CGContextRef, x: CGFloat, y: CGFloat);
    pub fn CGWindowListCreateImage(r: CGRect, opt: u32, win: u32, img_opt: u32) -> CGImageRef;
    pub fn CGImageGetDataProvider(img: CGImageRef) -> CFTypeRef;
    pub fn CGDataProviderCopyData(p: CFTypeRef) -> CFTypeRef;
    pub fn CGImageGetBytesPerRow(img: CGImageRef) -> usize;
    pub fn CGImageGetBitsPerPixel(img: CGImageRef) -> usize;
    pub fn CGPreflightScreenCaptureAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
    pub fn CFDataGetLength(d: CFTypeRef) -> isize;
}

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    pub static kCTFontAttributeName: CFStringRef;
    pub static kCTForegroundColorAttributeName: CFStringRef;
    pub fn CTFontCreateUIFontForLanguage(kind: u32, size: CGFloat, lang: CFStringRef) -> CTFontRef;
    pub fn CTLineCreateWithAttributedString(s: CFTypeRef) -> CTLineRef;
    pub fn CTLineCreateTruncatedLine(
        line: CTLineRef,
        width: f64,
        kind: u32,
        token: CTLineRef,
    ) -> CTLineRef;
    pub fn CTLineGetTypographicBounds(
        line: CTLineRef,
        ascent: *mut CGFloat,
        descent: *mut CGFloat,
        leading: *mut CGFloat,
    ) -> f64;
    pub fn CTLineDraw(line: CTLineRef, ctx: CGContextRef);
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    pub fn CGImageDestinationCreateWithURL(
        url: CFTypeRef,
        ty: CFStringRef,
        count: usize,
        opts: CFTypeRef,
    ) -> CFTypeRef;
    pub fn CGImageDestinationAddImage(d: CFTypeRef, img: CGImageRef, props: CFTypeRef);
    pub fn CGImageDestinationFinalize(d: CFTypeRef) -> bool;
    pub fn CGImageSourceCreateWithURL(url: CFTypeRef, opts: CFTypeRef) -> CFTypeRef;
    pub fn CGImageSourceCreateImageAtIndex(src: CFTypeRef, i: usize, opts: CFTypeRef)
        -> CGImageRef;
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct EventHotKeyID {
    pub signature: u32,
    pub id: u32,
}
#[repr(C)]
pub struct EventTypeSpec {
    pub class: u32,
    pub kind: u32,
}
pub type EventHandler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;
pub const EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
pub const EVENT_HOTKEY_PRESSED: u32 = 5;
pub const EVENT_HOTKEY_RELEASED: u32 = 6;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    pub fn GetApplicationEventTarget() -> *mut c_void;
    pub fn InstallEventHandler(
        target: *mut c_void,
        handler: EventHandler,
        n: usize,
        list: *const EventTypeSpec,
        user: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    pub fn RegisterEventHotKey(
        code: u32,
        mods: u32,
        id: EventHotKeyID,
        target: *mut c_void,
        opts: u32,
        out: *mut *mut c_void,
    ) -> i32;
    pub fn UnregisterEventHotKey(r: *mut c_void) -> i32;
    pub fn GetEventKind(e: *mut c_void) -> u32;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;
    pub fn AXIsProcessTrusted() -> bool;
    pub fn AXIsProcessTrustedWithOptions(opts: CFTypeRef) -> bool;
    pub fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    pub fn AXUIElementCopyAttributeValue(
        e: AXUIElementRef,
        attr: CFStringRef,
        out: *mut CFTypeRef,
    ) -> i32;
    pub fn AXUIElementSetAttributeValue(e: AXUIElementRef, attr: CFStringRef, v: CFTypeRef) -> i32;
    pub fn AXValueCreate(ty: u32, ptr: *const c_void) -> CFTypeRef;
    pub fn AXValueGetValue(v: CFTypeRef, ty: u32, ptr: *mut c_void) -> bool;
}
/// `kAXValueCGPointType` / `kAXValueCGSizeType`.
pub const AX_POINT: u32 = 1;
pub const AX_SIZE: u32 = 2;

// ---------------------------------------------------------------------------
// Tiện ích Objective-C
// ---------------------------------------------------------------------------

pub fn cls(name: &str) -> Class {
    let c = CString::new(name).unwrap();
    unsafe { objc_getClass(c.as_ptr()) }
}

pub fn sel(name: &str) -> Sel {
    let c = CString::new(name).unwrap();
    unsafe { sel_registerName(c.as_ptr()) }
}

/// `[obj sel]` / `[obj sel:a]`… — ép `objc_msgSend` về đúng kiểu hàm (không dùng variadic).
pub unsafe fn send<R>(obj: Id, s: &str) -> R {
    let f: unsafe extern "C" fn(Id, Sel) -> R =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(obj, sel(s))
}
pub unsafe fn send1<A, R>(obj: Id, s: &str, a: A) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A) -> R =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(obj, sel(s), a)
}
pub unsafe fn send2<A, B, R>(obj: Id, s: &str, a: A, b: B) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B) -> R =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(obj, sel(s), a, b)
}
pub unsafe fn send3<A, B, C, R>(obj: Id, s: &str, a: A, b: B, c: C) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B, C) -> R =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(obj, sel(s), a, b, c)
}
pub unsafe fn send4<A, B, C, D, R>(obj: Id, s: &str, a: A, b: B, c: C, d: D) -> R {
    let f: unsafe extern "C" fn(Id, Sel, A, B, C, D) -> R =
        std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(obj, sel(s), a, b, c, d)
}

/// `[obj sel]` trả về `NSRect` (x86_64 cần `objc_msgSend_stret` cho struct lớn).
pub unsafe fn send_rect(obj: Id, s: &str) -> CGRect {
    #[cfg(target_arch = "x86_64")]
    {
        let f: unsafe extern "C" fn(*mut CGRect, Id, Sel) =
            std::mem::transmute(objc_msgSend_stret as unsafe extern "C" fn());
        let mut r = CGRect::default();
        f(&mut r, obj, sel(s));
        r
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        send::<CGRect>(obj, s)
    }
}

/// `NSString` (autorelease) từ `&str`.
pub fn ns_string(s: &str) -> Id {
    let c = CString::new(s.replace('\0', "")).unwrap();
    unsafe { send1(cls("NSString"), "stringWithUTF8String:", c.as_ptr()) }
}

/// `NSString` → `String`.
pub fn from_ns_string(s: Id) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let p: *const c_char = send(s, "UTF8String");
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

/// `CFString` (cần `CFRelease`).
pub fn cf_string(s: &str) -> CFStringRef {
    unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            0x0800_0100, // kCFStringEncodingUTF8
            NO,
        )
    }
}

/// `CFString` → `String` (không release).
pub fn from_cf_string(s: CFStringRef) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let n = CFStringGetMaximumSizeForEncoding(CFStringGetLength(s), 0x0800_0100) + 1;
        let mut buf = vec![0 as c_char; n as usize];
        if CFStringGetCString(s, buf.as_mut_ptr(), n, 0x0800_0100) == NO {
            return String::new();
        }
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

/// `CFURL` file (cần `CFRelease`).
pub fn cf_file_url(path: &std::path::Path) -> CFTypeRef {
    let s = path.to_string_lossy();
    unsafe {
        CFURLCreateFromFileSystemRepresentation(std::ptr::null(), s.as_ptr(), s.len() as isize, NO)
    }
}

/// Tạo lớp Objective-C con của `sup` với các method (`sel`, hàm, type encoding).
pub fn make_class(name: &str, sup: &str, methods: &[(&str, *const c_void, &str)]) -> Class {
    let existing = cls(name);
    if !existing.is_null() {
        return existing;
    }
    let cname = CString::new(name).unwrap();
    unsafe {
        let c = objc_allocateClassPair(cls(sup), cname.as_ptr(), 0);
        for (s, imp, ty) in methods {
            let t = CString::new(*ty).unwrap();
            class_addMethod(c, sel(s), *imp, t.as_ptr());
        }
        objc_registerClassPair(c);
        c
    }
}

/// Bọc `NSAutoreleasePool` quanh `f`.
pub fn autorelease<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        let pool: Id = send(send(cls("NSAutoreleasePool"), "alloc"), "init");
        let r = f();
        let _: () = send(pool, "drain");
        r
    }
}
