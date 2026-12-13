// SPDX-License-Identifier: MPL-2.0

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clock;
mod desktop;
mod model;
mod store;

fn main() {
    desktop::run();
}
