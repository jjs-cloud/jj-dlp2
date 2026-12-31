//! Views of the Posts monitor and its settings.

use super::drives::tip;
use super::posts::{grid_scroll_id, AccountDraft, AccountField, AccountKey, AddOption, AddTarget, PostsMsg, Section, SiteDraft, SiteField, NEW_SITE};
use super::prefs;
use super::skin::{self, BtnKind, Skin};
use super::view::{btn_label, chip, clip, fmt_ago, muted, t, warn_text};
use super::{priority_choices, App, Msg, PriorityChoice};
use crate::api::CheckPriority;
use crate::posts::{self, PhotoDownloader, Post, PostLister, PostSite, PostState, Preset, VideoDownloader};
use iced::widget::text::Wrapping;
use iced::widget::text_editor::{self, Action};
use iced::widget::{Column, Row, Space, button, column, container, pick_list, row, scrollable, slider, stack, text_editor as editor, text_input, toggler, tooltip};
use iced::{Alignment, Background, Border, Color, ContentFit, Element, Length};

const SIDEBAR_W: f32 = 210.0;
const GAP: f32 = 10.0;
const CARD_PAD: f32 = 8.0;
/// One 13px line at the default 1.3 line height plus 5px padding top and bottom.
const ARGS_BOX_H: f32 = 13.0 * 1.3 + 10.0;
/// Width of the site icon on a card's top line.
const ICON_W: f32 = 14.0;
/// Width of the "ago" label on a card's top line.
const AGO_W: f32 = 46.0;
/// Narrowest room left for an account name.
const NAME_MIN_W: f32 = 24.0;
/// Average width of one 12px character.
const NAME_CHAR_W: f32 = 6.5;
/// Window width taken by the page padding, the sidebar gap and the scrollbar.
const CHROME_W: f32 = 36.0 + 12.0 + 26.0;

fn send(m: PostsMsg) -> Msg {
    Msg::Posts(m)
}

/// Pixels left for the account name on a card's top line.
fn name_room(iw: f32, has_hq: bool) -> f32 {
    let hq = if has_hq { 30.0 } else { 0.0 };
    (iw - ICON_W - 6.0 - hq - AGO_W - 6.0).max(NAME_MIN_W)
}

/// `text` cut with a trailing … to fit `budget` character widths; non-ASCII characters count double.
fn clip_wide(text: &str, budget: usize) -> String {
    let weight = |c: char| if c.is_ascii() { 1 } else { 2 };
    if text.chars().map(weight).sum::<usize>() <= budget {
        return text.to_string();
    }
    let (mut used, mut out) = (0, String::new());
    for c in text.chars() {
        if used + weight(c) >= budget {
            break;
        }
        used += weight(c);
        out.push(c);
    }
    out.push('…');
    out
}

/// A small button of the account settings popup; disabled without a message.
fn popup_button<'a>(s: Skin, label: &'static str, msg: Option<PostsMsg>, kind: BtnKind) -> Element<'a, Msg> {
    button(btn_label(&s, label).size(13)).on_press_maybe(msg.map(send)).padding([5.0, 12.0]).style(skin::btn(s, kind)).into()
}

/// One entry of an account's tikwm dropdown: on, off, or `None` to follow the site.
#[derive(Clone, PartialEq)]
struct TikwmChoice {
    value: Option<bool>,
    label: String,
}

impl std::fmt::Display for TikwmChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// `m:ss` or `h:mm:ss` for a clip length.
fn fmt_clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A small dark label that stays readable on top of a thumbnail.
fn badge<'a>(label: String, color: Color) -> Element<'a, Msg> {
    container(iced::widget::text(label).size(10).color(color))
        .padding([2.0, 6.0])
        .style(|_| container::Style {
            background: Some(Background::Color(Color { a: 0.72, ..Color::BLACK })),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// `mm:ss`, or `h:mm:ss` from an hour up, for a countdown.
fn fmt_countdown(secs: u64) -> String {
    if secs >= 3600 { format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60) } else { format!("{:02}:{:02}", secs / 60, secs % 60) }
}

/// True for a file path with an image extension.
fn is_image_path(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    ["jpg", "jpeg", "png", "webp", "gif"].iter().any(|e| lower.ends_with(&format!(".{e}")))
}

/// The picture icon shown on the cards of photo posts; its handle is made once so the image is not reloaded on every redraw.
fn photo_badge<'a>() -> Element<'a, Msg> {
    static HANDLE: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    let handle = HANDLE.get_or_init(|| iced::widget::image::Handle::from_bytes(include_bytes!("../../../../assets/photo_icon.png").as_slice()));
    iced::widget::image::<iced::widget::image::Handle>(handle.clone()).width(28.0).height(20.0).into()
}

/// The small site icon for a built-in site key; handles are made once so the images are not reloaded on every redraw.
fn site_icon<'a>(site_key: &str) -> Option<Element<'a, Msg>> {
    use iced::widget::image::Handle;
    use std::sync::OnceLock;
    static HANDLES: OnceLock<[(&'static str, Handle); 7]> = OnceLock::new();
    let handles = HANDLES.get_or_init(|| {
        let h = |b: &'static [u8]| Handle::from_bytes(b);
        let youtube = h(include_bytes!("../../../../assets/site_youtube.png"));
        [
            ("tiktok", h(include_bytes!("../../../../assets/site_tiktok.png"))),
            ("youtube_shorts", youtube.clone()),
            ("youtube_videos", youtube),
            ("twitch_vods", h(include_bytes!("../../../../assets/site_twitch.png"))),
            ("twitter_x", h(include_bytes!("../../../../assets/site_x.png"))),
            ("instagram", h(include_bytes!("../../../../assets/site_instagram.png"))),
            ("snapchat", h(include_bytes!("../../../../assets/site_snapchat.png"))),
        ]
    });
    let (_, handle) = handles.iter().find(|(k, _)| *k == site_key)?;
    Some(iced::widget::image::<Handle>(handle.clone()).width(ICON_W).height(ICON_W).into())
}

/// One entry of the sidebar lists; its border pulses with `pulse` (0..1) when that is set.
fn nav_item<'a>(s: Skin, label: String, count: usize, selected: bool, pulse: Option<f32>, waiting: Option<f32>, msg: PostsMsg) -> Element<'a, Msg> {
    let count_color = if count > 0 && !selected { s.accent2 } else { s.muted };
    button(
        row![
            t(&s, label).size(13).width(Length::Fill).wrapping(Wrapping::None),
            iced::widget::text(count.to_string()).font(s.font).size(12).color(count_color),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .on_press(send(msg))
    .padding([7.0, 10.0])
    .width(Length::Fill)
    .style(skin::waiting_btn(s, waiting, skin::tile_pulse(s, selected, pulse)))
    .into()
}

/// The small button that checks one account now; greyed out when `enabled` is false.
fn refresh_btn<'a>(s: Skin, key: AccountKey, enabled: bool) -> Element<'a, Msg> {
    button(btn_label(&s, "⟳").size(14))
        .on_press_maybe(enabled.then(|| send(PostsMsg::CheckAccount(key.0, key.1))))
        .padding([6.0, 8.0])
        .style(skin::btn(s, BtnKind::Ghost))
        .into()
}

/// A site's heading in the sidebar; clicking anywhere on it expands or collapses the site.
fn site_header<'a>(s: Skin, title: String, collapsed: bool, msg: PostsMsg) -> Element<'a, Msg> {
    button(
        row![
            container(muted(&s, if collapsed { "+" } else { "−" }).size(13)).width(10.0),
            muted(&s, title).size(11).width(Length::Fill),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .on_press(send(msg))
    .padding([3.0, 4.0])
    .width(Length::Fill)
    .style(move |_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hot.then(|| Background::Color(Color { a: 0.08, ..s.text })),
            text_color: s.muted,
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        }
    })
    .into()
}

fn card_btn<'a>(s: Skin, label: &'static str, msg: impl Into<Option<PostsMsg>>, kind: BtnKind) -> Element<'a, Msg> {
    button(btn_label(&s, label).size(11).width(Length::Fill).align_x(Alignment::Center))
        .on_press_maybe(msg.into().map(send))
        .padding([4.0, 2.0])
        .width(Length::Fill)
        .style(skin::btn(s, kind))
        .into()
}

fn flag<'a>(label: &'static str, on: bool, make: fn(bool) -> PostsMsg) -> Element<'a, Msg> {
    toggler(on).label(label).on_toggle(move |v| send(make(v))).text_size(12).into()
}

impl App {
    pub(super) fn posts_view(&self, s: Skin) -> Element<'_, Msg> {
        row![self.posts_sidebar(s), self.posts_main(s)].spacing(12).height(Length::Fill).into()
    }

    fn posts_sidebar(&self, s: Skin) -> Element<'_, Msg> {
        let p = &self.posts;
        let acct = p.account.as_ref().map(|(sid, n)| (*sid, n.as_str()));
        let mut nav = Column::new().spacing(4).push(self.section_title(s, "LIBRARY"));
        for sec in [Section::Unviewed, Section::Viewed, Section::Starred] {
            nav = nav.push(nav_item(s, sec.label().to_string(), p.count(sec, acct), p.section == sec, None, None, PostsMsg::SetSection(sec)));
        }
        if p.section == Section::Dismissed {
            let sec = Section::Dismissed;
            nav = nav.push(nav_item(s, sec.label().to_string(), p.count(sec, acct), true, None, None, PostsMsg::SetSection(sec)));
        }
        let failed = p.count(Section::Failed, acct);
        if failed > 0 {
            nav = nav.push(nav_item(s, "Failed".into(), failed, p.section == Section::Failed, None, None, PostsMsg::SetSection(Section::Failed)));
        }
        let counted = if matches!(p.section, Section::Viewed | Section::Starred) { p.section } else { Section::Unviewed };
        nav = nav.push(Space::new().height(8)).push(self.section_title(s, "ACCOUNTS"));
        nav = nav.push(nav_item(s, "All accounts".into(), p.count(counted, None), acct.is_none(), None, None, PostsMsg::SetAccount(None)));
        for (site, accounts) in p.sidebar_accounts() {
            // A search opens every listed site without changing which ones are collapsed.
            let collapsed = !p.searching() && p.collapsed.contains(&site.id);
            let name = clip(&site.name, 16);
            let title = match p.site_countdown(site) {
                Some(c) => format!("{name} • {c}"),
                None => name,
            };
            // A collapsed site shows the warning its hidden accounts would show.
            let hidden_error = collapsed && site.accounts.iter().any(|a| p.board.errors.contains_key(&(site.id, a.name.clone())));
            let title = if hidden_error { format!("⚠ {title}") } else { title };
            nav = nav.push(site_header(s, title, collapsed, PostsMsg::ToggleSite(site.id)));
            if collapsed {
                continue;
            }
            for a in accounts {
                let key = (site.id, a.name.clone());
                let caution = if p.board.errors.contains_key(&key) { "⚠ " } else { "" };
                let mark = format!("{caution}{}", if site.paused { "⏸" } else { "" });
                let off = if a.enabled { "" } else { " (off)" };
                let label = format!("{mark}{}{off}", clip(&a.name, 14));
                let selected = p.account.as_ref().is_some_and(|(sid, n)| *sid == site.id && n.eq_ignore_ascii_case(&a.name));
                let shown = p.count(counted, Some((site.id, a.name.as_str())));
                let pulse = (self.appearance.outline_posts && p.board.checking_accounts.contains(&key)).then(|| self.pulse());
                let waiting = p.board.waiting.contains_key(&key).then(|| self.pulse());
                let tile = nav_item(s, label, shown, selected, pulse, waiting, PostsMsg::SetAccount(Some(key.clone())));
                nav = nav.push(row![refresh_btn(s, key, a.enabled), tile].spacing(4).width(Length::Fill).align_y(Alignment::Center));
            }
        }
        let controls = column![
            row![
                card_btn(s, "Expand all", p.any_collapsed().then_some(PostsMsg::ExpandAll), BtnKind::Ghost),
                card_btn(s, "Collapse all", p.any_expanded().then_some(PostsMsg::CollapseAll), BtnKind::Ghost),
            ]
            .spacing(6),
            card_btn(s, if p.all_paused() { "Resume all" } else { "Pause all" }, PostsMsg::Paused(!p.all_paused()), BtnKind::Ghost),
        ]
        .spacing(6);
        let mut bottom = Column::new().spacing(10);
        if let Some((sid, name)) = &p.account {
            bottom = bottom.push(
                button(btn_label(&s, format!("{} Settings", clip(name, 14))).size(12).width(Length::Fill).align_x(Alignment::Center))
                    .on_press(send(PostsMsg::AccountSettings(Some((*sid, name.clone())))))
                    .padding([6.0, 10.0])
                    .width(Length::Fill)
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
            bottom = bottom.push(
                button(btn_label(&s, format!("Remove {}", clip(name, 14))).size(12).width(Length::Fill).align_x(Alignment::Center))
                    .on_press(send(PostsMsg::RemoveAccount(*sid, name.clone())))
                    .padding([6.0, 10.0])
                    .width(Length::Fill)
                    .style(skin::btn(s, BtnKind::Danger)),
            );
        }
        container(column![scrollable(container(nav).padding(iced::Padding { right: 12.0, ..Default::default() })).height(Length::Fill), bottom.push(controls)].spacing(10))
            .padding(12)
            .width(SIDEBAR_W)
            .height(Length::Fill)
            .style(skin::card(s, None))
            .into()
    }

    /// The popup with one account's settings, over a dimmed page.
    pub(super) fn account_settings_window(&self, s: Skin, key: &AccountKey) -> Element<'_, Msg> {
        let found = self.posts.board.cfg.site(key.0).and_then(|site| site.accounts.iter().find(|a| a.name == key.1).map(|a| (site, a)));
        let body: Element<'_, Msg> = match found {
            Some((site, a)) => {
                let (sid, name) = (key.0, key.1.clone());
                let saved = AccountDraft::from_account(a);
                let d = self.posts.account_drafts.get(key).cloned().unwrap_or_else(|| saved.clone());
                let dirty = d != saved;
                let choices = priority_choices(|p| site.interval_for(p));
                let selected = choices.iter().find(|c| c.priority == d.priority).cloned();
                let mut priority = column![
                    muted(&s, "Check frequency"),
                    pick_list(choices, selected, {
                        let name = name.clone();
                        move |c: PriorityChoice| send(PostsMsg::AccountEdit(sid, name.clone(), AccountField::Priority(c.priority)))
                    })
                    .padding(5)
                    .text_size(13)
                    .width(Length::Fill),
                ]
                .spacing(2);
                if let Some(holder) = self.posts.board.waiting.get(&(sid, name.clone())) {
                    priority = priority.push(iced::widget::text(format!("warning: waiting on {holder}")).font(s.font).size(12).color(s.danger));
                }
                let on_off = |on: bool| if on { "On" } else { "Off" };
                let tikwm_choices = vec![
                    TikwmChoice { value: None, label: format!("Inherit ({})", on_off(site.use_tikwm)) },
                    TikwmChoice { value: Some(true), label: "On".to_string() },
                    TikwmChoice { value: Some(false), label: "Off".to_string() },
                ];
                let tikwm_selected = tikwm_choices.iter().find(|c| c.value == d.tikwm).cloned();
                let tikwm = column![
                    muted(&s, "Resolve TikTok videos with tikwm (HQ)"),
                    pick_list(tikwm_choices, tikwm_selected, {
                        let name = name.clone();
                        move |c: TikwmChoice| send(PostsMsg::AccountEdit(sid, name.clone(), AccountField::Tikwm(c.value)))
                    })
                    .padding(5)
                    .text_size(13)
                    .width(Length::Fill),
                ]
                .spacing(2);
                let mut actions: Row<'_, Msg> = Row::new().spacing(8).align_y(Alignment::Center);
                if dirty {
                    actions = actions.push(chip(s, "unsaved changes", s.warn));
                }
                actions = actions
                    .push(Space::new().width(Length::Fill))
                    .push(popup_button(s, "Save changes", dirty.then(|| PostsMsg::SaveAccount(sid, name.clone())), BtnKind::Primary))
                    .push(popup_button(s, "Revert", dirty.then(|| PostsMsg::RevertAccount(sid, name.clone())), BtnKind::Ghost))
                    .push(popup_button(s, "Defaults", Some(PostsMsg::DefaultsAccount(sid, name.clone())), BtnKind::Ghost));
                column![priority, tikwm, actions].spacing(10).into()
            }
            None => muted(&s, "This account no longer exists.").into(),
        };
        let header = row![
            t(&s, format!("{} Settings", clip(&key.1, 24))).size(18).color(s.accent2),
            Space::new().width(Length::Fill),
            button(btn_label(&s, "X").size(13))
                .on_press(send(PostsMsg::AccountSettings(None)))
                .padding([4.0, 10.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .align_y(Alignment::Center);
        let card = container(column![header, body].spacing(12))
        .padding(18)
        .width(Length::Fill)
        .max_width(380.0)
        .style(skin::card(s, None));
        let dim = |_: &iced::Theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))),
            ..Default::default()
        };
        let backdrop = container(iced::widget::opaque(card)).padding(40.0).center_x(Length::Fill).center_y(Length::Fill).style(dim);
        iced::widget::opaque(iced::widget::mouse_area(backdrop).on_press(send(PostsMsg::AccountSettings(None))))
    }

    fn posts_main(&self, s: Skin) -> Element<'_, Msg> {
        let p = &self.posts;
        let visible = p.visible();
        let mut bar = Row::new().spacing(10).align_y(Alignment::Center);
        bar = bar.push(iced::widget::text(format!("{} · {}", p.section.label().to_uppercase(), visible.len())).font(s.font).size(13).color(s.accent2));
        bar = bar.push(container(muted(&s, p.status_text(self.now).unwrap_or(""))).width(Length::Fill).clip(true));
        bar = bar.push(
            text_input("Search", &p.search).on_input(|v| send(PostsMsg::Search(v))).padding([5.0, 8.0]).width(160).style(skin::input(s)),
        );
        bar = bar.push(flag("Newest first", p.newest_first, PostsMsg::NewestFirst));
        bar = bar.push(
            slider(prefs::CARD_W_MIN..=prefs::CARD_W_MAX, p.card_w, |v| send(PostsMsg::CardWidth(v)))
                .step(10.0_f32)
                .on_release(send(PostsMsg::CardWidthSave))
                .width(90),
        );
        if p.section == Section::Unviewed && !visible.is_empty() {
            bar = bar.push(
                button(btn_label(&s, "Mark all viewed").size(12))
                    .on_press(send(PostsMsg::MarkAllViewed))
                    .padding([4.0, 10.0])
                    .style(skin::btn(s, BtnKind::Ghost)),
            );
        }
        let mut col = Column::new().spacing(10).push(bar);
        let mut errors: Vec<(&(posts::SiteId, String), &String)> = p.board.errors.iter().collect();
        errors.sort();
        for ((_, name), e) in errors {
            col = col.push(warn_text(&s, format!("⚠ {name}: {}", clip(e, 200))));
        }
        if p.section == Section::Dismissed {
            col = col.push(muted(&s, format!("Removed {} days after dismissal, once no longer listed.", crate::posts::DISMISSED_KEEP_DAYS)));
        }
        let acct = p.account.as_ref().map(|(sid, n)| (*sid, n.as_str()));
        let dismissed_link = (!matches!(p.section, Section::Unviewed | Section::Dismissed) && p.count(Section::Dismissed, acct) > 0).then(|| {
            button(btn_label(&s, "View dismissed posts").size(12))
                .on_press(send(PostsMsg::SetSection(Section::Dismissed)))
                .padding([6.0, 14.0])
                // Borderless and muted, brightening under the pointer.
                .style(move |_, status| {
                    let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    button::Style { text_color: if hot { s.text } else { s.muted }, ..Default::default() }
                })
        });
        if visible.is_empty() {
            if let Some(link) = dismissed_link {
                col = col.push(link);
            }
            let empty = container(self.posts_empty(s)).height(Length::Fill);
            return col.push(empty).push(self.posts_add_bar(s)).height(Length::Fill).into();
        }
        let w = p.card_w;
        let avail = (self.display_prefs.win_w - SIDEBAR_W - CHROME_W).max(w);
        let cols = (((avail + GAP) / (w + GAP)).floor() as usize).max(1);
        let shown: Vec<&Post> = visible.iter().take(p.shown).copied().collect();
        let mut grid = Column::new().spacing(GAP);
        for chunk in shown.chunks(cols) {
            let mut r = Row::new().spacing(GAP);
            for post in chunk {
                r = r.push(self.post_card(s, *post, w));
            }
            grid = grid.push(r);
        }
        // "Show more" and the dismissed link share one row.
        let more = (visible.len() > shown.len()).then(|| {
            button(btn_label(&s, format!("Show more ({} remaining)", visible.len() - shown.len())).size(12))
                .on_press(send(PostsMsg::ShowMore))
                .padding([6.0, 14.0])
                .style(skin::btn(s, BtnKind::Ghost))
        });
        if more.is_some() || dismissed_link.is_some() {
            let mut footer = Row::new().spacing(8).align_y(Alignment::Center);
            if let Some(more) = more {
                footer = footer.push(more);
            }
            if let Some(link) = dismissed_link {
                footer = footer.push(link);
            }
            grid = grid.push(footer);
        }
        col.push(scrollable(container(grid).padding(iced::Padding { right: 10.0, ..Default::default() })).id(grid_scroll_id()).height(Length::Fill))
            .push(self.posts_add_bar(s))
            .height(Length::Fill)
            .into()
    }

    /// Site selector, username box and Add button under the posts.
    fn posts_add_bar(&self, s: Skin) -> Element<'_, Msg> {
        let p = &self.posts;
        let choices = p.add_options();
        let selected = p.add_choice();
        let can_add = selected.is_some() && !p.add_name.trim().is_empty();
        let pulsing = selected.is_some() && p.board.cfg.sites.iter().all(|x| x.accounts.is_empty());
        let (calm, pulse) = (skin::input(s), skin::input_pulse(s, self.pulse()));
        let hint = if selected.as_ref().is_some_and(|c| c.name.trim().eq_ignore_ascii_case(Preset::Instagram.label())) {
            "Instagram is temporarily disabled."
        } else {
            "Username"
        };
        row![
            pick_list(choices, selected, |c: AddOption| send(PostsMsg::PickAddSite(c.target))).placeholder("Site").padding(6).text_size(13).width(150),
            text_input(hint, &p.add_name)
                .on_input(|v| send(PostsMsg::AddName(v)))
                .on_submit_maybe(can_add.then(|| send(PostsMsg::AddAccount)))
                .padding(6)
                .size(13)
                .width(Length::Fill)
                .style(move |th, st| if pulsing { pulse(th, st) } else { calm(th, st) }),
            button(btn_label(&s, "Add").size(13))
                .on_press_maybe(can_add.then(|| send(PostsMsg::AddAccount)))
                .padding([6.0, 16.0])
                .style(skin::btn(s, BtnKind::Primary)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    }

    fn posts_empty(&self, s: Skin) -> Element<'_, Msg> {
        let p = &self.posts;
        if p.board.cfg.sites.iter().all(|x| x.accounts.is_empty()) {
            return muted(&s, "No accounts yet. Pick a site and add a username below.").into();
        }
        let text = match p.section {
            Section::Unviewed => "You're all caught up.",
            Section::Viewed => "Posts you have viewed will appear here.",
            Section::Starred => "Star a post to keep it here.",
            Section::Dismissed => "No dismissed posts.",
            Section::Failed => "No failed downloads.",
        };
        muted(&s, text).into()
    }

    fn post_card<'a>(&'a self, s: Skin, post: &'a Post, w: f32) -> Element<'a, Msg> {
        let iw = w - 2.0 * CARD_PAD;
        let ih = (iw * 1.45).round();
        let preview: Element<'a, Msg> = if post.has_thumb {
            iced::widget::image::<iced::widget::image::Handle>(iced::widget::image::Handle::from_path(post.thumb_path()))
                .width(iw)
                .height(ih)
                .content_fit(ContentFit::Cover)
                .opacity(if post.viewed || post.opened_at.is_some() { 0.6_f32 } else { 1.0_f32 })
                .border_radius(6.0)
                .into()
        } else {
            container(muted(&s, "No preview"))
                .center_x(iw)
                .center_y(ih)
                .style(skin::inset(s))
                .into()
        };
        let state_badge = match post.state {
            PostState::Downloading => Some(("Downloading…", s.accent2)),
            PostState::Queued => Some(("Queued", s.muted)),
            PostState::Failed => Some(("Failed", s.danger)),
            PostState::Remote => Some(("Not saved", s.warn)),
            PostState::Ready | PostState::Removed => None,
        };
        let top_left: Element<'a, Msg> = state_badge.map_or_else(|| Space::new().into(), |(l, c)| badge(l.to_string(), c));
        let dismiss: Element<'a, Msg> = if matches!(post.state, PostState::Remote | PostState::Failed) {
            button(iced::widget::text("✕").size(11).color(Color::WHITE))
                .on_press(send(PostsMsg::Dismiss(post.id.clone())))
                .padding([2.0, 7.0])
                .style(|_, status| {
                    let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let bg = if hot { Color { r: 0.85, g: 0.2, b: 0.2, a: 0.95 } } else { Color { a: 0.72, ..Color::BLACK } };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                })
                .into()
        } else {
            Space::new().into()
        };
        let top = row![top_left, Space::new().width(Length::Fill), dismiss].align_y(Alignment::Start);
        let bottom: Element<'a, Msg> = match post.duration {
            Some(d) => badge(fmt_clock(d), Color::WHITE),
            None => Space::new().into(),
        };
        let image = post.file.as_deref().is_none_or(is_image_path);
        let bottom_left: Element<'a, Msg> = if post.photo && image { photo_badge() } else { Space::new().into() };
        let middle: Element<'a, Msg> = match (post.state, post.wait_until) {
            (PostState::Queued, Some(at)) => container(badge(format!("Waiting {} before downloading", fmt_countdown(at.saturating_sub(self.now))), Color::WHITE))
                .center_x(Length::Fill)
                .center_y(Length::Fill)
                .into(),
            _ => Space::new().height(Length::Fill).into(),
        };
        let overlay = container(
            column![top, middle, row![bottom_left, Space::new().width(Length::Fill), bottom].align_y(Alignment::End)],
        )
        .padding(6)
        .width(iw)
        .height(ih);
        let thumb = button(stack([preview, overlay.into()]))
            .on_press_maybe((!matches!(post.state, PostState::Downloading | PostState::Removed)).then(|| send(PostsMsg::Play(post.id.clone()))))
            .padding(0)
            .style(|_, _| button::Style::default());

        let ago = fmt_ago(self.now.saturating_sub(post.sort_time()));
        let site_icon = self.posts.board.cfg.sites.iter().find(|x| x.id == post.site_id).and_then(|x| site_icon(&x.site_key));
        let has_hq = !(post.photo || !post.url.to_ascii_lowercase().contains("tiktok.com"));
        let room = name_room(iw, has_hq);
        let shown = clip_wide(&post.account, (room / NAME_CHAR_W) as usize);
        let name_btn = button(iced::widget::text(shown.clone()).font(s.font).size(12).color(s.accent2).wrapping(Wrapping::None))
            .on_press(send(PostsMsg::FilterFromCard((post.site_id, post.account.clone()))))
            .padding(0)
            .style(skin::link_btn(s));
        let name_box: Element<'a, Msg> = container(name_btn).max_width(room).clip(true).into();
        let name: Element<'a, Msg> = if shown == post.account {
            name_box
        } else {
            tooltip(name_box, tip(s, post.account.clone()), tooltip::Position::Bottom).into()
        };
        // A site without an icon of its own gets an arrow, so its profile can still be opened.
        let icon = site_icon.unwrap_or_else(|| iced::widget::text("↗").size(12).color(s.muted).width(ICON_W).into());
        let profile_btn = button(icon)
            .on_press(send(PostsMsg::OpenProfile(post.id.clone())))
            .padding(0)
            .style(skin::link_btn(s));
        let meta = Row::new().spacing(6).align_y(Alignment::Center).push(profile_btn).push(name).push(muted(&s, ago).size(11));
        let meta = (if !has_hq {
            meta
        } else {
            let lit = post.hq || post.hq_want;
            let free = !lit && matches!(post.state, PostState::Remote | PostState::Failed | PostState::Ready | PostState::Queued);
            let grey = skin::with_alpha(s.muted, 0.25);
            meta.push(Space::new().width(Length::Fill)).push(
                button(iced::widget::text("HQ").font(s.font).size(13))
                    .on_press_maybe(free.then(|| send(PostsMsg::DownloadHq(post.id.clone()))))
                    .padding(0)
                    .style(move |_, status| button::Style {
                        background: None,
                        text_color: if lit { s.live } else if status == button::Status::Hovered { Color::WHITE } else { grey },
                        border: Border::default(),
                        shadow: iced::Shadow::default(),
                        snap: false,
                    }),
            )
        })
        .width(Length::Fill);
        let caption = if post.title.is_empty() { "(no caption)".to_string() } else { clip(&post.title, 70) };
        let title = container(t(&s, caption).size(12)).height(32).clip(true);

        let id = &post.id;
        let seen_label = if post.viewed || post.opened_at.is_some() { "Unview" } else { "Viewed" };
        let row1 = row![
            card_btn(s, "Open", PostsMsg::Play(id.clone()), BtnKind::Primary),
            card_btn(s, seen_label, PostsMsg::ToggleViewed(id.clone()), BtnKind::Ghost),
        ]
        .spacing(6);
        let star = card_btn(
            s,
            if post.starred { "★" } else { "☆" },
            PostsMsg::ToggleStar(id.clone()),
            if post.starred { BtnKind::Primary } else { BtnKind::Ghost },
        );
        let page = card_btn(s, "Page", PostsMsg::OpenPage(id.clone()), BtnKind::Ghost);
        let row2 = match post.state {
            PostState::Ready => row![
                star,
                card_btn(s, "Folder", PostsMsg::Reveal(id.clone()), BtnKind::Ghost),
                card_btn(s, "Delete", PostsMsg::Delete(id.clone()), BtnKind::Danger),
            ],
            PostState::Remote => row![star, card_btn(s, "Save", PostsMsg::Download(id.clone()), BtnKind::Ghost), page],
            PostState::Failed => row![star, card_btn(s, "Retry", PostsMsg::Download(id.clone()), BtnKind::Ghost), page],
            PostState::Queued | PostState::Downloading => row![star, card_btn(s, "Cancel", PostsMsg::CancelDownload(id.clone()), BtnKind::Ghost), page],
            PostState::Removed => row![star, page],
        }
        .spacing(6);

        let mut body = Column::new().spacing(6).push(thumb).push(meta).push(title);
        if post.state == PostState::Failed && !post.error.is_empty() {
            let line = clip_wide(&post.error, (iw / 5.5) as usize);
            let err = container(warn_text(&s, line.clone()).size(10).wrapping(Wrapping::None)).width(Length::Fill).clip(true);
            body = body.push(if line == post.error {
                Element::from(err)
            } else {
                tooltip(err, tip(s, clip(&post.error, 200)), tooltip::Position::Top).into()
            });
        }
        // A dismissed card only offers to come back.
        let (row1, row2) = if post.state == PostState::Removed {
            let mut r = Row::new().spacing(6);
            if post.can_restore() {
                r = r.push(card_btn(s, "Restore and star", PostsMsg::RestoreStarred(id.clone()), BtnKind::Primary));
            }
            (r, row![card_btn(s, "Page", PostsMsg::OpenPage(id.clone()), BtnKind::Ghost)].spacing(6))
        } else {
            (row1, row2)
        };
        container(body.push(row1).push(row2)).padding(CARD_PAD).width(w).style(skin::card(s, None)).into()
    }

    pub(super) fn posts_settings(&self, s: Skin) -> Element<'_, Msg> {
        let p = &self.posts;
        let options = p.settings_options();
        let selected = p.settings_choice(&options);
        let target = selected.as_ref().map(|o| o.target);
        let picker = pick_list(options, selected, |o: AddOption| send(PostsMsg::PickSettingsSite(o.target))).placeholder("Site").padding(8).text_size(13).width(240);
        let status = muted(&s, p.status_text(self.now).unwrap_or(""));

        let mut col = Column::new().spacing(10).padding(iced::Padding { right: 8.0, ..Default::default() });
        col = col.push(row![picker, status].spacing(10).align_y(Alignment::Center));
        match target {
            Some(AddTarget::Template(Preset::Blank)) => {
                if let Some(d) = p.drafts.get(&NEW_SITE) {
                    col = col.push(self.post_site_editor(s, NEW_SITE, None, d));
                }
            }
            Some(AddTarget::Site(id)) => {
                if let (Some(site), Some(d)) = (p.board.cfg.site(id), p.drafts.get(&id)) {
                    col = col.push(self.post_site_editor(s, id, Some(site), d));
                }
            }
            _ => {}
        }
        scrollable(col).id(super::posts_scroll_id()).height(Length::Fill).into()
    }

    /// The settings card of one site; `saved` is `None` for the unsaved blank site.
    fn post_site_editor<'a>(&'a self, s: Skin, id: posts::SiteId, saved: Option<&'a PostSite>, d: &'a SiteDraft) -> Element<'a, Msg> {
        let edit = move |f: fn(String) -> SiteField| move |v: String| send(PostsMsg::Site(id, f(v)));
        let input = |label: &'static str, hint: &str, value: &str, f: fn(String) -> SiteField, invalid: bool| -> Element<'a, Msg> {
            column![
                muted(&s, label),
                text_input(hint, value).on_input(edit(f)).padding(5).size(13).style(skin::input_required(s, invalid)),
            ]
            .spacing(2)
            .into()
        };
        let cell = |e: Element<'a, Msg>, w: Length| -> Element<'a, Msg> { container(e).width(w).into() };
        let input_when = |label: &'static str, hint: &str, value: &str, f: fn(String) -> SiteField, invalid: bool, enabled: bool| -> Element<'a, Msg> {
            column![
                muted(&s, label),
                text_input(if enabled { hint } else { "" }, if enabled { value } else { "" })
                    .on_input_maybe(enabled.then(|| edit(f)))
                    .padding(5)
                    .size(13)
                    .style(skin::input_required(s, invalid && enabled)),
            ]
            .spacing(2)
            .into()
        };
        let toggle = |label: &'static str, on: bool, f: fn(bool) -> SiteField| -> Element<'a, Msg> {
            toggler(on).label(label).on_toggle(move |v| send(PostsMsg::Site(id, f(v)))).text_size(12).into()
        };
        let toggle_when = |label: &'static str, on: bool, f: fn(bool) -> SiteField, enabled: bool| -> Element<'a, Msg> {
            toggler(on && enabled).label(label).on_toggle_maybe(enabled.then(|| move |v: bool| send(PostsMsg::Site(id, f(v))))).text_size(12).into()
        };
        let bad_number = |text: &str, min: u64| !text.trim().is_empty() && !text.trim().parse::<u64>().is_ok_and(|n| n >= min);
        let base = saved.cloned().unwrap_or_default();
        let dirty = saved.is_none() || d.differs_from(&base);
        let valid = d.valid(&self.settings.notifications.ntfy_topic);
        let gallery = d.gallery_on();
        let ytdlp_unused = gallery && d.video_downloader != VideoDownloader::YtDlp;

        // Labelled with the intervals as typed, so the dropdown follows the fields below it.
        let new_choices = priority_choices(|n| d.check_every[n.rank()].trim().parse().unwrap_or(posts::POSTS_INTERVAL_DEFAULTS[n.rank()]).max(posts::MIN_INTERVAL_SECS));
        let new_selected = new_choices.iter().find(|c| c.priority == d.new_priority).cloned();
        let identity = row![
            cell(input("Site name", "", &d.name, SiteField::Name, d.name.trim().is_empty()), Length::FillPortion(1)),
            cell(
                input("Delete/dismiss files of unstarred posts after (days, blank = never)", "Never", &d.auto_delete, SiteField::AutoDelete, bad_number(&d.auto_delete, 1)),
                Length::FillPortion(1),
            ),
            cell(
                column![
                    muted(&s, "Default Check Frequency"),
                    pick_list(new_choices, new_selected, move |c: PriorityChoice| send(PostsMsg::Site(id, SiteField::NewPriority(c.priority))))
                        .padding(5)
                        .text_size(13)
                        .width(Length::Fill),
                ]
                .spacing(2)
                .into(),
                Length::Fixed(220.0),
            ),
        ]
        .spacing(8);

        let interval_cell = |p: CheckPriority| -> Element<'a, Msg> {
            let hint = posts::POSTS_INTERVAL_DEFAULTS[p.rank()].to_string();
            let value = &d.check_every[p.rank()];
            let field = text_input(&hint, value)
                .on_input(move |v| send(PostsMsg::Site(id, SiteField::CheckEvery(p, v))))
                .padding(5)
                .size(13)
                .style(skin::input_required(s, bad_number(value, posts::MIN_INTERVAL_SECS)));
            cell(column![muted(&s, format!("Check every, {p} (seconds)")), field].spacing(2).into(), Length::FillPortion(1))
        };
        let intervals = Row::with_children(CheckPriority::ALL.map(interval_cell)).spacing(8);

        let out_dir = PostSite { output_dir: d.output_dir.clone(), ..PostSite::default() }.output_folder(&self.settings.default_output_dir);
        let folder = row![
            cell(input("Profile URL template", "", &d.url_template, SiteField::UrlTemplate, d.url_template.trim().is_empty()), Length::FillPortion(1)),
            cell(
                input("Download folder (blank = global/posts)", &out_dir.to_string_lossy(), &d.output_dir, SiteField::OutDir, false),
                Length::FillPortion(1),
            ),
            column![
                muted(&s, " "),
                row![
                    button(btn_label(&s, "Browse").size(12)).on_press(send(PostsMsg::BrowseOutput(id))).padding([6.0, 12.0]).style(skin::btn(s, BtnKind::Ghost)),
                    button(btn_label(&s, "Open").size(12)).on_press(send(PostsMsg::OpenOutputDir(id))).padding([6.0, 12.0]).style(skin::btn(s, BtnKind::Ghost)),
                ]
                .spacing(6),
            ]
            .spacing(2),
        ]
        .spacing(8);

        let lister_picker = column![
            muted(&s, "Post lister:"),
            pick_list(PostLister::ALL, Some(d.post_lister), move |l: PostLister| send(PostsMsg::Site(id, SiteField::PostLister(l)))).padding(5).text_size(13).width(Length::Fill),
        ]
        .spacing(2);
        let blank_picker = || -> Element<'a, Msg> { text_input("", "").padding(5).size(13).style(skin::input_required(s, false)).into() };
        let photo_picker = column![
            muted(&s, "Photo Downloader:"),
            if gallery {
                pick_list(PhotoDownloader::ALL, Some(d.photo_downloader), move |v: PhotoDownloader| send(PostsMsg::Site(id, SiteField::PhotoDownloader(v)))).padding(5).text_size(13).width(Length::Fill).into()
            } else {
                blank_picker()
            },
        ]
        .spacing(2);
        let video_picker = column![
            muted(&s, "Video Downloader:"),
            if gallery {
                pick_list(VideoDownloader::ALL, Some(d.video_downloader), move |v: VideoDownloader| send(PostsMsg::Site(id, SiteField::VideoDownloader(v)))).padding(5).text_size(13).width(Length::Fill).into()
            } else {
                blank_picker()
            },
        ]
        .spacing(2);
        let downloaders = row![
            cell(photo_picker.into(), Length::FillPortion(1)),
            cell(video_picker.into(), Length::FillPortion(1)),
            cell(
                input("Seconds to wait between downloads", &posts::DEFAULT_DOWNLOAD_WAIT_SECS.to_string(), &d.download_wait, SiteField::DownloadWait, d.bad_download_wait()),
                Length::FillPortion(1),
            ),
            cell(
                input("Up to this many random extra seconds", &posts::DEFAULT_DOWNLOAD_JITTER_SECS.to_string(), &d.download_jitter, SiteField::DownloadJitter, d.bad_download_wait()),
                Length::FillPortion(1),
            ),
        ]
        .spacing(8);
        let gallery_col = column![
            row![
                cell(lister_picker.into(), Length::FillPortion(1)),
                cell(
                    input_when("Path to yt-dlp executable", crate::api::DEFAULT_EXE, &d.exe, SiteField::Exe, false, !ytdlp_unused || d.open_m3u8),
                    Length::FillPortion(1),
                ),
                cell(
                    input_when("Path to gallery-dl executable", posts::DEFAULT_GALLERY_DL_EXE, &d.gallery_exe, SiteField::GalleryExe, false, gallery),
                    Length::FillPortion(1),
                ),
            ]
            .spacing(8),
            input_when(
                "gallery-dl listing arguments ({url} = profile URL, {gallery_dl_dir} = gallery-dl folder)",
                posts::DEFAULT_GALLERY_DL_ARGS,
                &d.gallery_args,
                SiteField::GalleryArgs,
                d.bad_gallery_args(),
                gallery,
            ),
            input_when(
                "gallery-dl fast check arguments ({url} = profile URL)",
                "",
                &d.gallery_fast_args,
                SiteField::GalleryFastArgs,
                d.bad_gallery_fast_args(),
                gallery && d.gallery_fast,
            ),
            input_when(
                "gallery-dl download arguments ({url} = post URL)",
                posts::DEFAULT_GALLERY_DL_DOWNLOAD_ARGS,
                &d.gallery_download_args,
                SiteField::GalleryDownloadArgs,
                d.bad_gallery_download_args(),
                d.gallery_downloads(),
            ),
            downloaders,
        ]
        .spacing(6);

        let device_field: Element<'a, Msg> = column![
            muted(&s, "TikTok device_id"),
            text_input("", if d.tiktok { d.device_id.as_str() } else { "" })
                .on_input_maybe(d.tiktok.then(|| edit(SiteField::DeviceId)))
                .padding(5)
                .size(13)
                .width(190.0)
                .style(skin::input_required(s, d.bad_device_id())),
        ]
        .spacing(2)
        .into();
        let randomize: Element<'a, Msg> = column![
            muted(&s, " "),
            button(btn_label(&s, "Randomize").size(12))
                .on_press_maybe(d.tiktok.then(|| send(PostsMsg::Site(id, SiteField::RandomizeDeviceId))))
                .padding([6.0, 12.0])
                .style(skin::btn(s, BtnKind::Ghost)),
        ]
        .spacing(2)
        .into();
        let toggles = Row::new()
            .spacing(16)
            .push(toggle_when("Fast check latest post", d.gallery_fast, SiteField::GalleryFast, gallery))
            .push(toggle("Download new posts automatically", d.auto_download, SiteField::AutoDownload))
            .push(toggle("Download existing posts when an account is first checked", d.backfill, SiteField::Backfill))
            .push(toggle("Mark a post viewed when it is opened", d.mark_on_open, SiteField::MarkOnOpen))
            .push(toggle("Open m3u8 instead of site", d.open_m3u8, SiteField::OpenM3u8))
            .wrap()
            .vertical_spacing(6);

        let tikwm_checks: Element<'a, Msg> = column![
            muted(&s, "tikwm check times (seconds)"),
            text_input(posts::DEFAULT_TIKWM_CHECKS, &d.tikwm_checks)
                .on_input(edit(SiteField::TikwmChecks))
                .padding(5)
                .size(13)
                .width(130.0)
                .style(skin::input_required(s, d.bad_tikwm_checks())),
        ]
        .spacing(2)
        .into();
        let tiktok_row = Row::new()
            .spacing(16)
            .push(toggle("Use TikTok Photos scraper", d.tiktok_photos, SiteField::TiktokPhotos))
            .push(device_field)
            .push(randomize)
            .push(toggle("Resolve TikTok videos with tikwm (HQ)", d.tikwm, SiteField::UseTikwm))
            .push(toggle("Fall back to yt-dlp if tikwm fails", d.tikwm_fallback, SiteField::TikwmFallback))
            .push(tikwm_checks)
            .wrap()
            .vertical_spacing(6);

        let stream = row![
            cell(
                input(
                    "Size limit for auto-downloads (MB, blank = none)",
                    "None",
                    &d.auto_limit,
                    SiteField::AutoLimit,
                    bad_number(&d.auto_limit, 1),
                ),
                Length::FillPortion(1),
            ),
            cell(
                input(
                    "Time limit for auto-downloads (seconds, blank = none)",
                    "None",
                    &d.auto_secs,
                    SiteField::AutoSecs,
                    bad_number(&d.auto_secs, 1),
                ),
                Length::FillPortion(1),
            ),
            cell(input("m3u8 arguments ({url} = post URL)", posts::DEFAULT_M3U8_ARGS, &d.m3u8, SiteField::M3u8Args, false), Length::FillPortion(1)),
        ]
        .spacing(8);

        let (video_hint, image_hint) = (super::player_hint(&self.settings.players.video), super::player_hint(&self.settings.players.image));
        let players = row![
            cell(input(super::VIDEO_PLAYER_LABEL, &video_hint, &d.player, SiteField::Player, false), Length::FillPortion(1)),
            cell(input(super::IMAGE_PLAYER_LABEL, &image_hint, &d.image_player, SiteField::ImagePlayer, false), Length::FillPortion(1)),
        ]
        .spacing(8);

        let args = |label: &'static str, hint: &'static str, content: &'a text_editor::Content, f: fn(Action) -> SiteField, enabled: bool| -> Element<'a, Msg> {
            let text = content.text();
            let text = text.trim_end_matches('\n');
            let copied = if text.is_empty() { hint.to_string() } else { text.to_string() };
            let copy = |text: String| -> Element<'a, Msg> {
                button(btn_label(&s, "Copy").size(13)).on_press(Msg::CopyText(text)).padding([5.0, 12.0]).style(skin::btn(s, BtnKind::Ghost)).into()
            };
            if !enabled {
                let blank = container(Space::new()).width(Length::Fill).height(ARGS_BOX_H).style(skin::card(s, None));
                return column![muted(&s, label), row![blank, copy(copied)].spacing(8).align_y(Alignment::Center)].spacing(2).into();
            }
            let ed = editor(content).placeholder(hint).font(s.font).size(13).padding(5).height(ARGS_BOX_H).style(skin::editor(s));
            let ed = ed.on_action(move |a| send(PostsMsg::Site(id, f(a))));
            column![muted(&s, label), row![ed, copy(copied)].spacing(8).align_y(Alignment::Center)].spacing(2).into()
        };

        let action = |label: &'static str, msg: Option<PostsMsg>, kind: BtnKind| -> Element<'a, Msg> {
            button(btn_label(&s, label).size(13)).on_press_maybe(msg.map(send)).padding([5.0, 12.0]).style(skin::btn(s, kind)).into()
        };
        let mut actions: Row<'a, Msg> = row![toggle("Pause checking", d.paused, SiteField::Paused), Space::new().width(Length::Fill)].spacing(10).align_y(Alignment::Center);
        if saved.is_some() {
            if dirty {
                actions = actions.push(chip(s, "unsaved changes", s.warn));
            }
            actions = actions
                .push(muted(&s, format!("{} account(s)", saved.map_or(0, |site| site.accounts.len()))))
                .push(action("Save changes", (dirty && valid).then_some(PostsMsg::SaveSite(id)), BtnKind::Primary))
                .push(action("Revert", dirty.then_some(PostsMsg::RevertSite(id)), BtnKind::Ghost))
                .push(action("Defaults", Some(PostsMsg::DefaultsSite(id)), BtnKind::Ghost));
        } else {
            actions = actions
                .push(action("Add site", valid.then_some(PostsMsg::SaveSite(id)), BtnKind::Primary))
                .push(action("Discard", Some(PostsMsg::DiscardSite), BtnKind::Ghost));
        }

        let mut body = column![
            identity,
            intervals,
            folder,
            gallery_col,
            toggles,
            tiktok_row,
            stream,
            players,
            args(
                "yt-dlp listing arguments ({url} = profile URL, {secUid} = account id, {deviceID} = TikTok device_id, {yt_dlp_dir} = yt-dlp folder)",
                posts::DEFAULT_CHECKER_ARGS,
                &d.checker,
                SiteField::Checker,
                !ytdlp_unused,
            ),
            args(
                "yt-dlp download arguments ({url} = post URL, {dir} = download folder, {deviceID} = TikTok device_id)",
                posts::DEFAULT_DOWNLOAD_ARGS,
                &d.download,
                SiteField::Download,
                !ytdlp_unused,
            ),
            actions,
        ]
        .spacing(6);
        if let Some(site) = saved.filter(|site| site.key().is_none()) {
            let mut remove: Row<'a, Msg> = row![Space::new().width(Length::Fill)].spacing(10).align_y(Alignment::Center);
            if self.posts.confirm_remove == Some(id) {
                let n = site.accounts.len();
                let noun = if n == 1 { "account" } else { "accounts" };
                remove = remove
                    .push(warn_text(&s, format!("Really delete this site and {n} {noun}?")).size(13))
                    .push(action("Yes, delete", Some(PostsMsg::RemoveSite(id)), BtnKind::Danger))
                    .push(action("Cancel", Some(PostsMsg::AskRemoveSite(None)), BtnKind::Ghost));
            } else {
                remove = remove.push(action("Remove site", Some(PostsMsg::AskRemoveSite(Some(id))), BtnKind::Danger));
            }
            body = body.push(remove);
        }
        container(body).padding(10).width(Length::Fill).style(skin::card(s, None)).into()
    }
}
