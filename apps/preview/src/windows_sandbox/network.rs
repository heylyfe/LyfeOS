use super::windows_error;
use crate::PreviewError;
use std::ffi::c_void;
use std::mem::zeroed;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::core::{GUID, PCWSTR};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::*;
use windows_sys::Win32::System::Rpc::RPC_C_AUTHN_WINNT;

pub(super) struct NetworkBlock {
    _engine: Engine,
}

struct Engine(HANDLE);

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            FwpmEngineClose0(self.0);
        }
    }
}

struct AppId(*mut FWP_BYTE_BLOB);

impl Drop for AppId {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let mut pointer = self.0.cast::<c_void>();
            unsafe {
                FwpmFreeMemory0(&mut pointer);
            }
        }
    }
}

impl NetworkBlock {
    pub(super) fn new(worker_path: &Path) -> Result<Self, PreviewError> {
        let mut session: FWPM_SESSION0 = unsafe { zeroed() };
        session.flags = FWPM_SESSION_FLAG_DYNAMIC;
        let mut engine = 0;
        let result =
            unsafe { FwpmEngineOpen0(null(), RPC_C_AUTHN_WINNT, null(), &session, &mut engine) };
        if result != 0 {
            return Err(windows_error("FwpmEngineOpen0(dynamic)", result));
        }
        let engine = Engine(engine);
        let wide_path = wide_null(worker_path.as_os_str());
        let mut app_id = null_mut();
        let result = unsafe { FwpmGetAppIdFromFileName0(wide_path.as_ptr(), &mut app_id) };
        if result != 0 {
            return Err(windows_error("FwpmGetAppIdFromFileName0", result));
        }
        let app_id = AppId(app_id);
        for (layer, name) in filter_layers() {
            add_filter(engine.0, layer, app_id.0, name)?;
        }
        Ok(Self { _engine: engine })
    }
}

fn filter_weight() -> FWP_VALUE0 {
    let mut weight: FWP_VALUE0 = unsafe { zeroed() };
    weight.r#type = FWP_UINT8;
    weight.Anonymous.uint8 = 15;
    weight
}

fn add_filter(
    engine: HANDLE,
    layer: GUID,
    app_id: *mut FWP_BYTE_BLOB,
    name: PCWSTR,
) -> Result<(), PreviewError> {
    let mut condition: FWPM_FILTER_CONDITION0 = unsafe { zeroed() };
    condition.fieldKey = FWPM_CONDITION_ALE_APP_ID;
    condition.matchType = FWP_MATCH_EQUAL;
    condition.conditionValue.r#type = FWP_BYTE_BLOB_TYPE;
    condition.conditionValue.Anonymous.byteBlob = app_id;
    let mut filter: FWPM_FILTER0 = unsafe { zeroed() };
    filter.displayData.name = name.cast_mut();
    filter.layerKey = layer;
    filter.subLayerKey = FWPM_SUBLAYER_UNIVERSAL;
    filter.weight = filter_weight();
    filter.numFilterConditions = 1;
    filter.filterCondition = &mut condition;
    filter.action.r#type = FWP_ACTION_BLOCK;
    let mut id = 0;
    let result = unsafe { FwpmFilterAdd0(engine, &filter, null_mut(), &mut id) };
    if result == 0 {
        Ok(())
    } else {
        Err(windows_error("FwpmFilterAdd0", result))
    }
}

fn filter_layers() -> [(GUID, PCWSTR); 8] {
    [
        (
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            windows_sys::w!("Preview worker outbound IPv4 connect block"),
        ),
        (
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            windows_sys::w!("Preview worker outbound IPv6 connect block"),
        ),
        (
            FWPM_LAYER_ALE_AUTH_LISTEN_V4,
            windows_sys::w!("Preview worker inbound IPv4 listen block"),
        ),
        (
            FWPM_LAYER_ALE_AUTH_LISTEN_V6,
            windows_sys::w!("Preview worker inbound IPv6 listen block"),
        ),
        (
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
            windows_sys::w!("Preview worker inbound IPv4 accept block"),
        ),
        (
            FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
            windows_sys::w!("Preview worker inbound IPv6 accept block"),
        ),
        (
            FWPM_LAYER_ALE_RESOURCE_ASSIGNMENT_V4,
            windows_sys::w!("Preview worker IPv4 address assignment block"),
        ),
        (
            FWPM_LAYER_ALE_RESOURCE_ASSIGNMENT_V6,
            windows_sys::w!("Preview worker IPv6 address assignment block"),
        ),
    ]
}

fn wide_null(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(Some(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_uses_the_documented_range_identifier() {
        let weight = filter_weight();
        assert_eq!(weight.r#type, FWP_UINT8);
        assert_eq!(unsafe { weight.Anonymous.uint8 }, 15);
    }
}
