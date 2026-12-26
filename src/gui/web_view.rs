//! View of the Settings > Web UI tab.

use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, card_box, muted, t};
use super::{App, Msg, WebMsg};
use crate::api::WebStatus;
use iced::widget::{Column, Space, button, column, container, row, scrollable, text_input, toggler};
use iced::{Alignment, Element, Length, Padding};

const LABEL_W: f32 = 110.0;

fn status_visual(s: &Skin, status: &WebStatus) -> (iced::Color, String) {
    match status {
        WebStatus::Off => (s.muted, "Off".to_string()),
        WebStatus::NoLogin => (s.warn, "On, waiting for a username and password".to_string()),
        WebStatus::Running { port } => (s.live, format!("Running on port {port}")),
        WebStatus::Failed(e) => (s.danger, format!("Could not start: {e}")),
    }
}

impl App {
    pub(super) fn web_settings(&self, s: Skin) -> Element<'_, Msg> {
        let saved = &self.settings.web;
        let (color, status) = status_visual(&s, &self.web_panel.status);
        let status_row = row![
            container(Space::new().width(10).height(10)).style(skin::dot(color, 0.0)),
            t(&s, status).size(13).color(color),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let link: Element<'_, Msg> = match (&self.web_panel.status, &self.web_panel.ip) {
            (WebStatus::Running { port }, Some(ip)) => {
                let url = format!("http://{ip}:{port}");
                row![
                    t(&s, "Address").size(13).width(LABEL_W),
                    t(&s, url.clone()).size(13).color(s.accent2),
                    button(btn_label(&s, "Copy").size(12))
                        .on_press(Msg::CopyText(url))
                        .padding([4.0, 12.0])
                        .style(skin::btn(s, BtnKind::Ghost)),
                ]
                .spacing(12)
                .align_y(Alignment::Center)
                .into()
            }
            (WebStatus::Running { .. }, None) => muted(&s, "This PC's local address could not be found.").into(),
            _ => Space::new().into(),
        };

        let port_ok = self.web_panel.port.trim().parse::<u16>().is_ok_and(|p| p > 0);
        let dirty = self.web_panel.port.trim() != saved.port.to_string()
            || self.web_panel.user.trim() != saved.user
            || !self.web_panel.pass.is_empty();
        let pass_note = if saved.pass_hash.is_empty() {
            "No password is set."
        } else {
            "A password is set. Type a new one to change it."
        };

        let fields = column![
            row![
                t(&s, "Port").size(13).width(LABEL_W),
                text_input("8766", &self.web_panel.port)
                    .on_input(|v| Msg::Web(WebMsg::PortEdit(v)))
                    .on_submit(Msg::Web(WebMsg::Apply))
                    .padding(8)
                    .width(120)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Username").size(13).width(LABEL_W),
                text_input("username", &self.web_panel.user)
                    .on_input(|v| Msg::Web(WebMsg::UserEdit(v)))
                    .on_submit(Msg::Web(WebMsg::Apply))
                    .padding(8)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Password").size(13).width(LABEL_W),
                text_input("new password", &self.web_panel.pass)
                    .on_input(|v| Msg::Web(WebMsg::PassEdit(v)))
                    .on_submit(Msg::Web(WebMsg::Apply))
                    .secure(true)
                    .padding(8)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            muted(&s, pass_note),
            row![
                Space::new().width(Length::Fill),
                button(btn_label(&s, "Apply").size(13))
                    .on_press_maybe((dirty && port_ok).then_some(Msg::Web(WebMsg::Apply)))
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            ],
        ]
        .spacing(10);

        let bundle_note: Element<'_, Msg> = if crate::web::static_ready() {
            Space::new().into()
        } else {
            iced::widget::text("Static web bundle not found: copy the Svelte 'out' folder into bin/web-gui next to jj-dlp.")
                .font(s.font)
                .size(12)
                .color(s.warn)
                .into()
        };

        let card = column![
            self.section_title(s, "WEB UI"),
            iced::widget::text("The Web UI is intended to be used on your local network only.")
                .font(s.font)
                .size(12)
                .color(s.warn),
            muted(&s, "Open the address below on a mobile device or computer on the same network."),
            toggler(saved.enabled).label("Enable Web UI").on_toggle(|on| Msg::Web(WebMsg::Toggle(on))).text_size(13),
            status_row,
            link,
            bundle_note,
            fields,
        ]
        .spacing(10);

        let col = Column::new()
            .spacing(12)
            .padding(Padding { right: 8.0, ..Default::default() })
            .push(card_box(s, card));
        scrollable(col).height(Length::Fill).into()
    }
}
