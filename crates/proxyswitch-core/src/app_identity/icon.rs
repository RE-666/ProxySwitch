use super::*;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn rgba_to_png_data_url(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    if width == 0 || height == 0 || rgba.len() != (width as usize * height as usize * 4) {
        return None;
    }
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Some(format!("data:image/png;base64,{}", encoded))
}

#[cfg(target_os = "windows")]
unsafe fn extract_hicon_to_data_url(hicon: *mut c_void) -> Option<String> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    if hicon.is_null() {
        return None;
    }

    let mut icon_info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut icon_info) == 0 {
        return None;
    }

    let color_bmp = icon_info.hbmColor;
    let mask_bmp = icon_info.hbmMask;

    let result = (|| -> Option<String> {
        let target_bmp = if !color_bmp.is_null() {
            color_bmp
        } else {
            mask_bmp
        };
        if target_bmp.is_null() {
            return None;
        }

        let mut bmp: BITMAP = std::mem::zeroed();
        if GetObjectW(
            target_bmp,
            std::mem::size_of::<BITMAP>() as i32,
            (&mut bmp as *mut BITMAP).cast(),
        ) == 0
        {
            return None;
        }

        let width = bmp.bmWidth;
        let height = if !color_bmp.is_null() {
            bmp.bmHeight.abs()
        } else {
            (bmp.bmHeight.abs() / 2).max(1)
        };
        if width <= 0 || height <= 0 || width > 256 || height > 256 {
            return None;
        }

        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);
        if mem_dc.is_null() {
            return None;
        }

        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = width;
        bi.bmiHeader.biHeight = -height; // top-down DIB
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let pixel_count = (width as usize) * (height as usize);
        let mut pixels = vec![0u8; pixel_count * 4];

        let ok = if !color_bmp.is_null() {
            GetDIBits(
                mem_dc,
                color_bmp,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut bi,
                DIB_RGB_COLORS,
            ) != 0
        } else {
            false
        };

        if ok {
            let has_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
            if !has_alpha && !mask_bmp.is_null() {
                let mut mask_pixels = vec![0u8; pixel_count * 4];
                if GetDIBits(
                    mem_dc,
                    mask_bmp,
                    0,
                    height as u32,
                    mask_pixels.as_mut_ptr().cast(),
                    &mut bi,
                    DIB_RGB_COLORS,
                ) != 0
                {
                    for (px, msk) in pixels.chunks_exact_mut(4).zip(mask_pixels.chunks_exact(4)) {
                        let is_masked = msk[0] != 0 || msk[1] != 0 || msk[2] != 0;
                        px[3] = if is_masked { 0 } else { 255 };
                    }
                } else {
                    for px in pixels.chunks_exact_mut(4) {
                        px[3] = 255;
                    }
                }
            }
        } else if !mask_bmp.is_null() {
            // Monochrome icon fallback
            let mut mask_pixels = vec![0u8; pixel_count * 4];
            if GetDIBits(
                mem_dc,
                mask_bmp,
                0,
                height as u32,
                mask_pixels.as_mut_ptr().cast(),
                &mut bi,
                DIB_RGB_COLORS,
            ) != 0
            {
                for (px, msk) in pixels.chunks_exact_mut(4).zip(mask_pixels.chunks_exact(4)) {
                    let transparent = msk[0] != 0;
                    px[0] = 255;
                    px[1] = 255;
                    px[2] = 255;
                    px[3] = if transparent { 0 } else { 255 };
                }
            } else {
                DeleteDC(mem_dc);
                return None;
            }
        } else {
            DeleteDC(mem_dc);
            return None;
        }

        DeleteDC(mem_dc);

        // Convert BGRA -> RGBA in place
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }

        rgba_to_png_data_url(width as u32, height as u32, &pixels)
    })();

    if !color_bmp.is_null() {
        DeleteObject(color_bmp);
    }
    if !mask_bmp.is_null() {
        DeleteObject(mask_bmp);
    }

    result
}

/// Extract and cache the primary icon of a Windows executable as a `data:image/png;base64,...` URL.
#[cfg(target_os = "windows")]
pub fn extract_icon_data_url(exe_path: &str) -> Option<String> {
    use std::sync::OnceLock;
    use windows_sys::Win32::UI::Shell::{
        ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return None;
    }

    static CACHE: OnceLock<FileCache<Option<String>>> = OnceLock::new();
    CACHE.get_or_init(FileCache::new).get(
        trimmed,
        || {
            if !Path::new(trimmed).is_file() {
                return None;
            }
            let wide = to_wide_null(trimmed);
            let data_url = unsafe {
                let mut large_icon: HICON = std::ptr::null_mut();
                let extracted =
                    ExtractIconExW(wide.as_ptr(), 0, &mut large_icon, std::ptr::null_mut(), 1);
                let hicon = if extracted > 0 && !large_icon.is_null() {
                    large_icon
                } else {
                    let mut sfi: SHFILEINFOW = std::mem::zeroed();
                    let ok = SHGetFileInfoW(
                        wide.as_ptr(),
                        0,
                        &mut sfi,
                        std::mem::size_of::<SHFILEINFOW>() as u32,
                        SHGFI_ICON | SHGFI_LARGEICON,
                    );
                    if ok != 0 {
                        sfi.hIcon
                    } else {
                        std::ptr::null_mut()
                    }
                };

                if hicon.is_null() {
                    None
                } else {
                    let url = extract_hicon_to_data_url(hicon);
                    DestroyIcon(hicon);
                    url
                }
            };

            data_url
        },
        Option::is_some,
    )
}

#[cfg(not(target_os = "windows"))]
pub fn extract_icon_data_url(_exe_path: &str) -> Option<String> {
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rgba_to_png_data_url_produces_valid_png_payload() {
        let rgba = [
            255u8, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            255, 255, 255, 0, // transparent
        ];
        let url = rgba_to_png_data_url(2, 2, &rgba).expect("png data url");
        assert!(url.starts_with("data:image/png;base64,"));
        let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .expect("valid base64");
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
    }
}
