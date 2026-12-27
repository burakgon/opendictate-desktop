// On Windows a terminal would open beside the window otherwise, and close OpenDictate with it.
#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

fn main() { opendictate_lib::run() }
