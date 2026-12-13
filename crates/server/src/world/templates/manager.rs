use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::{fs, io};

use flate2::Compression;
use flate2::write::GzEncoder;
use calcite_nbt::{Accounter, write_named};
use calcite_world::read_nbt_file;
use calcite_worldgen::template::{self as worldgen, decode, decode_file, upgraded};

use super::paths::structure_file;
use super::{StructureTemplate, TemplateEntity, nbt};
use crate::log;

pub struct TemplateManager {
    generated: PathBuf,
    pack_files: HashMap<String, Vec<u8>>,
    cache: HashMap<String, Option<Loaded>>,
}

pub struct Loaded {
    pub size: [i32; 3],
    pub author: String,
    template: Arc<worldgen::Template>,
}

impl Loaded {
    fn new(template: StructureTemplate) -> Loaded {
        let compact = worldgen::Template::new(template.size, template.palettes, template.entities);
        Loaded { size: template.size, author: template.author, template: Arc::new(compact) }
    }

    pub fn structure(&self) -> StructureTemplate {
        let (palettes, entities) = self.template.parts();
        StructureTemplate { size: self.size, palettes, entities, author: self.author.clone() }
    }
}

#[derive(Clone)]
pub struct SharedTemplates(Arc<Mutex<TemplateManager>>);

impl SharedTemplates {
    pub fn new(generated: &Path) -> SharedTemplates {
        SharedTemplates(Arc::new(Mutex::new(TemplateManager {
            generated: generated.to_owned(),
            pack_files: HashMap::new(),
            cache: HashMap::new(),
        })))
    }

    pub fn install_for_worldgen(&self) {
        let shared = self.clone();
        worldgen::install_loader(Box::new(move |id| shared.lock().worldgen_template(id)));
    }

    pub fn lock(&self) -> MutexGuard<'_, TemplateManager> {
        self.0.lock().expect("no thread panics while it holds the templates")
    }
}

impl TemplateManager {
    pub fn set_pack_files(&mut self, files: HashMap<String, Vec<u8>>) {
        self.pack_files = files;
        self.cache.clear();
        worldgen::forget_all();
    }

    fn worldgen_template(&mut self, id: &str) -> Arc<worldgen::Template> {
        self.get(id).map(|loaded| Arc::clone(&loaded.template)).unwrap_or_default()
    }

    pub fn get(&mut self, id: &str) -> Option<&Loaded> {
        if !self.cache.contains_key(id) {
            let loaded = self.load(id);
            self.cache.insert(id.to_owned(), loaded);
        }
        self.cache.get(id).and_then(Option::as_ref)
    }

    pub fn store(&mut self, id: &str, template: StructureTemplate) {
        worldgen::forget(id);
        self.cache.insert(id.to_owned(), Some(Loaded::new(template)));
    }

    pub fn set_entities(&mut self, id: &str, entities: Vec<TemplateEntity>) {
        worldgen::forget(id);
        if let Some(Some(loaded)) = self.cache.get_mut(id) {
            let mut template = loaded.structure();
            template.entities = entities;
            *loaded = Loaded::new(template);
        }
    }

    pub fn list(&self) -> Vec<String> {
        let mut ids = generated_ids(&self.generated);
        ids.extend(self.pack_files.keys().cloned());
        ids.extend(calcite_data::vanilla_structure_names().map(str::to_owned));
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        ids
    }

    pub fn remove(&mut self, id: &str) {
        self.cache.remove(id);
        worldgen::forget(id);
    }

    pub fn save(&self, id: &str) -> bool {
        let Some(Some(template)) = self.cache.get(id) else {
            return false;
        };
        let Some(file) = structure_file(&self.generated, id) else {
            return false;
        };
        match write_template(&file, &template.structure()) {
            Ok(()) => true,
            Err(error) => {
                log::warn(&format!("Failed to save structure file {id} to {}\n{error}", file.display()));
                false
            }
        }
    }

    fn load(&self, id: &str) -> Option<Loaded> {
        self.load_generated(id).or_else(|| self.load_pack(id)).map(Loaded::new)
    }

    fn load_generated(&self, id: &str) -> Option<StructureTemplate> {
        let file = structure_file(&self.generated, id)?;
        match read_nbt_file(&file, Accounter::unlimited()) {
            Ok(tag) => tag.map(|tag| nbt::load(decode(&upgraded(tag)))),
            Err(error) => {
                log::error(&format!("Couldn't load structure from {}:{id}\n{error}", self.generated.display()));
                None
            }
        }
    }

    fn load_pack(&self, id: &str) -> Option<StructureTemplate> {
        let bytes = self.pack_files.get(id).map(Vec::as_slice).or_else(|| calcite_data::vanilla_structure(id))?;
        match decode_file(bytes) {
            Ok(decoded) => Some(nbt::load(decoded)),
            Err(error) => {
                log::error(&format!("Couldn't load structure {id}\n{error}"));
                None
            }
        }
    }
}

fn generated_ids(root: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(namespaces) = fs::read_dir(root) else {
        return ids;
    };
    for namespace in namespaces.flatten() {
        let name = namespace.file_name().to_string_lossy().into_owned();
        collect_structures(&namespace.path().join("structure"), &name, "", &mut ids);
    }
    ids
}

fn collect_structures(folder: &Path, namespace: &str, prefix: &str, ids: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{prefix}{name}");
        if entry.path().is_dir() {
            collect_structures(&entry.path(), namespace, &format!("{path}/"), ids);
        } else if let Some(stem) = path.strip_suffix(".nbt")
            && let Some(id) = calcite_data::identifier::parse(&format!("{namespace}:{stem}"))
        {
            ids.push(id);
        }
    }
}

fn write_template(file: &Path, template: &StructureTemplate) -> io::Result<()> {
    let Some(parent) = file.parent() else {
        return Ok(());
    };
    fs::create_dir_all(parent)?;
    let mut raw = Vec::new();
    write_named(&nbt::save(template).into_java_order(), &mut raw);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw)?;
    fs::write(file, encoder.finish()?)
}

