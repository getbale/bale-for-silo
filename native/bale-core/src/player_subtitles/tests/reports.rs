//! What the debug server says, word for word: scripts read it.

use super::page::*;
use crate::player_subtitles::Moment;
use crate::player_subtitles::drawn::Drawn;
use crate::player_subtitles::layer::{CaptionStats, OverlayStats};
use crate::player_subtitles::probes::NOT_READY;

#[test]
fn the_overlay_reports_its_counters() {
    let mut page = Page::new();
    assert_eq!(page.subtitles.overlay_report(), "State: not created\n");
    page.start(Drawn::InFile(2));
    assert_eq!(
        page.subtitles.overlay_report(),
        "State: stats unavailable\n"
    );
    let stats = OverlayStats {
        presents: 12,
        renders: 34,
        last_render_us: 1250,
        max_render_us: 20_000,
        images: 5,
        events: 678,
        width: 1920,
        height: 1080,
    };
    page.diary.count(Some(stats), None);
    assert_eq!(
        page.subtitles.overlay_report(),
        "State: loaded\nEvents: 678\nPresents: 12\nRenders: 34\nLast render ms: 1.25\nMax render ms: 20\nImages: 5\n\
         Size: 1920x1080\n"
    );
    page.diary.count(Some(OverlayStats::default()), None);
    let empty = page.subtitles.overlay_report();
    assert!(empty.starts_with("State: empty\nEvents: 0\n"));
    assert!(empty.contains("\nLast render ms: 0\nMax render ms: 0\n"));
}

#[test]
fn the_captions_report_what_is_offered_picked_and_decoded() {
    let mut page = Page::new();
    let report = |page: &Page, route| page.subtitles.captions_report(route);
    assert_eq!(
        report(&page, None),
        "offered=no picked=no decoder=none (no mount)"
    );
    page.play.is_served(Drawn::Nothing, false);
    page.subtitles.start(page.start_of(), &page.moment);
    let route = Some("route=windows codec=av1");
    assert_eq!(
        report(&page, route),
        "offered=no picked=no decoder=none (route=windows codec=av1)"
    );
    page.moment.timeline_offset = 1.25;
    let token = page.subtitles.open_captions(1, Some("h264"), &page.moment);
    let token = token.unwrap();
    page.subtitles.opened(1, false);
    page.diary.see(0b0101);
    page.tick(0);
    assert_eq!(
        report(&page, route),
        "offered=cc1,cc3 picked=no decoder=unavailable"
    );
    let stats = CaptionStats {
        packets: 1,
        caption_packets: 2,
        pairs: 3,
        cues: 4,
        late: 5,
        depth: 6,
        flushes: 7,
        seen: 0b0101 | 1 << 8 | 1 << 9,
    };
    page.diary.count(None, Some(stats));
    page.subtitles.pick(-4, &page.moment);
    let expected = format!(
        "offered=cc1,cc3 picked=cc3 attached=yes channel=cc3 token={token} seen=cc1,cc3,data,708 packets=1 captioned=2 \
         pairs=3 cues=4 late=5 depth=6 flushes=7 origin=1.25s"
    );
    assert_eq!(report(&page, route), expected);
    page.subtitles.pick(-1, &page.moment);
    page.diary.count(None, Some(CaptionStats::default()));
    let off = report(&page, route);
    assert!(off.starts_with("offered=cc1,cc3 picked=no attached=no channel=cc3 "));
    assert!(off.contains(" seen=none "));
}

#[test]
fn a_text_by_hand_replaces_the_plans_subtitle() {
    let mut page = Page::new();
    let nowhere = Moment {
        mount: 0,
        ..page.moment
    };
    let load = |page: &mut Page, moment: &Moment| {
        let fonts: [(&str, &[u8]); 1] = [("Font", b"font")];
        page.subtitles.load_by_hand(1, b"by hand", &fonts, moment)
    };
    page.start(Drawn::Nothing);
    assert_eq!(load(&mut page, &nowhere), NOT_READY);
    page.expect(&[]);
    let moment = page.moment;
    assert_eq!(load(&mut page, &moment), 0);
    page.expect(&[
        "overlay 1920x1080",
        "cover 0 by 0 in 0",
        "font Font 4",
        "load 1 by hand in Arial",
        "layout 0,0 1920x1080",
        "clock 10000 x1 stands",
    ]);
    page.diary.answer("load", -5);
    assert_eq!(load(&mut page, &moment), -5);
    page.expect(&["font Font 4", "load 1 by hand in Arial"]);
}
