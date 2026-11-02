use core::sync::atomic::{AtomicBool, Ordering};

use kernel_display::{ChannelMask, PixelFormat, framebuffer::FramebufferInfo};
use kernel_util::geometry::Scale;
use limine_protocol::request::{FramebufferRequest, FramebufferRespData, Response};

#[used]
#[unsafe(link_section = ".limine_requests")]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();
static REQUEST_TAKEN: AtomicBool = AtomicBool::new(false);

pub struct LimineFramebufferResp {
    inner: &'static Response<FramebufferRespData>,
}

impl LimineFramebufferResp {
    pub fn from_request() -> Option<Self> {
        if REQUEST_TAKEN.swap(true, Ordering::Relaxed) {
            return None;
        }

        Some(Self {
            inner: FRAMEBUFFER_REQUEST.response()?,
        })
    }

    fn inner(&self) -> &'static Response<FramebufferRespData> {
        self.inner
    }
}

impl IntoIterator for LimineFramebufferResp {
    type IntoIter = LimineFramebufferIter;
    type Item = FramebufferInfo;

    fn into_iter(self) -> Self::IntoIter {
        LimineFramebufferIter::new(self)
    }
}

pub struct LimineFramebufferIter {
    response: LimineFramebufferResp,
    index: usize,
}

impl LimineFramebufferIter {
    fn new(response: LimineFramebufferResp) -> Self {
        Self { response, index: 0 }
    }
}

impl Iterator for LimineFramebufferIter {
    type Item = FramebufferInfo;

    fn next(&mut self) -> Option<Self::Item> {
        let framebuffer = self.response.inner().framebuffers().get(self.index)?;

        let red_mask = ChannelMask::new(framebuffer.red_mask_size, framebuffer.red_mask_shift);
        let green_mask =
            ChannelMask::new(framebuffer.green_mask_size, framebuffer.green_mask_shift);
        let blue_mask = ChannelMask::new(framebuffer.blue_mask_size, framebuffer.blue_mask_shift);

        let px_format = PixelFormat::rgb(framebuffer.bpp, red_mask, blue_mask, green_mask);
        let address: *mut u8 = framebuffer.address().cast();

        self.index += 1;

        Some(FramebufferInfo::new(
            address,
            Scale::new(framebuffer.width, framebuffer.height),
            framebuffer.pitch,
            px_format,
            framebuffer.edid(),
        ))
    }
}
