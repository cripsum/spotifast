//! Settings for the background behind the window and the visualizer's colour.

use egui::{Align, Layout};

use super::settings::{
    RowText, filtered_row, filtered_row_sized, section, section_matches, setting_slider,
};
use super::widgets;
use crate::app::App;
use crate::background::{Background, Fit, Overlay, VisColour};
use crate::i18n::Locale;
use crate::theme::{self, Icon, Palette};

/// This build's own text: Italian, or English for everyone else. It stays
/// out of the catalogs, which belong to the official releases.
fn t(locale: Locale, english: &'static str, italian: &'static str) -> &'static str {
    if locale == Locale::Italian {
        italian
    } else {
        english
    }
}

/// What a row of choices offers, with its labels.
type Choices<T> = [(T, &'static str)];

/// One settings row being drawn: what every control below needs.
struct Rows<'a> {
    palette: &'a Palette,
    needle: &'a str,
    section: &'a str,
    changed: bool,
}

impl Rows<'_> {
    fn slider(
        &mut self,
        ui: &mut egui::Ui,
        row: &RowText<'_>,
        value: &mut f32,
        range: std::ops::RangeInclusive<f32>,
        unit: &'static str,
    ) {
        let palette = self.palette;
        let mut moved = false;
        filtered_row(ui, palette, self.needle, self.section, row, |ui| {
            moved = setting_slider(
                ui,
                palette,
                value,
                range,
                |slider| slider.step_by(1.0),
                |value| value.speed(0.5).max_decimals(0).suffix(unit),
            )
            .changed();
        });
        self.changed |= moved;
    }

    fn switch(&mut self, ui: &mut egui::Ui, row: &RowText<'_>, label: &str, on: &mut bool) {
        let palette = self.palette;
        let mut turned = false;
        filtered_row(ui, palette, self.needle, self.section, row, |ui| {
            turned = widgets::switch(ui, palette, label, on).changed();
        });
        self.changed |= turned;
    }

    fn choose<T: Copy + PartialEq>(
        &mut self,
        ui: &mut egui::Ui,
        row: &RowText<'_>,
        value: &mut T,
        choices: &Choices<T>,
    ) {
        let palette = self.palette;
        let gap = 6.0;
        let width = choices
            .iter()
            .map(|(_, label)| theme::soft_button_width(ui, label))
            .sum::<f32>()
            + gap * (choices.len() - 1) as f32;
        let mut chosen = false;
        filtered_row_sized(ui, palette, self.needle, self.section, row, width, |ui| {
            let mut button = |ui: &mut egui::Ui, choice: T, label: &str| {
                if theme::soft_button(ui, palette, None, label, *value == choice).clicked()
                    && *value != choice
                {
                    *value = choice;
                    chosen = true;
                }
            };
            if ui.available_width() >= width {
                // Laid right to left, so the last choice goes first.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (choice, label) in choices.iter().rev() {
                        button(ui, *choice, label);
                    }
                });
            } else {
                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.y = gap;
                    for (choice, label) in choices {
                        button(ui, *choice, label);
                    }
                });
            }
        });
        self.changed |= chosen;
    }
}

/// Draws the section. Returns whether any of it matches the search, and
/// whether a setting changed.
pub(super) fn show(app: &mut App, ui: &mut egui::Ui, needle: &str) -> (bool, bool) {
    let palette = app.palette;
    let locale = app.locale;
    let dark = palette.dark;
    let t = |english, italian| t(locale, english, italian);
    let title = t("Background and effects", "Sfondo ed effetti");

    let current = app.settings.background(dark).clone();
    let has = current.file.is_some();
    let moving = has && app.background.animated();
    let name = current.file.as_deref().map(|file| {
        std::path::Path::new(file).file_name().map_or_else(
            || file.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    });
    let about_file = match (app.background.error(), &name) {
        (Some(error), _) if error == crate::background::MISSING_FFMPEG => t(
            "Videos need FFmpeg: install it, or put it beside Spotifast.",
            "Per i video serve FFmpeg: installalo, oppure mettilo accanto a Spotifast.",
        )
        .to_owned(),
        (Some(error), _) => format!(
            "{} {error}",
            t(
                "This file cannot be shown.",
                "Questo file non si può mostrare."
            )
        ),
        (None, Some(name)) => name.clone(),
        (None, None) => t(
            "A picture, a GIF or a video behind the window.",
            "Un'immagine, una GIF o un video dietro la finestra.",
        )
        .to_owned(),
    };

    let row = |title: &'static str, about: &'static str| RowText::new(title, about).when(has);
    let file = RowText::new(t("Background", "Sfondo"), about_file);
    let per_theme = RowText::new(
        t("One for each theme", "Uno per ogni tema"),
        t(
            "Each theme keeps a background and effects of its own.",
            "Ogni tema ricorda il proprio sfondo e i propri effetti.",
        ),
    );
    let fit = row(t("Fit", "Adattamento"), "");
    let zoom = row(t("Zoom", "Ingrandimento"), "");
    let focus_x = row(
        t("Horizontal position", "Posizione orizzontale"),
        t(
            "Which part stays visible when cropped.",
            "Quale parte resta visibile quando viene tagliato.",
        ),
    );
    let focus_y = row(t("Vertical position", "Posizione verticale"), "");
    let flip = row(t("Mirror", "Specchia"), "");
    let page = row(
        t("Page opacity", "Opacità della pagina"),
        t(
            "Lower shows more of the background, higher reads better.",
            "Più bassa mostra meglio lo sfondo, più alta rende i testi più leggibili.",
        ),
    );
    let panels = row(
        t("Bar opacity", "Opacità delle barre"),
        t(
            "The sidebars and the player bar.",
            "Le barre laterali e quella del lettore.",
        ),
    );
    let blur = row(t("Blur", "Sfocatura"), "");
    let brightness = row(t("Brightness", "Luminosità"), "");
    let contrast = row(t("Contrast", "Contrasto"), "");
    let saturation = row(
        t("Saturation", "Saturazione"),
        t("0 is black and white.", "Con 0 diventa in bianco e nero."),
    );
    let hue = row(t("Hue", "Tonalità"), "");
    let tint = row(
        t("Tint with the theme", "Tinta del tema"),
        t(
            "Turns the background into shades of the theme's colour.",
            "Porta lo sfondo verso le sfumature del colore del tema.",
        ),
    );
    let vignette = row(
        t("Vignette", "Vignettatura"),
        t("Darker edges.", "Bordi più scuri."),
    );
    let grain = row(t("Film grain", "Grana"), "");
    let pixelate = row(t("Pixelate", "Pixel"), "");
    let overlay = row(
        t("Weather", "Effetto animato"),
        t(
            "Moves in front of the background, behind the interface.",
            "Si muove davanti allo sfondo e dietro l'interfaccia.",
        ),
    );
    let drift = row(
        t("Slow drift", "Movimento lento"),
        t(
            "The view wanders over the picture.",
            "L'inquadratura si sposta piano sull'immagine.",
        ),
    );
    let pulse = row(
        t("Pulse with the bass", "Pulsa con i bassi"),
        t(
            "While a song plays on this computer.",
            "Mentre un brano suona su questo computer.",
        ),
    );
    let speed = row(t("Playback speed", "Velocità"), "").when(moving);
    let fps = row(
        t("Video frame rate", "Fotogrammi al secondo del video"),
        t(
            "Lower uses fewer resources.",
            "Meno sono, meno risorse usa.",
        ),
    )
    .when(moving);
    let height = row(t("Video quality", "Qualità del video"), "").when(moving);
    let pause = row(
        t("Pause in the background", "Pausa in secondo piano"),
        t(
            "Stops while another window is in front.",
            "Si ferma mentre usi un'altra finestra.",
        ),
    );
    let reset = row(
        t("Reset the effects", "Azzera gli effetti"),
        t("The background stays.", "Lo sfondo resta."),
    );
    let vis = RowText::new(
        t("Visualizer colour", "Colore del visualizzatore"),
        t(
            "Used while Colour from album art is off.",
            "Vale quando il colore dalla copertina è disattivato.",
        ),
    );
    let rows = [
        file, per_theme, fit, zoom, focus_x, focus_y, flip, page, panels, blur, brightness,
        contrast, saturation, hue, tint, vignette, grain, pixelate, overlay, drift, pulse, speed,
        fps, height, pause, reset, vis,
    ];
    if !section_matches(needle, title, &rows) {
        return (false, false);
    }
    let [
        file,
        per_theme,
        fit,
        zoom,
        focus_x,
        focus_y,
        flip,
        page,
        panels,
        blur,
        brightness,
        contrast,
        saturation,
        hue,
        tint,
        vignette,
        grain,
        pixelate,
        overlay,
        drift,
        pulse,
        speed,
        fps,
        height,
        pause,
        reset,
        vis,
    ] = &rows;

    let mut changed = false;
    section(ui, &palette, title, |ui| {
        let mut draw = Rows {
            palette: &palette,
            needle,
            section: title,
            changed: false,
        };
        let choose = t("Choose…", "Scegli…");
        let remove = t("Remove", "Rimuovi");
        let width = theme::soft_button_width(ui, choose)
            + if has {
                theme::soft_button_width(ui, remove) + 6.0
            } else {
                0.0
            };
        filtered_row_sized(ui, &palette, needle, title, file, width, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if theme::soft_button(ui, &palette, None, choose, false).clicked() {
                    let ctx = ui.ctx().clone();
                    app.background
                        .pick(&ctx, t("Choose a background", "Scegli uno sfondo"));
                }
                if has && theme::soft_button(ui, &palette, None, remove, false).clicked() {
                    app.settings.background_mut(dark).file = None;
                    changed = true;
                }
            });
        });
        let mut own = app.settings.background_per_theme;
        draw.switch(
            ui,
            per_theme,
            t("One for each theme", "Uno per ogni tema"),
            &mut own,
        );
        if own != app.settings.background_per_theme {
            app.settings.background_per_theme = own;
            // The one in view stays in view.
            *app.settings.background_mut(dark) =
                if own && app.settings.background(dark).file.is_some() {
                    app.settings.background(dark).clone()
                } else {
                    current.clone()
                };
        } else if has {
            let mut edited = current.clone();
            effects(
                &mut draw,
                ui,
                &mut edited,
                &t,
                [
                    fit, zoom, focus_x, focus_y, flip, page, panels, blur, brightness, contrast,
                    saturation, hue, tint, vignette, grain, pixelate, overlay, drift, pulse, speed,
                    fps, height, pause,
                ],
            );
            filtered_row(ui, &palette, needle, title, reset, |ui| {
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Refresh),
                    t("Reset", "Azzera"),
                    false,
                )
                .clicked()
                {
                    edited.reset_effects();
                    draw.changed = true;
                }
            });
            // Not after Choose or Remove changed it in this same frame.
            if !changed && edited != current {
                *app.settings.background_mut(dark) = edited;
            }
        }
        let mut colour = app.settings.vis_colour;
        draw.choose(
            ui,
            vis,
            &mut colour,
            &[
                (VisColour::Sweep, t("Gradient", "Sfumato")),
                (VisColour::Accent, t("Theme colour", "Colore del tema")),
                (VisColour::Custom, t("My own", "A scelta")),
            ],
        );
        app.settings.vis_colour = colour;
        if colour == VisColour::Custom {
            let own = RowText::new(t("My colour", "Il mio colore"), "");
            filtered_row(ui, &palette, needle, title, &own, |ui| {
                draw.changed |= ui
                    .color_edit_button_srgb(&mut app.settings.vis_custom_colour)
                    .changed();
            });
        }
        changed |= draw.changed;
    });
    (true, changed)
}

/// The rows that change how the background looks.
fn effects(
    draw: &mut Rows<'_>,
    ui: &mut egui::Ui,
    edited: &mut Background,
    t: &dyn Fn(&'static str, &'static str) -> &'static str,
    rows: [&RowText<'_>; 23],
) {
    let [
        fit,
        zoom,
        focus_x,
        focus_y,
        flip,
        page,
        panels,
        blur,
        brightness,
        contrast,
        saturation,
        hue,
        tint,
        vignette,
        grain,
        pixelate,
        overlay,
        drift,
        pulse,
        speed,
        fps,
        height,
        pause,
    ] = rows;
    draw.choose(
        ui,
        fit,
        &mut edited.fit,
        &[
            (Fit::Cover, t("Fill", "Riempi")),
            (Fit::Contain, t("Whole", "Intero")),
            (Fit::Stretch, t("Stretch", "Allunga")),
            (Fit::Tile, t("Tile", "Ripeti")),
        ],
    );
    draw.slider(ui, zoom, &mut edited.zoom, 100.0..=300.0, "%");
    draw.slider(ui, focus_x, &mut edited.focus_x, 0.0..=100.0, "%");
    draw.slider(ui, focus_y, &mut edited.focus_y, 0.0..=100.0, "%");
    draw.switch(ui, flip, t("Mirror", "Specchia"), &mut edited.flip);
    draw.slider(ui, page, &mut edited.page, 0.0..=100.0, "%");
    draw.slider(ui, panels, &mut edited.panels, 0.0..=100.0, "%");
    draw.slider(ui, blur, &mut edited.blur, 0.0..=80.0, " px");
    draw.slider(ui, brightness, &mut edited.brightness, 0.0..=200.0, "%");
    draw.slider(ui, contrast, &mut edited.contrast, 0.0..=200.0, "%");
    draw.slider(ui, saturation, &mut edited.saturation, 0.0..=250.0, "%");
    draw.slider(ui, hue, &mut edited.hue, -180.0..=180.0, "°");
    draw.slider(ui, tint, &mut edited.tint, 0.0..=100.0, "%");
    draw.slider(ui, vignette, &mut edited.vignette, 0.0..=100.0, "%");
    draw.slider(ui, grain, &mut edited.grain, 0.0..=100.0, "%");
    draw.slider(ui, pixelate, &mut edited.pixelate, 0.0..=40.0, " px");
    draw.choose(
        ui,
        overlay,
        &mut edited.overlay,
        &[
            (Overlay::None, t("None", "Nessuno")),
            (Overlay::Snow, t("Snow", "Neve")),
            (Overlay::Rain, t("Rain", "Pioggia")),
            (Overlay::Petals, t("Petals", "Petali")),
            (Overlay::Scanlines, t("Old TV", "Vecchia TV")),
        ],
    );
    draw.switch(
        ui,
        drift,
        t("Slow drift", "Movimento lento"),
        &mut edited.drift,
    );
    draw.slider(ui, pulse, &mut edited.pulse, 0.0..=100.0, "%");
    draw.slider(ui, speed, &mut edited.speed, 25.0..=300.0, "%");
    draw.choose(
        ui,
        fps,
        &mut edited.video_fps,
        &[(15, "15"), (24, "24"), (30, "30"), (60, "60")],
    );
    draw.choose(
        ui,
        height,
        &mut edited.video_height,
        &[
            (480, "480p"),
            (720, "720p"),
            (1080, "1080p"),
            (1440, "1440p"),
        ],
    );
    draw.switch(
        ui,
        pause,
        t("Pause in the background", "Pausa in secondo piano"),
        &mut edited.pause_unfocused,
    );
}
