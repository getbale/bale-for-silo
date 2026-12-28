//! The size a film's picture is asked for. The media engine makes its swap chain as large as the picture and not as the
//! rectangle it is given: in a rectangle of another shape it moves the picture down or to the right inside the swap chain,
//! whose edge then cuts it off. So the rectangle gets the picture's own shape, and whoever shows it puts it in the middle.

#[cfg(windows)]
use windows::Win32::Media::MediaFoundation::IMFMediaEngine;

/// The largest size with the shape of `picture` that `place` has room for, both as width and height.
pub fn fitted(place: (u32, u32), picture: (u32, u32)) -> (u32, u32) {
    let (width, height) = (u64::from(place.0), u64::from(place.1));
    let (across, down) = (u64::from(picture.0), u64::from(picture.1));
    if [width, height, across, down].contains(&0) {
        return place;
    }
    let nearest = |length: u64, part: u64, whole: u64, most: u32| {
        u32::try_from((length * part + whole / 2) / whole).map_or(most, |size| size.clamp(1, most))
    };
    if across * height >= down * width {
        (place.0, nearest(width, down, across, place.1))
    } else {
        (nearest(height, across, down, place.0), place.1)
    }
}

/// The shape the film's pictures are shown in, as width and height, once the engine knows it.
#[cfg(windows)]
pub fn shape(engine: &IMFMediaEngine) -> Option<(u32, u32)> {
    let (mut across, mut down) = (0, 0);
    // SAFETY: a live engine, and two numbers that outlive the call.
    let told = unsafe { engine.GetVideoAspectRatio(Some(&mut across), Some(&mut down)) };
    (told.is_ok() && across > 0 && down > 0).then_some((across, down))
}

#[cfg(test)]
mod tests {
    use super::fitted;

    const SCREEN: (u32, u32) = (1920, 1080);

    #[test]
    fn a_picture_of_the_screens_shape_fills_it() {
        assert_eq!(fitted(SCREEN, (1920, 1080)), SCREEN);
        assert_eq!(fitted(SCREEN, (3840, 2160)), SCREEN);
        assert_eq!(fitted(SCREEN, (16, 9)), SCREEN);
        assert_eq!(fitted((3840, 2160), (1280, 720)), (3840, 2160));
    }

    #[test]
    fn a_wide_picture_keeps_its_height() {
        assert_eq!(fitted(SCREEN, (1920, 804)), (1920, 804));
        assert_eq!(fitted(SCREEN, (1920, 1040)), (1920, 1040));
        assert_eq!(fitted(SCREEN, (2048, 858)), (1920, 804));
        assert_eq!(fitted(SCREEN, (3840, 1600)), (1920, 800));
        assert_eq!(fitted((3840, 2160), (1920, 804)), (3840, 1608));
    }

    #[test]
    fn a_narrow_picture_keeps_its_width() {
        assert_eq!(fitted(SCREEN, (4, 3)), (1440, 1080));
        assert_eq!(fitted(SCREEN, (1080, 1920)), (608, 1080));
    }

    #[test]
    fn a_line_still_has_a_size() {
        assert_eq!(fitted(SCREEN, (100_000, 1)), (1920, 1));
        assert_eq!(fitted(SCREEN, (1, u32::MAX)), (1, 1080));
    }

    #[test]
    fn an_unknown_shape_takes_the_whole_place() {
        assert_eq!(fitted(SCREEN, (0, 0)), SCREEN);
        assert_eq!(fitted((0, 1080), (16, 9)), (0, 1080));
    }
}
