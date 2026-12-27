use windows::{
    core::*,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::Com::{StructuredStorage::PropVariantToStringAlloc, *},
    },
};
#[repr(transparent)]
#[derive(Clone)]
struct Policy(IUnknown);
unsafe impl Interface for Policy {
    type Vtable = PolicyTable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
#[repr(C)]
struct PolicyTable {
    base: IUnknown_Vtbl,
    other: [usize; 10],
    set: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> HRESULT,
}
unsafe fn string(s: PWSTR) -> String {
    let v = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0.cast()));
    v
}
unsafe fn devices() -> Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}
pub fn current() -> Result<String> {
    unsafe {
        Ok(string(
            devices()?
                .GetDefaultAudioEndpoint(eRender, eMultimedia)?
                .GetId()?,
        ))
    }
}
pub fn find(part: &str) -> Result<String> {
    unsafe {
        let list = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            let v = d
                .OpenPropertyStore(STGM_READ)?
                .GetValue(&PKEY_Device_FriendlyName)?;
            if string(PropVariantToStringAlloc(&v)?).contains(part) {
                return Ok(string(d.GetId()?));
            }
        }
        Err(Error::from_hresult(HRESULT(0x80070490u32 as i32)))
    }
}
pub fn select(id: &str) -> Result<()> {
    unsafe {
        let obj: Policy = CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )?;
        let w = HSTRING::from(id);
        for role in 0..2 {
            (obj.vtable().set)(obj.as_raw(), PCWSTR(w.as_ptr()), role).ok()?
        }
        Ok(())
    }
}
