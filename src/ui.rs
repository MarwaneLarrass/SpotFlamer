use crate::config::AppConfig;
use crate::downloader::{DownloadStatus, ItemPayload, QueueItem};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(20, 17, 19);
const SURFACE: Color32 = Color32::from_rgb(32, 27, 30);
const SURFACE_HOVER: Color32 = Color32::from_rgb(42, 35, 38);
const LINE: Color32 = Color32::from_rgb(62, 52, 55);
const FLAME: Color32 = Color32::from_rgb(255, 128, 56);
const FLAME_HOVER: Color32 = Color32::from_rgb(255, 154, 92);
const TEXT: Color32 = Color32::from_rgb(246, 240, 236);
const TEXT_MUTED: Color32 = Color32::from_rgb(176, 163, 160);
const OK: Color32 = Color32::from_rgb(104, 211, 145);
const FAIL: Color32 = Color32::from_rgb(255, 122, 112);

const COLUMN_WIDTH: f32 = 920.0;
const ROW_HEIGHT: f32 = 64.0;
const THUMB: f32 = 44.0;

// ---------------------------------------------------------------------------
// State & actions
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Active,
    Done,
    Failed,
}

impl Filter {
    fn matches(self, status: &DownloadStatus) -> bool {
        match self {
            Self::All => true,
            Self::Done => *status == DownloadStatus::Done,
            Self::Failed => matches!(status, DownloadStatus::Error(_)),
            Self::Active => !matches!(status, DownloadStatus::Done | DownloadStatus::Error(_)),
        }
    }
}

#[derive(Default)]
pub struct UiState {
    pub input: String,
    pub settings_open: bool,
    pub filter: Filter,
}

/// What the user asked for during this frame.
#[derive(Default)]
pub struct UiActions {
    pub submit: bool,
    pub open_folder: bool,
    pub browse: bool,
    pub clear_done: bool,
    pub retry_all: bool,
    pub retry: Option<u64>,
    pub remove: Option<u64>,
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

pub fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.selection.bg_fill = FLAME.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, FLAME);
    for (w, fill) in [
        (&mut v.widgets.inactive, SURFACE_HOVER),
        (&mut v.widgets.hovered, LINE),
        (&mut v.widgets.active, LINE),
        (&mut v.widgets.open, LINE),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = CornerRadius::same(8);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    ctx.set_visuals(v);
}

pub fn draw_ui(
    ctx: &egui::Context,
    state: &mut UiState,
    config: &mut AppConfig,
    queue: &[QueueItem],
) -> UiActions {
    let mut actions = UiActions::default();

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(BG))
        .show(ctx, |ui| {
            // Centered column, so rows stay readable on wide windows
            let avail = ui.available_rect_before_wrap();
            let width = (avail.width() - 40.0).min(COLUMN_WIDTH);
            let column = Rect::from_min_size(
                pos2(avail.center().x - width / 2.0, avail.top() + 16.0),
                vec2(width, avail.height() - 16.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                ui.spacing_mut().button_padding = vec2(12.0, 7.0);

                draw_header(ui, state, &mut actions);
                ui.add_space(16.0);

                if state.settings_open {
                    draw_settings(ui, config, &mut actions);
                    return;
                }

                draw_input(ui, state, &mut actions);
                ui.add_space(16.0);

                if queue.is_empty() {
                    draw_empty(ui);
                } else {
                    draw_overview(ui, state, queue, &mut actions);
                    ui.add_space(12.0);
                    draw_queue(ui, state.filter, queue, &mut actions);
                }
            });
        });

    actions
}

// ---------------------------------------------------------------------------
// Header
// ---------------------------------------------------------------------------

fn draw_header(ui: &mut Ui, state: &mut UiState, actions: &mut UiActions) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("🔥").size(22.0).color(FLAME));
        ui.label(RichText::new("SpotFlamer").size(22.0));

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if state.settings_open { "Retour" } else { "Paramètres" };
            if button(ui, label).clicked() {
                state.settings_open = !state.settings_open;
            }
            if button(ui, "Ouvrir le dossier").clicked() {
                actions.open_folder = true;
            }
        });
    });
}

// ---------------------------------------------------------------------------
// Link input
// ---------------------------------------------------------------------------

fn draw_input(ui: &mut Ui, state: &mut UiState, actions: &mut UiActions) {
    let input_id = ui.make_persistent_id("link_input");
    let focused = ui.memory(|m| m.has_focus(input_id));

    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, if focused { FLAME } else { LINE }))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin { left: 16, right: 6, top: 6, bottom: 6 })
        .show(ui, |ui| {
            let size = vec2(ui.available_width(), 40.0);
            ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
                let ready = !state.input.trim().is_empty();
                let submit = primary_button(ui, "Télécharger", ready).clicked();

                if ui
                    .add(egui::Button::new("Coller").min_size(vec2(0.0, 40.0)))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    ui.memory_mut(|m| m.request_focus(input_id));
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }

                let response = ui.add_sized(
                    vec2(ui.available_width(), 24.0),
                    egui::TextEdit::singleline(&mut state.input)
                        .id(input_id)
                        .frame(false)
                        .font(FontId::proportional(15.0))
                        .hint_text(
                            RichText::new("Collez un lien Spotify ou YouTube")
                                .size(15.0)
                                .color(TEXT_MUTED),
                        ),
                );
                let enter =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                actions.submit = ready && (submit || enter);
            });
        });
}

fn draw_empty(ui: &mut Ui) {
    ui.add_space((ui.available_height() * 0.28).max(12.0));
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("🔥").size(44.0).color(FLAME));
        ui.add_space(12.0);
        ui.label(RichText::new("Quelle musique voulez-vous ?").size(20.0));
        ui.add_space(8.0);
        ui.label(
            RichText::new("Titre, album ou playlist Spotify, ou vidéo YouTube.")
                .size(14.0)
                .color(TEXT_MUTED),
        );
    });
}

// ---------------------------------------------------------------------------
// Overview: overall progress + filters
// ---------------------------------------------------------------------------

fn draw_overview(ui: &mut Ui, state: &mut UiState, queue: &[QueueItem], actions: &mut UiActions) {
    let count = |f: Filter| queue.iter().filter(|q| f.matches(&q.status)).count();
    let total = queue.len();
    let (active, done, failed) = (count(Filter::Active), count(Filter::Done), count(Filter::Failed));

    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 32.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            let plural = if done > 1 { "s" } else { "" };
            ui.label(RichText::new(format!("{done} sur {total} terminé{plural}")).size(16.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if failed > 0 {
                    let label = if failed == 1 {
                        "Réessayer l'échec".to_string()
                    } else {
                        format!("Réessayer les {failed} échecs")
                    };
                    actions.retry_all = button(ui, &label).clicked();
                }
                if done > 0 {
                    actions.clear_done = button(ui, "Retirer les terminés").clicked();
                }
            });
        },
    );
    ui.add_space(10.0);

    // Overall bar: finished, then failed
    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    let radius = CornerRadius::same(3);
    ui.painter().rect_filled(bar, radius, SURFACE_HOVER);
    let done_t = ui.ctx().animate_value_with_time(
        ui.id().with("done_bar"),
        done as f32 / total as f32,
        0.3,
    );
    let done_x = bar.left() + bar.width() * done_t;
    let fail_x = (done_x + bar.width() * failed as f32 / total as f32).min(bar.right());
    if failed > 0 {
        ui.painter()
            .rect_filled(Rect::from_min_max(bar.min, pos2(fail_x, bar.bottom())), radius, FAIL);
    }
    if done > 0 {
        ui.painter()
            .rect_filled(Rect::from_min_max(bar.min, pos2(done_x, bar.bottom())), radius, OK);
    }
    ui.add_space(12.0);

    ui.horizontal(|ui| {
        for (filter, label, n) in [
            (Filter::All, "Tous", total),
            (Filter::Active, "En cours", active),
            (Filter::Done, "Terminés", done),
            (Filter::Failed, "Échecs", failed),
        ] {
            let selected = state.filter == filter;
            let text = RichText::new(format!("{label} {n}"))
                .size(13.0)
                .color(if selected { TEXT } else { TEXT_MUTED });
            let fill = if selected { SURFACE_HOVER } else { Color32::TRANSPARENT };
            if ui
                .add(egui::Button::new(text).fill(fill))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                state.filter = filter;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Queue
// ---------------------------------------------------------------------------

fn draw_queue(ui: &mut Ui, filter: Filter, queue: &[QueueItem], actions: &mut UiActions) {
    let items: Vec<&QueueItem> = queue.iter().filter(|q| filter.matches(&q.status)).collect();

    if items.is_empty() {
        ui.add_space(32.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Rien à afficher ici").size(14.0).color(TEXT_MUTED));
        });
        return;
    }

    ui.spacing_mut().item_spacing.y = 6.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW_HEIGHT, items.len(), |ui, range| {
            for item in &items[range] {
                draw_row(ui, item, actions);
            }
        });
}

fn draw_row(ui: &mut Ui, item: &QueueItem, actions: &mut UiActions) {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let fill = if response.contains_pointer() { SURFACE_HOVER } else { SURFACE };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);

    let inner = rect.shrink2(vec2(10.0, 10.0));
    let thumb = Rect::from_min_size(inner.min, vec2(THUMB, THUMB));
    draw_thumbnail(ui, thumb, item);

    let (title, link_only) = match (&item.payload, item.title.is_empty()) {
        (Some(ItemPayload::Input(input)), _) => (input.as_str(), true),
        (_, true) => ("Sans titre", false),
        _ => (item.title.as_str(), false),
    };

    // Right side: state, then actions
    let is_error = matches!(item.status, DownloadStatus::Error(_));
    let right_width = if is_error { 128.0 } else { 140.0 };
    let right = Rect::from_min_max(pos2(inner.right() - right_width, inner.top()), inner.max);
    // `new_child` leaves the list cursor alone: the row's space is already allocated
    {
        let ui = &mut ui.new_child(
            UiBuilder::new()
                .id_salt((item.id, "state"))
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
        );
        match &item.status {
            DownloadStatus::Done => {
                if close_button(ui).clicked() {
                    actions.remove = Some(item.id);
                }
                ui.label(RichText::new("Terminé").size(13.0).color(OK));
                draw_check(ui);
            }
            DownloadStatus::Error(_) => {
                if close_button(ui).clicked() {
                    actions.remove = Some(item.id);
                }
                if button(ui, "Réessayer").clicked() {
                    actions.retry = Some(item.id);
                }
            }
            status => draw_steps(ui, status),
        }
    }

    // Middle: title and subtitle
    let single_line = !is_error && item.artist.is_empty() && item.album.is_empty();
    let text_top = inner.top() + if single_line { 12.0 } else { 2.0 };
    let text = Rect::from_min_max(
        pos2(thumb.right() + 12.0, text_top),
        pos2(right.left() - 12.0, inner.bottom()),
    );
    {
        let ui = &mut ui.new_child(UiBuilder::new().id_salt((item.id, "text")).max_rect(text));
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add(egui::Label::new(RichText::new(title).size(15.0)).truncate());

        if let DownloadStatus::Error(raw) = &item.status {
            ui.add(
                egui::Label::new(RichText::new(friendly_error(raw)).size(13.0).color(FAIL))
                    .truncate(),
            )
            .on_hover_text(raw);
        } else if !link_only && !single_line {
            let parts: Vec<&str> = [item.artist.as_str(), item.album.as_str()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            ui.add(
                egui::Label::new(RichText::new(parts.join(" • ")).size(13.0).color(TEXT_MUTED))
                    .truncate(),
            );
        }
    }
}

fn draw_thumbnail(ui: &mut Ui, rect: Rect, item: &QueueItem) {
    let radius = CornerRadius::same(6);
    ui.painter().rect_filled(rect, radius, LINE);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        "♫",
        FontId::proportional(20.0),
        TEXT_MUTED,
    );

    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let (url, uv) = match &item.payload {
        Some(ItemPayload::Spotify(track)) => (track.cover_url.clone(), full),
        // 16:9 thumbnail, cropped to its central square
        Some(ItemPayload::YouTube(url)) => (
            crate::youtube::parse_youtube_url(url)
                .map(|id| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
            Rect::from_min_max(pos2(0.21875, 0.0), pos2(0.78125, 1.0)),
        ),
        _ => (None, full),
    };
    let Some(url) = url else { return };

    let image = egui::Image::new(url)
        .texture_options(egui::TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..egui::TextureOptions::LINEAR
        })
        .show_loading_spinner(false)
        .maintain_aspect_ratio(false)
        .uv(uv)
        .corner_radius(radius);
    // Only paint once loaded: offline, the placeholder stays
    if let Ok(egui::load::TexturePoll::Ready { .. }) = image.load_for_size(ui.ctx(), rect.size()) {
        image.paint_at(ui, rect);
    }
}

/// Current step name above a four-segment indicator.
fn draw_steps(ui: &mut Ui, status: &DownloadStatus) {
    let step = match status {
        DownloadStatus::Searching => 1,
        DownloadStatus::Downloading => 2,
        DownloadStatus::Converting => 3,
        DownloadStatus::Tagging => 4,
        _ => 0,
    };
    let rect = ui.max_rect();
    let color = if step == 0 { TEXT_MUTED } else { TEXT };
    ui.painter().text(
        pos2(rect.right(), rect.center().y - 7.0),
        Align2::RIGHT_CENTER,
        status.to_string(),
        FontId::proportional(13.0),
        color,
    );

    let (gap, segment) = (4.0, 24.0);
    let left = rect.right() - 4.0 * segment - 3.0 * gap;
    for i in 0..4 {
        let min = pos2(left + i as f32 * (segment + gap), rect.center().y + 9.0);
        let color = if i + 1 < step {
            FLAME
        } else if i + 1 == step {
            let pulse = (ui.input(|inp| inp.time) * 4.0).sin() as f32 * 0.3 + 0.7;
            FLAME.gamma_multiply(pulse)
        } else {
            LINE
        };
        ui.painter().rect_filled(
            Rect::from_min_size(min, vec2(segment, 4.0)),
            CornerRadius::same(2),
            color,
        );
    }
    if step > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// Turns a raw tool error into something actionable (raw text stays in the tooltip).
fn friendly_error(raw: &str) -> String {
    if raw.contains("403") {
        "YouTube a refusé le téléchargement. Réessayez dans un instant.".into()
    } else if raw.contains("Impossible de lancer yt-dlp") {
        "yt-dlp est introuvable. Placez-le à côté de SpotFlamer.".into()
    } else if raw.contains("Impossible de lancer ffmpeg") {
        "ffmpeg est introuvable. Placez-le à côté de SpotFlamer.".into()
    } else {
        raw.lines().next().unwrap_or("Erreur inconnue").to_string()
    }
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn draw_settings(ui: &mut Ui, config: &mut AppConfig, actions: &mut UiActions) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.label(RichText::new("Paramètres").size(20.0));
        ui.add_space(12.0);

        let folder = config.output_dir.to_string_lossy().to_string();
        setting(ui, "Dossier de destination", &folder, |ui| {
            actions.browse = button(ui, "Modifier").clicked();
        });
        setting(ui, "Un dossier par album ou playlist", "Range les titres d'un même lien ensemble.", |ui| {
            toggle(ui, &mut config.create_subfolder);
        });
        setting(ui, "Numéro de piste dans le nom", "Exemple : 01 - Artiste - Titre.mp3", |ui| {
            toggle(ui, &mut config.add_track_number);
        });
        setting(
            ui,
            "Imposer un débit fixe",
            "Désactivé, SpotFlamer choisit la meilleure qualité selon la source (recommandé).",
            |ui| toggle(ui, &mut config.force_quality),
        );
        if config.force_quality {
            setting(ui, "Débit MP3", "Plus il est élevé, plus le fichier est lourd.", |ui| {
                egui::ComboBox::from_id_salt("quality_combo")
                    .selected_text(format!("{} kbps", config.audio_quality))
                    .show_ui(ui, |ui| {
                        for q in ["320", "256", "192", "128"] {
                            ui.selectable_value(
                                &mut config.audio_quality,
                                q.to_string(),
                                format!("{q} kbps"),
                            );
                        }
                    });
            });
        }
    });
}

fn setting(ui: &mut Ui, title: &str, help: &str, control: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            let size = vec2(ui.available_width(), 40.0);
            ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
                control(ui);
                ui.add_space(8.0);
                let rect = ui.available_rect_before_wrap();
                ui.scope_builder(
                    UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(egui::Label::new(RichText::new(title).size(15.0)).truncate());
                        ui.add(
                            egui::Label::new(RichText::new(help).size(13.0).color(TEXT_MUTED))
                                .truncate(),
                        );
                    },
                );
            });
        });
    ui.add_space(6.0);
}

// ---------------------------------------------------------------------------
// Widgets
// ---------------------------------------------------------------------------

fn button(ui: &mut Ui, label: &str) -> Response {
    ui.add(egui::Button::new(RichText::new(label).size(13.0)))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = FLAME;
        w.hovered.weak_bg_fill = FLAME_HOVER;
        w.active.weak_bg_fill = FLAME_HOVER;
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(label).size(15.0).color(BG)).min_size(vec2(116.0, 40.0)),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

fn close_button(ui: &mut Ui) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let color = if response.hovered() { TEXT } else { TEXT_MUTED };
    let r = Rect::from_center_size(rect.center(), vec2(9.0, 9.0));
    let stroke = Stroke::new(1.5_f32, color);
    ui.painter().line_segment([r.left_top(), r.right_bottom()], stroke);
    ui.painter().line_segment([r.right_top(), r.left_bottom()], stroke);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Retirer de la liste")
}

fn draw_check(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let c = rect.center();
    let stroke = Stroke::new(2.0_f32, OK);
    ui.painter().line_segment([c + vec2(-5.0, 0.0), c + vec2(-1.5, 3.5)], stroke);
    ui.painter().line_segment([c + vec2(-1.5, 3.5), c + vec2(5.0, -4.0)], stroke);
}

fn toggle(ui: &mut Ui, on: &mut bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.15);
    let radius = CornerRadius::same(11);
    ui.painter().rect_filled(rect, radius, LINE.lerp_to_gamma(FLAME, t));
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(1.0_f32, TEXT), StrokeKind::Outside);
    }
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    ui.painter().circle_filled(pos2(x, rect.center().y), 8.0, TEXT);
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}
