// Original C++20 Win32 / GDI / Shell / WIC native helper for HyperUI.
// Provides fast icon extraction (premultiplied BGRA32) and WIC wallpaper sampling (RGB24).

#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#define WIN32_LEAN_AND_MEAN

#include <windows.h>
#include <objbase.h>
#include <shellapi.h>
#include <wincodec.h>
#include <cstdint>
#include <cstring>

namespace {

// Rasterize an HICON into a premultiplied top-down BGRA32 buffer of size*size*4 bytes.
bool rasterize_hicon_bgra(HICON icon, int size, uint8_t* out_bgra) {
    if (!icon || !out_bgra || size <= 0) {
        return false;
    }

    BITMAPINFO bmi{};
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = size;
    bmi.bmiHeader.biHeight = -size; // Top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    void* bits = nullptr;
    HDC screen_dc = GetDC(nullptr);
    HDC mem_dc = CreateCompatibleDC(screen_dc);
    HBITMAP dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &bits, nullptr, 0);
    if (!dib || !bits) {
        if (dib) DeleteObject(dib);
        if (mem_dc) DeleteDC(mem_dc);
        if (screen_dc) ReleaseDC(nullptr, screen_dc);
        return false;
    }

    const size_t byte_count = static_cast<size_t>(size) * static_cast<size_t>(size) * 4;
    std::memset(bits, 0, byte_count);

    HGDIOBJ old_bmp = SelectObject(mem_dc, dib);
    BOOL ok = DrawIconEx(mem_dc, 0, 0, icon, size, size, 0, nullptr, DI_NORMAL);
    SelectObject(mem_dc, old_bmp);

    if (ok) {
        auto* px = static_cast<uint8_t*>(bits);
        bool any_alpha = false;
        for (size_t i = 3; i < byte_count; i += 4) {
            if (px[i] != 0) {
                any_alpha = true;
                break;
            }
        }
        // Premultiply RGB by alpha for Direct2D (D2D1_ALPHA_MODE_PREMULTIPLIED).
        for (size_t i = 0; i < byte_count; i += 4) {
            uint8_t b = px[i + 0];
            uint8_t g = px[i + 1];
            uint8_t r = px[i + 2];
            uint8_t a = px[i + 3];
            if (!any_alpha && (r != 0 || g != 0 || b != 0)) {
                a = 255;
            }
            out_bgra[i + 0] = static_cast<uint8_t>((static_cast<uint32_t>(b) * a) / 255);
            out_bgra[i + 1] = static_cast<uint8_t>((static_cast<uint32_t>(g) * a) / 255);
            out_bgra[i + 2] = static_cast<uint8_t>((static_cast<uint32_t>(r) * a) / 255);
            out_bgra[i + 3] = a;
        }
    }

    DeleteObject(dib);
    DeleteDC(mem_dc);
    ReleaseDC(nullptr, screen_dc);
    return ok != FALSE;
}

HICON icon_from_path_shell(const wchar_t* path) {
    if (!path || !path[0]) {
        return nullptr;
    }
    SHFILEINFOW sfi{};
    if (SHGetFileInfoW(path, 0, &sfi, sizeof(sfi), SHGFI_ICON | SHGFI_LARGEICON)) {
        return sfi.hIcon;
    }
    return nullptr;
}

} // namespace

extern "C" {

// Extract a window's icon into premultiplied BGRA32 (size * size * 4 bytes).
bool hyperui_extract_hwnd_icon_bgra(intptr_t hwnd_raw, int size, uint8_t* out_bgra) {
    HWND hwnd = reinterpret_cast<HWND>(hwnd_raw);
    if (!hwnd || !IsWindow(hwnd)) {
        return false;
    }

    HICON icon = nullptr;
    bool owned = false;

    DWORD_PTR res = 0;
    if (SendMessageTimeoutW(hwnd, WM_GETICON, ICON_BIG, 0, SMTO_ABORTIFHUNG, 60, &res) && res) {
        icon = reinterpret_cast<HICON>(res);
    } else if (SendMessageTimeoutW(hwnd, WM_GETICON, ICON_SMALL2, 0, SMTO_ABORTIFHUNG, 60, &res) && res) {
        icon = reinterpret_cast<HICON>(res);
    } else if (SendMessageTimeoutW(hwnd, WM_GETICON, ICON_SMALL, 0, SMTO_ABORTIFHUNG, 60, &res) && res) {
        icon = reinterpret_cast<HICON>(res);
    }

    if (!icon) {
        icon = reinterpret_cast<HICON>(GetClassLongPtrW(hwnd, GCLP_HICON));
    }
    if (!icon) {
        icon = reinterpret_cast<HICON>(GetClassLongPtrW(hwnd, GCLP_HICONSM));
    }

    if (!icon) {
        DWORD pid = 0;
        GetWindowThreadProcessId(hwnd, &pid);
        if (pid != 0) {
            HANDLE proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
            if (proc) {
                wchar_t exe_path[MAX_PATH * 2]{};
                DWORD len = static_cast<DWORD>(sizeof(exe_path) / sizeof(wchar_t));
                if (QueryFullProcessImageNameW(proc, 0, exe_path, &len)) {
                    HICON large_icon = nullptr;
                    if (ExtractIconExW(exe_path, 0, &large_icon, nullptr, 1) > 0 && large_icon) {
                        icon = large_icon;
                        owned = true;
                    } else {
                        icon = icon_from_path_shell(exe_path);
                        owned = (icon != nullptr);
                    }
                }
                CloseHandle(proc);
            }
        }
    }

    if (!icon) {
        return false;
    }

    bool ok = rasterize_hicon_bgra(icon, size, out_bgra);
    if (owned) {
        DestroyIcon(icon);
    }
    return ok;
}

// Extract a file or shortcut (.lnk/.exe) icon into premultiplied BGRA32.
bool hyperui_extract_path_icon_bgra(const uint16_t* path_utf16, int size, uint8_t* out_bgra) {
    if (!path_utf16) {
        return false;
    }
    HICON icon = icon_from_path_shell(reinterpret_cast<const wchar_t*>(path_utf16));
    if (!icon) {
        return false;
    }
    bool ok = rasterize_hicon_bgra(icon, size, out_bgra);
    DestroyIcon(icon);
    return ok;
}

// Decode the current Windows wallpaper with WIC and downsample it to grid_w * grid_h RGB24 bytes.
bool hyperui_sample_wallpaper_rgb(uint8_t* out_rgb, int grid_w, int grid_h) {
    if (!out_rgb || grid_w <= 0 || grid_h <= 0) {
        return false;
    }

    wchar_t wall_path[MAX_PATH * 2]{};
    if (!SystemParametersInfoW(SPI_GETDESKWALLPAPER, MAX_PATH * 2, wall_path, 0) || !wall_path[0]) {
        return false;
    }

    IWICImagingFactory* factory = nullptr;
    HRESULT hr = CoCreateInstance(
        CLSID_WICImagingFactory,
        nullptr,
        CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&factory)
    );
    if (FAILED(hr) || !factory) {
        return false;
    }

    bool success = false;
    IWICBitmapDecoder* decoder = nullptr;
    IWICBitmapFrameDecode* frame = nullptr;
    IWICBitmapScaler* scaler = nullptr;
    IWICFormatConverter* converter = nullptr;

    do {
        if (FAILED(factory->CreateDecoderFromFilename(
                wall_path, nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &decoder))) {
            break;
        }
        if (FAILED(decoder->GetFrame(0, &frame))) {
            break;
        }
        if (FAILED(factory->CreateBitmapScaler(&scaler))) {
            break;
        }
        if (FAILED(scaler->Initialize(frame, static_cast<UINT>(grid_w), static_cast<UINT>(grid_h),
                                      WICBitmapInterpolationModeFant))) {
            break;
        }
        if (FAILED(factory->CreateFormatConverter(&converter))) {
            break;
        }
        if (FAILED(converter->Initialize(
                scaler,
                GUID_WICPixelFormat24bppRGB,
                WICBitmapDitherTypeNone,
                nullptr,
                0.0,
                WICBitmapPaletteTypeCustom))) {
            break;
        }

        const UINT stride = static_cast<UINT>(grid_w) * 3;
        const UINT buf_size = stride * static_cast<UINT>(grid_h);
        if (SUCCEEDED(converter->CopyPixels(nullptr, stride, buf_size, out_rgb))) {
            success = true;
        }
    } while (false);

    if (converter) converter->Release();
    if (scaler) scaler->Release();
    if (frame) frame->Release();
    if (decoder) decoder->Release();
    factory->Release();
    return success;
}

// Decode an encoded image buffer (PNG/JPEG/BMP/WebP) into a square premultiplied BGRA32 bitmap via WIC.
bool hyperui_decode_image_bgra(const uint8_t* data, size_t len, int target_size, uint8_t* out_bgra) {
    if (!data || len == 0 || !out_bgra || target_size <= 0) {
        return false;
    }

    HGLOBAL hglobal = GlobalAlloc(GMEM_MOVEABLE, len);
    if (!hglobal) {
        return false;
    }
    void* mem = GlobalLock(hglobal);
    if (!mem) {
        GlobalFree(hglobal);
        return false;
    }
    std::memcpy(mem, data, len);
    GlobalUnlock(hglobal);

    IStream* stream = nullptr;
    if (FAILED(CreateStreamOnHGlobal(hglobal, TRUE, &stream)) || !stream) {
        GlobalFree(hglobal);
        return false;
    }

    IWICImagingFactory* factory = nullptr;
    HRESULT hr = CoCreateInstance(
        CLSID_WICImagingFactory,
        nullptr,
        CLSCTX_INPROC_SERVER,
        IID_PPV_ARGS(&factory)
    );
    if (FAILED(hr) || !factory) {
        stream->Release();
        return false;
    }

    bool success = false;
    IWICBitmapDecoder* decoder = nullptr;
    IWICBitmapFrameDecode* frame = nullptr;
    IWICBitmapScaler* scaler = nullptr;
    IWICFormatConverter* converter = nullptr;

    do {
        if (FAILED(factory->CreateDecoderFromStream(
                stream, nullptr, WICDecodeMetadataCacheOnDemand, &decoder))) {
            break;
        }
        if (FAILED(decoder->GetFrame(0, &frame))) {
            break;
        }
        if (FAILED(factory->CreateBitmapScaler(&scaler))) {
            break;
        }
        if (FAILED(scaler->Initialize(
                frame,
                static_cast<UINT>(target_size),
                static_cast<UINT>(target_size),
                WICBitmapInterpolationModeFant))) {
            break;
        }
        if (FAILED(factory->CreateFormatConverter(&converter))) {
            break;
        }
        if (FAILED(converter->Initialize(
                scaler,
                GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                nullptr,
                0.0,
                WICBitmapPaletteTypeCustom))) {
            break;
        }

        const UINT stride = static_cast<UINT>(target_size) * 4;
        const UINT buf_size = stride * static_cast<UINT>(target_size);
        if (SUCCEEDED(converter->CopyPixels(nullptr, stride, buf_size, out_bgra))) {
            success = true;
        }
    } while (false);

    if (converter) converter->Release();
    if (scaler) scaler->Release();
    if (frame) frame->Release();
    if (decoder) decoder->Release();
    factory->Release();
    stream->Release();
    return success;
}

// Play the standard Windows notification chime asynchronously.
void hyperui_play_notification_sound() {
    MessageBeep(MB_ICONASTERISK);
}

} // extern "C"
