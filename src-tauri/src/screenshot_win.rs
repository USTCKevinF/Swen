// Windows only. The overlay is transparent and never caches the desktop. Read
// pixels from the selected rectangle only after the user finishes the drag.
use std::sync::OnceLock;
use windows::{
    core::{w, Error, Result as WinResult},
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        Foundation::{COLORREF, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
        UI::{
            HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::{SetCapture, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
};

const UNAVAILABLE: &str =
    "系统文字识别不可用。请检查 Windows 的 OCR 语言包，或用 Win+Shift+S 截图后在随问中粘贴图片。";

pub fn selected_text(
    _app: &tauri::AppHandle,
    current: impl FnOnce() -> bool,
) -> Result<Option<String>, String> {
    // This runs on a blocking thread, never on Tauri's event loop.
    let result = unsafe {
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let result = select().and_then(|area| match area {
            Some(r) if current() => capture(r).map(Some),
            _ => Ok(None),
        });
        if !old.0.is_null() {
            SetThreadDpiAwarenessContext(old);
        }
        result
    };
    let Some(pixels) = result.map_err(|_| "无法截取所选区域，请缩小范围后重试")?
    else {
        return Ok(None);
    };
    recognize(&pixels).map(Some)
}

fn bounds(a: POINT, b: POINT) -> RECT {
    RECT {
        left: a.x.min(b.x),
        top: a.y.min(b.y),
        right: a.x.max(b.x),
        bottom: a.y.max(b.y),
    }
}

fn region(start: POINT, end: POINT, origin: POINT) -> Option<RECT> {
    let mut rect = bounds(start, end);
    if rect.right - rect.left < 3 || rect.bottom - rect.top < 3 {
        return None;
    }
    rect.left += origin.x;
    rect.right += origin.x;
    rect.top += origin.y;
    rect.bottom += origin.y;
    Some(rect)
}

// Forward synchronous deactivation to this window's own message loop. Do not
// post WM_QUIT: this thread belongs to the async runtime and will be reused.
unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(
        msg,
        WM_CANCELMODE | WM_CAPTURECHANGED | WM_KILLFOCUS | WM_DISPLAYCHANGE | WM_CLOSE
    ) {
        let _ = PostMessageW(hwnd, WM_APP, WPARAM(0), LPARAM(0));
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, w, l)
}

unsafe fn select() -> WinResult<Option<RECT>> {
    const CLASS: windows::core::PCWSTR = w!("Swen.RegionPicker");
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    let instance = HINSTANCE(GetModuleHandleW(None)?.0);
    let cursor = LoadCursorW(None, IDC_CROSS)?;
    if !*REGISTERED.get_or_init(|| {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(overlay_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: CLASS,
            ..Default::default()
        }) != 0
    }) {
        return Err(Error::from_win32());
    }
    let origin = POINT {
        x: GetSystemMetrics(SM_XVIRTUALSCREEN),
        y: GetSystemMetrics(SM_YVIRTUALSCREEN),
    };
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        CLASS,
        w!("随问"),
        WS_POPUP,
        origin.x,
        origin.y,
        GetSystemMetrics(SM_CXVIRTUALSCREEN),
        GetSystemMetrics(SM_CYVIRTUALSCREEN),
        HWND::default(),
        HMENU::default(),
        instance,
        None,
    )?;
    let result = drag(hwnd, origin);
    let _ = DestroyWindow(hwnd);
    result
}

unsafe fn drag(hwnd: HWND, origin: POINT) -> WinResult<Option<RECT>> {
    // White punches a clear hole through the dimmed overlay.
    SetLayeredWindowAttributes(hwnd, COLORREF(0xffffff), 72, LWA_ALPHA | LWA_COLORKEY)?;
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = InvalidateRect(hwnd, None, false);
    let mut start = None;
    let mut end = POINT::default();
    let mut msg = MSG::default();
    loop {
        match GetMessageW(&mut msg, hwnd, 0, 0).0 {
            -1 => return Err(Error::from_win32()),
            0 => return Ok(None),
            _ => {}
        }
        // MSG.pt has full-width screen coordinates, even on very wide desktops.
        let point = POINT {
            x: msg.pt.x - origin.x,
            y: msg.pt.y - origin.y,
        };
        match msg.message {
            WM_APP | WM_RBUTTONDOWN => return Ok(None),
            WM_KEYDOWN | WM_SYSKEYDOWN if msg.wParam.0 == VK_ESCAPE.0 as usize => return Ok(None),
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                start = Some(point);
                end = point;
            }
            WM_MOUSEMOVE => {
                if let Some(a) = start {
                    let _ = InvalidateRect(hwnd, Some(&bounds(a, end)), false);
                    end = point;
                    let _ = InvalidateRect(hwnd, Some(&bounds(a, end)), false);
                }
            }
            WM_LBUTTONUP => return Ok(start.and_then(|a| region(a, point, origin))),
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                FillRect(dc, &paint.rcPaint, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                if let Some(a) = start {
                    FillRect(dc, &bounds(a, end), HBRUSH(GetStockObject(WHITE_BRUSH).0));
                }
                let _ = EndPaint(hwnd, &paint);
            }
            _ => {
                DispatchMessageW(&msg);
            }
        }
    }
}

struct Pixels {
    width: i32,
    height: i32,
    bytes: Vec<u8>,
}

unsafe fn capture(r: RECT) -> WinResult<Pixels> {
    let screen = GetDC(HWND::default());
    if screen.is_invalid() {
        return Err(Error::from_win32());
    }
    let result = draw(r.right - r.left, r.bottom - r.top, |dc, width, height| {
        BitBlt(dc, 0, 0, width, height, screen, r.left, r.top, SRCCOPY)
    });
    ReleaseDC(HWND::default(), screen);
    result
}

unsafe fn draw(
    width: i32,
    height: i32,
    paint: impl FnOnce(HDC, i32, i32) -> WinResult<()>,
) -> WinResult<Pixels> {
    if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 16_777_216 {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    let dc = CreateCompatibleDC(HDC::default());
    if dc.is_invalid() {
        return Err(Error::from_win32());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down BGRA, no row padding
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0);
    let result = bitmap.and_then(|bitmap| {
        let old = SelectObject(dc, bitmap);
        let result = if old.is_invalid() || bits.is_null() {
            Err(Error::from_win32())
        } else {
            let result = paint(dc, width, height).and_then(|_| {
                GdiFlush().ok()?;
                // The DIB owns these bytes until DeleteObject. Copy before releasing it.
                let bytes =
                    std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize);
                Ok(Pixels {
                    width,
                    height,
                    bytes: bytes.to_vec(),
                })
            });
            SelectObject(dc, old);
            result
        };
        let _ = DeleteObject(bitmap);
        result
    });
    let _ = DeleteDC(dc);
    result
}

struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn recognize(input: &Pixels) -> Result<String, String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| UNAVAILABLE)?;
    let _runtime = Runtime;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| UNAVAILABLE)?;
    let max = OcrEngine::MaxImageDimension().map_err(|_| UNAVAILABLE)? as i32;
    if input.width.max(input.height) > max {
        return Err(format!(
            "框选区域超出系统文字识别限制，长边不能超过 {max} 像素"
        ));
    }
    let text = (|| -> WinResult<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&input.bytes)?;
        let image = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            input.width,
            input.height,
            BitmapAlphaMode::Ignore,
        )?;
        Ok(engine.RecognizeAsync(&image)?.get()?.Text()?.to_string())
    })()
    .map_err(|_| "系统文字识别失败，请尝试重新框选清晰文字")?;
    if text.trim().is_empty() {
        return Err("未识别到文字，请重新框选".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_drag_on_left_monitor_and_click_cancellation() {
        let origin = POINT { x: -1920, y: -180 };
        let a = POINT { x: 1600, y: 800 };
        let b = POINT { x: 200, y: 40 };
        let r = region(a, b, origin).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (-1720, -140, -320, 620));
        assert!(region(a, a, origin).is_none());
        assert!(region(a, POINT { x: 1601, y: 400 }, origin).is_none());
    }

    #[test]
    fn local_ocr_synthetic_bitmap() {
        // Never touch a desktop, user data or the clipboard, even on a local run.
        let pixels = unsafe {
            draw(480, 120, |dc, width, height| {
                FillRect(
                    dc,
                    &RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    HBRUSH(GetStockObject(WHITE_BRUSH).0),
                );
                let font = CreateFontW(-64, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, w!("Arial"));
                let old = SelectObject(dc, font);
                let result =
                    TextOutW(dc, 20, 20, &"123456789".encode_utf16().collect::<Vec<_>>()).ok();
                SelectObject(dc, old);
                let _ = DeleteObject(font);
                result
            })
            .unwrap()
        };
        assert_eq!(pixels.bytes.len(), 480 * 120 * 4);
        match recognize(&pixels) {
            Err(reason) if reason == UNAVAILABLE => {
                eprintln!("OCR unavailable on this host: {reason}")
            }
            Ok(text) => assert!(text.replace(' ', "").contains("123456789")),
            Err(reason) => panic!("{reason}"),
        }
    }
}
