use std::{ffi::OsStr, iter::once, os::windows::ffi::OsStrExt};

pub(super) fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(once(0)).collect()
}
