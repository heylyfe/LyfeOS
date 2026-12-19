//! Detached, immutable UIA item. No App access or window calls from callbacks.
#![allow(dead_code)]
use crate::win32::*;
use std::{
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
};

const POINTER: i32 = 0x80004003u32 as i32;
const NO_INTERFACE: i32 = 0x80004002u32 as i32;
const OOM: i32 = 0x8007000eu32 as i32;
const UNKNOWN: [u8; 16] = 0xc000000000000046u128.to_be_bytes();
const SIMPLE_ID: [u8; 16] = [
    0xd1, 0x68, 0xdd, 0xd6, 0xfd, 0x86, 0x32, 0x43, 0x86, 0x66, 0x9a, 0xbe, 0xde, 0xa2, 0xd2, 0x4c,
];
const FRAGMENT_ID: [u8; 16] = [
    0xa8, 0x3d, 0x06, 0xf7, 0x59, 0x83, 0x9c, 0x43, 0x92, 0x97, 0xbb, 0xc5, 0x29, 0x9a, 0x7d, 0x87,
];

#[repr(C)]
struct Item {
    simple: &'static IRawElementProviderSimpleVtbl,
    fragment: &'static IRawElementProviderFragmentVtbl,
    refs: AtomicU32,
    name: Vec<u16>,
    kind: i32,
    bounds: UiaRect,
}

/// Returns one owned Simple reference. Use physical screen coordinates.
/// A fully invisible item must have empty bounds.
pub fn item_provider(name: String, control_type: i32, rect: RECT) -> UiaPtr {
    let bounds = UiaRect {
        left: rect.left.into(),
        top: rect.top.into(),
        width: (rect.right.saturating_sub(rect.left)).max(0).into(),
        height: (rect.bottom.saturating_sub(rect.top)).max(0).into(),
    };
    Box::into_raw(Box::new(Item {
        simple: &SIMPLE,
        fragment: &FRAGMENT,
        refs: AtomicU32::new(1),
        name: name.encode_utf16().collect(),
        kind: control_type,
        bounds,
    }))
    .cast()
}

/// # Safety
/// Pass the original WM_GETOBJECT arguments and one owned Simple reference
/// (consumed here). UIA can reenter the window. Drop all App guards first.
pub unsafe fn return_provider(hwnd: HWND, wp: WPARAM, lp: LPARAM, provider: UiaPtr) -> LRESULT {
    let result = UiaReturnRawElementProvider(hwnd, wp, lp, provider);
    if !provider.is_null() {
        let table = *provider.cast::<*const IRawElementProviderSimpleVtbl>();
        ((*table).unknown.Release)(provider);
    }
    result
}

// All shims require a live COM reference and writable non-null output
// storage when supplied. Fragment points to the second vtable slot.
unsafe fn base(this: UiaPtr) -> *mut Item {
    if *this.cast::<*const IRawElementProviderFragmentVtbl>() == &FRAGMENT {
        this.byte_sub(std::mem::offset_of!(Item, fragment)).cast()
    } else {
        this.cast()
    }
}
unsafe extern "system" fn query(this: UiaPtr, id: *const [u8; 16], out: *mut UiaPtr) -> i32 {
    let Some(dst) = out.as_mut() else {
        return POINTER;
    };
    *dst = null_mut();
    let Some(id) = id.as_ref() else {
        return POINTER;
    };
    let obj = base(this);
    *dst = match *id {
        UNKNOWN | SIMPLE_ID => obj.cast(),
        FRAGMENT_ID => std::ptr::addr_of_mut!((*obj).fragment).cast(),
        _ => return NO_INTERFACE,
    };
    retain(this);
    0
}
unsafe extern "system" fn retain(this: UiaPtr) -> u32 {
    (*base(this)).refs.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn release(this: UiaPtr) -> u32 {
    let obj = base(this);
    let n = (*obj).refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(Box::from_raw(obj))
    }
    n
}
unsafe extern "system" fn options(_: UiaPtr, out: *mut i32) -> i32 {
    let Some(dst) = out.as_mut() else {
        return POINTER;
    };
    *dst = 2; // ProviderOptions_ServerSideProvider
    0
}
unsafe extern "system" fn empty(_: UiaPtr, out: *mut UiaPtr) -> i32 {
    let Some(dst) = out.as_mut() else {
        return POINTER;
    };
    *dst = null_mut();
    0
}
unsafe extern "system" fn unsupported(this: UiaPtr, _: i32, out: *mut UiaPtr) -> i32 {
    empty(this, out)
}
unsafe extern "system" fn focus(_: UiaPtr) -> i32 {
    0x80040204u32 as i32
} // UIA_E_NOTSUPPORTED
unsafe extern "system" fn bounds(this: UiaPtr, out: *mut UiaRect) -> i32 {
    let Some(dst) = out.as_mut() else {
        return POINTER;
    };
    *dst = (*base(this)).bounds;
    0
}

// Transfer a complete VT_ARRAY | VT_R8 to the caller, or destroy it on error.
unsafe fn rectangle(r: UiaRect, v: &mut UiaVariant) -> i32 {
    let array = SafeArrayCreateVector(5, 0, 4);
    if array.is_null() {
        return OOM;
    }
    for (i, mut value) in [r.left, r.top, r.width, r.height].into_iter().enumerate() {
        let hr = SafeArrayPutElement(array, &(i as i32), std::ptr::addr_of_mut!(value).cast());
        if hr < 0 {
            SafeArrayDestroy(array);
            return hr;
        }
    }
    v.vt = 0x2005;
    v.data[0] = array as usize;
    0
}

unsafe extern "system" fn property(this: UiaPtr, id: i32, out: *mut UiaVariant) -> i32 {
    if out.is_null() {
        return POINTER;
    }
    out.write(UiaVariant::default());
    let v = &mut *out;
    let item = &*base(this);
    match id {
        UIA_NAME_PROPERTY_ID => {
            let Ok(len) = u32::try_from(item.name.len()) else {
                return OOM;
            };
            let s = SysAllocStringLen(item.name.as_ptr(), len);
            if s.is_null() {
                return OOM;
            }
            v.vt = 8;
            v.data[0] = s as usize;
        }
        UIA_CONTROL_TYPE_PROPERTY_ID => {
            v.vt = 3;
            v.data[0] = item.kind as u32 as usize;
        }
        UIA_IS_OFFSCREEN_PROPERTY_ID => {
            v.vt = 11;
            if item.bounds.width == 0. || item.bounds.height == 0. {
                v.data[0] = 0xffff
            }
        }
        UIA_BOUNDING_RECTANGLE_PROPERTY_ID => return rectangle(item.bounds, v),
        _ => {} // VT_EMPTY
    }
    0
}
const IUNKNOWN: UiaUnknownVtbl = UiaUnknownVtbl {
    QueryInterface: query,
    AddRef: retain,
    Release: release,
};
static SIMPLE: IRawElementProviderSimpleVtbl = IRawElementProviderSimpleVtbl {
    unknown: IUNKNOWN,
    get_ProviderOptions: options,
    GetPatternProvider: unsupported,
    GetPropertyValue: property,
    get_HostRawElementProvider: empty,
};
static FRAGMENT: IRawElementProviderFragmentVtbl = IRawElementProviderFragmentVtbl {
    unknown: IUNKNOWN,
    Navigate: unsupported,
    GetRuntimeId: empty,
    get_BoundingRectangle: bounds,
    GetEmbeddedFragmentRoots: empty,
    SetFocus: focus,
    get_FragmentRoot: empty,
};
