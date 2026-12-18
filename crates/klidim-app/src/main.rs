#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod screen_recorder;
mod stage_canvas;
mod theme;
mod widgets;

use app::KlidimApp;
use iced::Size;

pub fn main() -> iced::Result {
    iced::application(KlidimApp::title, KlidimApp::update, KlidimApp::view)
        .subscription(KlidimApp::subscription)
        .theme(KlidimApp::theme)
        .window_size(Size::new(1380.0, 840.0))
        .run_with(KlidimApp::new)
}
