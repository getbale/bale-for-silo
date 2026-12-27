//! A play's session with its server, from the first question to the last word: the start, its plans, what the server hears
//! on the way, and how it ends (docs/rust-app-plan.md, step 7).

pub mod adoption;
pub mod asks;
pub mod connection;
pub mod contract;
pub mod ended;
pub mod error;
pub mod features;
pub mod journal;
pub mod replan_body;
pub mod reporter;
pub mod reporter_queue;
pub mod start_body;
pub mod viewer;
pub mod withdraw;

#[cfg(test)]
mod tests;
