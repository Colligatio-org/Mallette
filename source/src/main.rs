#![windows_subsystem = "windows"]
#![allow(unknown_lints, unsafe_op_in_unsafe_fn, non_snake_case, static_mut_refs)]

// Mallette：离线开发者工具箱，Rust + Win32，单文件。
// 源码就这一个文件。依赖 winapi 0.3 与 regex 1，见 Cargo.toml。
// 其它文件：build.rs（编资源）、src/mallette.rc + .ico（图标/版本）、.cargo/config.toml（静态 CRT）、build.ps1（出包）。
//
// 编译（Windows x64，需要 x86_64-pc-windows-gnu 工具链）：
//   rustup target add x86_64-pc-windows-gnu
//   cargo build --release        -> target\release\mallette.exe
//   .\build.ps1                  -> dist\Mallette-<版本>-win64.zip
// 图标和版本信息交给 windres 编，没装它也能编过，只是产物里没有这两样。
// remap 参数只在 build.ps1 里给，别写进 .cargo/config.toml，那份会随源码发出去。

use std::ffi::OsStr;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use winapi::shared::minwindef::*;
use winapi::shared::windef::*;
use winapi::um::commctrl::*;
use winapi::um::commdlg::*;
use winapi::um::libloaderapi::{GetModuleHandleW, LoadLibraryW};
use winapi::um::wingdi::*;
use winapi::um::winbase::{GetPrivateProfileStringW, WritePrivateProfileStringW};
use winapi::um::winuser::*;
use winapi::um::timezoneapi::*;

// ================= 控件 ID =================
const ID_TAB: i32 = 100;
const ID_LABEL_IN: i32 = 110; const ID_LABEL_OUT: i32 = 111; const ID_LABEL_EXTRA: i32 = 112;
const ID_INPUT: i32 = 200; const ID_OUTPUT_TEXT: i32 = 201; const ID_OUTPUT_TREE: i32 = 206;
const ID_ACTION: i32 = 202; const ID_EXTRA: i32 = 203; const ID_STATUS: i32 = 204;
const ID_IMPORT: i32 = 205; const ID_EXPORT: i32 = 209; const ID_CLEAR: i32 = 210;
const ID_VIEW_TEXT: i32 = 207; const ID_VIEW_TREE: i32 = 208;
const ID_PROGRESS: i32 = 211;

const EM_SETUNDOLIMIT: UINT = 0x041E;

// 菜单 ID
const ID_MENU_ZH: i32 = 300; const ID_MENU_EN: i32 = 301; const ID_MENU_EXIT: i32 = 302;
const ID_MENU_TOPMOST: i32 = 303; const ID_MENU_ABOUT: i32 = 304; const ID_MENU_GET_TS: i32 = 305;
const ID_MENU_HELP: i32 = 306;
const HOTKEY_TOGGLE: i32 = 1; const HOTKEY_TOPMOST: i32 = 2;

const WM_APP_JSON_DONE: UINT = WM_APP + 1;
const WM_APP_STREAM_START: UINT = WM_APP + 4;
const WM_APP_STREAM_CHUNK: UINT = WM_APP + 5;
const WM_APP_STREAM_DONE: UINT = WM_APP + 6;

const TIMER_HIDE_PROGRESS: usize = 1;
const TIMER_REGEX_DEBOUNCE: usize = 2;

static mut LANG_ZH: bool = true;
static mut CURRENT_TAB: usize = 0;

static mut FORMATTED_BYTES: Vec<u8> = Vec::new();
static mut LINE_INDICES: Vec<u32> = Vec::new();
static mut MATCHES: Vec<(u32, u32)> = Vec::new();
static mut IS_JSON_VIEW: bool = false;

struct TabState {
    input: String,
    extra: String,
    bytes: Vec<u8>,
    indices: Vec<u32>,
    matches: Vec<(u32, u32)>,
    is_json: bool,
}
static mut TAB_STATES: [Option<TabState>; 4] = [None, None, None, None];

static mut SCROLL_Y: i32 = 0;
static mut SCROLL_X: i32 = 0;
static mut LINE_HEIGHT: i32 = 0;

static mut STREAM_TARGET_ID: i32 = ID_INPUT;

static mut FONT_NORMAL: HFONT = null_mut();
static mut FONT_BOLD: HFONT = null_mut();
static mut RENDER_BUF: Vec<u16> = Vec::new();

fn t(zh: &'static str, en: &'static str) -> &'static str { unsafe { if LANG_ZH { zh } else { en } } }
fn to_wide(s: &str) -> Vec<u16> { OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() }

unsafe fn ini_path() -> Vec<u16> {
    let mut p = std::env::current_exe().unwrap_or_else(|_| "Mallette.exe".into());
    p.set_file_name("Mallette.ini"); p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}
unsafe fn load_topmost() -> bool {
    let mut val = [0u16; 4];
    let n = GetPrivateProfileStringW(to_wide("ui").as_ptr(), to_wide("topmost").as_ptr(), to_wide("0").as_ptr(), val.as_mut_ptr(), 4u32, ini_path().as_ptr());
    n > 0 && val[0] == b'1' as u16
}
unsafe fn save_topmost(top: bool) {
    WritePrivateProfileStringW(to_wide("ui").as_ptr(), to_wide("topmost").as_ptr(), to_wide(if top { "1" } else { "0" }).as_ptr(), ini_path().as_ptr());
}
fn get_text(hwnd: HWND, id: i32) -> String {
    unsafe {
        let h = GetDlgItem(hwnd, id); let len = GetWindowTextLengthW(h) + 1;
        let mut buf = vec![0u16; len as usize]; GetWindowTextW(h, buf.as_mut_ptr(), len);
        String::from_utf16_lossy(&buf[..buf.len().saturating_sub(1)])
    }
}
unsafe fn set_text(hwnd: HWND, id: i32, s: &str) { SetWindowTextW(GetDlgItem(hwnd, id), to_wide(s).as_ptr()); }

unsafe fn show_progress_marquee(hwnd: HWND) {
    let prog = GetDlgItem(hwnd, ID_PROGRESS);
    SendMessageW(prog, PBM_SETMARQUEE, 1, 50);
    ShowWindow(prog, SW_SHOW);
    UpdateWindow(prog);
    KillTimer(hwnd, TIMER_HIDE_PROGRESS);
}

unsafe fn hide_progress_delayed(hwnd: HWND) { SetTimer(hwnd, TIMER_HIDE_PROGRESS, 300, None); }
unsafe fn hide_progress_now(hwnd: HWND) {
    KillTimer(hwnd, TIMER_HIDE_PROGRESS);
    let prog = GetDlgItem(hwnd, ID_PROGRESS);
    SendMessageW(prog, PBM_SETMARQUEE, 0, 0);
    ShowWindow(prog, SW_HIDE);
}

unsafe fn shrink_all_memory() {
    FORMATTED_BYTES.clear(); FORMATTED_BYTES.shrink_to_fit();
    LINE_INDICES.clear(); LINE_INDICES.shrink_to_fit();
    MATCHES.clear(); MATCHES.shrink_to_fit();
}

// ================= JSON 解析器 =================
#[derive(Debug, Clone)]
enum JsonNode { Object(Vec<(String, JsonNode)>), Array(Vec<JsonNode>), String(String), Number(String), Boolean(bool), Null }
struct JsonParser<'a> { chars: std::iter::Peekable<std::str::Chars<'a>> }
impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self { Self { chars: s.chars().peekable() } }
    fn parse(&mut self) -> Result<JsonNode, String> {
        self.skip_whitespace(); let node = self.parse_value()?; self.skip_whitespace();
        if self.chars.peek().is_some() { return Err("Trailing characters".into()); }
        Ok(node)
    }
    fn skip_whitespace(&mut self) { while let Some(&c) = self.chars.peek() { if c.is_whitespace() || c == '\u{FEFF}' { self.chars.next(); } else { break; } } }
    fn parse_value(&mut self) -> Result<JsonNode, String> {
        self.skip_whitespace();
        match self.chars.peek() {
            Some('{') => self.parse_object(), Some('[') => self.parse_array(), Some('"') => self.parse_string().map(JsonNode::String),
            Some('t') => { self.expect("true")?; Ok(JsonNode::Boolean(true)) } Some('f') => { self.expect("false")?; Ok(JsonNode::Boolean(false)) }
            Some('n') => { self.expect("null")?; Ok(JsonNode::Null) } Some(c) if *c == '-' || c.is_ascii_digit() => self.parse_number(),
            None => Err("Unexpected end of input".into()), Some(c) => Err(format!("Unexpected character: '{}'", c)),
        }
    }
    fn expect(&mut self, s: &str) -> Result<(), String> { for c in s.chars() { if self.chars.next() != Some(c) { return Err(format!("Expected '{}'", c)); } } Ok(()) }
    fn parse_object(&mut self) -> Result<JsonNode, String> {
        self.chars.next(); let mut obj = Vec::new(); self.skip_whitespace();
        if self.chars.peek() == Some(&'}') { self.chars.next(); return Ok(JsonNode::Object(obj)); }
        loop {
            self.skip_whitespace(); let key = self.parse_string()?; self.skip_whitespace();
            if self.chars.next() != Some(':') { return Err("Expected ':'".into()); }
            let val = self.parse_value()?; obj.push((key, val)); self.skip_whitespace();
            match self.chars.next() { Some(',') => continue, Some('}') => break, _ => return Err("Expected ',' or '}'".into()) }
        }
        Ok(JsonNode::Object(obj))
    }
    fn parse_array(&mut self) -> Result<JsonNode, String> {
        self.chars.next(); let mut arr = Vec::new(); self.skip_whitespace();
        if self.chars.peek() == Some(&']') { self.chars.next(); return Ok(JsonNode::Array(arr)); }
        loop {
            let val = self.parse_value()?; arr.push(val); self.skip_whitespace();
            match self.chars.next() { Some(',') => continue, Some(']') => break, _ => return Err("Expected ',' or ']'".into()) }
        }
        Ok(JsonNode::Array(arr))
    }
    fn parse_string(&mut self) -> Result<String, String> {
        if self.chars.next() != Some('"') { return Err("Expected '\"'".into()); }
        let mut s = String::new();
        while let Some(c) = self.chars.next() {
            match c { '"' => return Ok(s), '\\' => {
                if let Some(esc) = self.chars.next() { match esc { '"' => s.push('"'), '\\' => s.push('\\'), '/' => s.push('/'), 'b' => s.push('\x08'), 'f' => s.push('\x0c'), 'n' => s.push('\n'), 'r' => s.push('\r'), 't' => s.push('\t'), _ => s.push(esc) } }
            } _ => s.push(c) }
        }
        Err("Unterminated string".into())
    }
    fn parse_number(&mut self) -> Result<JsonNode, String> {
        let mut num_str = String::new();
        while let Some(&c) = self.chars.peek() { if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E' { num_str.push(c); self.chars.next(); } else { break; } }
        Ok(JsonNode::Number(num_str))
    }
}

// ================= 树状视图 =================
unsafe fn add_tree_node(hwnd: HWND, parent: HTREEITEM, text: &str) -> HTREEITEM {
    let mut item: TVINSERTSTRUCTW = std::mem::zeroed();
    item.hParent = parent; item.hInsertAfter = TVI_LAST; item.u.item_mut().mask = TVIF_TEXT;
    let wtext = to_wide(text); item.u.item_mut().pszText = wtext.as_ptr() as *mut _;
    SendMessageW(hwnd, TVM_INSERTITEMW, 0, &mut item as *mut _ as LPARAM) as HTREEITEM
}
unsafe fn populate_tree(hwnd_tree: HWND, parent: HTREEITEM, node: &JsonNode, key: Option<&str>) {
    let prefix = key.map(|k| format!("\"{}\": ", k)).unwrap_or_default();
    match node {
        JsonNode::Object(obj) => {
            let root = add_tree_node(hwnd_tree, parent, &format!("{}{{...}}", prefix));
            for (k, v) in obj { populate_tree(hwnd_tree, root, v, Some(k)); }
            if parent == TVI_ROOT { SendMessageW(hwnd_tree, TVM_EXPAND, TVE_EXPAND, root as LPARAM); }
        }
        JsonNode::Array(arr) => {
            let root = add_tree_node(hwnd_tree, parent, &format!("{}[...]", prefix));
            for (i, v) in arr.iter().enumerate() { populate_tree(hwnd_tree, root, v, Some(&format!("[{}]", i))); }
            if parent == TVI_ROOT { SendMessageW(hwnd_tree, TVM_EXPAND, TVE_EXPAND, root as LPARAM); }
        }
        JsonNode::String(s) => { add_tree_node(hwnd_tree, parent, &format!("{}\"{}\"", prefix, s)); }
        JsonNode::Number(n) => { add_tree_node(hwnd_tree, parent, &format!("{}{}", prefix, n)); }
        JsonNode::Boolean(b) => { add_tree_node(hwnd_tree, parent, &format!("{}{}", prefix, b)); }
        JsonNode::Null => { add_tree_node(hwnd_tree, parent, &format!("{}null", prefix)); }
    }
}

// ================= 极致流式解析 =================
fn stream_format_json(src: &str, compact: bool) -> Result<(Vec<u8>, Vec<u32>), String> {
    let mut bytes = Vec::with_capacity(src.len() + src.len() / 4);
    let mut indices = Vec::with_capacity(src.len() / 20);
    indices.push(0);

    let mut chars = src.chars().peekable();
    let mut in_string = false;
    let mut escape = false;
    let mut depth: usize = 0;

    macro_rules! push_char {
        ($c:expr) => {
            let c: char = $c;
            if c == '\n' {
                indices.push(bytes.len() as u32);
            }
            let mut buf = [0u8; 4];
            let s = c.encode_utf8(&mut buf);
            bytes.extend_from_slice(s.as_bytes());
        };
    }
    macro_rules! newline_and_indent {
        () => {
            if !compact {
                push_char!('\n');
                for _ in 0..depth { push_char!(' '); push_char!(' '); }
            }
        };
    }

    while let Some(c) = chars.next() {
        if in_string {
            push_char!(c);
            if escape { escape = false; } else if c == '\\' { escape = true; } else if c == '"' { in_string = false; }
        } else {
            match c {
                '"' => { in_string = true; push_char!(c); }
                '{' | '[' => { push_char!(c); depth += 1; newline_and_indent!(); }
                '}' | ']' => { depth = depth.saturating_sub(1); newline_and_indent!(); push_char!(c); }
                ',' => { push_char!(c); newline_and_indent!(); }
                ':' => { push_char!(c); if !compact { push_char!(' '); } }
                c if c.is_whitespace() => {}
                _ => { push_char!(c); }
            }
        }
    }
    indices.push(bytes.len() as u32);
    
    bytes.shrink_to_fit();
    indices.shrink_to_fit();
    
    Ok((bytes, indices))
}

fn safe_generate_plain_lines(text: &str) -> (Vec<u8>, Vec<u32>) {
    let bytes = text.as_bytes().to_vec();
    let mut indices = Vec::new();
    indices.push(0);
    let mut line_len = 0;
    for (i, &b) in bytes.iter().enumerate() {
        line_len += 1;
        if (b == b'\n' && i < bytes.len() - 1) || line_len > 1024 {
            indices.push((i + 1) as u32);
            line_len = 0;
        }
    }
    indices.push(bytes.len() as u32);
    indices.shrink_to_fit();
    (bytes, indices)
}

unsafe fn set_plain_text_viewer(hwnd: HWND, text: &str) {
    let (b, i) = safe_generate_plain_lines(text);
    FORMATTED_BYTES = b; LINE_INDICES = i; MATCHES.clear(); MATCHES.shrink_to_fit(); IS_JSON_VIEW = false;
    SCROLL_Y = 0;
    SCROLL_X = 0;
    let v = GetDlgItem(hwnd, ID_OUTPUT_TEXT);
    SendMessageW(v, WM_SIZE, 0, 0);
    InvalidateRect(v, null(), 1);
}

// ================= 极致渲染 =================
unsafe fn draw_line_text(hdc: HDC, x: &mut i32, y: i32, line_str: &str, is_json: bool, line_start_idx: u32) {
    if line_str.is_empty() { return; }

    RENDER_BUF.clear();
    RENDER_BUF.extend(line_str.encode_utf16());
    let text = &RENDER_BUF;
    let len = text.len();

    if !is_json {
        let mut drawn_until_u16 = 0;
        let mut x_cursor = *x;
        let line_end_byte = line_start_idx as usize + line_str.len();

        for &(m_start, m_end) in &MATCHES {
            let ms = m_start as usize;
            let me = m_end as usize;
            if me <= line_start_idx as usize || ms >= line_end_byte { continue; }
            
            let draw_ms = std::cmp::max(ms, line_start_idx as usize);
            let draw_me = std::cmp::min(me, line_end_byte);
            
            let local_ms_u16 = line_str[..(draw_ms - line_start_idx as usize)].chars().map(|c| c.len_utf16()).count();
            let local_me_u16 = local_ms_u16 + line_str[(draw_ms - line_start_idx as usize)..(draw_me - line_start_idx as usize)].chars().map(|c| c.len_utf16()).count();
            
            if local_ms_u16 > drawn_until_u16 {
                SetTextColor(hdc, 0x000000);
                TextOutW(hdc, x_cursor, y, text[drawn_until_u16..local_ms_u16].as_ptr(), (local_ms_u16 - drawn_until_u16) as i32);
                let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[drawn_until_u16..local_ms_u16].as_ptr(), (local_ms_u16 - drawn_until_u16) as i32, &mut size);
                x_cursor += size.cx;
            }
            
            SetTextColor(hdc, 0x0000FF);
            TextOutW(hdc, x_cursor, y, text[local_ms_u16..local_me_u16].as_ptr(), (local_me_u16 - local_ms_u16) as i32);
            let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[local_ms_u16..local_me_u16].as_ptr(), (local_me_u16 - local_ms_u16) as i32, &mut size);
            x_cursor += size.cx;
            
            drawn_until_u16 = local_me_u16;
        }
        
        if drawn_until_u16 < len {
            SetTextColor(hdc, 0x000000);
            TextOutW(hdc, x_cursor, y, text[drawn_until_u16..].as_ptr(), (len - drawn_until_u16) as i32);
            let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[drawn_until_u16..].as_ptr(), (len - drawn_until_u16) as i32, &mut size);
            x_cursor += size.cx;
        }
        
        *x = x_cursor;
        return;
    }

    let mut i = 0;
    while i < len {
        let c = text[i] as u8;
        if c == b'"' {
            let start = i; i += 1;
            let mut escaped = false;
            while i < len {
                if escaped { escaped = false; }
                else if text[i] == b'\\' as u16 { escaped = true; }
                else if text[i] == b'"' as u16 { break; }
                i += 1;
            }
            if i < len { i += 1; }
            let end = i;

            let mut j = end;
            while j < len && (text[j] == b' ' as u16 || text[j] == b'\t' as u16) { j += 1; }
            let is_key = j < len && text[j] == b':' as u16;

            SetTextColor(hdc, if is_key { 0xFF7700 } else { 0x22B822 }); // Key 蓝色 / Value 绿色
            TextOutW(hdc, *x, y, text[start..end].as_ptr(), (end - start) as i32);
            let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[start..end].as_ptr(), (end - start) as i32, &mut size);
            *x += size.cx;
        } else if c.is_ascii_digit() || c == b'-' {
            let start = i;
            while i < len && ((text[i] as u8).is_ascii_digit() || text[i] == b'.' as u16 || text[i] == b'e' as u16 || text[i] == b'E' as u16 || text[i] == b'-' as u16) { i += 1; }
            SetTextColor(hdc, 0x0000CD);
            TextOutW(hdc, *x, y, text[start..i].as_ptr(), (i - start) as i32);
            let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[start..i].as_ptr(), (i - start) as i32, &mut size);
            *x += size.cx;
        } else {
            let start = i;
            while i < len {
                let ch = text[i] as u8;
                if ch == b'"' || ch.is_ascii_digit() || ch == b'-' { break; }
                i += 1;
            }
            SetTextColor(hdc, 0x000000);
            TextOutW(hdc, *x, y, text[start..i].as_ptr(), (i - start) as i32);
            let mut size: SIZE = std::mem::zeroed(); GetTextExtentPoint32W(hdc, text[start..i].as_ptr(), (i - start) as i32, &mut size);
            *x += size.cx;
        }
    }
}

// ================= 自定义绘制引擎 =================
unsafe extern "system" fn viewer_wndproc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            let hdc = GetDC(hwnd); 
            let old = SelectObject(hdc, FONT_NORMAL as HGDIOBJ); 
            GetTextMetricsW(hdc, &mut tm); 
            SelectObject(hdc, old); 
            ReleaseDC(hwnd, hdc);
            LINE_HEIGHT = tm.tmHeight + tm.tmExternalLeading + 2;
            0
        }
        WM_SIZE => {
            let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
            let total_h = LINE_INDICES.len() as i32 * LINE_HEIGHT;
            let mut si: SCROLLINFO = std::mem::zeroed(); si.cbSize = std::mem::size_of::<SCROLLINFO>() as UINT;
            si.fMask = SIF_RANGE | SIF_PAGE | SIF_POS; si.nMin = 0; si.nMax = if total_h > 0 { total_h } else { 0 };
            si.nPage = (rect.bottom - rect.top) as UINT; si.nPos = SCROLL_Y;
            SetScrollInfo(hwnd, SB_VERT as i32, &si, TRUE);
            
            if total_h > (rect.bottom - rect.top) {
                ShowScrollBar(hwnd, SB_VERT as i32, TRUE);
            } else {
                ShowScrollBar(hwnd, SB_VERT as i32, FALSE);
            }

            let mut si_h: SCROLLINFO = std::mem::zeroed(); si_h.cbSize = std::mem::size_of::<SCROLLINFO>() as UINT;
            si_h.fMask = SIF_RANGE | SIF_PAGE | SIF_POS; si_h.nMin = 0; si_h.nMax = 20000;
            si_h.nPage = (rect.right - rect.left) as UINT; si_h.nPos = SCROLL_X;
            SetScrollInfo(hwnd, SB_HORZ as i32, &si_h, TRUE);

            InvalidateRect(hwnd, null(), 0); 0
        }
        WM_MOUSEWHEEL => {
            let delta = (GET_WHEEL_DELTA_WPARAM(wp) as i32 / 120) * -LINE_HEIGHT * 3;
            SCROLL_Y += delta; if SCROLL_Y < 0 { SCROLL_Y = 0; }
            let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
            let max_scroll = (LINE_INDICES.len() as i32 * LINE_HEIGHT) - (rect.bottom - rect.top);
            if SCROLL_Y > max_scroll { SCROLL_Y = if max_scroll > 0 { max_scroll } else { 0 }; }
            SetScrollPos(hwnd, SB_VERT as i32, SCROLL_Y, TRUE); InvalidateRect(hwnd, null(), 0); 0
        }
        WM_VSCROLL => {
            let action = LOWORD(wp as u32) as i32;
            if action == SB_LINEUP as i32 { SCROLL_Y -= LINE_HEIGHT; }
            else if action == SB_LINEDOWN as i32 { SCROLL_Y += LINE_HEIGHT; }
            else if action == SB_PAGEUP as i32 { SCROLL_Y -= 300; }
            else if action == SB_PAGEDOWN as i32 { SCROLL_Y += 300; }
            else if action == SB_THUMBTRACK as i32 {
                let mut si: SCROLLINFO = std::mem::zeroed(); si.cbSize = std::mem::size_of::<SCROLLINFO>() as UINT;
                si.fMask = SIF_TRACKPOS; GetScrollInfo(hwnd, SB_VERT as i32, &mut si); SCROLL_Y = si.nTrackPos;
            }
            if SCROLL_Y < 0 { SCROLL_Y = 0; }
            let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
            let max_scroll = (LINE_INDICES.len() as i32 * LINE_HEIGHT) - (rect.bottom - rect.top);
            if SCROLL_Y > max_scroll { SCROLL_Y = if max_scroll > 0 { max_scroll } else { 0 }; }
            SetScrollPos(hwnd, SB_VERT as i32, SCROLL_Y, TRUE); InvalidateRect(hwnd, null(), 0); 0
        }
        WM_HSCROLL => {
            let action = LOWORD(wp as u32) as i32;
            let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
            if action == SB_LINELEFT as i32 { SCROLL_X -= 20; }
            else if action == SB_LINERIGHT as i32 { SCROLL_X += 20; }
            else if action == SB_PAGELEFT as i32 { SCROLL_X -= rect.right - rect.left; }
            else if action == SB_PAGERIGHT as i32 { SCROLL_X += rect.right - rect.left; }
            else if action == SB_THUMBTRACK as i32 {
                let mut si: SCROLLINFO = std::mem::zeroed(); si.cbSize = std::mem::size_of::<SCROLLINFO>() as UINT;
                si.fMask = SIF_TRACKPOS; GetScrollInfo(hwnd, SB_HORZ as i32, &mut si); SCROLL_X = si.nTrackPos;
            }
            if SCROLL_X < 0 { SCROLL_X = 0; }
            let max_scroll = 20000 - (rect.right - rect.left);
            if SCROLL_X > max_scroll { SCROLL_X = if max_scroll > 0 { max_scroll } else { 0 }; }
            SetScrollPos(hwnd, SB_HORZ as i32, SCROLL_X, TRUE); InvalidateRect(hwnd, null(), 0); 0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed(); let hdc = BeginPaint(hwnd, &mut ps);
            let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
            
            let mem_dc = CreateCompatibleDC(hdc); let mem_bmp = CreateCompatibleBitmap(hdc, rect.right, rect.bottom);
            let old_bmp = SelectObject(mem_dc, mem_bmp as HGDIOBJ);
            FillRect(mem_dc, &rect, GetStockObject(WHITE_BRUSH as i32) as HBRUSH);
            
            let old_font = SelectObject(mem_dc, FONT_NORMAL as HGDIOBJ); SetBkMode(mem_dc, TRANSPARENT as i32);
            
            let start_line = (SCROLL_Y / LINE_HEIGHT) as usize;
            let visible_lines = (rect.bottom / LINE_HEIGHT + 2) as usize;
            let end_line = std::cmp::min(start_line + visible_lines, LINE_INDICES.len().saturating_sub(1));
            
            for i in start_line..end_line {
                let s = LINE_INDICES[i] as usize;
                let e = LINE_INDICES[i + 1] as usize;
                
                if s <= e && e <= FORMATTED_BYTES.len() {
                    if let Ok(line_str) = std::str::from_utf8(&FORMATTED_BYTES[s..e]) {
                        let y = (i as i32 * LINE_HEIGHT) - SCROLL_Y;
                        let mut x = 5 - SCROLL_X;
                        draw_line_text(mem_dc, &mut x, y, line_str, IS_JSON_VIEW, s as u32);
                    }
                }
            }
            SelectObject(mem_dc, old_font); BitBlt(hdc, 0, 0, rect.right, rect.bottom, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp); DeleteObject(mem_bmp as HGDIOBJ); DeleteDC(mem_dc);
            EndPaint(hwnd, &ps); 0
        }
        WM_DESTROY => { 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ================= 动态 UI 布局 =================
unsafe fn resize_ui(hwnd: HWND) {
    let mut rect: RECT = std::mem::zeroed(); GetClientRect(hwnd, &mut rect);
    let (width, height, margin) = (rect.right - rect.left, rect.bottom - rect.top, 10);
    if width <= 0 || height <= 0 { return; }

    let t_w = if LANG_ZH { (60, 60, 80, 70) } else { (60, 80, 120, 100) };
    let mut x = margin;
    SetWindowPos(GetDlgItem(hwnd, ID_TAB), null_mut(), x, 10, t_w.0, 24, SWP_NOZORDER); x += t_w.0 + 5;
    SetWindowPos(GetDlgItem(hwnd, ID_TAB + 1), null_mut(), x, 10, t_w.1, 24, SWP_NOZORDER); x += t_w.1 + 5;
    SetWindowPos(GetDlgItem(hwnd, ID_TAB + 2), null_mut(), x, 10, t_w.2, 24, SWP_NOZORDER); x += t_w.2 + 5;
    SetWindowPos(GetDlgItem(hwnd, ID_TAB + 3), null_mut(), x, 10, t_w.3, 24, SWP_NOZORDER);

    let y_lbl = 45; let y_edit = 65;
    let main_h = height - y_edit - 145;
    if main_h < 50 { return; } 

    let half_w = (width - margin * 3) / 2;
    let left_w = if half_w > 0 { half_w } else { 100 };
    let right_x = margin + left_w + margin;
    let right_w = width - right_x - margin;
    if right_w < 150 { return; }

    SetWindowPos(GetDlgItem(hwnd, ID_LABEL_IN), null_mut(), margin, y_lbl, left_w, 20, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_LABEL_OUT), null_mut(), right_x, y_lbl, right_w - 150, 20, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_VIEW_TEXT), null_mut(), right_x + right_w - 140, y_lbl, 60, 20, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_VIEW_TREE), null_mut(), right_x + right_w - 70, y_lbl, 60, 20, SWP_NOZORDER);

    SetWindowPos(GetDlgItem(hwnd, ID_INPUT), null_mut(), margin, y_edit, left_w, main_h, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_OUTPUT_TEXT), null_mut(), right_x, y_edit, right_w, main_h, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_OUTPUT_TREE), null_mut(), right_x, y_edit, right_w, main_h, SWP_NOZORDER);

    let extra_y = height - 135;
    SetWindowPos(GetDlgItem(hwnd, ID_LABEL_EXTRA), null_mut(), margin, extra_y, width - margin * 2, 20, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_EXTRA), null_mut(), margin, extra_y + 20, width - margin * 2, 70, SWP_NOZORDER);

    let btn_y = height - 35;
    SetWindowPos(GetDlgItem(hwnd, ID_IMPORT), null_mut(), margin, btn_y, 80, 28, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_ACTION), null_mut(), margin + 90, btn_y, 80, 28, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_EXPORT), null_mut(), margin + 180, btn_y, 80, 28, SWP_NOZORDER);
    SetWindowPos(GetDlgItem(hwnd, ID_CLEAR), null_mut(), margin + 270, btn_y, 80, 28, SWP_NOZORDER);
    
    let prog_w = 150;
    if width > 700 {
        SetWindowPos(GetDlgItem(hwnd, ID_PROGRESS), null_mut(), margin + 360, btn_y + 2, prog_w, 24, SWP_NOZORDER);
        SetWindowPos(GetDlgItem(hwnd, ID_STATUS), null_mut(), margin + 520, btn_y + 5, width - margin * 2 - 520, 20, SWP_NOZORDER);
    } else {
        SetWindowPos(GetDlgItem(hwnd, ID_STATUS), null_mut(), margin + 360, btn_y + 5, width - margin * 2 - 360, 20, SWP_NOZORDER);
    }
}

unsafe fn apply_language(hwnd: HWND) {
    let title = if LANG_ZH { "Mallette - 离线开发者工具" } else { "Mallette - Offline DevTools" };
    SetWindowTextW(hwnd, to_wide(title).as_ptr());
    
    set_text(hwnd, ID_TAB, t("JSON", "JSON"));
    set_text(hwnd, ID_TAB + 1, t("正则", "Regex"));
    set_text(hwnd, ID_TAB + 2, t("编码哈希", "Hash/Codec"));
    set_text(hwnd, ID_TAB + 3, t("时间戳", "Timestamp"));
    set_text(hwnd, ID_LABEL_IN, t("输入区", "Input"));
    set_text(hwnd, ID_LABEL_OUT, t("输出区", "Output"));
    set_text(hwnd, ID_VIEW_TEXT, t("代码", "Code"));
    set_text(hwnd, ID_VIEW_TREE, t("树状", "Tree"));
    set_text(hwnd, ID_LABEL_EXTRA, t("额外参数", "Extra"));
    set_text(hwnd, ID_ACTION, t("执行", "Execute"));
    set_text(hwnd, ID_IMPORT, t("导入", "Import"));
    set_text(hwnd, ID_EXPORT, t("导出", "Export"));
    set_text(hwnd, ID_CLEAR, t("清空", "Clear"));

    let hmenu = GetMenu(hwnd);
    let hmenu_file = GetSubMenu(hmenu, 0); let hmenu_view = GetSubMenu(hmenu, 1);
    let hmenu_lang = GetSubMenu(hmenu, 2); let hmenu_tools = GetSubMenu(hmenu, 3);
    let hmenu_help = GetSubMenu(hmenu, 4);

    ModifyMenuW(hmenu, 0, MF_BYPOSITION | MF_POPUP, hmenu_file as usize, to_wide(t("文件", "File")).as_ptr());
    ModifyMenuW(hmenu, 1, MF_BYPOSITION | MF_POPUP, hmenu_view as usize, to_wide(t("视图", "View")).as_ptr());
    ModifyMenuW(hmenu, 2, MF_BYPOSITION | MF_POPUP, hmenu_lang as usize, to_wide(t("语言", "Language")).as_ptr());
    ModifyMenuW(hmenu, 3, MF_BYPOSITION | MF_POPUP, hmenu_tools as usize, to_wide(t("工具", "Tools")).as_ptr());
    ModifyMenuW(hmenu, 4, MF_BYPOSITION | MF_POPUP, hmenu_help as usize, to_wide(t("帮助", "Help")).as_ptr());

    ModifyMenuW(hmenu_file, ID_MENU_EXIT as UINT, MF_BYCOMMAND | MF_STRING, ID_MENU_EXIT as usize, to_wide(t("退出", "Exit")).as_ptr());
    ModifyMenuW(hmenu_view, ID_MENU_TOPMOST as UINT, MF_BYCOMMAND | MF_STRING, ID_MENU_TOPMOST as usize, to_wide(t("总在最前", "Always on Top")).as_ptr());
    ModifyMenuW(hmenu_tools, ID_MENU_GET_TS as UINT, MF_BYCOMMAND | MF_STRING, ID_MENU_GET_TS as usize, to_wide(t("获取当前时间戳", "Get Current Timestamp")).as_ptr());
    
    ModifyMenuW(hmenu_help, ID_MENU_HELP as UINT, MF_BYCOMMAND | MF_STRING, ID_MENU_HELP as usize, to_wide(t("操作说明", "Instructions")).as_ptr());
    ModifyMenuW(hmenu_help, ID_MENU_ABOUT as UINT, MF_BYCOMMAND | MF_STRING, ID_MENU_ABOUT as usize, to_wide(t("关于", "About")).as_ptr());
    
    DrawMenuBar(hwnd);
    resize_ui(hwnd); 
}

unsafe fn realtime_regex(hwnd: HWND) {
    let pat_raw = get_text(hwnd, ID_INPUT); 
    let pat = pat_raw.trim();
    let text = get_text(hwnd, ID_EXTRA).replace("\r\n", "\n");
    
    MATCHES.clear();
    MATCHES.shrink_to_fit();
    IS_JSON_VIEW = false;
    if !text.is_empty() {
        let (b, i) = safe_generate_plain_lines(&text);
        FORMATTED_BYTES = b;
        LINE_INDICES = i;

        if !pat.is_empty() {
            match regex::Regex::new(&pat) {
                Ok(re) => {
                    let mut count = 0;
                    for m in re.find_iter(&text) {
                        if MATCHES.len() < 10000 {
                            // 存字节偏移，绘制端就是按字节切 line_str 的；
                            // 原来存 UTF-16 下标，遇到中文/emoji/BOM 会整体错位。
                            MATCHES.push((m.start() as u32, m.end() as u32));
                        }
                        count += 1;
                        if count >= 10000 && MATCHES.len() == 10000 { break; }
                    }
                    MATCHES.shrink_to_fit();
                    if count >= 10000 {
                        set_text(hwnd, ID_STATUS, &format!("{} 10000+ {}", t("实时匹配:", "Live matches:"), t("处", "")));
                    } else {
                        set_text(hwnd, ID_STATUS, &format!("{} {} {}", t("实时匹配:", "Live matches:"), count, t("处", "")));
                    }
                }
                Err(e) => {
                    set_text(hwnd, ID_STATUS, &format!("Regex Error: {}", e));
                }
            }
        }
    } else {
        FORMATTED_BYTES.clear();
        FORMATTED_BYTES.shrink_to_fit();
        LINE_INDICES.clear();
        LINE_INDICES.shrink_to_fit();
    }
    
    SCROLL_Y = 0;
    SCROLL_X = 0;
    let v = GetDlgItem(hwnd, ID_OUTPUT_TEXT);
    SendMessageW(v, WM_SIZE, 0, 0);
    InvalidateRect(v, null(), 1);
}

// ================= 编码 / 哈希 =================
const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn b64_encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0]; let b1 = *chunk.get(1).unwrap_or(&0u8); let b2 = *chunk.get(2).unwrap_or(&0u8);
        out.push(B64[(b0 >> 2) as usize] as char);
        out.push(B64[(((b0 & 0b11) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 { B64[(((b1 & 0b1111) << 2) | (b2 >> 6)) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { B64[(b2 & 0b111111) as usize] as char } else { '=' });
    }
    out
}
fn b64_decode(s: &str) -> String {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::new(); let mut buf = 0u32; let mut bits = 0u32;
    for &c in &clean {
        if c == b'=' { break; }
        let v: u32 = match c {
            b'A'..=b'Z' => (c - b'A') as u32, b'a'..=b'z' => (c - b'a') as u32 + 26u32,
            b'0'..=b'9' => (c - b'0') as u32 + 52u32, b'+' => 62u32, b'/' => 63u32,
            _ => return "Base64 decode: Illegal char".into(),
        };
        buf = (buf << 6u32) | v; bits += 6u32;
        if bits >= 8u32 { bits -= 8u32; out.push((buf >> bits) as u8); buf &= (1u32 << bits) - 1u32; }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() { if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { out.push(b as char); } else { out.push_str(&format!("%{:02X}", b)); } }
    out
}
fn url_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::new(); let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) { out.push((h << 4u8) | l); i += 3; continue; }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn hex_val(b: u8) -> Option<u8> { match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10u8), b'A'..=b'F' => Some(b - b'A' + 10u8), _ => None } }
fn md5_hex(data: &[u8]) -> String {
    let mut msg = data.to_vec(); let bit_len = (msg.len() as u64).wrapping_mul(8u64);
    msg.push(0x80u8); while msg.len() % 64usize != 56usize { msg.push(0u8); } msg.extend_from_slice(&bit_len.to_le_bytes());
    let s: [u32; 64] = [7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,5,9,14,20,5,9,14,20,5,9,14,20,5,9,14,20,4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21];
    let k: [u32; 64] = [0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391];
    let mut a0: u32 = 0x67452301; let mut b0: u32 = 0xefcdab89; let mut c0: u32 = 0x98badcfe; let mut d0: u32 = 0x10325476;
    for chunk in msg.chunks(64usize) {
        let mut m = [0u32; 16]; for i in 0..16usize { m[i] = u32::from_le_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]); }
        let (mut a, mut b, mut c, mut d): (u32, u32, u32, u32) = (a0, b0, c0, d0);
        for i in 0..64usize {
            let (f, g) = match i { 0..=15 => ((b & c) | (!b & d), i), 16..=31 => ((d & b) | (!d & c), (5usize.wrapping_mul(i) + 1usize) % 16usize), 32..=47 => (b ^ c ^ d, (3usize.wrapping_mul(i) + 5usize) % 16usize), _ => (c ^ (b | !d), (7usize.wrapping_mul(i)) % 16usize) };
            let tmp = d; d = c; c = b; b = b.wrapping_add(a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]).rotate_left(s[i])); a = tmp;
        }
        a0 = a0.wrapping_add(a); b0 = b0.wrapping_add(b); c0 = c0.wrapping_add(c); d0 = d0.wrapping_add(d);
    }
    let mut out = String::new(); for v in [a0, b0, c0, d0] { out.push_str(&format!("{:08x}", v.swap_bytes())); } out
}
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut msg = data.to_vec(); let bit_len = (msg.len() as u64).wrapping_mul(8u64);
    msg.push(0x80u8); while msg.len() % 64usize != 56usize { msg.push(0u8); } msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    for chunk in msg.chunks(64usize) {
        let mut w = [0u32; 64];
        for i in 0..16usize { w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]); }
        for i in 16..64usize {
            let s0 = w[i-15].rotate_right(7u32) ^ w[i-15].rotate_right(18u32) ^ (w[i-15] >> 3u32);
            let s1 = w[i-2].rotate_right(17u32) ^ w[i-2].rotate_right(19u32) ^ (w[i-2] >> 10u32);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh): (u32, u32, u32, u32, u32, u32, u32, u32) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64usize {
            let s1 = e.rotate_right(6u32) ^ e.rotate_right(11u32) ^ e.rotate_right(25u32);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2u32) ^ a.rotate_right(13u32) ^ a.rotate_right(22u32);
            let maj = (a & b) ^ (a & c) ^ (b & c); let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b); h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d); h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f); h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{:08x}", v)).collect()
}

// ================= 时间戳 =================
unsafe fn get_local_timezone_offset() -> i64 {
    let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
    let res = GetTimeZoneInformation(&mut tz);
    let mut bias = tz.Bias as i64;
    // TIME_ZONE_ID_DAYLIGHT = 2, TIME_ZONE_ID_STANDARD = 1
    if res == 2 {
        bias += tz.DaylightBias as i64;
    } else if res == 1 {
        bias += tz.StandardBias as i64;
    }
    -bias * 60
}

fn ts_to_string(ts: i64) -> String {
    let offset = unsafe { get_local_timezone_offset() };
    
    let local_ts = ts + offset;
    let days_l = local_ts.div_euclid(86400i64); 
    let rem_l = local_ts.rem_euclid(86400i64);
    let (y_l, mo_l, d_l) = civil_from_days(days_l);
    let local_str = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y_l, mo_l, d_l, rem_l / 3600i64, (rem_l % 3600i64) / 60i64, rem_l % 60i64);
    
    let days_u = ts.div_euclid(86400i64); 
    let rem_u = ts.rem_euclid(86400i64);
    let (y_u, mo_u, d_u) = civil_from_days(days_u);
    let utc_str = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y_u, mo_u, d_u, rem_u / 3600i64, (rem_u % 3600i64) / 60i64, rem_u % 60i64);
    
    format!("Local: {}\nUTC:   {}", local_str, utc_str)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468i64; let era = if z >= 0i64 { z } else { z - 146096i64 } / 146097i64;
    let doe = (z - era * 146097i64) as u64; let yoe = (doe - doe / 1460u64 + doe / 36524u64 - doe / 146096u64) / 365u64;
    let y = yoe as i64 + era * 400i64; let doy = doe - (365u64 * yoe + yoe / 4u64 - yoe / 100u64);
    let mp = (5u64 * doy + 2u64) / 153u64; let d = (doy - (153u64 * mp + 2u64) / 5u64 + 1u64) as u32;
    let m = (if mp < 10u64 { mp + 3u64 } else { mp - 9u64 }) as u32;
    (y + if m <= 2u32 { 1i64 } else { 0i64 }, m, d)
}

fn local_to_ts(s: &str, is_utc: bool) -> Result<i64, String> {
    let s = s.replace('T', " "); let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 2usize { return Err("Format: YYYY-MM-DD HH:MM:SS".into()); }
    let d: Vec<i64> = parts[0].split('-').filter_map(|x| x.parse::<i64>().ok()).collect();
    let t: Vec<i64> = parts[1].split(':').filter_map(|x| x.parse::<i64>().ok()).collect();
    if d.len() != 3usize || t.len() != 3usize { return Err("Date/Time incomplete".into()); }
    let (y, m, day) = (d[0], d[1], d[2]); let (hh, mm, ss) = (t[0], t[1], t[2]);
    if m < 1 || m > 12 { return Err("Invalid month".into()); }
    let is_leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
    let days_in_month = match m { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, 2 => if is_leap { 29 } else { 28 }, _ => return Err("Invalid month".into()) };
    if day < 1 || day > days_in_month { return Err("Invalid day".into()); }
    if hh < 0 || hh > 23 { return Err("Invalid hour".into()); } if mm < 0 || mm > 59 { return Err("Invalid minute".into()); } if ss < 0 || ss > 59 { return Err("Invalid second".into()); }
    
    let utc_days = days_from_civil(y, m as u32, day as u32); 
    let base_ts = utc_days * 86400i64 + hh * 3600i64 + mm * 60i64 + ss;
    
    if is_utc {
        Ok(base_ts)
    } else {
        let offset = unsafe { get_local_timezone_offset() };
        Ok(base_ts - offset)
    }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2u32 { 1i64 } else { 0i64 }; let era = if y >= 0i64 { y } else { y - 399i64 } / 400i64;
    let yoe = y - era * 400i64; let mp = (if m > 2u32 { m - 3u32 } else { m + 9u32 }) as i64;
    let doy = (153i64 * mp + 2i64) / 5i64 + d as i64 - 1i64; let doe = yoe * 365i64 + yoe / 4i64 - yoe / 100i64 + doy;
    era * 146097i64 + doe - 719468i64
}

// ================= 文件操作 =================
unsafe fn import_file(hwnd: HWND) {
    let mut ofn: OPENFILENAMEW = std::mem::zeroed(); let mut file_buf = [0u16; 1024];
    let filter = to_wide("JSON/TXT Files (*.json;*.txt)\0*.json;*.txt\0All Files (*.*)\0*.*\0");
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD; ofn.hwndOwner = hwnd; ofn.lpstrFile = file_buf.as_mut_ptr(); ofn.nMaxFile = file_buf.len() as DWORD; ofn.lpstrFilter = filter.as_ptr(); ofn.nFilterIndex = 1; ofn.Flags = OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST;
    if GetOpenFileNameW(&mut ofn) != 0 {
        let mut len = 0; while file_buf[len] != 0 { len += 1; }
        let path_str = String::from_utf16_lossy(&file_buf[..len]);
        
        show_progress_marquee(hwnd);
        EnableWindow(GetDlgItem(hwnd, ID_ACTION), FALSE);
        set_text(hwnd, ID_STATUS, t("正在读取文件...", "Reading file..."));
        
        if CURRENT_TAB == 1 {
            STREAM_TARGET_ID = ID_EXTRA;
        } else {
            STREAM_TARGET_ID = ID_INPUT;
        }

        let hwnd_copy = hwnd as isize;
        std::thread::spawn(move || {
            if let Ok(file) = std::fs::File::open(&path_str) {
                let file_size = file.metadata().map(|m| m.len()).unwrap_or(0);
                PostMessageW(hwnd_copy as HWND, WM_APP_STREAM_START, file_size as WPARAM, 0);

                let mut reader = std::io::BufReader::new(file);
                let mut buf = vec![0u8; 1048576];
                loop {
                    let n = reader.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        PostMessageW(hwnd_copy as HWND, WM_APP_STREAM_DONE, 0, 0);
                        break;
                    }
                    let chunk = String::from_utf8_lossy(&buf[..n]).into_owned();
                    let ptr = Box::into_raw(Box::new(chunk));
                    PostMessageW(hwnd_copy as HWND, WM_APP_STREAM_CHUNK, ptr as WPARAM, n as isize);
                }
            } else {
                PostMessageW(hwnd_copy as HWND, WM_APP_STREAM_DONE, 0, 0);
            }
        });
    }
}
unsafe fn export_file(hwnd: HWND) {
    let mut content = String::new();
    for i in 0..LINE_INDICES.len().saturating_sub(1) {
        let s = LINE_INDICES[i] as usize;
        let e = LINE_INDICES[i+1] as usize;
        if s < e {
            content.push_str(&String::from_utf8_lossy(&FORMATTED_BYTES[s..e]));
        }
        content.push('\n');
    }
    
    if content.trim().is_empty() { set_text(hwnd, ID_STATUS, t("输出区为空，无内容可导出", "Output is empty")); return; }
    let mut ofn: OPENFILENAMEW = std::mem::zeroed(); let mut file_buf = [0u16; 1024];
    let filter = to_wide("Text Files (*.txt)\0*.txt\0JSON Files (*.json)\0*.json\0All Files (*.*)\0*.*\0");
    let default_ext = to_wide("txt"); let default_name = to_wide("output.txt\0"); file_buf[..default_name.len()].copy_from_slice(&default_name);
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as DWORD; ofn.hwndOwner = hwnd; ofn.lpstrFile = file_buf.as_mut_ptr(); ofn.nMaxFile = file_buf.len() as DWORD; ofn.lpstrFilter = filter.as_ptr(); ofn.nFilterIndex = 1; ofn.lpstrDefExt = default_ext.as_ptr(); ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
    if GetSaveFileNameW(&mut ofn) != 0 {
        let mut len = 0; while file_buf[len] != 0 { len += 1; }
        let path_str = String::from_utf16_lossy(&file_buf[..len]);
        match std::fs::write(&path_str, content) { Ok(_) => { set_text(hwnd, ID_STATUS, t("结果已成功导出", "Exported successfully")); } Err(_) => { set_text(hwnd, ID_STATUS, t("导出失败", "Export failed")); } }
    }
}

// ================= 主窗口过程 =================
// ================= global hotkeys / esc hide =================
static mut INPUT_HWND: HWND = null_mut();
static mut OLD_INPUT_PROC: WNDPROC = None;
static mut OLD_EXTRA_PROC: WNDPROC = None;

unsafe extern "system" fn edit_esc_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let old = if hwnd == INPUT_HWND { OLD_INPUT_PROC } else { OLD_EXTRA_PROC };
    if msg == WM_KEYDOWN && wp == VK_ESCAPE as WPARAM {
        let parent = GetParent(hwnd);
        if !parent.is_null() { ShowWindow(parent, SW_HIDE); }
        return 0;
    }
    match old {
        Some(f) => CallWindowProcW(Some(f), hwnd, msg, wp, lp),
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn install_esc_handler(hwnd: HWND) {
    let input = GetDlgItem(hwnd, ID_INPUT);
    let extra = GetDlgItem(hwnd, ID_EXTRA);
    if !input.is_null() {
        INPUT_HWND = input;
        OLD_INPUT_PROC = std::mem::transmute::<isize, WNDPROC>(SetWindowLongPtrW(input, GWLP_WNDPROC, edit_esc_proc as isize));
    }
    if !extra.is_null() {
        OLD_EXTRA_PROC = std::mem::transmute::<isize, WNDPROC>(SetWindowLongPtrW(extra, GWLP_WNDPROC, edit_esc_proc as isize));
    }
}

unsafe fn toggle_topmost(hwnd: HWND) {
    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let is_top = (ex & (WS_EX_TOPMOST as isize)) != 0;
    SetWindowPos(hwnd, if !is_top { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
    save_topmost(!is_top);
}
unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            let hinst: HINSTANCE = GetModuleHandleW(null());
            LoadLibraryW(to_wide("Msftedit.dll").as_ptr());
            
            FONT_NORMAL = CreateFontW(-15, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, FIXED_PITCH | FF_MODERN, to_wide("Consolas").as_ptr());
            FONT_BOLD = CreateFontW(-15, 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, FIXED_PITCH | FF_MODERN, to_wide("Consolas").as_ptr());
            
            let hfont = CreateFontW(-15, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH | FF_DONTCARE, to_wide("Microsoft YaHei").as_ptr());
            
            let viewer_class = to_wide("MalletteViewer");
            let wc = WNDCLASSW { style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: Some(viewer_wndproc), hInstance: hinst, hCursor: LoadCursorW(null_mut(), IDC_ARROW), hbrBackground: (COLOR_WINDOW + 1i32) as usize as HBRUSH, lpszClassName: viewer_class.as_ptr(), ..std::mem::zeroed() };
            RegisterClassW(&wc);

            let mk = |class: &str, text: &str, style: DWORD, id: i32, x: i32, y: i32, w: i32, h: i32, ex: DWORD| {
                let hwnd_child = CreateWindowExW(ex, to_wide(class).as_ptr(), to_wide(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, x, y, w, h, hwnd, id as usize as HMENU, hinst, null_mut());
                if hfont != null_mut() { SendMessageW(hwnd_child, WM_SETFONT, hfont as WPARAM, 1); }
                hwnd_child
            };

            mk("BUTTON", "JSON", BS_AUTORADIOBUTTON | WS_GROUP, ID_TAB, 0, 0, 0, 0, 0);
            mk("BUTTON", "Regex", BS_AUTORADIOBUTTON, ID_TAB + 1, 0, 0, 0, 0, 0);
            mk("BUTTON", "Hash", BS_AUTORADIOBUTTON, ID_TAB + 2, 0, 0, 0, 0, 0);
            mk("BUTTON", "Time", BS_AUTORADIOBUTTON, ID_TAB + 3, 0, 0, 0, 0, 0);
            CheckRadioButton(hwnd, ID_TAB, ID_TAB + 3, ID_TAB);

            mk("STATIC", "Input", SS_LEFT, ID_LABEL_IN, 0, 0, 0, 0, 0);
            mk("STATIC", "Output", SS_LEFT, ID_LABEL_OUT, 0, 0, 0, 0, 0);
            mk("BUTTON", "Code", BS_AUTORADIOBUTTON | WS_GROUP, ID_VIEW_TEXT, 0, 0, 0, 0, 0);
            mk("BUTTON", "Tree", BS_AUTORADIOBUTTON, ID_VIEW_TREE, 0, 0, 0, 0, 0);
            CheckRadioButton(hwnd, ID_VIEW_TEXT, ID_VIEW_TREE, ID_VIEW_TEXT);

            let hwnd_input = mk("RICHEDIT50W", "", ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | WS_VSCROLL | WS_HSCROLL | WS_BORDER | ES_WANTRETURN, ID_INPUT, 0, 0, 0, 0, 0);
            SendMessageW(hwnd_input, EM_SETUNDOLIMIT, 0, 0); 
            
            mk("MalletteViewer", "", WS_VSCROLL | WS_HSCROLL | WS_BORDER, ID_OUTPUT_TEXT, 0, 0, 0, 0, WS_EX_CLIENTEDGE);
            mk("SysTreeView32", "", WS_VSCROLL | WS_BORDER | TVS_HASBUTTONS | TVS_HASLINES | TVS_LINESATROOT, ID_OUTPUT_TREE, 0, 0, 0, 0, WS_EX_CLIENTEDGE);

            mk("STATIC", "Extra", SS_LEFT, ID_LABEL_EXTRA, 0, 0, 0, 0, 0);
            mk("EDIT", "", ES_MULTILINE | ES_AUTOVSCROLL | WS_VSCROLL | WS_BORDER, ID_EXTRA, 0, 0, 0, 0, 0);

            mk("BUTTON", "Import", BS_PUSHBUTTON, ID_IMPORT, 0, 0, 0, 0, 0);
            mk("BUTTON", "Execute", BS_PUSHBUTTON, ID_ACTION, 0, 0, 0, 0, 0);
            mk("BUTTON", "Export", BS_PUSHBUTTON, ID_EXPORT, 0, 0, 0, 0, 0);
            mk("BUTTON", "Clear", BS_PUSHBUTTON, ID_CLEAR, 0, 0, 0, 0, 0);
            mk("STATIC", "Ready", SS_LEFT, ID_STATUS, 0, 0, 0, 0, 0);

            mk("msctls_progress32", "", PBS_SMOOTH | PBS_MARQUEE, ID_PROGRESS, 0, 0, 0, 0, 0);
            ShowWindow(GetDlgItem(hwnd, ID_PROGRESS), SW_HIDE);
            SendMessageW(GetDlgItem(hwnd, ID_PROGRESS), PBM_SETBARCOLOR, 0, RGB(0, 150, 255) as LPARAM);
            SendMessageW(GetDlgItem(hwnd, ID_PROGRESS), PBM_SETBKCOLOR, 0, RGB(240, 240, 240) as LPARAM);

            ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TREE), SW_HIDE);
            apply_language(hwnd); 
            install_esc_handler(hwnd);
            0
        }
        WM_TIMER => {
            if wp == TIMER_HIDE_PROGRESS {
                hide_progress_now(hwnd);
            } else if wp == TIMER_REGEX_DEBOUNCE {
                KillTimer(hwnd, TIMER_REGEX_DEBOUNCE);
                if CURRENT_TAB == 1 {
                    realtime_regex(hwnd);
                }
            }
            0
        }
        WM_APP_STREAM_START => {
            let prog = GetDlgItem(hwnd, ID_PROGRESS);
            SendMessageW(prog, PBM_SETMARQUEE, 0, 0); 
            SendMessageW(prog, PBM_SETRANGE32, 0, wp as isize);
            SendMessageW(prog, PBM_SETPOS, 0, 0);
            ShowWindow(prog, SW_SHOW);
            UpdateWindow(prog);
            
            SetWindowTextW(GetDlgItem(hwnd, STREAM_TARGET_ID), to_wide("").as_ptr());
            0
        }
        WM_APP_STREAM_CHUNK => {
            let ptr = wp as *mut String;
            let n = lp as usize;
            let chunk = *Box::from_raw(ptr);
            let hwnd_target = GetDlgItem(hwnd, STREAM_TARGET_ID);
            
            SendMessageW(hwnd_target, EM_SETSEL as UINT, -1isize as usize, -1isize);
            SendMessageW(hwnd_target, EM_REPLACESEL as UINT, 0, to_wide(&chunk).as_ptr() as isize);
            
            UpdateWindow(hwnd_target);
            let prog = GetDlgItem(hwnd, ID_PROGRESS);
            let mut pos = SendMessageW(prog, PBM_GETPOS, 0, 0) as usize;
            pos += n;
            SendMessageW(prog, PBM_SETPOS, pos as WPARAM, 0);
            UpdateWindow(prog);
            0
        }
        WM_APP_STREAM_DONE => {
            hide_progress_delayed(hwnd);
            EnableWindow(GetDlgItem(hwnd, ID_ACTION), TRUE);
            set_text(hwnd, ID_STATUS, t("文件已成功导入", "File imported"));
            
            if CURRENT_TAB == 1 {
                realtime_regex(hwnd);
            }
            0
        }
        WM_APP_JSON_DONE => {
            let ptr = wp as *mut Result<(Vec<u8>, Vec<u32>), String>;
            let res = *Box::from_raw(ptr);
            
            hide_progress_delayed(hwnd);
            EnableWindow(GetDlgItem(hwnd, ID_ACTION), TRUE);

            match res {
                Ok((bytes, indices)) => {
                    FORMATTED_BYTES = bytes; FORMATTED_BYTES.shrink_to_fit();
                    LINE_INDICES = indices; LINE_INDICES.shrink_to_fit();
                    MATCHES.clear(); MATCHES.shrink_to_fit();
                    IS_JSON_VIEW = true;
                    
                    SCROLL_Y = 0;
                    SCROLL_X = 0;
                    let v = GetDlgItem(hwnd, ID_OUTPUT_TEXT);
                    SendMessageW(v, WM_SIZE, 0, 0);
                    InvalidateRect(v, null(), 1);
                    set_text(hwnd, ID_STATUS, "JSON Rendered (Streaming)");
                }
                Err(e) => {
                    set_plain_text_viewer(hwnd, &format!("JSON Error: {}", e));
                    set_text(hwnd, ID_STATUS, "JSON Error");
                }
            }
            0
        }
        WM_SIZE => { resize_ui(hwnd); 0 }
        WM_COMMAND => {
            let id = LOWORD(wp as u32) as i32;
            let code = HIWORD(wp as u32) as i32;

            if (id == ID_INPUT || id == ID_EXTRA) && code == EN_CHANGE as i32 {
                if CURRENT_TAB == 1 { 
                    SetTimer(hwnd, TIMER_REGEX_DEBOUNCE, 150, None); 
                }
            }
            else if id == ID_VIEW_TEXT { 
                ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TEXT), SW_SHOW);
                ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TREE), SW_HIDE); 
            }
            else if id == ID_VIEW_TREE { 
                show_progress_marquee(hwnd);
                let hwnd_tree = GetDlgItem(hwnd, ID_OUTPUT_TREE); 
                SendMessageW(hwnd_tree, WM_SETREDRAW, 0, 0);
                SendMessageW(hwnd_tree, TVM_DELETEITEM, 0, TVI_ROOT as LPARAM);
                
                let input_text = get_text(hwnd, ID_INPUT);
                if input_text.len() <= 100_000 {
                    let mut parser = JsonParser::new(&input_text);
                    if let Ok(root) = parser.parse() {
                        populate_tree(hwnd_tree, TVI_ROOT, &root, None);
                    } else {
                        add_tree_node(hwnd_tree, TVI_ROOT, t("JSON 格式错误", "JSON Format Error"));
                    }
                } else {
                    add_tree_node(hwnd_tree, TVI_ROOT, t("文本过大(>100KB)，为节省内存已禁用树状视图", "Text too large (>100KB), tree view disabled to save memory"));
                }

                SendMessageW(hwnd_tree, WM_SETREDRAW, 1, 0);
                InvalidateRect(hwnd_tree, null(), 1);
                
                ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TEXT), SW_HIDE);
                ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TREE), SW_SHOW); 
                hide_progress_delayed(hwnd);
            }
            else if id == ID_MENU_EXIT { PostMessageW(hwnd, WM_CLOSE, 0, 0); }
            else if id == ID_MENU_TOPMOST { toggle_topmost(hwnd); }

            else if id == ID_MENU_HELP {
                let help_text = t(
                    "【JSON 工作台】\n输入或导入 JSON，额外区填“压缩”则压缩，不填则格式化。\n\n【正则测试】\n输入区填正则，额外区填测试文本（可导入）。实时高亮并统计。\n\n【编码/哈希】\n输入或导入文本，额外区填 MD5/SHA256/Base64解码/URL解码，不填默认 Base64编码。\n\n【时间戳】\n输入时间戳或日期字符串，额外区填 UTC 或 Local（默认同时输出）。\n\n【快捷键】\nCtrl+Alt+L：呼出/隐藏\nEsc：隐藏\nCtrl+Alt+T：置顶",
                    "[JSON Workspace]\nInput or import JSON. Type 'compact' in extra to minify.\n\n[Regex Test]\nInput pattern in input, test text in extra. Realtime highlight.\n\n[Hash/Codec]\nInput text, extra: MD5/SHA256/b64d/urld. Default b64e.\n\n[Timestamp]\nInput ts or date string, extra: UTC or Local.\n\n[Hotkeys]\nCtrl+Alt+L: Show/Hide\nEsc: Hide\nCtrl+Alt+T: Topmost"
                );
                MessageBoxW(hwnd, to_wide(help_text).as_ptr(), to_wide(t("操作说明", "Instructions")).as_ptr(), MB_OK | MB_ICONINFORMATION);
            }
            else if id == ID_MENU_ABOUT {
                let about_text = t(
                    "Mallette V1.0.0-rc2\n\n纯原生、极速秒开的离线开发者工具。\n\n完全离线 | 单文件极简 | Rust + Win32\n\n© 2026 Colligatio.\n本程序是自由软件，依据 GNU 通用公共许可证第 3 版或更高版本发布，完整条款见随包 LICENSE。\n\n免责声明：\n本软件按“原样”提供，不提供任何明示或暗示的保证。因使用本软件造成的任何数据丢失或损坏，均由使用者自行承担。",
                    "Mallette V1.0.0-rc2\n\nBlazing fast offline developer tool.\n\nOffline | Single EXE | Rust + Win32\n\n© 2026 Colligatio.\nThis program is free software, distributed under the GNU General Public License v3 or later. See LICENSE for the full terms.\n\nDisclaimer:\nThis software is provided 'as is', without any express or implied warranty. The author assumes no responsibility for any data loss or damage caused by the use of this software."
                );
                MessageBoxW(hwnd, to_wide(about_text).as_ptr(), to_wide(t("关于 Mallette", "About Mallette")).as_ptr(), MB_OK | MB_ICONINFORMATION);
            }
            else if id == ID_MENU_ZH { LANG_ZH = true; apply_language(hwnd); }
            else if id == ID_MENU_EN { LANG_ZH = false; apply_language(hwnd); }
            else if id == ID_MENU_GET_TS { 
                show_progress_marquee(hwnd);
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
                CheckRadioButton(hwnd, ID_TAB, ID_TAB + 3, ID_TAB + 3); CheckRadioButton(hwnd, ID_VIEW_TEXT, ID_VIEW_TREE, ID_VIEW_TEXT); 
                ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TEXT), SW_SHOW); ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TREE), SW_HIDE);
                set_text(hwnd, ID_INPUT, &now.to_string()); set_text(hwnd, ID_EXTRA, ""); 
                set_plain_text_viewer(hwnd, &ts_to_string(now as i64)); 
                CURRENT_TAB = 3;
                set_text(hwnd, ID_STATUS, t("已获取当前时间戳", "Got current timestamp"));
                hide_progress_delayed(hwnd);
            }
            else if id == ID_CLEAR {
                hide_progress_now(hwnd);
                EnableWindow(GetDlgItem(hwnd, ID_ACTION), TRUE);

                set_text(hwnd, ID_INPUT, ""); set_text(hwnd, ID_EXTRA, "");
                let hwnd_tree = GetDlgItem(hwnd, ID_OUTPUT_TREE); SendMessageW(hwnd_tree, TVM_DELETEITEM, 0, TVI_ROOT as LPARAM);
                TAB_STATES[CURRENT_TAB] = None; 
                set_text(hwnd, ID_STATUS, t("已清空", "Cleared"));
                set_plain_text_viewer(hwnd, "");
                
                shrink_all_memory();
            }
            else if id >= ID_TAB && id <= ID_TAB + 3 {
                let mut new_tab: usize = 0;
                for i in 0..4 { if IsDlgButtonChecked(hwnd, ID_TAB + i) != 0 { new_tab = i as usize; break; } }
                if new_tab != CURRENT_TAB {
                    hide_progress_now(hwnd);
                    EnableWindow(GetDlgItem(hwnd, ID_ACTION), TRUE);
                    KillTimer(hwnd, TIMER_REGEX_DEBOUNCE);

                    show_progress_marquee(hwnd);

                    let cur_bytes = std::mem::take(&mut FORMATTED_BYTES);
                    let cur_indices = std::mem::take(&mut LINE_INDICES);
                    let cur_matches = std::mem::take(&mut MATCHES);
                    let cur_is_json = IS_JSON_VIEW;

                    TAB_STATES[CURRENT_TAB] = Some(TabState {
                        input: get_text(hwnd, ID_INPUT),
                        extra: get_text(hwnd, ID_EXTRA),
                        bytes: cur_bytes, indices: cur_indices, matches: cur_matches,
                        is_json: cur_is_json,
                    });

                    CURRENT_TAB = new_tab;
                    if let Some(state) = TAB_STATES[CURRENT_TAB].take() {
                        set_text(hwnd, ID_INPUT, &state.input);
                        set_text(hwnd, ID_EXTRA, &state.extra);
                        FORMATTED_BYTES = state.bytes; LINE_INDICES = state.indices; MATCHES = state.matches;
                        IS_JSON_VIEW = state.is_json;
                    } else {
                        set_text(hwnd, ID_INPUT, ""); set_text(hwnd, ID_EXTRA, "");
                        FORMATTED_BYTES.clear(); FORMATTED_BYTES.shrink_to_fit(); 
                        LINE_INDICES.clear(); LINE_INDICES.shrink_to_fit(); 
                        MATCHES.clear(); MATCHES.shrink_to_fit();
                        IS_JSON_VIEW = false; 
                    }

                    let hwnd_tree = GetDlgItem(hwnd, ID_OUTPUT_TREE); SendMessageW(hwnd_tree, TVM_DELETEITEM, 0, TVI_ROOT as LPARAM);
                    
                    CheckRadioButton(hwnd, ID_VIEW_TEXT, ID_VIEW_TREE, ID_VIEW_TEXT); 
                    ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TEXT), SW_SHOW); ShowWindow(GetDlgItem(hwnd, ID_OUTPUT_TREE), SW_HIDE);

                    if CURRENT_TAB == 1 {
                        realtime_regex(hwnd);
                    } else {
                        set_text(hwnd, ID_STATUS, t("已就绪", "Ready"));
                        let v = GetDlgItem(hwnd, ID_OUTPUT_TEXT);
                        SendMessageW(v, WM_SIZE, 0, 0);
                        InvalidateRect(v, null(), 1);
                    }
                    hide_progress_delayed(hwnd);
                }
            }
            else if id == ID_IMPORT { import_file(hwnd); }
            else if id == ID_EXPORT { export_file(hwnd); }
            else if id == ID_ACTION {
                let input = get_text(hwnd, ID_INPUT);
                let extra = get_text(hwnd, ID_EXTRA);
                
                if CURRENT_TAB == 0 {
                    let compact = extra.contains("compact") || extra.contains("压缩");
                    
                    show_progress_marquee(hwnd);
                    EnableWindow(GetDlgItem(hwnd, ID_ACTION), FALSE);
                    set_text(hwnd, ID_STATUS, t("正在解析 JSON...", "Parsing JSON..."));
                    
                    let hwnd_copy = hwnd as isize;
                    std::thread::Builder::new()
                        .stack_size(64 * 1024 * 1024)
                        .spawn(move || {
                            let res = stream_format_json(&input, compact);
                            let ptr = Box::into_raw(Box::new(res));
                            PostMessageW(hwnd_copy as HWND, WM_APP_JSON_DONE, ptr as WPARAM, 0);
                        }).unwrap();
                } else if CURRENT_TAB == 1 {
                    show_progress_marquee(hwnd);
                    realtime_regex(hwnd);
                    hide_progress_delayed(hwnd);
                } else if CURRENT_TAB == 2 {
                    show_progress_marquee(hwnd);
                    let extra_lower = extra.to_lowercase();
                    let out = if extra_lower.contains("md5") { md5_hex(input.as_bytes()) }
                    else if extra_lower.contains("sha256") { sha256_hex(input.as_bytes()) }
                    else if extra_lower.contains("b64d") || extra.contains("Base64解码") { b64_decode(&input) }
                    else if extra_lower.contains("urld") || extra.contains("URL解码") { url_decode(&input) }
                    else if extra_lower.contains("url") { url_encode(&input) }
                    else { b64_encode(input.as_bytes()) };
                    set_plain_text_viewer(hwnd, &out);
                    set_text(hwnd, ID_STATUS, t("编码/哈希转换完成", "Hash/Codec done"));
                    hide_progress_delayed(hwnd);
                } else if CURRENT_TAB == 3 {
                    show_progress_marquee(hwnd);
                    let extra_trim = extra.trim().to_lowercase();
                    
                    if let Ok(n) = input.trim().parse::<i64>() {
                        if extra_trim == "utc" {
                            let days = n.div_euclid(86400i64); let rem = n.rem_euclid(86400i64);
                            let (y, mo, d) = civil_from_days(days);
                            set_plain_text_viewer(hwnd, &format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, mo, d, rem / 3600i64, (rem % 3600i64) / 60i64, rem % 60i64));
                        } else if extra_trim == "local" {
                            let offset = get_local_timezone_offset();
                            let local_ts = n + offset;
                            let days = local_ts.div_euclid(86400i64); let rem = local_ts.rem_euclid(86400i64);
                            let (y, mo, d) = civil_from_days(days);
                            set_plain_text_viewer(hwnd, &format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, mo, d, rem / 3600i64, (rem % 3600i64) / 60i64, rem % 60i64));
                        } else {
                            set_plain_text_viewer(hwnd, &ts_to_string(n));
                        }
                        set_text(hwnd, ID_STATUS, t("时间戳转换完成", "Timestamp converted"));
                    } else {
                        let is_utc = extra_trim == "utc" || input.trim().ends_with('Z');
                        let out = local_to_ts(&input, is_utc).map(|v| v.to_string()).unwrap_or_else(|e| e);
                        set_plain_text_viewer(hwnd, &out);
                        set_text(hwnd, ID_STATUS, t("日期转换完成", "Date converted"));
                    }
                    hide_progress_delayed(hwnd);
                }
            }
            0
        }
        WM_HOTKEY => {
            if wp == HOTKEY_TOGGLE as WPARAM {
                if IsWindowVisible(hwnd) != 0 {
                    ShowWindow(hwnd, SW_HIDE);
                } else {
                    ShowWindow(hwnd, SW_SHOW);
                    SetForegroundWindow(hwnd);
                }
            } else if wp == HOTKEY_TOPMOST as WPARAM {
                toggle_topmost(hwnd);
            }
            0
        }        WM_KEYDOWN if wp == VK_ESCAPE as WPARAM => { ShowWindow(hwnd, SW_HIDE); 0 }
        WM_DESTROY => { 
            if !FONT_NORMAL.is_null() { DeleteObject(FONT_NORMAL as HGDIOBJ); }
            if !FONT_BOLD.is_null() { DeleteObject(FONT_BOLD as HGDIOBJ); }
            PostQuitMessage(0); 
            0 
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(null());
        let class = to_wide("MalletteWnd");
        let mut icc: INITCOMMONCONTROLSEX = std::mem::zeroed();
        icc.dwSize = std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32;
        icc.dwICC = ICC_TREEVIEW_CLASSES | ICC_PROGRESS_CLASS; 
        InitCommonControlsEx(&icc);

        let hmenu = CreateMenu();
        let hmenu_file = CreatePopupMenu(); AppendMenuW(hmenu_file, MF_STRING, ID_MENU_EXIT as usize, to_wide("Exit").as_ptr()); AppendMenuW(hmenu, MF_POPUP, hmenu_file as usize, to_wide("File").as_ptr());
        let hmenu_view = CreatePopupMenu(); AppendMenuW(hmenu_view, MF_STRING, ID_MENU_TOPMOST as usize, to_wide("Always on Top").as_ptr()); AppendMenuW(hmenu, MF_POPUP, hmenu_view as usize, to_wide("View").as_ptr());
        let hmenu_lang = CreatePopupMenu(); AppendMenuW(hmenu_lang, MF_STRING, ID_MENU_ZH as usize, to_wide("中文").as_ptr()); AppendMenuW(hmenu_lang, MF_STRING, ID_MENU_EN as usize, to_wide("English").as_ptr()); AppendMenuW(hmenu, MF_POPUP, hmenu_lang as usize, to_wide("Language").as_ptr());
        let hmenu_tools = CreatePopupMenu(); AppendMenuW(hmenu_tools, MF_STRING, ID_MENU_GET_TS as usize, to_wide("Get Current Timestamp").as_ptr()); AppendMenuW(hmenu, MF_POPUP, hmenu_tools as usize, to_wide("Tools").as_ptr());
        
        let hmenu_help = CreatePopupMenu(); 
        AppendMenuW(hmenu_help, MF_STRING, ID_MENU_HELP as usize, to_wide("Instructions").as_ptr());
        AppendMenuW(hmenu_help, MF_STRING, ID_MENU_ABOUT as usize, to_wide("About").as_ptr()); 
        AppendMenuW(hmenu, MF_POPUP, hmenu_help as usize, to_wide("Help").as_ptr());

        let icon_large = LoadIconW(hinst, 1usize as *const u16);
        let icon_small = LoadImageW(hinst, 1usize as *const u16, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_SHARED) as HICON;
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as UINT;
        wc.style = CS_HREDRAW | CS_VREDRAW;
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.hIcon = icon_large;
        wc.hIconSm = icon_small;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_WINDOW + 1i32) as usize as HBRUSH;
        wc.lpszClassName = class.as_ptr();
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(0, class.as_ptr(), to_wide("Mallette").as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1100, 600, null_mut(), hmenu, hinst, null_mut());
        RegisterHotKey(hwnd, HOTKEY_TOGGLE, (MOD_CONTROL | MOD_ALT) as UINT, 'L' as UINT); RegisterHotKey(hwnd, HOTKEY_TOPMOST, (MOD_CONTROL | MOD_ALT) as UINT, 'T' as UINT);
        if load_topmost() { SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE); }
        ShowWindow(hwnd, SW_SHOW); UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
}