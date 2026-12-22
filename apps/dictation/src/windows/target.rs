#![allow(unsafe_code)]

use crate::transcript::{unicode_batches, unicode_key_events};
use std::mem::size_of;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::{VariantClear, VT_BOOL, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationValuePattern, UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_IsEnabledPropertyId,
    UIA_IsPasswordPropertyId, UIA_TextPatternId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY,
};

pub struct Automation {
    inner: IUIAutomation,
    _apartment: ComApartment,
}

pub struct TargetSnapshot {
    element: IUIAutomationElement,
}

struct ComApartment;

impl ComApartment {
    fn new() -> Result<Self, String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|error| format!("cannot initialize Windows COM: {error}"))?;
        }
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

impl Automation {
    pub fn new() -> Result<Self, String> {
        let apartment = ComApartment::new()?;
        let inner = unsafe {
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|error| format!("cannot start UI Automation: {error}"))?
        };
        Ok(Self {
            inner,
            _apartment: apartment,
        })
    }

    pub fn capture_target(&self) -> Result<TargetSnapshot, String> {
        let element = self.validated_focus()?;
        Ok(TargetSnapshot { element })
    }

    pub fn insert_text(&self, target: &TargetSnapshot, text: &str) -> Result<(), String> {
        let events = unicode_key_events(text)?;
        for chunk in unicode_batches(&events) {
            let focused = self.validated_focus()?;
            let same = unsafe { self.inner.CompareElements(&target.element, &focused) }
                .map_err(|error| format!("cannot revalidate the focused control: {error}"))?;
            if same.0 == 0 {
                return Err("the focused control changed; dictation was not inserted".into());
            }
            let inputs: Vec<INPUT> = chunk
                .iter()
                .map(|event| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VIRTUAL_KEY(0),
                            wScan: event.unit,
                            dwFlags: if event.pressed {
                                KEYEVENTF_UNICODE
                            } else {
                                KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                            },
                            ..Default::default()
                        },
                    },
                })
                .collect();
            let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
            if sent != inputs.len() as u32 {
                return Err(format!(
                    "Windows accepted only {sent} of {} text events: {}",
                    inputs.len(),
                    std::io::Error::last_os_error()
                ));
            }
        }
        Ok(())
    }

    fn validated_focus(&self) -> Result<IUIAutomationElement, String> {
        unsafe {
            let focused = self
                .inner
                .GetFocusedElement()
                .map_err(|error| format!("cannot inspect the focused control: {error}"))?;
            let walker = self
                .inner
                .ControlViewWalker()
                .map_err(|error| format!("cannot walk the focused control tree: {error}"))?;
            let mut current = focused.clone();
            let mut password_verified = false;
            let mut editable = false;
            let mut reached_root = false;
            for _ in 0..32 {
                match bool_property(&current, UIA_IsPasswordPropertyId) {
                    Some(true) => {
                        return Err(
                            "dictation is blocked in a password field; nothing was typed".into(),
                        )
                    }
                    Some(false) => password_verified = true,
                    None => {}
                }
                if bool_property(&current, UIA_IsEnabledPropertyId) == Some(false) {
                    return Err("the focused control is disabled".into());
                }
                if is_editable_control(&current)? {
                    editable = true;
                }
                match walker.GetParentElement(&current) {
                    Ok(parent) => current = parent,
                    Err(_) => {
                        reached_root = true;
                        break;
                    }
                }
            }
            if reached_root && password_verified && editable {
                Ok(focused)
            } else {
                Err(concat!(
                    "dictation requires an editable UI Automation control with an explicit ",
                    "IsPassword=false value; unknown or unsupported targets are refused"
                )
                .into())
            }
        }
    }
}

unsafe fn is_editable_control(element: &IUIAutomationElement) -> Result<bool, String> {
    let Some(control_type) = (unsafe { int_property(element, UIA_ControlTypePropertyId) }) else {
        return Ok(false);
    };
    if ![
        UIA_EditControlTypeId.0,
        UIA_DocumentControlTypeId.0,
        UIA_ComboBoxControlTypeId.0,
    ]
    .contains(&control_type)
    {
        return Ok(false);
    }
    if let Ok(pattern) =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
    {
        let read_only = unsafe { pattern.CurrentIsReadOnly() }
            .map(|value| value.0 != 0)
            .unwrap_or(false);
        if read_only {
            return Err("the focused control is read-only".into());
        }
        return Ok(true);
    }
    Ok(
        unsafe { element.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) }
            .is_ok(),
    )
}

unsafe fn bool_property(
    element: &IUIAutomationElement,
    property: windows::Win32::UI::Accessibility::UIA_PROPERTY_ID,
) -> Option<bool> {
    let mut value = unsafe { element.GetCurrentPropertyValue(property) }.ok()?;
    let inner = unsafe { &*value.Anonymous.Anonymous };
    let result = if inner.vt == VT_BOOL {
        Some(unsafe { inner.Anonymous.boolVal }.0 != 0)
    } else {
        None
    };
    let _ = unsafe { VariantClear(&mut value) };
    result
}

unsafe fn int_property(
    element: &IUIAutomationElement,
    property: windows::Win32::UI::Accessibility::UIA_PROPERTY_ID,
) -> Option<i32> {
    let mut value = unsafe { element.GetCurrentPropertyValue(property) }.ok()?;
    let inner = unsafe { &*value.Anonymous.Anonymous };
    let result = if inner.vt == VT_I4 {
        Some(unsafe { inner.Anonymous.lVal })
    } else {
        None
    };
    let _ = unsafe { VariantClear(&mut value) };
    result
}
