//! Drives the window of another process, for the end-to-end tests: what it
//! shows is read through UI Automation, as a screen reader does, and input
//! is posted to that window alone. The mouse and the keyboard of the user
//! are never moved, and nothing typed can reach another application.

use nexora_core::AppError;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VariantClear};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId, UIA_HasKeyboardFocusPropertyId,
    UIA_IsEnabledPropertyId, UIA_NamePropertyId, UIA_ValueValuePropertyId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsWindowVisible, PostMessageW, WM_CHAR, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
};
use windows::core::BOOL;

/// A rectangle of the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge.
    pub right: i32,
    /// Bottom edge.
    pub bottom: i32,
}

/// What an element is, among the UI Automation control types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Control(pub i32);

impl Control {
    /// A button.
    pub const BUTTON: Self = Self(50000);
    /// A check box or a switch.
    pub const CHECK_BOX: Self = Self(50002);
    /// A field.
    pub const EDIT: Self = Self(50004);
    /// A list of choices that opens.
    pub const COMBO_BOX: Self = Self(50003);
    /// A link.
    pub const LINK: Self = Self(50005);
    /// An item of a list.
    pub const LIST_ITEM: Self = Self(50007);
    /// An item of a menu.
    pub const MENU_ITEM: Self = Self(50011);
    /// One choice among several.
    pub const RADIO: Self = Self(50013);
    /// A tab.
    pub const TAB: Self = Self(50019);
    /// A text.
    pub const TEXT: Self = Self(50020);
    /// A row or a cell of a table.
    pub const ROW: Self = Self(50029);
    /// A row of a tree.
    pub const TREE_ITEM: Self = Self(50024);
}

/// An element of the window.
#[derive(Clone, Debug)]
pub struct Element {
    /// What it is.
    pub control: Control,
    /// Its accessible name.
    pub name: String,
    /// Its value (a field).
    pub value: String,
    /// Where it is.
    pub bounds: Bounds,
    /// It can be used.
    pub enabled: bool,
    /// It has the focus.
    pub focused: bool,
}

/// The keys the tests press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Enter.
    Enter,
    /// Escape.
    Escape,
    /// Tab.
    Tab,
    /// Down arrow.
    Down,
    /// Backspace.
    Backspace,
    /// Space.
    Space,
    /// F9, which no shortcut uses by default.
    F9,
    /// F2: another name.
    F2,
    /// F8: the next problem.
    F8,
    /// F12: the definition.
    F12,
    /// The end of the line.
    End,
}

impl Key {
    const fn code(self) -> usize {
        match self {
            Self::Backspace => 0x08,
            Self::Space => 0x20,
            Self::F9 => 0x78,
            Self::F2 => 0x71,
            Self::F8 => 0x77,
            Self::F12 => 0x7B,
            Self::End => 0x23,
            Self::Tab => 0x09,
            Self::Enter => 0x0D,
            Self::Escape => 0x1B,
            Self::Down => 0x28,
        }
    }
}

/// What a window shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Pixels in a line.
    pub width: u32,
    /// Lines.
    pub height: u32,
    /// Red, green, blue and alpha of each pixel, from the top left.
    pub pixels: Vec<u8>,
}

/// The window of a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window(HWND);

/// UI Automation, for the thread that created it.
#[derive(Debug)]
pub struct Automation {
    api: IUIAutomation,
    cache: IUIAutomationCacheRequest,
}

/// The visible windows with a title of the process `pid`, front to back.
#[must_use]
pub fn windows_of(pid: u32) -> Vec<Window> {
    struct Search {
        pid: u32,
        found: Vec<Window>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the address of the `Search` below, alive and
        // used by nobody else during `EnumWindows`.
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut pid = 0;
        // SAFETY: a window given by Windows, and a valid place for its process.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
        // SAFETY: both calls only read the state of the window.
        let shown = unsafe { IsWindowVisible(hwnd).as_bool() && GetWindowTextLengthW(hwnd) > 0 };
        if pid == search.pid && shown {
            search.found.push(Window(hwnd));
        }
        true.into()
    }
    let mut search = Search {
        pid,
        found: Vec::new(),
    };
    // SAFETY: `visit` has the expected signature and `search` outlives the
    // call. An error leaves the windows found so far.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.found
}

/// Two threads that load UI Automation at the same moment make one fail.
static LOADING: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Automation {
    /// Connects to UI Automation.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if it is not available.
    pub fn new() -> Result<Self, AppError> {
        // SAFETY: initialises COM for this thread; calling it again is
        // allowed, and COM stays until the thread ends.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // Positions are those of the screen, whatever its scale.
        // SAFETY: changes this process only; refused when already chosen.
        let _ = unsafe {
            windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            )
        };
        let _loading = LOADING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: COM is initialised; the class implements the interface.
        let api: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }
            .map_err(AppError::internal)?;
        // SAFETY: a valid interface.
        let cache = unsafe { api.CreateCacheRequest() }.map_err(AppError::internal)?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_ValueValuePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_HasKeyboardFocusPropertyId,
        ] {
            // SAFETY: a valid interface and a known property.
            unsafe { cache.AddProperty(property) }.map_err(AppError::internal)?;
        }
        Ok(Self { api, cache })
    }

    /// Every element of `window`, in reading order.
    ///
    /// # Errors
    ///
    /// `INTERNAL` if the window is gone.
    pub fn elements(&self, window: Window) -> Result<Vec<Element>, AppError> {
        // SAFETY: the interfaces are valid; a window that is gone is an error.
        let list = unsafe {
            let root = self.api.ElementFromHandle(window.0).map_err(AppError::internal)?;
            let all = self.api.CreateTrueCondition().map_err(AppError::internal)?;
            root.FindAllBuildCache(TreeScope_Descendants, &all, &self.cache)
                .map_err(AppError::internal)?
        };
        // SAFETY: a valid array.
        let count = unsafe { list.Length() }.map_err(AppError::internal)?;
        Ok((0..count)
            // SAFETY: an index below the length.
            .filter_map(|i| unsafe { list.GetElement(i) }.ok())
            .map(|e| read(&e))
            .collect())
    }
}

/// The text of a value; empty when it is not a text.
fn text_of(mut value: VARIANT) -> String {
    // SAFETY: the field read is the one its type names; the value is ours
    // and freed once, after its text was copied.
    unsafe {
        let inner = &value.Anonymous.Anonymous;
        let text = if inner.vt == VT_BSTR {
            String::from_utf16_lossy(&inner.Anonymous.bstrVal)
        } else {
            String::new()
        };
        let _ = VariantClear(&raw mut value);
        text
    }
}

/// What the cache holds of an element; what is missing is left empty.
fn read(e: &IUIAutomationElement) -> Element {
    // SAFETY: every property was asked for in the cache request; one that an
    // element does not have is an error, not undefined.
    unsafe {
        let bounds = e.CachedBoundingRectangle().unwrap_or_default();
        Element {
            control: Control(e.CachedControlType().map_or_default(|c| c.0)),
            name: e.CachedName().map_or_default(|n| String::from_utf16_lossy(&n)),
            value: e
                .GetCachedPropertyValue(UIA_ValueValuePropertyId)
                .map_or_default(text_of),
            bounds: Bounds {
                left: bounds.left,
                top: bounds.top,
                right: bounds.right,
                bottom: bounds.bottom,
            },
            enabled: e.CachedIsEnabled().is_ok_and(BOOL::as_bool),
            focused: e.CachedHasKeyboardFocus().is_ok_and(BOOL::as_bool),
        }
    }
}

impl Window {
    fn post(self, message: u32, wparam: usize, lparam: isize) {
        // SAFETY: posts plain numbers; a window that is gone is an error.
        let _ = unsafe { PostMessageW(Some(self.0), message, WPARAM(wparam), LPARAM(lparam)) };
    }

    /// Where the window is.
    #[must_use]
    pub fn bounds(self) -> Bounds {
        let mut r = windows::Win32::Foundation::RECT::default();
        // SAFETY: a valid place for the rectangle; left empty when the
        // window is gone.
        let _ = unsafe { GetWindowRect(self.0, &raw mut r) };
        Bounds {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }

    fn at(self, x: i32, y: i32) -> Option<isize> {
        let mut point = windows::Win32::Foundation::POINT { x, y };
        // SAFETY: a valid place for the point.
        let known = unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(self.0, &raw mut point) };
        known
            .as_bool()
            .then_some(((point.y as isize & 0xFFFF) << 16) | (point.x as isize & 0xFFFF))
    }

    /// Moves the pointer to a point of the screen that is in the window.
    pub fn hover(self, x: i32, y: i32) {
        if let Some(at) = self.at(x, y) {
            self.post(WM_MOUSEMOVE, 0, at);
        }
    }

    /// Clicks a point of the screen that is in the window.
    pub fn click(self, x: i32, y: i32) {
        if let Some(at) = self.at(x, y) {
            self.post(WM_MOUSEMOVE, 0, at);
            self.post(WM_LBUTTONDOWN, 1, at);
            self.post(WM_LBUTTONUP, 0, at);
        }
    }

    /// Clicks a point of the screen that is in the window with the right
    /// button.
    pub fn right_click(self, x: i32, y: i32) {
        if let Some(at) = self.at(x, y) {
            self.post(WM_MOUSEMOVE, 0, at);
            self.post(WM_RBUTTONDOWN, 2, at);
            self.post(WM_RBUTTONUP, 0, at);
        }
    }

    /// Turns the wheel over a point of the screen, down when `notches` is
    /// negative.
    pub fn wheel(self, x: i32, y: i32, notches: i16) {
        let turn = notches.saturating_mul(120).cast_unsigned();
        let at = ((y as isize & 0xFFFF) << 16) | (x as isize & 0xFFFF);
        self.post(WM_MOUSEWHEEL, usize::from(turn) << 16, at);
    }

    /// What the window shows, even behind others; `None` when it is gone or
    /// not drawn.
    #[must_use]
    pub fn capture(self) -> Option<Image> {
        let mut area = windows::Win32::Foundation::RECT::default();
        // SAFETY: a valid place for the rectangle.
        unsafe { GetClientRect(self.0, &raw mut area) }.ok()?;
        let (width, height) = (area.right, area.bottom);
        let (columns, rows) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
        if columns == 0 || rows == 0 {
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?;
        info.bmiHeader.biWidth = width;
        // Negative: from the top.
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0_u8; columns * rows * 4];
        // SAFETY: the bitmap has the size of the window; the pixels are
        // copied in a buffer of that size, 4 bytes each, while the bitmap
        // is not selected; every object made here is freed once.
        let copied = unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let before = SelectObject(memory, bitmap.into());
            // The client area only (1), drawn by the graphics card (2).
            let drawn = PrintWindow(self.0, memory, PRINT_WINDOW_FLAGS(3)).as_bool();
            SelectObject(memory, before);
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                height.cast_unsigned(),
                Some(pixels.as_mut_ptr().cast()),
                &raw mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            drawn && lines == height
        };
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 0xFF;
        }
        copied.then_some(Image {
            width: width.cast_unsigned(),
            height: height.cast_unsigned(),
            pixels,
        })
    }

    /// Types a text where the focus of the window is.
    pub fn text(self, text: &str) {
        for unit in text.encode_utf16() {
            self.post(WM_CHAR, usize::from(unit), 1);
        }
    }

    /// Presses and releases a key.
    pub fn key(self, key: Key) {
        self.post(WM_KEYDOWN, key.code(), 1);
        self.post(WM_KEYUP, key.code(), 0xC000_0001_u32.cast_signed() as isize);
    }

    /// Asks the window to close, as its close button does.
    pub fn close(self) {
        self.post(WM_CLOSE, 0, 0);
    }
}
