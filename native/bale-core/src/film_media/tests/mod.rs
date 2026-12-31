mod addresses;
#[cfg(feature = "debug-probes")]
mod playlist_packets;
mod readers;
mod remux_packets;

use huitzil_packet_source::types::{Api, OK, Packet};

use super::MediaReader;

/// Reads on as FFmpegInteropX does: how many packets each track had, and what ended them.
fn read_packets(reader: &MediaReader) -> ([usize; 2], i32) {
    let (api, source) = reader.packets().unwrap();
    // SAFETY: HuitzilAV's table, which lives as long as the program.
    let api = unsafe { &*api.cast::<Api>() };
    let mut counts = [0; 2];
    loop {
        let mut packet = Packet::new();
        // SAFETY: the reader holds the source, and each packet is given back once.
        match unsafe { (api.read)(source, &mut packet) } {
            OK => {
                counts[packet.track as usize] += 1;
                // SAFETY: as above.
                unsafe { (api.free_packet)(packet.token) };
            }
            end => return (counts, end),
        }
    }
}
