use anyhow::{Context, Result, ensure};
use clap::Args;
use fuzzy_matcher::{FuzzyMatcher, skim::SkimMatcherV2};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env, fs, io,
    path::{Component, Path, PathBuf},
    process::Command,
};
use tempfile::NamedTempFile;

#[cfg(test)]
mod tests;

#[derive(Args, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Original script file (not copied)
    pub script: String,
    /// Searchable purpose, e.g. "Rekap invoice toko"
    #[arg(short, long)]
    pub name: String,
    /// One program name or path; omit to run an executable directly
    #[arg(short, long, default_value = "")]
    pub interpreter: String,
    /// Working directory for the child process
    #[arg(long, default_value = ".")]
    pub cwd: String,
    #[arg(short, long, default_value = "")]
    pub description: String,
    /// Comma-separated labels, optionally name:color (e.g. finance:mint,local)
    #[arg(short, long, default_value = "")]
    pub tags: String,
    /// Shared display name for this working directory
    #[serde(default)]
    #[arg(long, default_value = "")]
    pub project: String,
    /// Project accent: amber, mint, sky, lilac, rose or coral (default: automatic)
    #[serde(default)]
    #[arg(long, default_value = "")]
    pub project_color: String,
    /// Searchable notes, never passed to the script
    #[serde(default)]
    #[arg(long, default_value = "")]
    pub notes: String,
    /// Literal script arguments following --
    #[arg(last = true)]
    pub args: Vec<String>,
}

pub const COLORS: [&str; 6] = ["amber", "mint", "sky", "lilac", "rose", "coral"];

pub fn labels(tags: &str) -> impl Iterator<Item = (&str, Option<&str>)> {
    tags.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|tag| {
            // Unrecognized suffixes belong to the literal label, including pre-color tags.
            match tag.rsplit_once(':') {
                Some((name, color)) if !name.is_empty() && COLORS.contains(&color) => {
                    (name, Some(color))
                }
                _ => (tag, None),
            }
        })
}

fn absolute(value: &str) -> Result<String> {
    ensure!(
        !value.is_empty(),
        "Enter both the script path and working directory"
    );
    std::path::absolute(value)?
        .into_os_string()
        .into_string()
        .map_err(|_| anyhow::anyhow!("Paths must be UTF-8"))
}

fn interpreter_is_path(value: &str) -> bool {
    let path = Path::new(value);
    path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::Prefix(_)))
        || value.contains(std::path::MAIN_SEPARATOR)
        || (cfg!(windows) && value.contains('/'))
}

impl Entry {
    fn identity(&self) -> (&str, &str, &str, &str, &[String]) {
        (
            &self.script,
            &self.name,
            &self.interpreter,
            &self.cwd,
            &self.args,
        )
    }

    pub fn id(&self) -> String {
        let identity =
            serde_json::to_vec(&self.identity()).expect("execution identity is serializable");
        let digest = Sha256::digest(identity);
        let mut id = String::with_capacity(32);
        for byte in &digest[..16] {
            use std::fmt::Write as _;
            write!(&mut id, "{byte:02x}").expect("writing to a String cannot fail");
        }
        id
    }

    pub fn record(&self) -> serde_json::Value {
        let mut record = serde_json::to_value(self).expect("entry is serializable");
        let fields = record
            .as_object_mut()
            .expect("an Entry serializes to a JSON object");
        fields.insert("id".into(), serde_json::Value::String(self.id()));
        fields.insert("command".into(), serde_json::Value::String(self.preview()));
        record
    }

    pub fn prepare(mut self) -> Result<Self> {
        self.script = absolute(&self.script)?;
        self.cwd = absolute(&self.cwd)?;
        self.project_color = self.project_color.trim().to_ascii_lowercase();
        if interpreter_is_path(&self.interpreter) {
            self.interpreter = absolute(&self.interpreter)?;
        }
        self.validate()?;
        self.check_paths()?;
        Ok(self)
    }

    // Stored paths must never be reinterpreted relative to a later launch directory.
    fn validate(&self) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "Enter a name");
        ensure!(
            Path::new(&self.script).is_absolute()
                && Path::new(&self.cwd).is_absolute()
                && (!interpreter_is_path(&self.interpreter)
                    || Path::new(&self.interpreter).is_absolute()),
            "Stored paths must be absolute"
        );
        let fields = [
            &self.name,
            &self.cwd,
            &self.script,
            &self.interpreter,
            &self.description,
            &self.tags,
            &self.project,
            &self.project_color,
        ];
        ensure!(
            !fields
                .into_iter()
                .chain(&self.args)
                .any(|s| s.contains(char::is_control)),
            "Use single-line values without control characters"
        );
        ensure!(
            self.project_color.is_empty() || COLORS.contains(&self.project_color.as_str()),
            "Unknown project color. Use {} or leave blank.",
            COLORS.join(", ")
        );
        ensure!(
            !self.notes.chars().any(|c| c.is_control() && c != '\n'),
            "Notes may contain line breaks but no other control characters"
        );
        Ok(())
    }

    // A cwd owns the project identity. An edit may rename it for all its entries;
    // moving an entry must not silently rename the destination project.
    pub fn save(mut self, entries: &mut Vec<Entry>, index: Option<usize>) -> Result<usize> {
        let old = index.map(|i| &entries[i]);
        if let Some(project) = entries.iter().find(|e| e.cwd == self.cwd)
            && old.is_none_or(|e| e.cwd != self.cwd)
        {
            if old.map_or(self.project.is_empty(), |e| e.project == self.project) {
                self.project.clone_from(&project.project);
            }
            if old.map_or(self.project_color.is_empty(), |e| {
                e.project_color == self.project_color
            }) {
                self.project_color.clone_from(&project.project_color);
            }
        }
        // Compare the effective metadata (including inherited project fields)
        // before propagating any project changes to the rest of the directory.
        if let Some((i, existing)) = entries
            .iter()
            .enumerate()
            .find(|(i, e)| Some(*i) != index && e.identity() == self.identity())
        {
            ensure!(index.is_none(), "Another reference already has this ID");
            ensure!(
                existing == &self,
                "Entry with ID {} already exists with different metadata",
                self.id()
            );
            return Ok(i);
        }
        for other in entries.iter_mut().filter(|e| e.cwd == self.cwd) {
            other.project.clone_from(&self.project);
            other.project_color.clone_from(&self.project_color);
        }
        if let Some(i) = index {
            entries[i] = self;
            Ok(i)
        } else {
            entries.push(self);
            Ok(entries.len() - 1)
        }
    }

    pub fn check_paths(&self) -> Result<()> {
        ensure!(
            Path::new(&self.script).is_file(),
            "Script missing or inaccessible: {}",
            self.script
        );
        ensure!(
            Path::new(&self.cwd).is_dir(),
            "Working directory missing or inaccessible: {}",
            self.cwd
        );
        if interpreter_is_path(&self.interpreter) {
            ensure!(
                Path::new(&self.interpreter).is_file(),
                "Interpreter missing or inaccessible: {}",
                self.interpreter
            );
        }
        Ok(())
    }

    fn argv(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.interpreter.as_str())
            .filter(|s| !s.is_empty())
            .chain(std::iter::once(self.script.as_str()))
            .chain(self.args.iter().map(String::as_str))
    }

    pub fn preview(&self) -> String {
        shell_words::join(self.argv())
    }

    pub fn command(&self) -> Result<Command> {
        self.check_paths()?;
        let mut argv = self.argv();
        let mut child = Command::new(argv.next().unwrap());
        child.args(argv).current_dir(&self.cwd);
        Ok(child)
    }
}

pub fn search(entries: &[Entry], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return (0..entries.len()).collect();
    }
    let matcher = SkimMatcherV2::default().ignore_case();
    let mut hits = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let fields = [
            &entry.name,
            &entry.description,
            &entry.project,
            &entry.notes,
            &entry.script,
            &entry.cwd,
        ];
        let score: Option<i64> = query
            .split_whitespace()
            .map(|word| {
                fields
                    .iter()
                    .map(|s| s.as_str())
                    .chain(labels(&entry.tags).map(|(name, _)| name))
                    .filter_map(|field| matcher.fuzzy_match(field, word))
                    .max()
            })
            .sum();
        if let Some(score) = score {
            hits.push((std::cmp::Reverse(score), index));
        }
    }
    hits.sort_unstable();
    hits.into_iter().map(|(_, index)| index).collect()
}

pub struct Store(PathBuf);

impl Store {
    pub fn local() -> Result<Self> {
        let data = env::var_os("LACISH_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                #[cfg(windows)]
                {
                    env::var_os("LOCALAPPDATA")
                        .map(PathBuf::from)
                        .map(|path| path.join("lacish"))
                        .or_else(|| {
                            env::home_dir()
                                .map(|home| home.join("AppData").join("Local").join("lacish"))
                        })
                }
                #[cfg(not(windows))]
                {
                    env::var_os("XDG_DATA_HOME")
                        .map(PathBuf::from)
                        .filter(|path| path.is_absolute())
                        .map(|path| path.join("lacish"))
                        .or_else(|| env::home_dir().map(|home| home.join(".local/share/lacish")))
                }
            })
            .context("Set LACISH_HOME to an absolute directory")?;
        ensure!(
            data.is_absolute(),
            "LACISH_HOME must be an absolute directory"
        );
        Ok(Self(data))
    }

    fn index(entries: &[Entry], id: &str) -> Result<usize> {
        let mut matches = entries.iter().enumerate().filter(|(_, e)| e.id() == id);
        let (index, _) = matches.next().context("No entry with that ID")?;
        ensure!(matches.next().is_none(), "Entry ID is ambiguous");
        Ok(index)
    }

    pub fn get(&self, id: &str) -> Result<Entry> {
        let mut entries = self.read()?;
        let index = Self::index(&entries, id)?;
        Ok(entries.swap_remove(index))
    }

    pub fn note(&self, id: &str, text: &str, append: bool) -> Result<Entry> {
        let (mut entries, index) = self.update(None, |entries| {
            let index = Self::index(entries, id)?;
            let entry = &mut entries[index];
            if append {
                if !text.is_empty() {
                    if !entry.notes.is_empty() {
                        entry.notes.push('\n');
                    }
                    entry.notes.push_str(text);
                }
            } else {
                entry.notes = text.to_owned();
            }
            Ok(index)
        })?;
        Ok(entries.swap_remove(index))
    }

    pub fn read(&self) -> Result<Vec<Entry>> {
        let path = self.0.join("entries.json");
        let data = match fs::read(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            result => result.with_context(|| format!("Cannot read {}", path.display()))?,
        };
        let entries: Vec<Entry> = serde_json::from_slice(&data)
            .with_context(|| format!("Invalid library: {}", path.display()))?;
        for entry in &entries {
            entry
                .validate()
                .with_context(|| format!("Invalid entry in {}", path.display()))?;
        }
        Ok(entries)
    }

    // Serialize writers, not interactive sessions. Never apply an old UI index to a new list.
    pub fn update<T>(
        &self,
        previous: Option<&[Entry]>,
        change: impl FnOnce(&mut Vec<Entry>) -> Result<T>,
    ) -> Result<(Vec<Entry>, T)> {
        fs::create_dir_all(&self.0)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.0.join("library.lock"))?;
        lock.lock()?;
        let mut entries = self.read()?;
        if let Some(previous) = previous {
            ensure!(
                previous == entries,
                "Library changed elsewhere. Esc, then Ctrl+R to reload."
            );
        }
        let result = change(&mut entries)?;
        let mut identities = HashSet::with_capacity(entries.len());
        for entry in &entries {
            entry.validate().context("Invalid entry in library")?;
            ensure!(
                identities.insert(entry.identity()),
                "Duplicate execution identity in library"
            );
        }
        let mut file = NamedTempFile::new_in(&self.0)?;
        serde_json::to_writer_pretty(file.as_file_mut(), &entries)?;
        file.as_file().sync_all()?;
        file.persist(self.0.join("entries.json"))?;
        Ok((entries, result))
    }
}
