//! Keep the toolbar and cards mounted while the service probes run.
use super::*;
use crate::diagnostics::{Change, Check, Diagnostics, Service, State};
use std::{cell::RefCell, rc::Rc};

struct Card {
    state: gtk::Label,
    detail: gtk::Label,
    timing: gtk::Label,
}

impl Card {
    fn new(p: &Panel, row: &Box, service: Service) -> Self {
        let content = Box::new(Vertical, 7);
        let heading = Box::new(Horizontal, 4);
        let name = label(service.name(), "heading");
        name.set_hexpand(true);
        heading.append(&name);
        heading.append(&gtk::Image::from_icon_name("go-next-symbolic"));
        content.append(&heading);
        let state = label("", "heading");
        content.append(&state);
        let detail = label("", "caption");
        detail.set_wrap(true);
        detail.set_lines(2);
        detail.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        detail.set_vexpand(true);
        detail.set_valign(Align::Start);
        content.append(&detail);
        let timing = label("", "caption");
        timing.add_css_class("dim-label");
        timing.add_css_class("numeric");
        content.append(&timing);
        let btn = gtk::Button::builder()
            .child(&content)
            .css_classes(["card", "probe"])
            .build();
        let page = match service {
            Service::Fabric => Page::Devices,
            Service::Vault => Page::Vault,
            Service::Astral => Page::Astral,
        };
        let tx = p.events.clone();
        btn.connect_clicked(move |_| {
            let _ = tx.try_send(Event::Open(page.clone(), None));
        });
        row.append(&btn);
        Self {
            state,
            detail,
            timing,
        }
    }

    fn update(&self, check: &Check) {
        let tone = match check.state {
            State::Ready => "success",
            State::Unavailable => "error",
            _ => "dim-label",
        };
        self.state.set_css_classes(&["heading", tone]);
        self.state.set_label(&format!("●  {}", check.state.label()));
        let detail = match check.state {
            State::Disabled => "Off for this circle",
            State::Checking => "Waiting for first check",
            State::Ready => &check.summary,
            State::Unavailable => &check.detail,
        };
        self.detail.set_label(detail);
        self.detail.set_tooltip_text(Some(detail));
        self.timing.set_label(if check.state == State::Disabled {
            ""
        } else {
            &check.timing
        });
    }
}

pub(crate) struct DiagnosticsView {
    cards: [Card; 3],
    rows: Box,
    filter: Option<Service>,
    selector: gtk::DropDown,
    paused: bool,
    revision: Option<u64>,
    summary: Rc<RefCell<String>>,
}

impl DiagnosticsView {
    pub fn new(p: &Panel, body: &Box, data: &Diagnostics) -> Self {
        let summary = Rc::new(RefCell::new(String::new()));
        let text = summary.clone();
        let copy = gtk::Button::builder()
            .label("Copy summary")
            .tooltip_text("Copy check times and counts without names, IDs, paths or errors")
            .css_classes(["flat", "accent"])
            .build();
        let overlay = p.overlay.downgrade();
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&text.borrow());
            if let Some(root) = overlay.upgrade() {
                let toast = adw::Toast::new("Service summary copied");
                toast.set_timeout(1);
                root.add_toast(toast);
            }
        });
        body.append(&header("Local services", &[copy.upcast_ref()]));
        let strip = Box::new(Horizontal, 12);
        strip.set_homogeneous(true);
        let cards = Service::ALL.map(|s| Card::new(p, &strip, s));
        body.append(&strip);

        let selector = gtk::DropDown::from_strings(&["All services", "Fabric", "Vault", "Astral"]);
        selector.set_tooltip_text(Some("Filter recent changes"));
        let tx = p.events.clone();
        selector.connect_selected_notify(move |choice| {
            let filter = choice
                .selected()
                .checked_sub(1)
                .and_then(|i| Service::ALL.get(i as usize))
                .copied();
            let _ = tx.try_send(Event::Filter(filter));
        });
        let pause = gtk::ToggleButton::builder()
            .icon_name("media-playback-pause-symbolic")
            .tooltip_text("Pause display while collecting changes")
            .build();
        let tx = p.events.clone();
        pause.connect_toggled(move |btn| {
            let paused = btn.is_active();
            btn.set_icon_name(if paused {
                "media-playback-start-symbolic"
            } else {
                "media-playback-pause-symbolic"
            });
            btn.set_tooltip_text(Some(if paused {
                "Resume live display"
            } else {
                "Pause display while collecting changes"
            }));
            let _ = tx.try_send(Event::Pause(paused));
        });
        body.append(&header(
            "Recent changes",
            &[selector.upcast_ref(), pause.upcast_ref()],
        ));
        let note = label(
            "Sampled this session   ·   Newest first   ·   Local time",
            "caption",
        );
        note.add_css_class("dim-label");
        note.set_margin_bottom(12);
        body.append(&note);
        let rows = Box::new(Vertical, 0);
        rows.add_css_class("card");
        rows.set_overflow(gtk::Overflow::Hidden);
        body.append(&rows);
        let mut view = Self {
            cards,
            rows,
            filter: None,
            selector,
            paused: false,
            revision: None,
            summary,
        };
        view.update(data);
        view
    }

    pub fn filter(&mut self, filter: Option<Service>, data: &Diagnostics) {
        self.filter = filter;
        self.revision = None;
        self.update(data);
    }

    pub fn pause(&mut self, paused: bool, data: &Diagnostics) {
        self.paused = paused;
        self.selector.set_sensitive(!paused);
        self.update(data);
    }

    pub fn update(&mut self, data: &Diagnostics) {
        if self.paused {
            return;
        }
        for (card, check) in self.cards.iter().zip(&data.checks) {
            card.update(check);
        }
        self.summary.replace(data.summary());
        if self.revision == Some(data.revision) {
            return;
        }
        self.revision = Some(data.revision);
        while let Some(child) = self.rows.first_child() {
            self.rows.remove(&child);
        }
        for change in data
            .recent
            .iter()
            .filter(|c| self.filter.is_none_or(|s| c.service == s))
        {
            append(&self.rows, &change_row(change));
        }
        if self.rows.first_child().is_none() {
            append(
                &self.rows,
                &entry(
                    "document-open-recent-symbolic",
                    "No changes observed yet",
                    "",
                ),
            );
        }
    }
}

fn header(title: &str, actions: &[&gtk::Widget]) -> Box {
    let row = Box::new(Horizontal, 8);
    row.add_css_class("section");
    let name = label(title, "title-4");
    name.set_hexpand(true);
    row.append(&name);
    for action in actions {
        row.append(*action);
    }
    row
}

fn change_row(change: &Change) -> Box {
    let row = Box::new(Horizontal, 16);
    row.add_css_class("change");
    let clock = label(&change.time, "numeric");
    clock.add_css_class("dim-label");
    row.append(&clock);
    let color = match change.service {
        Service::Fabric => "mesh-tag",
        Service::Vault => "vault-tag",
        Service::Astral => "astral-tag",
    };
    let tag = label(change.service.name(), color);
    tag.add_css_class("badge");
    tag.set_width_chars(6);
    tag.set_xalign(0.5);
    tag.set_valign(Align::Center);
    row.append(&tag);
    let lines = Box::new(Vertical, 3);
    lines.set_hexpand(true);
    let title = label(&change.title, "heading");
    if change.warning {
        title.add_css_class("error");
    }
    title.set_tooltip_text(Some(&change.title));
    lines.append(&title);
    let detail = label(&change.detail, "caption");
    detail.add_css_class("dim-label");
    detail.set_tooltip_text(Some(&change.detail));
    lines.append(&detail);
    row.append(&lines);
    row
}
