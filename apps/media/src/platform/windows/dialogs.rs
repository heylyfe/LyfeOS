#![allow(unsafe_code)]

use super::{os, wide_null};
use crate::{MediaError, Result};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_NONETWORKBUTTON, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_NONEWFOLDERBUTTON,
    BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};

pub fn choose_folder(hwnd: HWND, title: &str) -> Result<Option<PathBuf>> {
    let title = wide_null(title);
    let info = BROWSEINFOW {
        hwndOwner: hwnd,
        lpszTitle: PCWSTR(title.as_ptr()),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_NONEWFOLDERBUTTON,
        ..BROWSEINFOW::default()
    };
    let item = unsafe { SHBrowseForFolderW(&info) };
    if item.is_null() {
        return Ok(None);
    }
    let mut path = [0_u16; 260];
    let result = unsafe { SHGetPathFromIDListW(item, &mut path) };
    unsafe { CoTaskMemFree(Some(item.cast::<c_void>())) };
    if !result.as_bool() {
        return Err(MediaError::new("could not resolve the chosen local folder"));
    }
    let length = path
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(path.len());
    Ok(Some(path_from_wide(&path[..length])))
}

pub fn choose_subtitle(hwnd: HWND) -> Result<Option<PathBuf>> {
    choose_file(
        hwnd,
        "Open local subtitles",
        "Subtitles and lyrics\0*.srt;*.vtt;*.lrc\0All files\0*.*\0\0",
        false,
        None,
    )
}

pub fn choose_png_save(hwnd: HWND, current: &Path) -> Result<Option<PathBuf>> {
    let initial = current
        .file_stem()
        .map(|stem| format!("{}-edit.png", stem.to_string_lossy()))
        .unwrap_or_else(|| "media-edit.png".to_string());
    choose_file(
        hwnd,
        "Save a new PNG (the original is never overwritten)",
        "PNG image\0*.png\0\0",
        true,
        Some(Path::new(&initial)),
    )
}

fn choose_file(
    hwnd: HWND,
    title: &str,
    filter: &str,
    save: bool,
    initial: Option<&Path>,
) -> Result<Option<PathBuf>> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let filter = wide_null(filter);
    let mut file = vec![0_u16; 32_768];
    if let Some(initial) = initial {
        let wide: Vec<u16> = initial.as_os_str().encode_wide().collect();
        let length = wide.len().min(file.len() - 1);
        file[..length].copy_from_slice(&wide[..length]);
    }
    let title = wide_null(title);
    let extension = wide_null("png");
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(extension.as_ptr()),
        Flags: OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_NONETWORKBUTTON
            | if save {
                Default::default()
            } else {
                OFN_FILEMUSTEXIST
            },
        ..OPENFILENAMEW::default()
    };
    let accepted = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if accepted.as_bool() {
        let length = file
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(file.len());
        return Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
            &file[..length],
        ))));
    }
    let error = unsafe { CommDlgExtendedError() }.0;
    if error == 0 {
        Ok(None)
    } else {
        Err(os(
            "file dialog",
            windows::core::Error::from_hresult(windows::core::HRESULT(error as i32)),
        ))
    }
}

fn path_from_wide(value: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_wide(value))
}
