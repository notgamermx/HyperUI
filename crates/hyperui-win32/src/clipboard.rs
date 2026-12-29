//! Native Win32 clipboard monitoring and text read/write helpers.

use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalFree, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

const CF_UNICODETEXT_U32: u32 = 13;

pub fn register_listener(hwnd: HWND) {
    unsafe {
        let _ = AddClipboardFormatListener(hwnd);
    }
}

pub fn unregister_listener(hwnd: HWND) {
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd);
    }
}

/// Decode a bounded UTF-16 clipboard buffer. CF_UNICODETEXT must be NUL-terminated.
fn decode_clipboard_buffer(buffer: &[u16]) -> Option<String> {
    let end = buffer.iter().position(|unit| *unit == 0)?;
    Some(String::from_utf16_lossy(&buffer[..end]))
}

/// Read the current UTF-16 clipboard text, if present.
pub fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }

        let result = (|| {
            let handle: HANDLE = GetClipboardData(CF_UNICODETEXT_U32).ok()?;
            let global = HGLOBAL(handle.0);
            let byte_len = GlobalSize(global);
            let unit_len = byte_len / std::mem::size_of::<u16>();
            if unit_len == 0 {
                return None;
            }

            let ptr = GlobalLock(global) as *const u16;
            if ptr.is_null() {
                return None;
            }

            // Bound the scan to the allocation reported by GlobalSize. Always unlock
            // before returning, including when the clipboard data is malformed.
            let buffer = std::slice::from_raw_parts(ptr, unit_len);
            let text = decode_clipboard_buffer(buffer);
            let _ = GlobalUnlock(global);
            text
        })();

        let _ = CloseClipboard();
        result
    }
}

/// Write UTF-16 text to the Windows clipboard.
pub fn write_clipboard_text(text: &str) -> bool {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let bytes = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        // Allocate and populate the movable global-memory block before emptying the
        // clipboard. This avoids destroying the previous clipboard contents if
        // allocation or locking fails.
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            return false;
        };

        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(hmem);
            return false;
        }

        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(HWND::default()).is_err() {
            let _ = GlobalFree(hmem);
            return false;
        }

        let transferred = if EmptyClipboard().is_ok() {
            // On success, ownership of hmem transfers to the system. On failure,
            // the caller still owns it and must free it.
            SetClipboardData(CF_UNICODETEXT_U32, HANDLE(hmem.0)).is_ok()
        } else {
            false
        };

        if !transferred {
            let _ = GlobalFree(hmem);
        }
        let _ = CloseClipboard();
        transferred
    }
}

#[cfg(test)]
mod tests {
    use super::decode_clipboard_buffer;

    #[test]
    fn decodes_nul_terminated_clipboard_text() {
        assert_eq!(decode_clipboard_buffer(&[72, 105, 0, 88]), Some("Hi".into()));
    }

    #[test]
    fn accepts_empty_clipboard_text() {
        assert_eq!(decode_clipboard_buffer(&[0]), Some(String::new()));
    }

    #[test]
    fn rejects_unterminated_clipboard_data() {
        assert_eq!(decode_clipboard_buffer(&[72, 105]), None);
    }
}
