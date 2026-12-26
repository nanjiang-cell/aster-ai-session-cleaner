//! Application entry point.
//!
//! On Windows release builds the console subsystem is disabled so the app
//! behaves like a regular desktop application.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    ai_session_cleaner_lib::run()
}
