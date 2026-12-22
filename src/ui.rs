mod display;
mod view;

use crate::library::{Entry, Store, search};
use anyhow::{Context, Result};
use crossterm::{
    cursor::Show,
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode as Key, KeyEvent,
        KeyEventKind, KeyModifiers,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};
#[cfg(unix)]
use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
use std::{
    env,
    io::{self, Write},
    process::Command,
};
use tui_input::{Input, InputRequest, backend::crossterm::EventHandler};

struct Screen;

impl Screen {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let guard = Self;
        execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
        Ok(guard)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            Show
        );
    }
}

pub fn open(store: Store) -> Result<()> {
    let mut app = App::new(store)?;
    // The foreground process group receives SIGINT together. Keep Lacish alive;
    // exec resets this caught signal to its default disposition in the child.
    ctrlc::set_handler(|| {})?;
    loop {
        let screen = Screen::enter()?;
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        terminal.clear()?;
        let child = loop {
            let size = terminal
                .draw(|frame| {
                    view::draw(frame, &mut app);
                    if app.monochrome {
                        for cell in &mut frame.buffer_mut().content {
                            cell.fg = ratatui::style::Color::Reset;
                            cell.bg = ratatui::style::Color::Reset;
                        }
                    }
                })?
                .area;
            let event = event::read()?;
            if let Event::Key(key) = event {
                if key.kind == KeyEventKind::Release {
                    continue;
                }
                if control(key, 'c') {
                    return Ok(());
                }
                if !view::fits(size) {
                    if key.code == Key::Esc {
                        return Ok(());
                    }
                    continue;
                }
            }
            match app.handle(event) {
                Ok(Effect::Quit) => return Ok(()),
                Ok(Effect::Run(command)) => break command,
                Ok(Effect::Stay) => (),
                Err(err) => app.notice = format!("{err:#}"),
            }
        };
        drop(terminal);
        drop(screen);
        app.notice = run(child)?;
    }
}

fn run(mut child: Command) -> Result<String> {
    #[cfg(unix)]
    let original = tcgetattr(io::stdin())?;
    let result = child.status();
    #[cfg(unix)]
    tcsetattr(io::stdin(), OptionalActions::Now, &original)?;
    let message = match result {
        Ok(status) => format!("{status}"),
        Err(err) => format!("Could not start {:?}: {err}", child.get_program()),
    };
    print!("\n[lacish] {message}  |  Enter to return ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(message)
}

fn control(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL) && key.code == Key::Char(letter)
}

fn type_into(input: &mut Input, event: &Event) {
    match event {
        Event::Key(key) if control(*key, 'u') => input.reset(),
        Event::Paste(text) => {
            for c in text.chars().filter(|c| !c.is_control()) {
                input.handle(InputRequest::InsertChar(c));
            }
        }
        _ => {
            input.handle_event(event);
        }
    }
}

struct Form {
    index: Option<usize>,
    fields: [Input; 10],
    focus: usize,
}

impl Form {
    fn blank() -> Result<Self> {
        let mut fields = std::array::from_fn(|_| Input::default());
        fields[2] = env::current_dir()?
            .into_os_string()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Working directory must be UTF-8"))?
            .into();
        Ok(Self {
            index: None,
            fields,
            focus: 0,
        })
    }

    fn edit(index: usize, entry: &Entry) -> Self {
        let fields = [
            entry.name.as_str().into(),
            entry.script.as_str().into(),
            entry.cwd.as_str().into(),
            entry.interpreter.as_str().into(),
            shell_words::join(&entry.args).into(),
            entry.description.as_str().into(),
            entry.tags.as_str().into(),
            entry.project.as_str().into(),
            entry.project_color.as_str().into(),
            entry.notes.as_str().into(),
        ];
        Self {
            index: Some(index),
            fields,
            focus: 0,
        }
    }

    fn entry(&self) -> Result<Entry> {
        let [
            name,
            script,
            cwd,
            interpreter,
            args,
            description,
            tags,
            project,
            color,
            notes,
        ] = &self.fields;
        Entry {
            name: name.value().into(),
            script: script.value().into(),
            cwd: cwd.value().into(),
            interpreter: interpreter.value().into(),
            args: shell_words::split(args.value()).context("Unmatched quote in arguments")?,
            description: description.value().into(),
            tags: tags.value().into(),
            project: project.value().trim().into(),
            project_color: color.value().into(),
            notes: notes.value().into(),
        }
        .prepare()
    }
}

enum Mode {
    Browse,
    Edit(Box<Form>),
    Delete,
}
enum Effect {
    Stay,
    Quit,
    Run(Command),
}

struct App {
    store: Store,
    entries: Vec<Entry>,
    query: Input,
    hits: Vec<usize>,
    selected: usize,
    directories: Vec<String>,
    monochrome: bool,
    full: bool,
    help: bool,
    scroll: usize,
    mode: Mode,
    notice: String,
}

impl App {
    fn new(store: Store) -> Result<Self> {
        let entries = store.read()?;
        let hits = search(&entries, "");
        Ok(Self {
            directories: display::directories(&entries),
            monochrome: env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
            full: false,
            help: false,
            store,
            entries,
            hits,
            query: Input::default(),
            selected: 0,
            scroll: 0,
            mode: Mode::Browse,
            notice: String::new(),
        })
    }

    fn refresh(&mut self) {
        self.hits = search(&self.entries, self.query.value());
        self.selected = 0;
        self.scroll = 0;
    }

    fn replace_entries(&mut self, entries: Vec<Entry>) {
        self.directories = display::directories(&entries);
        self.entries = entries;
        self.full = false;
        self.refresh();
    }

    fn handle(&mut self, event: Event) -> Result<Effect> {
        let key = match &event {
            Event::Key(k) => *k,
            Event::Paste(_) => KeyEvent::from(Key::Null),
            _ => return Ok(Effect::Stay),
        };
        if self.help {
            if matches!(key.code, Key::Esc | Key::F(1)) {
                self.help = false;
            }
            return Ok(Effect::Stay);
        }
        if key.code == Key::F(1) && !matches!(self.mode, Mode::Delete) {
            self.help = true;
            return Ok(Effect::Stay);
        }
        self.notice.clear();
        let current = self.hits.get(self.selected).copied();
        match &mut self.mode {
            Mode::Edit(form) => match key.code {
                Key::Esc => self.mode = Mode::Browse,
                Key::Tab | Key::Down | Key::Enter => {
                    form.focus = (form.focus + 1) % form.fields.len()
                }
                Key::BackTab | Key::Up => {
                    form.focus = (form.focus + form.fields.len() - 1) % form.fields.len()
                }
                _ if control(key, 's') => {
                    let entry = form.entry()?;
                    let (entries, index) = self.store.update(Some(&self.entries), |entries| {
                        entry.save(entries, form.index)
                    })?;
                    self.mode = Mode::Browse;
                    self.query.reset();
                    self.replace_entries(entries);
                    self.selected = index;
                    self.notice = "Saved reference".into();
                }
                Key::F(2) if form.focus == 9 => {
                    form.fields[9].handle(InputRequest::InsertChar('\n'));
                }
                Key::Null if form.focus == 9 => {
                    if let Event::Paste(text) = event {
                        for c in text
                            .replace("\r\n", "\n")
                            .chars()
                            .filter(|c| !c.is_control() || *c == '\n')
                        {
                            form.fields[9].handle(InputRequest::InsertChar(c));
                        }
                    }
                }
                _ => type_into(&mut form.fields[form.focus], &event),
            },
            Mode::Delete => {
                if key.code == Key::Char('y') {
                    let (entries, ()) = self.store.update(Some(&self.entries), |entries| {
                        entries.remove(current.unwrap());
                        Ok(())
                    })?;
                    self.replace_entries(entries);
                    self.notice = "Reference removed. Original file untouched.".into();
                }
                self.mode = Mode::Browse;
            }
            Mode::Browse => match key.code {
                Key::Tab | Key::Esc if self.full => {
                    self.full = false;
                    self.scroll = 0;
                }
                Key::Tab if current.is_some() => self.full = true,
                Key::Esc if self.query.value().is_empty() => return Ok(Effect::Quit),
                Key::Esc => {
                    self.query.reset();
                    self.refresh();
                }
                Key::Up | Key::Down => {
                    self.selected = if key.code == Key::Up {
                        self.selected.saturating_sub(1)
                    } else {
                        (self.selected + 1).min(self.hits.len().saturating_sub(1))
                    };
                    self.scroll = 0;
                }
                Key::PageUp => self.scroll = self.scroll.saturating_sub(3),
                Key::PageDown if current.is_some() => {
                    if self.full {
                        self.scroll = self.scroll.saturating_add(3);
                    }
                    self.full = true;
                }
                _ if control(key, 'n') => self.mode = Mode::Edit(Box::new(Form::blank()?)),
                _ if control(key, 'r') => {
                    self.replace_entries(self.store.read()?);
                }
                _ if control(key, 'd') && current.is_some() => self.mode = Mode::Delete,
                _ if ['e', 'l', 'p', 'o'].iter().any(|&c| control(key, c))
                    || key.code == Key::Enter =>
                {
                    if let Some(index) = current {
                        let entry = &self.entries[index];
                        let mut focus = match key.code {
                            Key::Char('l') => 6,
                            Key::Char('p') => 7,
                            Key::Char('o') => 9,
                            _ => 0,
                        };
                        if key.code == Key::Enter {
                            match entry.command() {
                                Ok(child) => return Ok(Effect::Run(child)),
                                Err(err) => {
                                    self.notice = format!("Not run. {err}");
                                    focus = if !std::path::Path::new(&entry.script).is_file() {
                                        1
                                    } else if !std::path::Path::new(&entry.cwd).is_dir() {
                                        2
                                    } else {
                                        3
                                    };
                                }
                            }
                        }
                        let mut form = Form::edit(index, entry);
                        form.focus = focus;
                        self.mode = Mode::Edit(Box::new(form));
                    }
                }
                _ => {
                    self.full = false;
                    type_into(&mut self.query, &event);
                    self.refresh();
                }
            },
        }
        Ok(Effect::Stay)
    }
}
