// Read only the selection exposed by the foreground control. Simulating Ctrl+C
// would overwrite the clipboard and could send its previous contents on failure.
use windows::Win32::{
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    UI::{
        Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId,
        },
        WindowsAndMessaging::GetForegroundWindow,
    },
};

pub fn foreground() -> usize {
    // Only compare the handle, never dereference it or move a COM object between threads.
    unsafe { GetForegroundWindow().0 as usize }
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        // The only constructor below follows a successful CoInitializeEx on this worker.
        unsafe { CoUninitialize() };
    }
}

fn read() -> windows::core::Result<String> {
    // All interfaces remain in this apartment and drop before CoUninitialize.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _apartment = Apartment;
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let element = automation.GetFocusedElement()?;
        if element.CurrentIsPassword()?.as_bool() {
            return Ok(String::new());
        }
        let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId)?;
        let ranges = pattern.GetSelection()?;
        let mut result = Vec::new();
        let mut remaining = 65536;
        for i in 0..ranges.Length()?.min(32) {
            let part = ranges.GetElement(i)?.GetText(remaining + 1)?;
            if part.len() > remaining as usize {
                return Ok(String::new());
            }
            remaining -= part.len() as i32;
            if !part.is_empty() {
                result.push(part.to_string());
            }
        }
        Ok(result.join("\n"))
    }
}

pub fn selected_text(source: usize) -> Result<Option<String>, String> {
    if source == 0 || source != foreground() {
        return Ok(None);
    }
    let text = read().unwrap_or_default();
    if source != foreground() {
        return Ok(None);
    }
    if text.trim().is_empty() {
        return Err("没有读到选中文字。请重新选择，或复制后在随问里按 Ctrl+V。".to_owned());
    }
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    #[test]
    fn never_reads_the_clipboard_when_there_is_no_source() {
        assert_eq!(super::selected_text(0), Ok(None));
    }
}
