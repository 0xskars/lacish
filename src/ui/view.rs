mod detail;

use super::{App, Form, Mode, display};
use crate::library::{COLORS, Entry, labels};
use fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Stylize},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};
use tui_input::Input;
use unicode_width::UnicodeWidthStr;

const BG: Color = Color::Rgb(23, 25, 30);
const PANEL: Color = Color::Rgb(29, 32, 37);
const FG: Color = Color::Rgb(235, 238, 243);
const DIM: Color = Color::Rgb(163, 170, 184);
const RULE: Color = Color::Rgb(72, 73, 68);
const FOCUS: Color = Color::Rgb(52, 46, 39);
const AMBER: Color = Color::Rgb(242, 188, 120);
const PALETTE: [Color; 6] = [
    AMBER,
    Color::Rgb(116, 220, 180),
    Color::Rgb(121, 197, 255),
    Color::Rgb(197, 164, 255),
    Color::Rgb(255, 148, 182),
    Color::Rgb(255, 154, 125),
];

fn tint(key: &str, color: &str) -> Color {
    let index = COLORS
        .iter()
        .position(|&name| name == color)
        .unwrap_or_else(|| {
            // Stable across processes, unlike the standard randomized map hasher.
            key.bytes()
                .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())) as usize
                % PALETTE.len()
        });
    PALETTE[index]
}

fn project(e: &Entry) -> Color {
    tint(&e.cwd, &e.project_color)
}

fn tags(text: &str) -> Line<'_> {
    let mut line = Line::default();
    for (label, color) in labels(text) {
        if !line.spans.is_empty() {
            line.push_span(" ");
        }
        line.push_span(format!("#{label}").fg(tint(label, color.unwrap_or_default())));
    }
    line
}

fn row(x: u16, y: u16, width: u16) -> Rect {
    Rect::new(x, y, width, 1)
}
fn rule(f: &mut Frame, x: u16, y: u16, width: u16) {
    f.render_widget("─".repeat(width as usize).fg(RULE), row(x, y, width));
}

pub(super) fn fits(area: Rect) -> bool {
    area.width >= 52 && area.height >= 17
}

pub(super) fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::default().bg(BG).fg(FG), area);
    if !fits(area) {
        f.render_widget(
            Paragraph::new("Resize to at least 52 x 17. Esc to quit.").wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    let wide = area.width >= 100;
    let pad = if wide { 4 } else { 2 };
    let top = if area.height >= 28 { 3 } else { 2 };
    let bottom = area.height - if area.height >= 24 { 4 } else { 3 };
    let body = Rect::new(pad, top + 1, area.width - pad * 2, bottom - top - 1);
    let footer = row(pad, area.height - 2, body.width);
    let title = if app.help {
        "Keyboard help"
    } else {
        match &app.mode {
            Mode::Edit(form) if form.index.is_some() => "Edit reference",
            Mode::Edit(_) => "New reference",
            _ if app.full => "Full preview",
            _ => "Lacish",
        }
    };
    f.render_widget(title.bold(), row(pad, 1, body.width));
    rule(f, pad, top, body.width);
    rule(f, pad, bottom, body.width);
    if app.help {
        help(f, body, footer);
        return;
    }
    if !app.notice.is_empty() {
        f.render_widget(app.notice.as_str().fg(AMBER), row(pad, top, body.width));
    }
    if let Mode::Edit(form) = &app.mode {
        edit(f, body, footer, form);
        return;
    }
    let selected = app.hits.get(app.selected).copied();
    if let Some(index) = selected.filter(|_| app.full) {
        detail::full(f, body, &app.entries[index], &mut app.scroll);
    } else if area.width >= 80 && area.height >= 24 {
        let mid = if wide {
            (u32::from(area.width) * 43 / 100) as u16
        } else {
            area.width * 45 / 100
        };
        let left = Rect::new(pad, body.y, mid - pad * 2, body.height);
        let right = Rect::new(mid + 1, body.y, body.right() - mid - 1, body.height);
        for y in body.y..bottom {
            f.render_widget("│".fg(RULE), row(mid, y, 1));
        }
        f.render_widget(Block::default().bg(PANEL), right);
        results(f, left, app, false);
        let content = Rect::new(mid + pad, right.y, right.width - pad - 1, right.height);
        if let Some(i) = selected {
            detail::panel(f, content, &app.entries[i], &app.directories[i]);
        } else {
            let prompt = if app.entries.is_empty() {
                "Ctrl+N   Add your first reference"
            } else {
                "Esc   Clear the search"
            };
            f.render_widget(
                prompt.fg(AMBER),
                row(content.x, content.y + 1, content.width),
            );
        }
    } else {
        let rows = (body.height / 2).min(body.height - 6);
        results(
            f,
            Rect {
                height: rows,
                ..body
            },
            app,
            true,
        );
        if let Some(i) = selected {
            let detail = Rect::new(pad, body.y + rows, body.width, body.height - rows);
            detail::stacked(f, detail, &app.entries[i], &app.directories[i]);
        }
    }
    if matches!(app.mode, Mode::Delete) {
        f.render_widget(
            "Remove selected reference?  y yes / other no"
                .fg(AMBER)
                .bold(),
            footer,
        );
    } else {
        shortcuts(f, footer, wide);
    }
}

fn shortcuts(f: &mut Frame, area: Rect, wide: bool) {
    let gap = if wide { "    " } else { "  " };
    let mut line = Line::default();
    for (key, action) in [
        ("Enter", "Run"),
        ("↑↓", "Select"),
        ("Ctrl+E", "Edit"),
        ("Esc", "Close"),
    ] {
        if area.width < 58 && key == "Ctrl+E" {
            continue;
        }
        line.push_span(key.fg(AMBER).bold());
        line.push_span(format!(" {action}{gap}"));
    }
    f.render_widget(line, area);
    f.render_widget(
        Line::from(vec!["F1".fg(AMBER).bold(), " Help".fg(DIM)]).right_aligned(),
        area,
    );
}

fn input(f: &mut Frame, area: Rect, field: &Input, active: bool) {
    let shown;
    let field = if field.value().contains('\n') {
        shown = Input::new(field.value().replace('\n', "↵")).with_cursor(field.cursor());
        &shown
    } else {
        field
    };
    let scroll = field.visual_scroll((area.width - 1) as usize);
    f.render_widget(
        Paragraph::new(field.value())
            .bold()
            .scroll((0, scroll as u16)),
        area,
    );
    if active {
        let x = field.visual_cursor().saturating_sub(scroll) as u16;
        f.set_cursor_position((area.x + x.min(area.width - 1), area.y));
    }
}

fn highlight<'a>(matcher: &SkimMatcherV2, name: &'a str, query: &str) -> Line<'a> {
    let mut positions: Vec<_> = query
        .split_whitespace()
        .filter_map(|term| matcher.fuzzy_indices(name, term))
        .flat_map(|(_, indices)| indices)
        .collect();
    if positions.is_empty() {
        return Line::from(name);
    }
    positions.sort_unstable();
    let mut line = Line::default();
    let mut start = 0;
    let mut marked = false;
    for (i, (offset, _)) in name.char_indices().enumerate() {
        let hit = positions.binary_search(&i).is_ok();
        if hit != marked {
            if offset > start {
                let s = &name[start..offset];
                line.push_span(if marked {
                    s.fg(AMBER).bold()
                } else {
                    Span::raw(s)
                });
            }
            start = offset;
            marked = hit;
        }
    }
    let s = &name[start..];
    line.push_span(if marked {
        s.fg(AMBER).bold()
    } else {
        Span::raw(s)
    });
    line
}

fn results(f: &mut Frame, area: Rect, app: &App, stacked: bool) {
    let x = area.x;
    let y = area.y + u16::from(!stacked);
    let count = format!("{} of {}", app.hits.len(), app.entries.len());
    f.render_widget("Search".fg(DIM), row(x, y, 8));
    input(
        f,
        row(
            x + 9,
            y,
            area.width.saturating_sub(10 + count.len() as u16).max(1),
        ),
        &app.query,
        matches!(app.mode, Mode::Browse),
    );
    let count_width = count.len() as u16;
    f.render_widget(
        count.fg(DIM),
        row(area.right() - count_width, y, count_width),
    );
    let header = y + if stacked { 1 } else { 3 };
    let first = header + if stacked { 1 } else { 2 };
    let rows = (area.bottom() - first) as usize;
    let start = app.selected.saturating_sub(rows - 1);
    let visible = &app.hits[start..(start + rows).min(app.hits.len())];
    let max_target = area.width / 2;
    let target = visible
        .iter()
        .map(|&i| {
            let p = &app.entries[i].project;
            app.directories[i].width() + p.width() + usize::from(!p.is_empty())
        })
        .max()
        .unwrap_or(8)
        .clamp(8, max_target as usize) as u16;
    let col = area.right() - target;
    if !stacked {
        rule(f, x, header - 1, area.width);
    }
    f.render_widget("SCRIPT".fg(DIM).bold(), row(x + 2, header, 8));
    f.render_widget("RUN IN".fg(DIM).bold(), row(col, header, target));
    if visible.is_empty() {
        let message = if app.entries.is_empty() {
            "No saved scripts. Ctrl+N adds one; Esc quits."
        } else {
            "No matches. Esc clears search."
        };
        f.render_widget(message, row(x, first, area.width));
    }
    let matcher = SkimMatcherV2::default().ignore_case();
    for (n, &i) in visible.iter().enumerate() {
        let entry = &app.entries[i];
        let active = start + n == app.selected;
        let y = first + n as u16;
        if active {
            f.render_widget(Block::default().bg(FOCUS).bold(), row(x, y, area.width + 1));
            if app.monochrome {
                f.render_widget(">".bold(), row(x, y, 1));
            } else {
                f.render_widget(Block::default().bg(AMBER), row(x, y, 1));
            }
        }
        let size = col - x - 3;
        let name = display::clip(&entry.name, size as usize);
        f.render_widget(
            highlight(&matcher, &name, app.query.value()),
            row(x + 2, y, size),
        );
        let color = project(entry);
        let dir = &app.directories[i];
        let mut target_line = Line::default();
        let mut room = target as usize;
        if !entry.project.is_empty() {
            let name = display::clip(&entry.project, room.saturating_sub(dir.width() + 1).max(4));
            room -= name.width() + 1;
            target_line.push_span(Span::raw(name).fg(color).bold());
            target_line.push_span(" ");
        }
        if dir.width() > room {
            let id = format!("·{}", i + 1);
            target_line.push_span(
                Span::raw(display::clip(dir, room.saturating_sub(id.width()))).fg(color),
            );
            target_line.push_span(id.fg(DIM));
        } else {
            target_line.push_span(dir.as_str().fg(color));
        }
        f.render_widget(target_line, row(col, y, target));
    }
}

fn edit(f: &mut Frame, area: Rect, footer: Rect, form: &Form) {
    let fields = [
        ("Name", "What do you use this script for?"),
        ("Script", "Original file path, without quotes."),
        ("Run in", "Working directory for the script."),
        ("Interpreter", "One program, or blank for direct execution."),
        ("Arguments", "Example: --month 'June 2026'. No expansion."),
        ("Description", "Optional search terms."),
        ("Labels", "Comma-separated: finance:mint,audit:rose"),
        ("Project", "Shared by entries in this working directory."),
        ("Color", "Project color; blank chooses automatically."),
        ("Notes", "F2 inserts a line break. Ctrl+U clears notes."),
    ];
    let step = if area.height >= 22 { 2 } else { 1 };
    for (i, (label, _)) in fields.iter().enumerate() {
        let active = i == form.focus;
        let y = area.y + i as u16 * step;
        if active {
            f.render_widget(Block::default().bg(FOCUS), row(area.x, y, area.width));
        }
        f.render_widget(
            label.fg(if active { AMBER } else { DIM }),
            row(area.x, y, 13),
        );
        input(
            f,
            row(area.x + 14, y, area.width - 14),
            &form.fields[i],
            active,
        );
    }
    let palette = matches!(form.focus, 6 | 8);
    if !palette || area.height > 11 {
        f.render_widget(
            fields[form.focus].1.fg(DIM),
            row(area.x, area.bottom() - 1 - u16::from(palette), area.width),
        );
    }
    if palette {
        let line = Line::from(
            COLORS
                .iter()
                .zip(PALETTE)
                .map(|(s, c)| format!("{s}  ").fg(c).bold())
                .collect::<Vec<_>>(),
        );
        f.render_widget(line, row(area.x, area.bottom() - 1, area.width));
    }
    f.render_widget(
        "Tab move   Ctrl+U clear   Ctrl+S save   Esc back".fg(AMBER),
        footer,
    );
}

fn help(f: &mut Frame, area: Rect, footer: Rect) {
    let hints = [
        ("Type", "Search script, project, label, notes"),
        ("↑ / ↓", "Select a reference"),
        ("Enter", "Run or repair missing paths"),
        ("Tab", "Full paths, exact command and notes"),
        ("PgUp / PgDn", "Scroll full preview"),
        ("Ctrl+N / E", "New / edit reference"),
        ("Ctrl+L / P", "Labels / project and color"),
        ("Ctrl+O", "Edit notes; F2 adds a line break"),
        ("Ctrl+D / R", "Delete / reload library"),
        ("Ctrl+U / S", "Clear field / save form"),
        ("Esc / Ctrl+C", "Clear or back / quit"),
    ];
    for (n, (key, action)) in hints.into_iter().enumerate() {
        f.render_widget(
            Line::from(vec![format!("{key:<14}").fg(AMBER).bold(), action.into()]),
            row(area.x, area.y + n as u16, area.width),
        );
    }
    f.render_widget("F1 or Esc   Back".fg(AMBER), footer);
}
