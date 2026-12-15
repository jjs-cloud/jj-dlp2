//! View of the Settings > Web UI tab, featuring the built-in WEB UI panel and the mirrored NEXT.JS WEB UI panel.

use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, card_box, muted, t};
use super::{App, Msg};
use crate::web::WebStatus;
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
        let (color, status) = status_visual(&s, &self.web_status);
        let status_row = row![
            container(Space::new().width(10).height(10)).style(skin::dot(color, 0.0)),
            t(&s, status).size(13).color(color),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let link: Element<'_, Msg> = match (&self.web_status, &self.web_ip) {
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

        let port_ok = self.web_port.trim().parse::<u16>().is_ok_and(|p| p > 0);
        let dirty = self.web_port.trim() != saved.port.to_string()
            || self.web_user.trim() != saved.user
            || !self.web_pass.is_empty();
        let pass_note = if saved.pass_hash.is_empty() {
            "No password is set."
        } else {
            "A password is set. Type a new one to change it."
        };

        let fields = column![
            row![
                t(&s, "Port").size(13).width(LABEL_W),
                text_input("8765", &self.web_port)
                    .on_input(Msg::WebPortEdit)
                    .on_submit(Msg::WebApply)
                    .padding(8)
                    .width(120)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Username").size(13).width(LABEL_W),
                text_input("username", &self.web_user)
                    .on_input(Msg::WebUserEdit)
                    .on_submit(Msg::WebApply)
                    .padding(8)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Password").size(13).width(LABEL_W),
                text_input("new password", &self.web_pass)
                    .on_input(Msg::WebPassEdit)
                    .on_submit(Msg::WebApply)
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
                    .on_press_maybe((dirty && port_ok).then_some(Msg::WebApply))
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            ],
        ]
        .spacing(10);

        let legacy_card = column![
            self.section_title(s, "WEB UI"),
            iced::widget::text("The Web UI is intended to be used on your local network only.")
                .font(s.font)
                .size(12)
                .color(s.warn),
            muted(&s, "Open the address below on a mobile device or computer on the same network to manage streamers."),
            toggler(saved.enabled).label("Enable Web UI").on_toggle(Msg::WebToggle).text_size(13),
            status_row,
            link,
            fields,
        ]
        .spacing(10);

        // Mirrored Next.js Web UI panel (Posts GUI over Wi-Fi)
        let next_saved = &saved.next;
        let (next_color, next_status) = status_visual(&s, &self.next_web_status);
        let next_status_row = row![
            container(Space::new().width(10).height(10)).style(skin::dot(next_color, 0.0)),
            t(&s, next_status).size(13).color(next_color),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let next_link: Element<'_, Msg> = match (&self.next_web_status, &self.web_ip) {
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

        let next_port_ok = self.next_web_port.trim().parse::<u16>().is_ok_and(|p| p > 0);
        let next_dirty = self.next_web_port.trim() != next_saved.port.to_string()
            || self.next_web_user.trim() != next_saved.user
            || !self.next_web_pass.is_empty();
        let next_pass_note = if next_saved.pass_hash.is_empty() {
            "No password is set."
        } else {
            "A password is set. Type a new one to change it."
        };

        let next_fields = column![
            row![
                t(&s, "Port").size(13).width(LABEL_W),
                text_input("8766", &self.next_web_port)
                    .on_input(Msg::NextWebPortEdit)
                    .on_submit(Msg::NextWebApply)
                    .padding(8)
                    .width(120)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Username").size(13).width(LABEL_W),
                text_input("username", &self.next_web_user)
                    .on_input(Msg::NextWebUserEdit)
                    .on_submit(Msg::NextWebApply)
                    .padding(8)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                t(&s, "Password").size(13).width(LABEL_W),
                text_input("new password", &self.next_web_pass)
                    .on_input(Msg::NextWebPassEdit)
                    .on_submit(Msg::NextWebApply)
                    .secure(true)
                    .padding(8)
                    .style(skin::input(s)),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            muted(&s, next_pass_note),
            row![
                Space::new().width(Length::Fill),
                button(btn_label(&s, "Apply").size(13))
                    .on_press_maybe((next_dirty && next_port_ok).then_some(Msg::NextWebApply))
                    .padding([8.0, 16.0])
                    .style(skin::btn(s, BtnKind::Primary)),
            ],
        ]
        .spacing(10);

        let bundle_note: Element<'_, Msg> = if crate::web::next_static_ready() {
            Space::new().into()
        } else {
            iced::widget::text("Static web bundle not found: copy the Next.js 'out' folder into bin/web-gui next to jj-dlp.")
                .font(s.font)
                .size(12)
                .color(s.warn)
                .into()
        };

        let next_card = column![
            self.section_title(s, "NEXT.JS WEB UI"),
            iced::widget::text("The Next.js Web UI is intended to be used on your local network only.")
                .font(s.font)
                .size(12)
                .color(s.warn),
            muted(&s, "Open the address below on a mobile device or computer on the same network to browse and manage posts."),
            toggler(next_saved.enabled).label("Enable Next.js Web UI").on_toggle(Msg::NextWebToggle).text_size(13),
            next_status_row,
            next_link,
            bundle_note,
            next_fields,
        ]
        .spacing(10);

        let col = Column::new()
            .spacing(12)
            .padding(Padding { right: 8.0, ..Default::default() })
            .push(card_box(s, legacy_card))
            .push(card_box(s, next_card));
        scrollable(col).height(Length::Fill).into()
    }
}
