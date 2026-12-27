//! A play's session with its server, from the first question to the last word: the start, its plans, what the server hears
//! on the way, and how it ends (docs/rust-app-plan.md, step 7).

pub mod adoption;
pub mod contract;
pub mod features;
pub mod replan_body;
pub mod start_body;
pub mod withdraw;

#[cfg(test)]
mod tests;
