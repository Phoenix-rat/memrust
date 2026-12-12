//! Bildirim alanı simgesi: kullanım yüzdesini keskin, temaya uyan bir simgeye çizer.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject, FW_SEMIBOLD,
    GetTextExtentPoint32W, GetTextMetricsW, OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW,
    TRANSPARENT, TextOutW,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO, SM_CXSMICON};

use crate::config;
use crate::sys::{copy_wide, wide};

pub const TRAY_ID: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Normal,
    Warning,
    Danger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct IconKey {
    percent: u32,
    level: Level,
    light: bool,
    size: i32,
}

pub struct Tray {
    hwnd: HWND,
    callback: u32,
    icon: HICON,
    key: Option<IconKey>,
    tip: String,
    light_taskbar: bool,
}

impl Tray {
    pub fn new(hwnd: HWND, callback: u32) -> Tray {
        Tray {
            hwnd,
            callback,
            icon: std::ptr::null_mut(),
            key: None,
            tip: String::new(),
            light_taskbar: light_taskbar(),
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            ..Default::default()
        }
    }

    /// Simgeyi ekler (Gezgin yeniden başladığında da çağrılır).
    pub fn add(&mut self) {
        let mut data = self.data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = self.callback;
        data.hIcon = self.icon;
        copy_wide(&mut data.szTip, &self.tip);
        // SAFETY: Yapı doğru boyutta dolduruldu.
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    pub fn remove(&mut self) {
        let data = self.data();
        // SAFETY: Aynı kimlikle eklenmiş simge.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }

    /// Tema ya da DPI değişti: bir sonraki güncellemede yeniden çiz.
    pub fn invalidate(&mut self) {
        self.light_taskbar = light_taskbar();
        self.key = None;
    }

    pub fn update(&mut self, load: f32, levels: &config::Tray, tip: &str) {
        let percent = load.round().clamp(0.0, 100.0) as u32;
        let level = if percent >= u32::from(levels.danger) {
            Level::Danger
        } else if percent >= u32::from(levels.warning) {
            Level::Warning
        } else {
            Level::Normal
        };
        // SAFETY: Yan etkisiz sistem ölçüsü.
        let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16);
        let key = IconKey { percent, level, light: self.light_taskbar, size };

        let mut data = self.data();
        if self.key != Some(key)
            && let Some(icon) = render(key)
        {
            if !self.icon.is_null() {
                // SAFETY: Önceki simge bizim oluşturduğumuz ve artık kullanılmıyor.
                unsafe { DestroyIcon(self.icon) };
            }
            self.icon = icon;
            self.key = Some(key);
            data.uFlags |= NIF_ICON;
            data.hIcon = icon;
        }
        if self.tip != tip {
            tip.clone_into(&mut self.tip);
            data.uFlags |= NIF_TIP | NIF_SHOWTIP;
            copy_wide(&mut data.szTip, tip);
        }
        if data.uFlags != 0 {
            // SAFETY: Yapı doğru boyutta dolduruldu.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        }
    }

    /// Sistem bildirimi (Odaklanma kipine saygılı, sessiz).
    pub fn notify(&self, title: &str, body: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        copy_wide(&mut data.szInfoTitle, title);
        copy_wide(&mut data.szInfo, body);
        // SAFETY: Yapı doğru boyutta dolduruldu.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            // SAFETY: Simge bizim; bir kez yok ediliyor.
            unsafe { DestroyIcon(self.icon) };
        }
    }
}

/// Görev çubuğu açık temada mı (`SystemUsesLightTheme`).
fn light_taskbar() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = wide("SystemUsesLightTheme");
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: DWORD çıktısı ve boyutu doğru.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut data as *mut u32).cast(),
            &mut size,
        )
    };
    status == 0 && data != 0
}

#[derive(Clone, Copy)]
struct Rgb(u8, u8, u8);

/// Normal: yalnız rakam, görev çubuğu temasına göre beyaz/koyu.
/// Uyarı: kehribar rakam. Kritik: mercan zemin üstünde koyu rakam (uzaktan fark edilir).
fn palette(level: Level, light: bool) -> (Rgb, Option<Rgb>) {
    match (level, light) {
        (Level::Normal, false) => (Rgb(0xF2, 0xF2, 0xF4), None),
        (Level::Normal, true) => (Rgb(0x1A, 0x1A, 0x1E), None),
        (Level::Warning, false) => (Rgb(0xE8, 0xC1, 0x70), None),
        (Level::Warning, true) => (Rgb(0x8F, 0x62, 0x00), None),
        (Level::Danger, _) => (Rgb(0x14, 0x0D, 0x0C), Some(Rgb(0xEE, 0x8B, 0x82))),
    }
}

/// Rakamları GDI ile gri tonlu örtüşme maskesine yazar, sonra renk ve alfa ile birleştirir.
fn render(key: IconKey) -> Option<HICON> {
    let s = key.size;
    let text: Vec<u16> = key.percent.to_string().encode_utf16().collect();
    let (fg, bg) = palette(key.level, key.light);

    let coverage = rasterize_text(&text, s, bg.is_some())?;
    let mut pixels = vec![0u32; (s * s) as usize];
    let radius = s as f32 * 0.24;
    for y in 0..s {
        for x in 0..s {
            let i = (y * s + x) as usize;
            let t = f32::from(coverage[i]) / 255.0;
            let b = if bg.is_some() { rounded_rect_coverage(x, y, s, radius) } else { 0.0 };
            let alpha = t + (1.0 - t) * b;
            if alpha <= 0.0 {
                continue;
            }
            let bgc = bg.unwrap_or(fg);
            let mix = |f: u8, g: u8| ((f32::from(f) * t + f32::from(g) * b * (1.0 - t)) / alpha).round() as u32;
            let (r, g, bl) = (mix(fg.0, bgc.0), mix(fg.1, bgc.1), mix(fg.2, bgc.2));
            pixels[i] = ((alpha * 255.0).round() as u32) << 24 | r << 16 | g << 8 | bl;
        }
    }
    create_icon(&pixels, s)
}

/// Kenarları yumuşatılmış yuvarlak kare kapsaması (0–1).
fn rounded_rect_coverage(x: i32, y: i32, s: i32, r: f32) -> f32 {
    let half = s as f32 / 2.0;
    let px = (x as f32 + 0.5 - half).abs();
    let py = (y as f32 + 0.5 - half).abs();
    let qx = px - (half - r);
    let qy = py - (half - r);
    let outside = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
    (0.5 - outside).clamp(0.0, 1.0)
}

/// Metni simgeye sığan en büyük boyutta, rakam yüksekliğine göre dikey ortalanmış çizer.
fn rasterize_text(text: &[u16], s: i32, boxed: bool) -> Option<Vec<u8>> {
    let face = wide("Segoe UI");
    // SAFETY: Bellek DC'si, DIB ve font bu işlev içinde oluşturulup serbest bırakılıyor.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s,
                biHeight: -s,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old_bitmap = SelectObject(dc, dib);

        // Kutulu görünümde kenarlara pay bırak; yalın rakam tüm alanı kullanır.
        let max_width = if boxed { s - s / 6 } else { s + 1 };
        let max_digit_height = if boxed { s as f32 * 0.56 } else { s as f32 * 0.78 };
        let mut font = std::ptr::null_mut();
        let mut metrics = TEXTMETRICW::default();
        let mut extent = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        let mut height = (s as f32 * 1.25) as i32;
        while height >= 6 {
            let candidate = CreateFontW(
                -height,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                DEFAULT_PITCH as u32,
                face.as_ptr(),
            );
            let previous = SelectObject(dc, candidate);
            GetTextMetricsW(dc, &mut metrics);
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut extent);
            let digit_height = (metrics.tmAscent - metrics.tmInternalLeading) as f32 * 0.98;
            if extent.cx <= max_width && digit_height <= max_digit_height {
                font = candidate;
                break;
            }
            SelectObject(dc, previous);
            DeleteObject(candidate);
            height -= 1;
        }
        if font.is_null() {
            SelectObject(dc, old_bitmap);
            DeleteObject(dib);
            DeleteDC(dc);
            return None;
        }

        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);
        let digit_height = metrics.tmAscent - metrics.tmInternalLeading;
        let x = (s - extent.cx) / 2;
        let y = (s - digit_height) / 2 - metrics.tmInternalLeading;
        TextOutW(dc, x, y, text.as_ptr(), text.len() as i32);

        let raw = std::slice::from_raw_parts(bits as *const u32, (s * s) as usize);
        let coverage = raw.iter().map(|p| ((p >> 8) & 0xFF) as u8).collect();

        DeleteObject(font);
        SelectObject(dc, old_bitmap);
        DeleteObject(dib);
        DeleteDC(dc);
        Some(coverage)
    }
}

fn create_icon(pixels: &[u32], s: i32) -> Option<HICON> {
    // SAFETY: DIB ve maske burada oluşturulup simge yaratıldıktan sonra siliniyor.
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s,
                biHeight: -s,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(std::ptr::null_mut(), &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if color.is_null() || bits.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        let mask_bytes = vec![0u8; (((s + 15) / 16) * 2 * s) as usize];
        let mask = CreateBitmap(s, s, 1, 1, mask_bytes.as_ptr().cast());
        let icon_info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&icon_info);
        DeleteObject(color);
        DeleteObject(mask);
        (!icon.is_null()).then_some(icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_rect_is_solid_inside_and_clear_at_corner() {
        assert_eq!(rounded_rect_coverage(8, 8, 16, 4.0), 1.0);
        assert_eq!(rounded_rect_coverage(0, 0, 16, 4.0), 0.0);
        let edge = rounded_rect_coverage(0, 8, 16, 4.0);
        assert!(edge > 0.0 && edge <= 1.0);
    }

    #[test]
    fn renders_every_percent_at_common_sizes() {
        for size in [16, 20, 24, 32] {
            for percent in [0, 7, 42, 99, 100] {
                for level in [Level::Normal, Level::Warning, Level::Danger] {
                    let icon = render(IconKey { percent, level, light: false, size })
                        .unwrap_or_else(|| panic!("{percent} @ {size}px çizilemedi"));
                    // SAFETY: Test içinde oluşturulan simge.
                    unsafe { DestroyIcon(icon) };
                }
            }
        }
    }
}
