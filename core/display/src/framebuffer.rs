use kernel_util::geometry::Scale;

use super::PixelFormat;

pub struct FramebufferInfo {
    pub address: *mut u8,
    pub resolution: Scale<u64>,
    pub pitch: u64,
    pub format: PixelFormat,
    edid: &'static [u8],
}

impl FramebufferInfo {
    pub fn new(
        address: *mut u8,
        resolution: Scale<u64>,
        pitch: u64,
        format: PixelFormat,
        edid: &'static [u8],
    ) -> Self {
        Self {
            address,
            resolution,
            pitch,
            format,
            edid,
        }
    }

    pub fn edid<'a>(&'a self) -> &'a [u8] {
        self.edid
    }
}
