use crate::{model::Event, native, runtime::UiSender};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::SHCreateStdEnumFmtEtc,
    },
};
fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: 15,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}
#[implement(IDropTarget)]
struct Target {
    ui: UiSender,
    accepts_files: std::sync::atomic::AtomicBool,
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            *effect = if data
                .map(|d| d.QueryGetData(&format()).is_ok())
                .unwrap_or(false)
            {
                self.accepts_files
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                self.ui.send(Event::Drag {
                    x: point.x,
                    y: point.y,
                });
                DROPEFFECT_COPY
            } else {
                self.accepts_files
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }
    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            if self
                .accepts_files
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                self.ui.send(Event::Drag {
                    x: point.x,
                    y: point.y,
                });
                *effect = DROPEFFECT_COPY;
            } else {
                *effect = DROPEFFECT_NONE;
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.accepts_files
            .store(false, std::sync::atomic::Ordering::Relaxed);
        self.ui.send(Event::DragLeave);
        Ok(())
    }
    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            *effect = DROPEFFECT_NONE;
            self.accepts_files
                .store(false, std::sync::atomic::Ordering::Relaxed);
            if let Some(d) = data {
                if let Ok(mut medium) = d.GetData(&format()) {
                    let files = native::files_from_drop(medium.u.hGlobal.0 as isize);
                    ReleaseStgMedium(&mut medium);
                    if !files.is_empty() {
                        self.ui.send(Event::Files(files));
                        *effect = DROPEFFECT_COPY;
                    }
                }
            }
            if *effect == DROPEFFECT_NONE {
                self.ui.send(Event::DragLeave);
            }
        }
        Ok(())
    }
}
pub unsafe fn register(hwnd: isize, ui: UiSender) -> Result<IDropTarget> {
    let target: IDropTarget = Target {
        ui,
        accepts_files: std::sync::atomic::AtomicBool::new(false),
    }
    .into();
    RegisterDragDrop(HWND(hwnd as _), &target)?;
    Ok(target)
}
#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & 1 == 0 {
            DRAGDROP_S_DROP
        } else {
            HRESULT(0)
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}
#[implement(IDataObject)]
struct Data {
    paths: Vec<String>,
}
fn encode_drop_paths(paths: &[String]) -> Vec<u16> {
    let mut text = Vec::new();
    for path in paths {
        text.extend(path.encode_utf16());
        text.push(0);
    }
    text.push(0);
    text
}
impl IDataObject_Impl for Data_Impl {
    fn QueryGetData(&self, p: *const FORMATETC) -> HRESULT {
        unsafe {
            if !p.is_null() && (*p).cfFormat == 15 && (*p).tymed & 1 != 0 {
                HRESULT(0)
            } else {
                DV_E_FORMATETC
            }
        }
    }
    fn GetData(&self, p: *const FORMATETC) -> Result<STGMEDIUM> {
        self.QueryGetData(p).ok()?;
        unsafe {
            let text = encode_drop_paths(&self.paths);
            let size = std::mem::size_of::<native::DropFiles>();
            let memory = native::GlobalAlloc(0x42, size + text.len() * 2);
            if memory == 0 {
                return Err(E_OUTOFMEMORY.into());
            }
            let pointer = native::GlobalLock(memory);
            if pointer.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            std::ptr::write(
                pointer as *mut native::DropFiles,
                native::DropFiles {
                    offset: size as u32,
                    point: native::Point::default(),
                    nonclient: 0,
                    wide: 1,
                },
            );
            std::ptr::copy_nonoverlapping(
                text.as_ptr() as *const u8,
                (pointer as *mut u8).add(size),
                text.len() * 2,
            );
            native::GlobalUnlock(memory);
            Ok(STGMEDIUM {
                tymed: 1,
                u: STGMEDIUM_0 {
                    hGlobal: HGLOBAL(memory as _),
                },
                ..Default::default()
            })
        }
    }
    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
        E_NOTIMPL
    }
    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn EnumFormatEtc(&self, d: u32) -> Result<IEnumFORMATETC> {
        if d == 1 {
            unsafe { SHCreateStdEnumFmtEtc(&[format()]) }
        } else {
            Err(E_NOTIMPL.into())
        }
    }
    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Option<&IAdviseSink>) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}
fn external_copy(result: HRESULT, effect: DROPEFFECT, over_self: bool) -> bool {
    result == DRAGDROP_S_DROP && effect.0 & DROPEFFECT_COPY.0 != 0 && !over_self
}
pub unsafe fn drag(paths: &[String], owner: isize) -> bool {
    if paths.is_empty() {
        return false;
    }
    let data: IDataObject = Data {
        paths: paths.to_vec(),
    }
    .into();
    let source: IDropSource = Source.into();
    let mut effect = DROPEFFECT_NONE;
    let result = DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect);
    let mut point = native::Point::default();
    if native::GetCursorPos(&mut point) == 0 {
        return false;
    }
    external_copy(result, effect, native::WindowFromPoint(point) == owner)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_completed_external_copies_consume_a_shelf_item() {
        assert!(external_copy(DRAGDROP_S_DROP, DROPEFFECT_COPY, false));
        assert!(!external_copy(DRAGDROP_S_CANCEL, DROPEFFECT_NONE, false));
        assert!(!external_copy(DRAGDROP_S_DROP, DROPEFFECT_NONE, false));
        assert!(!external_copy(DRAGDROP_S_DROP, DROPEFFECT_COPY, true));
    }
    #[test]
    fn encode_drop_paths_writes_double_null_terminated_wide_list() {
        let paths = vec!["C:\\a.txt".to_string(), "C:\\b.txt".to_string()];
        let encoded = encode_drop_paths(&paths);
        let expected: Vec<u16> = "C:\\a.txt\0C:\\b.txt\0\0".encode_utf16().collect();
        assert_eq!(encoded, expected);
    }
}
