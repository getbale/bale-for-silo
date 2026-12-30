//! What a viewer's build has in the place of overrides.rs: there are none, so that nothing here can ever be asked.

use super::settings::{DecoderMode, MediaOptions};
use super::{DolbyRoute, OwnDecoders, Question, Settings};
use crate::engine_output::Ceiling;
use crate::film_streams::DecodedBy;
use crate::route::RouteDecision;

#[derive(Clone, Debug)]
pub enum Overrides {}

impl Overrides {
    pub(super) fn opens_near(&self) -> Option<bool> {
        match *self {}
    }

    pub(super) fn starts_by_seeking(&self, _: &mut MediaOptions) -> bool {
        match *self {}
    }

    pub(super) fn matches_level(&self) -> Option<bool> {
        match *self {}
    }

    pub(super) fn sdr_white(&self) -> Option<i32> {
        match *self {}
    }

    pub(super) fn buffer_ms(&self) -> Option<i32> {
        match *self {}
    }

    pub(super) fn output_depth(&self) -> Ceiling {
        match *self {}
    }

    pub(super) fn engine_target(&self) -> Option<(u32, String)> {
        match *self {}
    }

    pub(super) fn keeps_from_switching(&self, _: &mut Vec<String>) -> bool {
        match *self {}
    }

    pub(super) fn dolby_type(&self, _: &mut Vec<String>) -> Option<i32> {
        match *self {}
    }

    pub(super) fn has_many_pcm_types(&self, _: &mut Vec<String>) -> bool {
        match *self {}
    }

    pub(super) fn keeps_swresample(&self, _: &mut Vec<String>) -> bool {
        match *self {}
    }

    pub(super) fn keeps_ffmpegs_subtitles(&self) -> bool {
        match *self {}
    }

    pub(super) fn dolby_route(&self) -> Option<DolbyRoute> {
        match *self {}
    }

    pub(super) fn decoder_mode(&self, _: DecoderMode) -> DecoderMode {
        match *self {}
    }

    pub(super) fn removes_stage(&self) -> bool {
        match *self {}
    }

    pub(crate) fn takes(&self, _: &RouteDecision) -> Option<&'static [DecodedBy]> {
        match *self {}
    }

    pub(super) fn software_video(&self, _: bool) -> bool {
        match *self {}
    }

    pub(super) fn admits_software_fallback(&self, _: &RouteDecision) -> bool {
        match *self {}
    }

    pub(super) fn turn_on_decoders(&self, _: &mut MediaOptions) {
        match *self {}
    }

    pub(super) fn choose_decoders(&self, _: &mut OwnDecoders, _: &mut Vec<String>) {
        match *self {}
    }

    pub(super) fn settle(&self, _: &mut Settings, _: &Question, _: bool, _: bool, _: Option<&str>) {
        match *self {}
    }
}
