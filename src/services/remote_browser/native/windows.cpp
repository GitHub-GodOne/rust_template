#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <objidl.h>
#include <gdiplus.h>
#include "window.h"

static bool owns(HWND w, DWORD pid) {
    DWORD owner = 0;
    WCHAR name[64] = {};
    return w && pid && GetWindowThreadProcessId(w, &owner) && pid == owner
        && GetClassNameW(w, name, 64) && wcsncmp(name, L"Chrome_WidgetWin_", 17) == 0;
}
static BOOL CALLBACK findBrowser(HWND w, LPARAM arg) {
    BrowserWindow *target = reinterpret_cast<BrowserWindow *>(arg);
    RECT rect;
    if (!owns(w, target->pid) || !IsWindowVisible(w) || IsIconic(w)
        || !GetClientRect(w, &rect) || rect.right < 200 || rect.bottom < 100
        || (GetWindowLongW(w, GWL_EXSTYLE) & WS_EX_TOOLWINDOW)) return TRUE;
    target->window = reinterpret_cast<uintptr_t>(w);
    target->width = rect.right;
    target->height = rect.bottom;
    return FALSE;
}
struct GraphicsRuntime {
    ULONG_PTR token = 0;
    GraphicsRuntime() {
        Gdiplus::GdiplusStartupInput options;
        if (Gdiplus::GdiplusStartup(&token, &options, nullptr) != Gdiplus::Ok) token = 0;
    }
    ~GraphicsRuntime() { if (token) Gdiplus::GdiplusShutdown(token); }
};
static int encode(HBITMAP image, uint8_t *buffer, int capacity) {
    Gdiplus::Bitmap bitmap(image, nullptr);
    // Windows GDI+ built-in JPEG encoder CLSID.
    const CLSID jpeg = {0x557cf401,0x1a04,0x11d3,{0x9a,0x73,0x00,0x00,0xf8,0x1e,0xf3,0x2e}};
    IStream *stream = nullptr;
    if (FAILED(CreateStreamOnHGlobal(nullptr, TRUE, &stream))) return 0;
    STATSTG info = {};
    LARGE_INTEGER start = {};
    ULONG size = 0;
    if (bitmap.Save(stream, &jpeg, nullptr) == Gdiplus::Ok &&
        SUCCEEDED(stream->Stat(&info, STATFLAG_NONAME)) && info.cbSize.QuadPart <= (ULONG)capacity &&
        SUCCEEDED(stream->Seek(start, STREAM_SEEK_SET, nullptr))) {
        if (stream->Read(buffer, info.cbSize.LowPart, &size) != S_OK) size = 0;
    }
    stream->Release();
    return (int)size;
}

int rb_frame(BrowserWindow *target, uint8_t *buffer, int capacity) {
    static GraphicsRuntime runtime;
    if (!runtime.token) return -1;
    target->window = 0;
    EnumWindows(findBrowser, reinterpret_cast<LPARAM>(target));
    HWND w = reinterpret_cast<HWND>(target->window);
    if (!owns(w, target->pid) || IsHungAppWindow(w) || target->width > 7680 ||
        target->height > 4320 || target->width * target->height > 16777216) return 0;
    HDC dc = GetDC(w);
    if (!dc) return 0;
    HDC mem = CreateCompatibleDC(dc);
    HBITMAP bmp = CreateCompatibleBitmap(dc, target->width, target->height);
    ReleaseDC(w, dc);
    int size = 0;
    if (mem && bmp) {
        HGDIOBJ old = SelectObject(mem, bmp);
        if (old) {
            // Never BitBlt the desktop, even if PrintWindow fails.
            PatBlt(mem, 0, 0, target->width, target->height, BLACKNESS);
            BOOL ok = PrintWindow(w, mem, PW_CLIENTONLY | 2 /* PW_RENDERFULLCONTENT */);
            SelectObject(mem, old);
            if (ok && owns(w, target->pid)) size = encode(bmp, buffer, capacity);
        }
    }
    if (bmp) DeleteObject(bmp);
    if (mem) DeleteDC(mem);
    return size;
}
static bool key(HWND w, int vk, bool down) {
    LPARAM detail = 1 | ((LPARAM)MapVirtualKeyW(vk, MAPVK_VK_TO_VSC) << 16);
    return PostMessageW(w, down ? WM_KEYDOWN : WM_KEYUP, vk, down ? detail : detail | 0xc0000000) != 0;
}
int rb_input(const BrowserWindow *target, const BrowserEvent *e, const uint16_t *text, int length) {
    HWND w = reinterpret_cast<HWND>(target->window);
    if (!owns(w, target->pid)) return 0;
    if (e->kind == CLOSE_BROWSER) return PostMessageW(w, WM_CLOSE, 0, 0);
    if (!IsWindowVisible(w) || IsIconic(w)) return 0;
    if (e->kind == TEXT || e->kind == ADDRESS) {
        // Chromium starts about:blank with its address selected. F6 would
        // move focus to the tab strip. ADDRESS is allowed only at first launch.
        for (int i=0;i<length;i++) {
            if ((i % 128 == 0 && !owns(w, target->pid)) || !PostMessageW(w, WM_CHAR, text[i], 1)) return 0;
        }
        return e->kind != ADDRESS || (key(w,VK_RETURN,true) && key(w,VK_RETURN,false));
    }
    if (e->kind == KEY_DOWN || e->kind == KEY_UP) {
        // Never synthesize system-wide modifier keys or use SendInput.
        return key(w,e->key,e->kind == KEY_DOWN);
    }
    POINT pt = {e->x, e->y};
    WPARAM buttons = (e->buttons & 3) | ((e->buttons & 4) ? MK_MBUTTON : 0)
        | ((e->flags & 8) ? MK_SHIFT : 0) | ((e->flags & 2) ? MK_CONTROL : 0);
    if (e->kind == SCROLL) {
        if (!ClientToScreen(w, &pt)) return 0;
        if (e->dy) PostMessageW(w, WM_MOUSEWHEEL, MAKEWPARAM(buttons, -e->dy), MAKELPARAM(pt.x, pt.y));
        if (e->dx) PostMessageW(w, WM_MOUSEHWHEEL, MAKEWPARAM(buttons, e->dx), MAKELPARAM(pt.x, pt.y));
        return 1;
    }
    UINT msg = WM_MOUSEMOVE;
    if (e->kind == PRESS) msg = e->key == 2 ? WM_RBUTTONDOWN : e->key == 1 ? WM_MBUTTONDOWN :
        e->clicks == 2 ? WM_LBUTTONDBLCLK : WM_LBUTTONDOWN;
    if (e->kind == RELEASE) msg = e->key == 2 ? WM_RBUTTONUP : e->key == 1 ? WM_MBUTTONUP : WM_LBUTTONUP;
    return PostMessageW(w, msg, buttons, MAKELPARAM(pt.x, pt.y));
}
