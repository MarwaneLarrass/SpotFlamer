use crate::config::AppConfig;
use crate::downloader::{
    DownloadCommand, DownloadStatus, ItemPayload, QueueItem, StatusUpdate,
};
use crate::ui;
use tokio::sync::mpsc;

pub struct SpotFlamerApp {
    config: AppConfig,
    ui: ui::UiState,
    queue: Vec<QueueItem>,
    cmd_tx: mpsc::UnboundedSender<DownloadCommand>,
    status_rx: mpsc::UnboundedReceiver<StatusUpdate>,
}

impl SpotFlamerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
    ) -> Self {
        let config = AppConfig::load();

        let (cmd_tx, status_rx) =
            crate::downloader::spawn_worker(cc.egui_ctx.clone());

        // Load Inter font (or fallback)

        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "Inter".to_owned(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../assets/Inter-Regular.ttf"
            ))),
        );
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "Inter".to_owned());
        cc.egui_ctx.set_fonts(fonts);
        egui_extras::install_image_loaders(&cc.egui_ctx);
        ui::apply_theme(&cc.egui_ctx);

        Self {
            config,
            ui: ui::UiState::default(),
            queue: Vec::new(),
            cmd_tx,
            status_rx,
        }
    }

    /// Drain all pending status updates from the worker.
    fn poll_updates(&mut self) {
        while let Ok(update) = self.status_rx.try_recv() {
            // If this update carries metadata, create a new QueueItem
            if let Some(ref meta) = update.meta {
                if let Some(existing) = self.queue.iter_mut().find(|q| q.id == update.item_id) {
                    // Update existing item (e.g., YouTube direct title update)
                    if !meta.title.is_empty() {
                        existing.title = meta.title.clone();
                    }
                    if !meta.artist.is_empty() {
                        existing.artist = meta.artist.clone();
                    }
                    existing.status = update.status;
                } else {
                    // New item
                    let item = QueueItem {
                        id: update.item_id,
                        title: meta.title.clone(),
                        artist: meta.artist.clone(),
                        album: meta.album.clone(),
                        status: update.status.clone(),
                        payload: meta.payload.clone(),
                    };
                    self.queue.push(item);
                }
            } else if let Some(item) = self.queue.iter_mut().find(|q| q.id == update.item_id) {
                item.status = update.status;
            }
        }
    }

    /// Restarts the failed items selected by `select`.
    fn retry(&mut self, select: impl Fn(&QueueItem) -> bool) {
        let selected =
            |q: &QueueItem| matches!(q.status, DownloadStatus::Error(_)) && select(q);
        let items: Vec<QueueItem> = self.queue.iter().filter(|q| selected(q)).cloned().collect();

        // Unresolved inputs are processed from scratch and come back as new items
        self.queue
            .retain(|q| !(selected(q) && matches!(q.payload, Some(ItemPayload::Input(_)))));

        if !items.is_empty() {
            let _ = self.cmd_tx.send(DownloadCommand::Retry {
                items,
                config: self.config.clone(),
            });
        }
    }
}

impl eframe::App for SpotFlamerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_updates();

        let previous_config = self.config.clone();
        let actions = ui::draw_ui(ctx, &mut self.ui, &mut self.config, &self.queue);

        if actions.submit {
            let _ = self.cmd_tx.send(DownloadCommand::ProcessInput {
                input: self.ui.input.trim().to_string(),
                config: self.config.clone(),
            });
            self.ui.input.clear();
            self.ui.filter = ui::Filter::All;
        }

        if actions.open_folder {
            // The folder only exists after a first download
            let _ = std::fs::create_dir_all(&self.config.output_dir);
            let _ = open::that(&self.config.output_dir);
        }

        if actions.browse {
            if let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.config.output_dir)
                .pick_folder()
            {
                self.config.output_dir = path;
            }
        }

        if actions.clear_done {
            self.queue.retain(|q| q.status != DownloadStatus::Done);
        }

        if let Some(id) = actions.remove {
            self.queue.retain(|q| q.id != id);
        }

        if actions.retry_all {
            self.retry(|_| true);
        } else if let Some(id) = actions.retry {
            self.retry(|q| q.id == id);
        }

        if self.config != previous_config {
            self.config.save();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.config.save();
    }
}
