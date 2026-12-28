use super::*;
use crate::app_storage::device::*;

#[test]
fn the_first_start_makes_the_id_and_every_later_one_reads_it() {
    let (stores, settings, _) = new_device();
    let id = device_id(&stores).unwrap();
    assert_eq!(id.len(), 32);
    assert!(
        id.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert!(settings.read("DeviceId").unwrap() == Some(text(&id)));
    assert_eq!(device_id(&stores).unwrap(), id);
    settings.put("DeviceId", text("as it was"));
    assert_eq!(device_id(&stores).unwrap(), "as it was");
    // A store that can't be read doesn't give the device another id.
    assert_eq!(device_id(&broken_device()), Err(REFUSED));
}

#[test]
fn a_new_device_asks_who_is_watching_and_offers_to_remember() {
    let (stores, settings, _) = new_device();
    assert_eq!(opens_last_profile(&stores), Ok(false));
    assert_eq!(remember_offer_answered(&stores), Ok(false));
    set_opens_last_profile(&stores, true).unwrap();
    set_remember_offer_answered(&stores, true).unwrap();
    assert!(settings.read("OpenProfileAutomatically").unwrap() == Some(Value::YesNo(true)));
    assert!(settings.read("ProfileRememberOfferAnswered").unwrap() == Some(Value::YesNo(true)));
    assert_eq!(opens_last_profile(&stores), Ok(true));
    set_opens_last_profile(&stores, false).unwrap();
    assert!(settings.read("OpenProfileAutomatically").unwrap() == Some(Value::YesNo(false)));
    settings.put("OpenProfileAutomatically", text("true"));
    assert_eq!(opens_last_profile(&stores), Ok(false));
}

#[test]
fn the_white_is_a_whole_number_and_the_default_is_no_value() {
    // The default first, then from dim to bright, all in the player's range of 80 to 400.
    assert_eq!(SDR_WHITES, [100, 80, 120, 150, 200, 250, 300]);
    let (stores, settings, _) = new_device();
    assert_eq!(sdr_white_nits(&stores), 100);
    for nits in SDR_WHITES.into_iter().filter(|nits| *nits != 100) {
        set_sdr_white_nits(&stores, nits).unwrap();
        assert!(settings.read("SdrWhiteNits").unwrap() == Some(Value::Whole(nits)));
        assert_eq!(sdr_white_nits(&stores), nits);
    }
    for default in [100, 175] {
        set_sdr_white_nits(&stores, 250).unwrap();
        set_sdr_white_nits(&stores, default).unwrap();
        assert!(settings.read("SdrWhiteNits").unwrap().is_none());
    }
    // It is read each time, and another type or level is never another choice.
    for other in [
        text("150"),
        Value::Long(150),
        Value::Other,
        Value::YesNo(true),
        Value::Whole(175),
        Value::Whole(0),
        Value::Whole(1000),
        Value::Whole(-150),
    ] {
        settings.put("SdrWhiteNits", other);
        assert_eq!(sdr_white_nits(&stores), 100);
    }
    assert_eq!(sdr_white_nits(&broken_device()), 100);
}

#[test]
fn a_row_of_the_picker_is_a_white_by_its_number() {
    for nits in SDR_WHITES {
        assert_eq!(white_of_row(Some(&nits.to_string())), nits);
    }
    for (id, nits) in [
        (Some("0150"), 150),
        (None, 100),
        (Some(""), 100),
        (Some("+150"), 100),
        (Some(" 150"), 100),
        (Some("150.0"), 100),
        (Some("175"), 100),
        (Some("99999999999"), 100),
        (Some("default"), 100),
        (Some("1e2"), 100),
        (Some("-80"), 100),
    ] {
        assert_eq!(white_of_row(id), nits, "{id:?}");
    }
}

#[test]
fn the_hardware_decodes_all_it_can_unless_only_4k_is_stored() {
    let (stores, settings, _) = new_device();
    for (stored, meant) in [
        ("on", "on"),
        ("above_1080p", "above_1080p"),
        ("unknown", "on"),
    ] {
        settings.put("HardwareDecodingMode", text(stored));
        assert_eq!(hardware_decoding(&stores), meant);
    }
    set_hardware_decoding(&stores, "above_1080p").unwrap();
    assert!(settings.read("HardwareDecodingMode").unwrap() == Some(text("above_1080p")));
    set_hardware_decoding(&stores, "invalid").unwrap();
    assert!(settings.read("HardwareDecodingMode").unwrap().is_none());
    settings.put("HardwareDecodingMode", Value::Whole(1));
    assert_eq!(hardware_decoding(&stores), "on");
    assert_eq!(hardware_decoding(&broken_device()), "on");
}

#[test]
fn the_calendars_view_can_be_taken_away() {
    let (stores, settings, _) = new_device();
    assert_eq!(calendar_filter(&stores), Ok(None));
    set_calendar_filter(&stores, Some("trending")).unwrap();
    assert!(settings.read("calendar.filter").unwrap() == Some(text("trending")));
    set_calendar_filter(&stores, None).unwrap();
    assert!(settings.read("calendar.filter").unwrap().is_none());
}

#[test]
fn a_servers_accent_says_whether_it_was_asked() {
    use crate::app_storage::server::*;
    let (stores, settings, _) = new_device();
    let address = "https://tv.example";
    assert_eq!(accent(&stores, address), Ok(None));
    keep_accent(&stores, address, None).unwrap();
    assert!(settings.read("ServerAccent.https://tv.example").unwrap() == Some(text("")));
    assert_eq!(accent(&stores, address).unwrap().as_deref(), Some(""));
    keep_name(&stores, address, "Home").unwrap();
    assert!(settings.read("ServerName.https://tv.example").unwrap() == Some(text("Home")));
    keep_mark(&stores, address, Some("https://tv.example/mark.png")).unwrap();
    assert_eq!(
        mark(&stores, address).unwrap().as_deref(),
        Some("https://tv.example/mark.png")
    );
    keep_mark(&stores, address, None).unwrap();
    assert!(
        settings
            .read("ServerMark.https://tv.example")
            .unwrap()
            .is_none()
    );
}
