use crate::ScriptApp;
use egui::{Align2, Color32, Event, FontId, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum FieldToken {
    Page,
    LastName,
    Date,
    Scene,
    Label,
    ActiveRevision,
    CollatedRevisions,
    FileName,
}

impl FieldToken {
    pub(crate) fn display_label(&self) -> &'static str {
        match self {
            Self::Page => "Page #",
            Self::LastName => "Last Name",
            Self::Date => "Date",
            Self::Scene => "Scene",
            Self::Label => "Label",
            Self::ActiveRevision => "Active Revision",
            Self::CollatedRevisions => "Collated Revisions",
            Self::FileName => "File Name",
        }
    }

    pub(crate) fn button_label(&self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::LastName => self.display_label(),
            _ => self.display_label(),
        }
    }

    pub(crate) fn token_tag(&self) -> &'static str {
        match self {
            Self::Page => "{{Page}}",
            Self::LastName => "{{Last Name}}",
            Self::Date => "{{Date}}",
            Self::Scene => "{{Scene}}",
            Self::Label => "{{Label}}",
            Self::ActiveRevision => "{{Active Revision}}",
            Self::CollatedRevisions => "{{Collated Revisions}}",
            Self::FileName => "{{File Name}}",
        }
    }

    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "{{Page}}" | "{{Page #}}" => Some(Self::Page),
            "{{Last Name}}" => Some(Self::LastName),
            "{{Date}}" => Some(Self::Date),
            "{{Scene}}" => Some(Self::Scene),
            "{{Label}}" => Some(Self::Label),
            "{{Active Revision}}" => Some(Self::ActiveRevision),
            "{{Collated Revisions}}" => Some(Self::CollatedRevisions),
            "{{File Name}}" => Some(Self::FileName),
            _ => None,
        }
    }
}

pub(crate) const TOOLBAR_FIELDS: [FieldToken; 8] = [
    FieldToken::Page,
    FieldToken::LastName,
    FieldToken::Date,
    FieldToken::Scene,
    FieldToken::Label,
    FieldToken::ActiveRevision,
    FieldToken::CollatedRevisions,
    FieldToken::FileName,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ZoneItem {
    Token(FieldToken),
    Text(String),
}

pub(crate) fn parse_zone_items(s: &str) -> Vec<ZoneItem> {
    let mut items = Vec::new();
    let mut pos = 0;
    while pos < s.len() {
        if let Some(open) = s[pos..].find("{{") {
            let open_idx = pos + open;
            if open_idx > pos {
                items.push(ZoneItem::Text(s[pos..open_idx].to_string()));
            }
            if let Some(close) = s[open_idx..].find("}}") {
                let close_idx = open_idx + close + 2;
                let token_str = &s[open_idx..close_idx];
                if let Some(tok) = FieldToken::from_tag(token_str) {
                    items.push(ZoneItem::Token(tok));
                } else {
                    items.push(ZoneItem::Text(token_str.to_string()));
                }
                pos = close_idx;
            } else {
                items.push(ZoneItem::Text(s[open_idx..].to_string()));
                break;
            }
        } else {
            items.push(ZoneItem::Text(s[pos..].to_string()));
            break;
        }
    }
    items
}

pub(crate) fn serialize_zone_items(items: &[ZoneItem]) -> String {
    let mut out = String::new();
    for item in items {
        match item {
            ZoneItem::Token(t) => out.push_str(t.token_tag()),
            ZoneItem::Text(s) => out.push_str(s),
        }
    }
    out
}

pub(crate) fn parse_header_zones(s: &str) -> [Vec<ZoneItem>; 3] {
    let parts: Vec<&str> = s.split('\t').collect();
    let (left_str, center_str, right_str) = match parts.as_slice() {
        [single] => {
            if single.contains("{{Page") {
                ("", "", *single)
            } else if single.contains("{{Collated") || single.contains("{{Active") {
                ("", *single, "")
            } else {
                (*single, "", "")
            }
        }
        [first, second] => {
            if second.contains("{{Page") {
                if first.contains("{{Collated") || first.contains("{{Active") {
                    ("", *first, *second)
                } else {
                    (*first, "", *second)
                }
            } else {
                (*first, *second, "")
            }
        }
        [l, c, r] => (*l, *c, *r),
        [first, rest @ ..] => {
            let last = rest.last().copied().unwrap_or("");
            if first.contains("{{Collated") || first.contains("{{Active") {
                ("", *first, last)
            } else {
                (*first, "", last)
            }
        }
        [] => ("", "", ""),
    };
    [
        parse_zone_items(left_str),
        parse_zone_items(center_str),
        parse_zone_items(right_str),
    ]
}

pub(crate) fn serialize_header_zones(zones: &[Vec<ZoneItem>; 3]) -> String {
    let l = serialize_zone_items(&zones[0]);
    let c = serialize_zone_items(&zones[1]);
    let r = serialize_zone_items(&zones[2]);
    if r.is_empty() && c.is_empty() {
        l
    } else if r.is_empty() {
        format!("{l}\t{c}")
    } else {
        format!("{l}\t{c}\t{r}")
    }
}

impl ScriptApp {
    pub fn open_header_footer(&mut self) {
        let mut settings = self.session.document.header_footer.clone();
        // Earlier builds saved an empty value before the starter template existed.
        if settings.show_header && settings.header.trim().is_empty() {
            settings.header = scrupulous_studio_doc::HeaderFooterSettings::default().header;
        }
        self.header_footer_settings = Some(settings);
        self.header_footer_tab = 0;
        self.header_footer_zone = 2; // Right zone active initially
    }

    pub(crate) fn header_footer_window(&mut self, ctx: &egui::Context) {
        let Some(mut settings) = self.header_footer_settings.take() else {
            return;
        };
        let mut cancel = false;
        let mut apply = false;
        let tab = self.header_footer_tab;
        let available = ctx.content_rect().size();
        let dialog_width = (available.x - 32.0).clamp(640.0, 996.0);
        let dialog_height = (available.y - 32.0).clamp(440.0, 480.0);

        let modal =
            egui::Modal::new(egui::Id::unique("header-and-footer-window")).show(ctx, |ui| {
                let (modal_rect, _) =
                    ui.allocate_exact_size(Vec2::new(dialog_width, dialog_height), Sense::hover());

                // Top Segmented Control (Tabs)
                let tab_bar_width = 234.0;
                let tab_bar_height = 24.0;
                let tab_bar_rect = Rect::from_min_size(
                    Pos2::new(
                        modal_rect.center().x - tab_bar_width * 0.5,
                        modal_rect.top() + 14.0,
                    ),
                    Vec2::new(tab_bar_width, tab_bar_height),
                );

                ui.painter()
                    .rect_filled(tab_bar_rect, 6.0, Color32::from_rgb(43, 43, 43));
                ui.painter().rect_stroke(
                    tab_bar_rect,
                    6.0,
                    Stroke::new(1.0, Color32::from_rgb(70, 70, 70)),
                    StrokeKind::Inside,
                );

                let tab_names = ["Header", "Footer", "Options"];
                let seg_width = tab_bar_width / tab_names.len() as f32;
                for (idx, label) in tab_names.into_iter().enumerate() {
                    let seg_rect = Rect::from_min_size(
                        Pos2::new(
                            tab_bar_rect.left() + idx as f32 * seg_width,
                            tab_bar_rect.top(),
                        ),
                        Vec2::new(seg_width, tab_bar_height),
                    );
                    let seg_resp = ui.interact(
                        seg_rect,
                        egui::Id::unique(format!("hf-tab-{label}")),
                        Sense::click(),
                    );
                    self.control_rects.insert(format!("{label} Tab"), seg_rect);

                    if idx == tab {
                        ui.painter().rect_filled(
                            seg_rect.shrink(1.0),
                            5.0,
                            Color32::from_rgb(96, 96, 96),
                        );
                        ui.painter().text(
                            seg_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(13.0),
                            Color32::WHITE,
                        );
                    } else {
                        if seg_resp.hovered() {
                            ui.painter().rect_filled(
                                seg_rect.shrink(1.0),
                                5.0,
                                Color32::from_rgb(58, 58, 58),
                            );
                        }
                        ui.painter().text(
                            seg_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(13.0),
                            Color32::from_rgb(222, 222, 222),
                        );
                    }

                    if seg_resp.clicked() {
                        self.header_footer_tab = idx;
                    }
                }

                // Main Content Container
                let container_rect = Rect::from_min_max(
                    Pos2::new(modal_rect.left() + 14.0, modal_rect.top() + 48.0),
                    Pos2::new(modal_rect.right() - 14.0, modal_rect.bottom() - 48.0),
                );

                ui.painter()
                    .rect_filled(container_rect, 6.0, Color32::from_rgb(39, 39, 39));
                ui.painter().rect_stroke(
                    container_rect,
                    6.0,
                    Stroke::new(1.0, Color32::from_rgb(59, 59, 59)),
                    StrokeKind::Inside,
                );

                if tab == 2 {
                    // Options Tab
                    let col1_x = container_rect.left() + 140.0;
                    let col2_x = container_rect.left() + 380.0;
                    let row1_y = container_rect.top() + 44.0;
                    let row2_y = row1_y + 36.0;

                    // Column 1: Header options
                    let r_hdr = draw_custom_checkbox(
                        ui,
                        Pos2::new(col1_x, row1_y),
                        &mut settings.show_header,
                        "Show Header",
                        true,
                    );
                    self.control_rects.insert("Show Header".into(), r_hdr);

                    let r_hdr_p1 = draw_custom_checkbox(
                        ui,
                        Pos2::new(col1_x, row2_y),
                        &mut settings.header_first_page,
                        "Show Header on first page",
                        settings.show_header,
                    );
                    self.control_rects
                        .insert("Show Header on first page".into(), r_hdr_p1);

                    // Column 2: Footer options
                    let r_ftr = draw_custom_checkbox(
                        ui,
                        Pos2::new(col2_x, row1_y),
                        &mut settings.show_footer,
                        "Show Footer",
                        true,
                    );
                    self.control_rects.insert("Show Footer".into(), r_ftr);

                    let r_ftr_p1 = draw_custom_checkbox(
                        ui,
                        Pos2::new(col2_x, row2_y),
                        &mut settings.footer_first_page,
                        "Show Footer on first page",
                        settings.show_footer,
                    );
                    self.control_rects
                        .insert("Show Footer on first page".into(), r_ftr_p1);

                    // Row 3: Starting page number
                    let page_row_y = row2_y + 48.0;
                    let label_text = "Starting page number:";
                    let label_pos = Pos2::new(col1_x + 30.0, page_row_y + 13.0);
                    ui.painter().text(
                        label_pos,
                        Align2::LEFT_CENTER,
                        label_text,
                        FontId::proportional(13.0),
                        Color32::from_rgb(222, 222, 222),
                    );

                    let input_rect = Rect::from_min_size(
                        Pos2::new(col1_x + 215.0, page_row_y),
                        Vec2::new(55.0, 26.0),
                    );
                    let input_resp = ui.interact(
                        input_rect,
                        egui::Id::unique("hf-starting-page-input"),
                        Sense::click_and_drag(),
                    );
                    self.control_rects
                        .insert("Starting Page Number".into(), input_rect);

                    ui.painter()
                        .rect_filled(input_rect, 4.0, Color32::from_rgb(34, 34, 34));
                    ui.painter().rect_stroke(
                        input_rect,
                        4.0,
                        Stroke::new(1.5, Color32::from_rgb(70, 165, 45)),
                        StrokeKind::Inside,
                    );

                    ui.painter().text(
                        input_rect.center(),
                        Align2::CENTER_CENTER,
                        settings.starting_page.to_string(),
                        FontId::proportional(13.0),
                        Color32::WHITE,
                    );

                    if input_resp.dragged() {
                        let delta = input_resp.drag_delta().y;
                        if delta < -2.0 {
                            settings.starting_page = settings.starting_page.saturating_add(1);
                        } else if delta > 2.0 && settings.starting_page > 1 {
                            settings.starting_page = settings.starting_page.saturating_sub(1);
                        }
                    }
                } else {
                    // Header (tab 0) or Footer (tab 1) Editor
                    let target = if tab == 0 {
                        &mut settings.header
                    } else {
                        &mut settings.footer
                    };
                    let mut zones = parse_header_zones(target);

                    // Toolbar Buttons Row
                    let toolbar_rect = Rect::from_min_max(
                        Pos2::new(container_rect.left() + 8.0, container_rect.top() + 8.0),
                        Pos2::new(container_rect.right() - 8.0, container_rect.top() + 32.0),
                    );

                    ui.painter()
                        .rect_filled(toolbar_rect, 4.0, Color32::from_rgb(66, 66, 66));
                    ui.painter().rect_stroke(
                        toolbar_rect,
                        4.0,
                        Stroke::new(1.0, Color32::from_rgb(84, 84, 84)),
                        StrokeKind::Inside,
                    );

                    // Proportional button weights matching screenshot dividers:
                    let weights = [1.0f32, 1.0, 1.0, 1.0, 1.45, 1.55, 1.2];
                    let weight_sum: f32 = weights.iter().sum();
                    let total_w = toolbar_rect.width();

                    let mut cur_x = toolbar_rect.left();
                    for (i, tok) in TOOLBAR_FIELDS.into_iter().enumerate() {
                        let is_last = i == TOOLBAR_FIELDS.len() - 1;
                        let btn_w = if is_last {
                            toolbar_rect.right() - cur_x
                        } else {
                            (total_w * weights[i] / weight_sum).round()
                        };
                        let btn_rect = Rect::from_min_size(
                            Pos2::new(cur_x, toolbar_rect.top()),
                            Vec2::new(btn_w, toolbar_rect.height()),
                        );
                        let resp = ui.interact(
                            btn_rect,
                            egui::Id::unique(format!("hf-btn-{}", tok.button_label())),
                            Sense::click(),
                        );
                        self.control_rects
                            .insert(format!("Insert {}", tok.button_label()), btn_rect);

                        if resp.is_pointer_button_down_on() {
                            ui.painter()
                                .rect_filled(btn_rect, 0.0, Color32::from_rgb(52, 52, 52));
                        } else if resp.hovered() {
                            ui.painter()
                                .rect_filled(btn_rect, 0.0, Color32::from_rgb(80, 80, 80));
                        }

                        // Divider line
                        if !is_last {
                            ui.painter().vline(
                                btn_rect.right(),
                                btn_rect.y_range(),
                                Stroke::new(1.0, Color32::from_rgb(50, 50, 50)),
                            );
                        }

                        ui.painter().text(
                            btn_rect.center(),
                            Align2::CENTER_CENTER,
                            tok.button_label(),
                            FontId::proportional(12.0),
                            Color32::from_rgb(225, 225, 225),
                        );

                        if resp.clicked() {
                            let active_zone = self.header_footer_zone.min(2);
                            // If inserting Page in right zone and no dot exists, append dot
                            if tok == FieldToken::Page && active_zone == 2 {
                                zones[active_zone].push(ZoneItem::Token(tok));
                                let has_dot = zones[active_zone].iter().any(|item| match item {
                                    ZoneItem::Text(s) => s.contains('.'),
                                    _ => false,
                                });
                                if !has_dot {
                                    zones[active_zone].push(ZoneItem::Text(".".into()));
                                }
                            } else {
                                zones[active_zone].push(ZoneItem::Token(tok));
                            }
                            *target = serialize_header_zones(&zones);
                        }

                        cur_x += btn_w;
                    }

                    // Screenplay Ruler
                    let ruler_rect = Rect::from_min_max(
                        Pos2::new(container_rect.left() + 8.0, container_rect.top() + 38.0),
                        Pos2::new(container_rect.right() - 8.0, container_rect.top() + 62.0),
                    );

                    ui.painter()
                        .rect_filled(ruler_rect, 0.0, Color32::from_rgb(34, 34, 34));
                    ui.painter().hline(
                        ruler_rect.x_range(),
                        ruler_rect.top(),
                        Stroke::new(1.0, Color32::from_rgb(68, 68, 68)),
                    );
                    ui.painter().hline(
                        ruler_rect.x_range(),
                        ruler_rect.bottom(),
                        Stroke::new(1.0, Color32::from_rgb(68, 68, 68)),
                    );

                    // 'L' well box at left
                    let l_box_rect = Rect::from_min_size(
                        Pos2::new(ruler_rect.left() + 8.0, ruler_rect.center().y - 7.0),
                        Vec2::new(14.0, 14.0),
                    );
                    ui.painter().rect_filled(l_box_rect, 2.0, Color32::WHITE);
                    ui.painter().rect_stroke(
                        l_box_rect,
                        2.0,
                        Stroke::new(1.0, Color32::from_rgb(180, 180, 180)),
                        StrokeKind::Inside,
                    );
                    ui.painter().text(
                        l_box_rect.center(),
                        Align2::CENTER_CENTER,
                        "L",
                        FontId::proportional(10.5),
                        Color32::BLACK,
                    );

                    // Scale calculations (8.5 inch screenplay page width)
                    let x0 = ruler_rect.left() + 28.0;
                    let scale = (ruler_rect.width() - 40.0) / 8.5;

                    // Tick marks
                    for eighth in 0..=(8 * 8) {
                        let inch_val = eighth as f32 / 8.0;
                        if inch_val > 8.0 {
                            break;
                        }
                        let tx = x0 + inch_val * scale;
                        let is_integer = eighth % 8 == 0;
                        let is_half = eighth % 4 == 0;
                        let is_quarter = eighth % 2 == 0;

                        if is_integer && eighth > 0 && eighth < 64 {
                            // Integer inch number drawn below
                        } else if is_half {
                            ui.painter().vline(
                                tx,
                                (ruler_rect.center().y - 3.0)..=(ruler_rect.center().y + 3.0),
                                Stroke::new(1.0, Color32::from_rgb(160, 160, 160)),
                            );
                        } else if is_quarter {
                            ui.painter().vline(
                                tx,
                                (ruler_rect.center().y - 2.0)..=(ruler_rect.center().y + 2.0),
                                Stroke::new(1.0, Color32::from_rgb(140, 140, 140)),
                            );
                        } else {
                            ui.painter().vline(
                                tx,
                                (ruler_rect.center().y - 1.0)..=(ruler_rect.center().y + 1.0),
                                Stroke::new(1.0, Color32::from_rgb(120, 120, 120)),
                            );
                        }
                    }

                    // Inch numbers 1..=7
                    for inch in 1..=7 {
                        let nx = x0 + inch as f32 * scale;
                        ui.painter().text(
                            Pos2::new(nx, ruler_rect.center().y),
                            Align2::CENTER_CENTER,
                            inch.to_string(),
                            FontId::proportional(11.0),
                            Color32::from_rgb(200, 200, 200),
                        );
                    }

                    // Ruler Screenplay Markers:
                    // 1. Hourglass Marker at 1.25" (Left Indent)
                    let xm = x0 + 1.25 * scale;
                    let top_tri = [
                        Pos2::new(xm - 3.5, ruler_rect.top() + 2.0),
                        Pos2::new(xm + 3.5, ruler_rect.top() + 2.0),
                        Pos2::new(xm, ruler_rect.top() + 7.0),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(
                        top_tri.to_vec(),
                        Color32::WHITE,
                        Stroke::NONE,
                    ));

                    let bot_tri = [
                        Pos2::new(xm, ruler_rect.bottom() - 8.0),
                        Pos2::new(xm - 3.5, ruler_rect.bottom() - 4.0),
                        Pos2::new(xm + 3.5, ruler_rect.bottom() - 4.0),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(
                        bot_tri.to_vec(),
                        Color32::WHITE,
                        Stroke::NONE,
                    ));

                    let base_rect = Rect::from_min_max(
                        Pos2::new(xm - 3.5, ruler_rect.bottom() - 4.0),
                        Pos2::new(xm + 3.5, ruler_rect.bottom() - 1.5),
                    );
                    ui.painter().rect_filled(base_rect, 0.0, Color32::WHITE);

                    // 2. Center Tab Stop Marker at 4.5" (Inverted T)
                    let xc = x0 + 4.5 * scale;
                    ui.painter().vline(
                        xc,
                        (ruler_rect.bottom() - 10.0)..=(ruler_rect.bottom() - 2.0),
                        Stroke::new(1.5, Color32::WHITE),
                    );
                    ui.painter().hline(
                        (xc - 4.0)..=(xc + 4.0),
                        ruler_rect.bottom() - 2.0,
                        Stroke::new(1.5, Color32::WHITE),
                    );

                    // 3. Right Tab Stop Marker at 7.25" (Vertical + left foot)
                    let xr = x0 + 7.25 * scale;
                    ui.painter().vline(
                        xr,
                        (ruler_rect.bottom() - 10.0)..=(ruler_rect.bottom() - 2.0),
                        Stroke::new(1.5, Color32::WHITE),
                    );
                    ui.painter().hline(
                        (xr - 4.0)..=xr,
                        ruler_rect.bottom() - 2.0,
                        Stroke::new(1.5, Color32::WHITE),
                    );

                    // 4. Right Margin Marker at 7.5" (Upward triangle)
                    let xrm = x0 + 7.5 * scale;
                    let rm_tri = [
                        Pos2::new(xrm, ruler_rect.bottom() - 9.0),
                        Pos2::new(xrm - 3.5, ruler_rect.bottom() - 2.0),
                        Pos2::new(xrm + 3.5, ruler_rect.bottom() - 2.0),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(
                        rm_tri.to_vec(),
                        Color32::WHITE,
                        Stroke::NONE,
                    ));

                    // WYSIWYG Editor Canvas
                    let canvas_rect = Rect::from_min_max(
                        Pos2::new(container_rect.left() + 8.0, container_rect.top() + 64.0),
                        Pos2::new(container_rect.right() - 8.0, container_rect.bottom() - 8.0),
                    );

                    let canvas_resp = ui.interact(
                        canvas_rect,
                        egui::Id::unique("hf-editor-canvas"),
                        Sense::click(),
                    );

                    ui.painter()
                        .rect_filled(canvas_rect, 0.0, Color32::from_rgb(68, 69, 69));
                    ui.painter().rect_stroke(
                        canvas_rect,
                        0.0,
                        Stroke::new(1.0, Color32::from_rgb(46, 46, 46)),
                        StrokeKind::Inside,
                    );

                    // Right scrollbar track simulation matching screenshot
                    let sb_rect = Rect::from_min_max(
                        Pos2::new(canvas_rect.right() - 14.0, canvas_rect.top() + 1.0),
                        Pos2::new(canvas_rect.right() - 1.0, canvas_rect.bottom() - 1.0),
                    );
                    ui.painter()
                        .rect_filled(sb_rect, 0.0, Color32::from_rgb(56, 56, 56));
                    let sb_thumb = Rect::from_min_max(
                        Pos2::new(sb_rect.left() + 1.0, sb_rect.top() + 4.0),
                        Pos2::new(sb_rect.right() - 1.0, sb_rect.bottom() - 4.0),
                    );
                    ui.painter()
                        .rect_filled(sb_thumb, 2.0, Color32::from_rgb(88, 88, 88));

                    // Text / Token drawing in the 3 zones
                    let line_y = canvas_rect.top() + 8.0;
                    let token_font = FontId::proportional(12.0);
                    let text_font = FontId::monospace(12.5);

                    let left_origin = x0 + 1.25 * scale;
                    let center_origin = x0 + 4.5 * scale;
                    let right_origin = x0 + 7.25 * scale;

                    let (w_left, widths_left) =
                        measure_items(&zones[0], &token_font, &text_font, ui);
                    let (w_center, widths_center) =
                        measure_items(&zones[1], &token_font, &text_font, ui);
                    let (w_right, widths_right) =
                        measure_items(&zones[2], &token_font, &text_font, ui);

                    let start_left = left_origin;
                    let start_center = center_origin - w_center * 0.5;
                    let start_right = right_origin - w_right;

                    // Draw items
                    draw_zone_items(
                        ui,
                        start_left,
                        line_y,
                        &zones[0],
                        &widths_left,
                        &token_font,
                        &text_font,
                    );
                    draw_zone_items(
                        ui,
                        start_center,
                        line_y,
                        &zones[1],
                        &widths_center,
                        &token_font,
                        &text_font,
                    );
                    draw_zone_items(
                        ui,
                        start_right,
                        line_y,
                        &zones[2],
                        &widths_right,
                        &token_font,
                        &text_font,
                    );

                    // Control rects for testing each zone
                    let r_left_zone = Rect::from_min_size(
                        Pos2::new(left_origin, line_y),
                        Vec2::new(w_left.max(40.0), 20.0),
                    );
                    let r_center_zone = Rect::from_min_size(
                        Pos2::new(start_center, line_y),
                        Vec2::new(w_center.max(40.0), 20.0),
                    );
                    let r_right_zone = Rect::from_min_size(
                        Pos2::new(start_right, line_y),
                        Vec2::new(w_right.max(40.0), 20.0),
                    );
                    self.control_rects
                        .insert("Header Canvas Left".into(), r_left_zone);
                    self.control_rects
                        .insert("Header Canvas Center".into(), r_center_zone);
                    self.control_rects
                        .insert("Header Canvas Right".into(), r_right_zone);

                    // Blinking cursor in active zone
                    let show_cursor = (ui.input(|i| i.time) * 2.0).fract() < 0.5;
                    if show_cursor {
                        let cursor_x = match self.header_footer_zone {
                            0 => start_left + w_left,
                            1 => start_center + w_center,
                            _ => start_right + w_right,
                        };
                        ui.painter().vline(
                            cursor_x + 2.0,
                            line_y..=(line_y + 18.0),
                            Stroke::new(1.5, Color32::WHITE),
                        );
                    }

                    // Interactivity: clicking anywhere sets active zone
                    if canvas_resp.clicked()
                        && let Some(pos) = canvas_resp.interact_pointer_pos()
                    {
                        if pos.x < center_origin - 100.0 {
                            self.header_footer_zone = 0;
                        } else if pos.x < right_origin - 100.0 {
                            self.header_footer_zone = 1;
                        } else {
                            self.header_footer_zone = 2;
                        }
                    }

                    // Keyboard handling for typing and deleting
                    let mut changed = false;
                    let active = self.header_footer_zone.min(2);
                    let events = ui.input(|i| i.events.clone());
                    for ev in events {
                        match ev {
                            Event::Key {
                                key: Key::Tab,
                                pressed: true,
                                ..
                            } => {
                                self.header_footer_zone = (self.header_footer_zone + 1) % 3;
                            }
                            Event::Key {
                                key: Key::Backspace,
                                pressed: true,
                                ..
                            } => {
                                if let Some(last) = zones[active].last_mut() {
                                    match last {
                                        ZoneItem::Token(_) => {
                                            zones[active].pop();
                                            changed = true;
                                        }
                                        ZoneItem::Text(s) => {
                                            s.pop();
                                            if s.is_empty() {
                                                zones[active].pop();
                                            }
                                            changed = true;
                                        }
                                    }
                                }
                            }
                            Event::Text(t)
                                if !t.is_empty() && t.chars().all(|c| !c.is_control()) =>
                            {
                                if let Some(ZoneItem::Text(s)) = zones[active].last_mut() {
                                    s.push_str(&t);
                                } else {
                                    zones[active].push(ZoneItem::Text(t));
                                }
                                changed = true;
                            }
                            _ => {}
                        }
                    }

                    if changed {
                        *target = serialize_header_zones(&zones);
                    }
                }

                // Bottom Buttons: Cancel and OK
                let btn_y = modal_rect.bottom() - 36.0;
                let ok_rect = Rect::from_min_size(
                    Pos2::new(modal_rect.right() - 14.0 - 74.0, btn_y),
                    Vec2::new(74.0, 24.0),
                );
                let ok_resp = ui.interact(ok_rect, egui::Id::unique("hf-ok-btn"), Sense::click());
                self.control_rects
                    .insert("Header/Footer OK".into(), ok_rect);

                let ok_bg = if ok_resp.hovered() {
                    Color32::from_rgb(84, 185, 52)
                } else {
                    Color32::from_rgb(72, 168, 42)
                };
                ui.painter().rect_filled(ok_rect, 5.0, ok_bg);
                ui.painter().rect_stroke(
                    ok_rect,
                    5.0,
                    Stroke::new(1.0, Color32::from_rgb(86, 188, 54)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    ok_rect.center(),
                    Align2::CENTER_CENTER,
                    "OK",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );

                let cancel_rect = Rect::from_min_size(
                    Pos2::new(ok_rect.left() - 10.0 - 72.0, btn_y),
                    Vec2::new(72.0, 24.0),
                );
                let cancel_resp = ui.interact(
                    cancel_rect,
                    egui::Id::unique("hf-cancel-btn"),
                    Sense::click(),
                );
                self.control_rects
                    .insert("Header/Footer Cancel".into(), cancel_rect);

                let cancel_bg = if cancel_resp.hovered() {
                    Color32::from_rgb(102, 102, 102)
                } else {
                    Color32::from_rgb(88, 88, 88)
                };
                ui.painter().rect_filled(cancel_rect, 5.0, cancel_bg);
                ui.painter().rect_stroke(
                    cancel_rect,
                    5.0,
                    Stroke::new(1.0, Color32::from_rgb(100, 100, 100)),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    cancel_rect.center(),
                    Align2::CENTER_CENTER,
                    "Cancel",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );

                if ok_resp.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    apply = true;
                }
                if cancel_resp.clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
            });

        if apply {
            self.command(scrupulous_studio_engine::Command::SetHeaderFooterSettings { settings });
            self.header_footer_settings = None;
        } else if cancel || modal.should_close() {
            self.header_footer_settings = None;
        } else {
            self.header_footer_settings = Some(settings);
        }
    }
}

fn measure_items(
    items: &[ZoneItem],
    token_font: &FontId,
    text_font: &FontId,
    ui: &egui::Ui,
) -> (f32, Vec<f32>) {
    let mut widths = Vec::with_capacity(items.len());
    let mut total = 0.0f32;
    for item in items {
        let w = match item {
            ZoneItem::Token(t) => {
                let tw = ui
                    .painter()
                    .layout_no_wrap(t.display_label().into(), token_font.clone(), Color32::BLACK)
                    .size()
                    .x;
                tw + 12.0 // 6px padding on each side
            }
            ZoneItem::Text(s) => {
                ui.painter()
                    .layout_no_wrap(s.clone(), text_font.clone(), Color32::WHITE)
                    .size()
                    .x
            }
        };
        widths.push(w);
        total += w;
    }
    (total, widths)
}

fn draw_zone_items(
    ui: &mut egui::Ui,
    mut cur_x: f32,
    y: f32,
    items: &[ZoneItem],
    widths: &[f32],
    token_font: &FontId,
    text_font: &FontId,
) {
    for (i, item) in items.iter().enumerate() {
        let w = widths.get(i).copied().unwrap_or(0.0);
        match item {
            ZoneItem::Token(t) => {
                let pill_rect = Rect::from_min_size(Pos2::new(cur_x, y), Vec2::new(w, 18.0));
                ui.painter().rect_filled(pill_rect, 0.0, Color32::WHITE);
                ui.painter().rect_stroke(
                    pill_rect,
                    0.0,
                    Stroke::new(1.0, Color32::BLACK),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    t.display_label(),
                    token_font.clone(),
                    Color32::BLACK,
                );
            }
            ZoneItem::Text(s) => {
                ui.painter().text(
                    Pos2::new(cur_x, y + 9.0),
                    Align2::LEFT_CENTER,
                    s,
                    text_font.clone(),
                    Color32::WHITE,
                );
            }
        }
        cur_x += w;
    }
}

fn draw_custom_checkbox(
    ui: &mut egui::Ui,
    pos: Pos2,
    checked: &mut bool,
    label: &str,
    enabled: bool,
) -> Rect {
    let box_size = 15.0;
    let box_rect = Rect::from_min_size(pos, Vec2::new(box_size, box_size));

    let label_font = FontId::proportional(13.0);
    let label_w = ui
        .painter()
        .layout_no_wrap(label.into(), label_font.clone(), Color32::WHITE)
        .size()
        .x;
    let full_rect = Rect::from_min_size(pos, Vec2::new(box_size + 8.0 + label_w, box_size + 4.0));

    let resp = ui.interact(
        full_rect,
        egui::Id::unique(format!("hf-chk-{label}")),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    if enabled && resp.clicked() {
        *checked = !*checked;
    }

    if enabled {
        if *checked {
            ui.painter()
                .rect_filled(box_rect, 3.0, Color32::from_rgb(74, 170, 45));
            ui.painter().rect_stroke(
                box_rect,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(60, 150, 35)),
                StrokeKind::Inside,
            );
            // White checkmark
            let p1 = Pos2::new(box_rect.left() + 3.5, box_rect.top() + 7.5);
            let p2 = Pos2::new(box_rect.left() + 6.0, box_rect.top() + 10.5);
            let p3 = Pos2::new(box_rect.left() + 11.5, box_rect.top() + 4.0);
            ui.painter()
                .line_segment([p1, p2], Stroke::new(1.8, Color32::WHITE));
            ui.painter()
                .line_segment([p2, p3], Stroke::new(1.8, Color32::WHITE));
        } else {
            ui.painter()
                .rect_filled(box_rect, 3.0, Color32::from_rgb(45, 45, 45));
            ui.painter().rect_stroke(
                box_rect,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(80, 80, 80)),
                StrokeKind::Inside,
            );
        }
        ui.painter().text(
            Pos2::new(box_rect.right() + 8.0, box_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            label_font,
            Color32::from_rgb(222, 222, 222),
        );
    } else {
        // Disabled
        if *checked {
            ui.painter()
                .rect_filled(box_rect, 3.0, Color32::from_rgb(55, 55, 55));
            ui.painter().rect_stroke(
                box_rect,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(68, 68, 68)),
                StrokeKind::Inside,
            );
            let p1 = Pos2::new(box_rect.left() + 3.5, box_rect.top() + 7.5);
            let p2 = Pos2::new(box_rect.left() + 6.0, box_rect.top() + 10.5);
            let p3 = Pos2::new(box_rect.left() + 11.5, box_rect.top() + 4.0);
            ui.painter()
                .line_segment([p1, p2], Stroke::new(1.8, Color32::from_rgb(110, 110, 110)));
            ui.painter()
                .line_segment([p2, p3], Stroke::new(1.8, Color32::from_rgb(110, 110, 110)));
        } else {
            ui.painter()
                .rect_filled(box_rect, 3.0, Color32::from_rgb(38, 38, 38));
            ui.painter().rect_stroke(
                box_rect,
                3.0,
                Stroke::new(1.0, Color32::from_rgb(60, 60, 60)),
                StrokeKind::Inside,
            );
        }
        ui.painter().text(
            Pos2::new(box_rect.right() + 8.0, box_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            label_font,
            Color32::from_rgb(95, 95, 95),
        );
    }

    full_rect
}
