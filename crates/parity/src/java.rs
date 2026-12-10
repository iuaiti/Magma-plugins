use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::Mutex;

use calcite_vanilla::Vanilla;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use crate::shelf::{self, COMPLETE, FILES, Mode, contents, copy, entries, file_name, part_hash, read, remove, replaced, restore, toolchain, write};

pub const JAVA_SHELF: &str = "java";
const CLASSES: &str = "classes";
const OUTPUT: &str = "stdout.gz";
const SOURCE_SUFFIX: &str = ".java";
const VANILLA_MARK: &[u8] = b"<vanilla>";
const FAILED_TAIL: usize = 40;

pub struct Helper<'a> {
    pub manifest_dir: &'a str,
    pub source: &'a str,
    pub args: &'a [&'a str],
    pub input: &'a [u8],
    pub reads: &'a [&'a Path],
    pub writes: &'a [&'a Path],
}

pub fn run_java(manifest_dir: &str, source: &str, args: &[&str], input: &[u8]) -> Vec<String> {
    Helper { manifest_dir, source, args, input, reads: &[], writes: &[] }.run()
}

impl Helper<'_> {
    pub fn run(&self) -> Vec<String> {
        let vanilla = Vanilla::locate(Path::new(self.manifest_dir));
        let mode = shelf::mode();
        if mode == Mode::Live {
            return self.launch(&vanilla);
        }
        let tape = self.tape(&vanilla);
        if mode == Mode::Replay
            && let Some(lines) = self.replay(&tape)
        {
            return lines;
        }
        let lines = self.launch(&vanilla);
        self.record(&tape, &lines);
        lines
    }

    fn source_path(&self) -> PathBuf {
        Path::new(self.manifest_dir).join(self.source)
    }

    fn folder(&self) -> PathBuf {
        self.source_path().parent().expect("a helper sits in a folder").to_path_buf()
    }

    fn class_name(&self) -> String {
        let path = self.source_path();
        path.file_stem().expect("a helper has a name").to_string_lossy().into_owned()
    }

    fn package(&self) -> String {
        file_name(Path::new(self.manifest_dir))
    }

    fn label(&self) -> String {
        format!("{}-{}", self.package(), self.class_name())
    }

    fn tape(&self, vanilla: &Vanilla) -> PathBuf {
        let key = self.key(vanilla);
        shelf::shelf(vanilla, JAVA_SHELF).join(self.label()).join(format!("{key:016x}"))
    }

    fn key(&self, vanilla: &Vanilla) -> u64 {
        let mut hash = toolchain(vanilla);
        for source in self.sources() {
            hash = part_hash(hash, file_name(&source).as_bytes());
            hash = part_hash(hash, &read(&source));
        }
        for argument in self.args {
            hash = part_hash(hash, &self.portable(vanilla, argument.as_bytes()));
        }
        hash = part_hash(hash, &self.portable(vanilla, self.input));
        self.reads.iter().fold(hash, |hash, path| contents(path, hash))
    }

    fn sources(&self) -> Vec<PathBuf> {
        let folder = self.folder();
        let siblings: BTreeSet<String> = folder_sources(&folder).iter().map(|path| stem(path)).collect();
        let mut found = BTreeSet::new();
        let mut pending = vec![self.class_name()];
        while let Some(name) = pending.pop() {
            if !found.insert(name.clone()) {
                continue;
            }
            let text = String::from_utf8_lossy(&read(&folder.join(format!("{name}{SOURCE_SUFFIX}")))).into_owned();
            pending.extend(words(&text).filter(|word| siblings.contains(*word)).map(str::to_owned));
        }
        found.into_iter().map(|name| folder.join(format!("{name}{SOURCE_SUFFIX}"))).collect()
    }

    fn portable(&self, vanilla: &Vanilla, text: &[u8]) -> Vec<u8> {
        let mut declared: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for (kind, paths) in [("read", self.reads), ("write", self.writes)] {
            for (index, path) in paths.iter().enumerate() {
                declared.push((path_bytes(path), format!("<{kind} {index}>").into_bytes()));
            }
        }
        declared.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        declared.push((path_bytes(vanilla.dir()), VANILLA_MARK.to_vec()));
        let mut text = text.to_vec();
        for (path, mark) in &declared {
            text = replaced(&text, path, mark);
        }
        for place in [vanilla.repository().to_path_buf(), env::temp_dir()] {
            let mut prefix = path_bytes(&place);
            prefix.push(b'/');
            assert!(
                !contains(&text, &prefix),
                "{} is handed a path under {} that its tape does not know: declare it in reads or writes",
                self.source,
                place.display()
            );
        }
        text
    }

    fn replay(&self, tape: &Path) -> Option<Vec<String>> {
        if !shelf::complete(tape) {
            return None;
        }
        let mut text = String::new();
        GzDecoder::new(read(&tape.join(OUTPUT)).as_slice())
            .read_to_string(&mut text)
            .unwrap_or_else(|error| panic!("the tape {} can't be read: {error}", tape.display()));
        for (index, path) in self.writes.iter().enumerate() {
            restore(&tape.join(FILES).join(index.to_string()), path);
        }
        shelf::touch(tape);
        Some(text.lines().map(str::to_owned).collect())
    }

    fn record(&self, tape: &Path, lines: &[String]) {
        shelf::record(tape, |recording| {
            let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
            for line in lines {
                packed.write_all(line.as_bytes()).and_then(|()| packed.write_all(b"\n")).expect("gzip writes to memory");
            }
            write(&recording.join(OUTPUT), &packed.finish().expect("gzip finishes"));
            for (index, path) in self.writes.iter().enumerate() {
                copy(path, &recording.join(FILES).join(index.to_string()));
            }
        });
    }

    fn launch(&self, vanilla: &Vanilla) -> Vec<String> {
        let source = self.source;
        let classes = classes(vanilla, &self.folder(), &self.package());
        let classpath = env::join_paths([classes].into_iter().chain(vanilla.classpath())).expect("classpath entries contain a separator");
        let mut child = Command::new(vanilla.java())
            .arg("-cp")
            .arg(classpath)
            .arg(self.class_name())
            .args(self.args)
            .current_dir(env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap_or_else(|error| panic!("cannot start java for {source}: {error}"));
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let input = self.input.to_vec();
        let writer = std::thread::spawn(move || stdin.write_all(&input));
        let stdout = child.stdout.take().expect("stdout is piped");
        let lines = BufReader::new(stdout)
            .lines()
            .collect::<Result<Vec<_>, _>>()
            .unwrap_or_else(|error| panic!("cannot read output of {source}: {error}"));
        writer
            .join()
            .expect("stdin writer panicked")
            .unwrap_or_else(|error| panic!("cannot write input of {source}: {error}"));
        let status = child.wait().unwrap_or_else(|error| panic!("java for {source} did not finish: {error}"));
        let failures: Vec<&String> = lines.iter().filter(|line| line.starts_with("failure")).collect();
        let tail = lines[lines.len().saturating_sub(FAILED_TAIL)..].join("
");
        assert!(status.success(), "{source} failed with {status}: {failures:?}
last output:
{tail}");
        lines
    }
}

fn classes(vanilla: &Vanilla, folder: &Path, package: &str) -> PathBuf {
    static COMPILING: Mutex<()> = Mutex::new(());
    let sources = folder_sources(folder);
    let key = sources.iter().fold(toolchain(vanilla), |key, source| part_hash(part_hash(key, file_name(source).as_bytes()), &read(source)));
    let built = shelf::shelf(vanilla, JAVA_SHELF).join(CLASSES).join(format!("{package}-{}-{key:016x}", file_name(folder)));
    let _compiling = COMPILING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if shelf::complete(&built) {
        shelf::touch(&built);
        return built;
    }
    let building = built.with_extension(format!("building-{}", process::id()));
    if building.exists() {
        remove(&building);
    }
    fs::create_dir_all(&building).unwrap_or_else(|error| panic!("the class folder {} can't be created: {error}", building.display()));
    let javac = vanilla.java().with_file_name("javac");
    let classpath = env::join_paths(vanilla.classpath()).expect("classpath entries contain a separator");
    let compiled = Command::new(&javac)
        .args(["-proc:none", "-nowarn", "-d"])
        .arg(&building)
        .arg("-cp")
        .arg(classpath)
        .args(&sources)
        .status()
        .unwrap_or_else(|error| panic!("cannot start {}: {error}", javac.display()));
    if !compiled.success() {
        remove(&building);
        panic!("javac failed on the helpers in {}", folder.display());
    }
    write(&building.join(COMPLETE), &[]);
    if fs::rename(&building, &built).is_err() {
        remove(&building);
    }
    built
}

fn folder_sources(folder: &Path) -> Vec<PathBuf> {
    let mut sources: Vec<PathBuf> = entries(folder).into_iter().filter(|path| path.is_file() && file_name(path).ends_with(SOURCE_SUFFIX)).collect();
    sources.sort();
    sources
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|word| !word.is_empty())
}

fn contains(text: &[u8], part: &[u8]) -> bool {
    text.windows(part.len()).any(|window| window == part)
}

