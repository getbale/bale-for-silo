use super::*;

const SIZE: Size = ((960.0, 540.0), 2.0);

#[test]
fn the_picture_is_as_large_as_the_screen() {
    let window = (1920.0, 1080.0);
    assert_eq!(picture((3840, 2160), window), (3840, 2160));
    assert_eq!(picture((0, 2160), window), (1920, 1080));
    assert_eq!(picture((3840, 0), window), (1920, 1080));
    // Never nothing at all, which no picture can be.
    assert_eq!(picture((3840, 2160), (0.0, 0.0)), (1, 1));
}

#[test]
fn the_error_is_in_front_and_the_film_behind() {
    use Part::*;
    assert_eq!(PARTS, [Film, Subtitles, Controls, Error]);
}

#[test]
fn a_film_that_is_over_doesnt_hide_the_next() {
    let mut place = Place::default();
    place.show_film(1);
    place.show_film(2);
    assert!(!place.hide_film(1));
    assert_eq!(place.film(), Some(2));
    assert!(place.hide_film(2) && !place.hide_film(2));
}

#[test]
fn an_error_is_drawn_once_for_each_size() {
    let mut place = Place::default();
    assert_eq!(place.error_size(SIZE), None);
    place.error_comes();
    assert_eq!(place.error_size(SIZE), Some(SIZE));
    assert_eq!(place.error_size(SIZE), None);
    let larger = (SIZE.0, 4.0);
    assert_eq!(place.error_size(larger), Some(larger));
    // The next one starts over.
    place.error_comes();
    assert_eq!(place.error_size(larger), Some(larger));
    place.error_goes();
    assert_eq!(place.error_size(SIZE), None);
}

#[test]
fn the_controls_stay_once_they_were_there() {
    let mut place = Place::default();
    assert!(!place.has_controls());
    place.controls_come();
    assert!(place.has_controls());
}
