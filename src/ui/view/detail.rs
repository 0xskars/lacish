use super::{
    AMBER, DIM, Entry, Frame, Line, Rect, Span, Stylize, display, project, row, rule, tags,
};
use unicode_width::UnicodeWidthStr;

fn status(f: &mut Frame, area: Rect, e: &Entry, wide: bool) {
    if let Err(err) = e.check_paths() {
        f.render_widget(format!("Enter to repair: {err}").light_red(), area);
    } else {
        let hint = if wide {
            "  Absolute paths and exact command"
        } else {
            "  Full paths and command"
        };
        f.render_widget(Line::from(vec!["Tab".fg(AMBER).bold(), hint.fg(DIM)]), area);
    }
}

fn arguments(e: &Entry) -> String {
    match e.args.as_slice() {
        [] => "—".into(),
        [arg] if !arg.is_empty() => arg.clone(),
        args => shell_words::join(args),
    }
}

fn identity(e: &Entry, directory: &str, width: usize) -> Line<'static> {
    let mut line = Line::default();
    let color = project(e);
    if !e.project.is_empty() {
        line.push_span(
            display::clip(
                &e.project,
                (width / 2).min(width.saturating_sub(directory.width() + 3).max(5)),
            )
            .into_owned()
            .fg(color)
            .bold(),
        );
        line.push_span("   ");
    }
    let rest = width.saturating_sub(line.width());
    line.push_span(display::clip(directory, rest).into_owned().fg(color).bold());
    line
}

fn note(f: &mut Frame, area: Rect, e: &Entry) {
    let (key, value) = if !e.notes.is_empty() {
        ("Notes  ", &e.notes)
    } else {
        ("About  ", &e.description)
    };
    if value.is_empty() {
        return;
    }
    let text = value.replace('\n', " / ");
    let value = display::clip(&text, area.width as usize - key.len());
    f.render_widget(Line::from(vec![key.fg(DIM), Span::raw(value)]), area);
}

fn command(f: &mut Frame, area: Rect, e: &Entry) {
    let lines = display::command(e, area.width as usize);
    for (n, line) in lines.iter().take(area.height as usize).enumerate() {
        let more = n + 1 == area.height as usize && lines.len() > n + 1;
        let text = display::clip(line, area.width as usize - usize::from(more));
        let mut spans = Line::default();
        if let Some(tail) = text.strip_prefix("$ ") {
            spans.push_span("$ ".fg(AMBER).bold());
            spans.push_span(tail);
        } else {
            spans.push_span(text.as_ref());
        }
        if more {
            spans.push_span("…".fg(AMBER));
        }
        f.render_widget(spans, row(area.x, area.y + n as u16, area.width));
    }
}

pub(super) fn panel(f: &mut Frame, area: Rect, e: &Entry, directory: &str) {
    let (x, y, w) = (area.x, area.y, area.width);
    let roomy = area.height >= 21;
    let at = |dy| row(x, y + dy, w);
    let labels = tags(&e.tags);
    let tag_width = labels.width().min(w as usize / 2) as u16;
    let name_width = w.saturating_sub(tag_width + 2);
    f.render_widget(
        Span::raw(display::clip(&e.name, name_width as usize)).bold(),
        row(x, y + 1, name_width),
    );
    f.render_widget(
        labels.right_aligned(),
        row(area.right() - tag_width, y + 1, tag_width),
    );
    rule(f, x, y + 3, w);
    f.render_widget("WORKING DIRECTORY".fg(DIM).bold(), at(4));
    f.render_widget(identity(e, directory, w as usize), at(5));
    let interpreter = if e.interpreter.is_empty() {
        "Direct"
    } else {
        &e.interpreter
    };
    let args = arguments(e);
    for (dy, label, value) in [
        (7, "Interpreter", interpreter),
        (
            if roomy { 11 } else { 10 },
            if e.args.len() == 1 {
                "Argument"
            } else {
                "Arguments"
            },
            args.as_str(),
        ),
    ] {
        f.render_widget(label.fg(DIM), row(x, y + dy, 14));
        f.render_widget(
            Span::raw(display::clip(value, (w - 15) as usize)).bold(),
            row(x + 15, y + dy, w - 15),
        );
    }
    let path = display::suffix(&e.script, 3);
    let inline = roomy && path.width() + 15 <= w as usize;
    f.render_widget("Script".fg(DIM), at(if inline { 9 } else { 8 }));
    let offset = if inline { 15 } else { 0 };
    let path = display::clip(&path, (w - offset) as usize);
    let split = path.rfind('/').map_or(0, |i| i + 1);
    f.render_widget(
        Line::from(vec![path[..split].fg(DIM), path[split..].bold()]),
        row(x + offset, y + 9, w - offset),
    );
    let sep = if roomy { 13 } else { 11 };
    rule(f, x, y + sep, w);
    f.render_widget("COMMAND".fg(DIM).bold(), at(sep + 1));
    let start = y + sep + if roomy { 3 } else { 2 };
    let hint = area.bottom() - if roomy { 2 } else { 1 };
    command(f, Rect::new(x, start, w + 1, hint - start - 1), e);
    note(f, row(x, hint - 1, w), e);
    status(f, row(x, hint, w), e, roomy);
}

pub(super) fn stacked(f: &mut Frame, area: Rect, e: &Entry, directory: &str) {
    let (x, y, w) = (area.x, area.y, area.width);
    rule(f, x, y, w);
    let labels = tags(&e.tags);
    let tag_width = labels.width().min(w as usize / 3) as u16;
    let name_width = w - tag_width - u16::from(tag_width != 0);
    f.render_widget(
        identity(e, directory, name_width as usize),
        row(x, y + 1, name_width),
    );
    f.render_widget(
        labels.right_aligned(),
        row(area.right() - tag_width, y + 1, tag_width),
    );
    command(f, Rect::new(x, y + 2, w, area.height - 4), e);
    note(f, row(x, area.bottom() - 2, w), e);
    status(f, row(x, area.bottom() - 1, w), e, false);
}

pub(super) fn full(f: &mut Frame, area: Rect, e: &Entry, scroll: &mut usize) {
    let command = e.preview();
    let mut lines = Vec::new();
    for (label, value) in [
        ("Reference", e.name.as_str()),
        ("Project", &e.project),
        ("Working directory", &e.cwd),
        ("Script", &e.script),
        ("Exact command", &command),
        ("Labels", &e.tags),
        ("Notes", &e.notes),
        ("Description", &e.description),
    ] {
        if value.is_empty() {
            continue;
        }
        lines.push(Line::from(label.fg(AMBER).bold()));
        for part in value.split('\n') {
            lines.extend(
                display::chunks(part, area.width as usize)
                    .into_iter()
                    .map(Line::from),
            );
        }
    }
    if let Err(err) = e.check_paths() {
        lines.insert(0, Line::from(format!("Enter to repair: {err}").light_red()));
    }
    let visible = area.height as usize - 1;
    let overflow = lines.len().saturating_sub(visible);
    *scroll = (*scroll).min(overflow);
    for (n, line) in lines.into_iter().skip(*scroll).take(visible).enumerate() {
        f.render_widget(line, row(area.x, area.y + n as u16, area.width));
    }
    let hint = if overflow == 0 {
        "Tab  Back".into()
    } else {
        format!(
            "Tab  Back   PgUp/Dn  Scroll   {}/{}",
            *scroll + 1,
            overflow + 1
        )
    };
    f.render_widget(hint.fg(DIM), row(area.x, area.bottom() - 1, area.width));
}
