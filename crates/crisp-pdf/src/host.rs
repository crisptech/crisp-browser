//! What the page around us gives: the bytes of a font file.

#[cfg(target_arch = "wasm32")]
pub fn font(file: usize) -> Option<Vec<u8>> {
    #[link(wasm_import_module = "crisp")]
    unsafe extern "C" {
        /// Size of the font file, 0 when there is none. The next call hands it over.
        fn font_size(file: u32) -> u32;
        fn font_read(to: *mut u8, size: u32);
    }
    let size = unsafe { font_size(file as u32) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    unsafe { font_read(data.as_mut_ptr(), size) };
    Some(data)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn font(file: usize) -> Option<Vec<u8>> {
    std::fs::read(format!("C:\\Windows\\Fonts\\{}", crate::fonts::FILES[file])).ok()
}
