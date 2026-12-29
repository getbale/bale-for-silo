//! The format of the engine's frames.

/// The format requested as `MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// `DXGI_FORMAT_B8G8R8A8_UNORM`.
    Bgra,
    /// `DXGI_FORMAT_R16G16B16A16_FLOAT`: scRGB.
    Fp16,
    /// `DXGI_FORMAT_R10G10B10A2_UNORM`.
    Rgb10,
}

impl Target {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Bgra => "bgra",
            Self::Fp16 => "fp16",
            Self::Rgb10 => "rgb10",
        }
    }

    /// The `DXGI_FORMAT` value.
    pub(crate) fn dxgi_format(self) -> u32 {
        match self {
            Self::Bgra => 87,
            Self::Fp16 => 10,
            Self::Rgb10 => 24,
        }
    }

    pub(crate) fn format_name(self) -> &'static str {
        match self {
            Self::Bgra => "B8G8R8A8_UNORM",
            Self::Fp16 => "R16G16B16A16_FLOAT",
            Self::Rgb10 => "R10G10B10A2_UNORM",
        }
    }
}
