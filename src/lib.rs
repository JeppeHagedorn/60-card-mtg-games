//! The simulator as a library: used by the command line (main.rs) and by the web page (web.rs, WebAssembly).
pub mod combo;
pub mod db;
pub mod game;
pub mod human;
pub mod pilot;
#[cfg(test)]
mod tests;
pub mod web;
