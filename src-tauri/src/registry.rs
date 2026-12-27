//! The few values OpenDictate reads from the Windows registry, all of them the user's own.

use std::ptr;

use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    RRF_RT_REG_DWORD, RRF_RT_REG_QWORD,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A number, whichever size it has.
pub fn number(key: &str, name: &str) -> Option<u64> {
    let (key, name) = (wide(key), wide(name));
    let (mut value, mut size) = (0u64, 8u32);
    // SAFETY: both names end with a zero, and `size` tells how much room there is for the value.
    let failed = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD | RRF_RT_REG_QWORD, ptr::null_mut(), ptr::from_mut(&mut value).cast(), &mut size)
    };
    (failed == 0).then_some(value)
}

/// Waits until something in a key changes. False when that will never be known.
pub fn wait_for_change(key: &str) -> bool {
    let (path, mut open) = (wide(key), ptr::null_mut());
    // SAFETY: the key is closed again, and only when it was opened. Without an event to signal, the call itself waits.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_NOTIFY, &mut open) != 0 {
            return false;
        }
        let failed = RegNotifyChangeKeyValue(open, 0, REG_NOTIFY_CHANGE_LAST_SET, ptr::null_mut(), 0);
        RegCloseKey(open);
        failed == 0
    }
}

/// The names of the keys in one.
pub fn keys(key: &str) -> Vec<String> {
    let (path, mut open, mut names) = (wide(key), ptr::null_mut(), Vec::new());
    // SAFETY: the key is closed again below, and only when it was opened.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut open) } != 0 {
        return names;
    }
    for i in 0.. {
        // No name is longer than 255 signs.
        let (mut name, mut length) = ([0u16; 256], 256u32);
        // SAFETY: `length` tells how much room there is, and is told how much was needed.
        if unsafe { RegEnumKeyExW(open, i, name.as_mut_ptr(), &mut length, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) } != 0 {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..length as usize]));
    }
    // SAFETY: opened above.
    unsafe { RegCloseKey(open) };
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_is_there() {
        assert!(keys("Software").iter().any(|k| k == "Microsoft"));
        assert!(number(r"Control Panel\Nowhere", "Nothing").is_none() && keys(r"Software\Nowhere at all").is_empty());
    }
}
