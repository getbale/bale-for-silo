//! The rules of a title's page, against a server that answers when the test says so (`driven.rs`).

mod answers;
mod driven;
mod episode_gaps;
mod focus;
mod json;
mod opening;
mod order;
mod picks;
mod questions;
mod returns;
mod season_rail;
mod writes;

use driven::{Driven, Server, names};
use json::Page;
