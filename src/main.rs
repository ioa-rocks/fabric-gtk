mod diagnostics;
mod indicator;
mod login;
mod monitor;
mod panel;
mod services;
mod views;

use adw::prelude::*;
use clap::Parser;
use fabric_client::Client;
use gtk::{gio, glib};
use std::path::PathBuf;

const APP_ID: &str = "rocks.ioa.Fabric";

const VERSION: &str = match option_env!("FABRIC_GTK_BUILD") {
    Some(build) => build,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Parser)]
#[command(version = VERSION, about = "Fabric desktop and panel indicator")]
struct Options {
    /// Rust Fabric workspace (defaults to the fabric-rs directory under XDG_DATA_HOME).
    #[arg(long, env = "FABRIC_STATE")]
    state: Option<PathBuf>,
    /// Start with only the indicator if a panel host is available
    #[arg(long)]
    background: bool,
}

fn main() -> glib::ExitCode {
    let options = Options::parse();
    let background = options.background;
    let root = options
        .state
        .unwrap_or_else(|| glib::user_data_dir().join("fabric-rs"));
    let client = Client::new(std::path::absolute(root).expect("resolve workspace"));
    let id = if std::env::var_os("FABRIC_DEMO").is_some() {
        "rocks.ioa.Fabric.Demo"
    } else {
        APP_ID
    };
    gio::resources_register_include!("fabric.gresource").expect("register Fabric artwork");
    let app = adw::Application::builder()
        .application_id(id)
        // Share the embedded icon with the demo while keeping its separate bus name.
        .resource_base_path("/rocks/ioa/Fabric")
        .build();
    app.connect_startup(move |app| {
        gtk::Window::set_default_icon_name(APP_ID);
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("display"),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let quit = gio::SimpleAction::new("quit", None);
        let weak = app.downgrade();
        quit.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                app.quit();
            }
        });
        app.add_action(&quit);
        app.set_accels_for_action("app.quit", &["<primary>q"]);
        app.set_accels_for_action("window.close", &["<primary>w"]);
        panel::start(app, client.clone());
    });
    let initial = std::cell::Cell::new(background);
    app.connect_activate(move |app| {
        if !initial.replace(false)
            && let Some(window) = app.windows().first()
        {
            window.present();
        }
    });
    app.run_with_args(&["fabric-gtk"])
}
