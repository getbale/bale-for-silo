//! Bale's platform-independent playback logic, ported from `src/Bale.Core` (docs/rust-port.md).
//!
//! The C# side keeps its public API as thin wrappers over one generic call: a function name and a
//! JSON argument in, a JSON result out ([`abi`]). These calls run once per playback decision, not per
//! frame, so JSON costs nothing that matters and keeps the ABI two functions wide.
//!
//! Nothing here logs. Error messages never carry argument values: they could hold URLs, tokens or
//! media titles.

mod counting_allocator;
#[cfg(feature = "debug-probes")]
pub use counting_allocator::heap_bytes;

pub mod abi;
pub mod abi_api;
pub mod abi_calendar_locale;
pub mod abi_card_overlay;
pub mod abi_layout;
pub mod abi_meters;
pub mod abi_packet_source;
pub mod abi_page;
pub mod abi_pictures;
pub mod abi_player;
pub mod abi_progressive;
pub mod abi_stream;
pub mod account_calls;
pub mod api;
pub mod api_session;
pub mod app_log;
pub mod app_session;
pub mod app_storage;
pub mod artwork_settings;
pub mod audio_selection;
pub mod auth_client;
pub mod av1_decoder;
pub mod avatar_presets;
mod brotli_answer;
pub mod buffering;
pub mod calendar_calls;
pub mod calendar_locale;
mod calendar_locale_table;
pub mod calendar_view;
pub mod card_overlay;
pub mod catalog;
pub mod catalog_browse;
pub mod client_identity;
pub mod connection_settings;
pub mod connection_speed;
pub mod device_code;
pub mod device_naming;
pub mod display;
pub mod dolby_vision7;
pub mod dotnet;
pub mod early_answer;
pub mod engine_output;
mod events_socket;
mod events_ticket;
pub mod evidence;
pub mod film_media;
pub mod film_network;
pub mod film_opening;
pub mod film_order;
pub mod film_reader;
pub mod film_streams;
pub mod formatting;
#[cfg(any(test, feature = "debug-probes"))]
pub mod frames;
pub mod grid_calls;
#[cfg(any(test, feature = "debug-probes"))]
pub mod hand_download;
pub mod hardware;
pub mod hls;
pub mod home_events;
pub mod home_follow;
pub mod home_layout;
pub mod household;
pub mod http;
mod http_connect;
pub mod http_redirect;
pub mod http_request;
mod http_tcp;
pub mod iec61937;
pub mod known_artwork;
// Only Windows browses the network; elsewhere nothing but the tests uses it.
#[cfg_attr(not(windows), allow(dead_code))]
pub mod lan_search;
pub mod landing_calls;
pub mod language;
mod language_names_table;
pub mod layout_helpers;
pub mod layout_tokens;
pub mod log_redaction;
pub mod look;
pub mod media_fault;
pub mod meters;
pub mod models;
mod name_order;
pub mod outage_budget;
pub mod page_calls;
pub mod pgs_schedule;
pub mod pictures;
pub mod playback_calls;
pub mod playback_closed_captions;
pub mod playback_input;
pub mod playback_plan;
mod playback_progress;
pub mod playback_seek;
pub mod playback_stats;
pub mod playback_up_next;
pub mod player_session;
pub mod player_subtitles;
pub mod problem_log;
pub mod profile_form;
pub mod progressive_stream;
pub mod rail;
pub mod range_stream;
mod rating_sources;
pub mod reanchor;
#[cfg(test)]
mod recorded_answers;
#[cfg(test)]
mod recorded_rules;
#[cfg(test)]
mod recorded_scripts;
pub mod region_formats;
pub mod request_calls;
pub mod request_detail;
mod request_presentation;
mod resume_ahead;
pub mod retry_window;
pub mod route;
pub mod saved_servers;
pub mod seek_watchdog;
pub mod segment_media;
pub mod server_address;
pub mod server_host;
pub mod server_probe;
pub mod session_memory;
mod setting_value;
pub mod settings_calls;
pub mod sign_in;
pub mod skip_markers;
pub mod smoothness;
pub mod software_decode;
mod speed_test;
pub mod start_budget;
pub mod stored_address;
pub mod subtitle_appearance;
pub mod subtitle_stage;
pub mod subtitles;
pub mod system_captions;
#[cfg(any(test, feature = "test-server"))]
pub mod test_http;
pub mod throughput;
pub mod time_zone;
pub mod title_calls;
pub mod title_choice;
pub mod title_page;
pub mod tone_map;
pub mod track_preferences;
pub mod version_notice;
pub mod viewer_accent;
pub mod viewer_settings;
pub mod winrt_stream;

mod packet_source;
mod packet_source_net;

#[cfg(windows)]
#[allow(clippy::undocumented_unsafe_blocks)]
pub mod ffmpeginteropx_bindings;
#[cfg(any(test, windows))]
mod video_output_guard;
#[cfg(windows)]
pub mod windows_threads;
#[cfg(windows)]
pub mod winrt_video_output_guard;
