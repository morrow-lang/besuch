//! Works out what a script can do before any of it runs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use morrow::{
    CompileLimits, HostValue, ImportLimits, Program, RenderOptions, SourceSet, TypeDef, TypeRef,
    TypeTable,
};

use morrow_bytecode::{Op, decode_inst};

use crate::host::{MODULES, lookup};
use crate::permissions::{Declaration, Kind, Rule};
use crate::text::{field, plain};

const ENTRY: &str = "main";

/// A compiled script and everything it asks for.
#[derive(Debug)]
pub struct Plan {
    pub program: Arc<Program>,
    /// What the script asks for, limited to kinds its code can reach.
    pub declared: Vec<Declaration>,
    /// Where the code uses each kind, such as `report.mr:12`.
    pub uses: BTreeMap<Kind, Vec<String>>,
    /// SHA-256 over every source file of the script.
    pub hash: String,
}

/// Why a script cannot run.
#[derive(Debug)]
pub enum Refusal {
    /// The code can reach these kinds without declaring them.
    Undeclared(BTreeMap<Kind, Vec<String>>),
    Other(String),
}

impl From<String> for Refusal {
    fn from(text: String) -> Self {
        Self::Other(text)
    }
}

/// Compile `entry` and check that every kind of access its code can reach is declared in its
/// header or in `extra`. `load` returns the source of an imported module.
pub fn plan(
    entry: &str,
    origin: &str,
    extra: &[Rule],
    mut load: impl FnMut(&str, usize) -> Result<String, String>,
) -> Result<Plan, Refusal> {
    let mut declared =
        Declaration::from_source(entry).map_err(|err| format!("{}: {err}", plain(origin)))?;
    for rule in extra {
        if !declared.iter().any(|known| known.rule == *rule) {
            declared.push(Declaration {
                rule: rule.clone(),
                optional: false,
                reason: None,
            });
        }
    }
    let mut sources = SourceSet::new();
    sources
        .add_with_origin(ENTRY, entry, origin)
        .map_err(|err| err.to_string())?;
    let limits = ImportLimits {
        max_modules: 64,
        max_module_bytes: 1 << 20,
        max_total_bytes: 4 << 20,
    };
    let sources = morrow::resolve_imports(sources, ENTRY, limits, |name, max| {
        MODULES
            .iter()
            .find(|(known, _)| *known == name)
            .map_or_else(|| load(name, max), |(_, text)| Ok(String::from(*text)))
    })
    .map_err(|err| plain(&err.render(RenderOptions::plain())))?;
    let hash = hash_sources(&sources);
    let program = compile(&sources)?;
    check_entry(&program)?;

    for name in morrow::export_reaches(&program, ENTRY).unwrap_or_default() {
        if lookup(&name).is_none() {
            return Err(format!("the script calls `{name}`, which Besuch does not provide").into());
        }
    }
    let mut uses = find_uses(&program, &file_name(origin));
    let mut missing = uses.clone();
    missing.retain(|kind, _| !declared.iter().any(|known| known.rule.kind == *kind));
    if !missing.is_empty() {
        return Err(Refusal::Undeclared(missing));
    }
    check_interface(&program)?;
    // Programs get the variables the script may read, so starting one uses them too.
    if declared.iter().any(|known| known.rule.kind == Kind::Env)
        && let Some(starts) = uses.get(&Kind::Exec).cloned()
    {
        let places = uses.entry(Kind::Env).or_default();
        for place in starts {
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    declared.retain(|declaration| uses.contains_key(&declaration.rule.kind));
    Ok(Plan {
        program,
        declared,
        uses,
        hash,
    })
}

/// Every place reachable from `main` that calls a function which needs permission.
fn find_uses(program: &Program, entry_file: &str) -> BTreeMap<Kind, Vec<String>> {
    let mut places: BTreeMap<Kind, BTreeSet<(String, u32)>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut pending: Vec<u32> = program
        .find_export(ENTRY)
        .map(|(idx, _)| idx)
        .into_iter()
        .collect();
    while let Some(func_idx) = pending.pop() {
        if !seen.insert(func_idx) {
            continue;
        }
        let Some(func) = get(&program.funcs, func_idx) else {
            continue;
        };
        for offset in 0..func.code_len {
            let word = func
                .code_start
                .checked_add(offset)
                .and_then(|at| get(&program.code, at));
            match word.and_then(|word| decode_inst(*word)) {
                Some((Op::Call, callee)) => pending.push(callee),
                Some((Op::CallHost, ext)) => {
                    let kind = get(&program.externs, ext)
                        .and_then(|ext| lookup(&ext.qualified_name))
                        .and_then(|(_, kind)| kind);
                    if let Some(kind) = kind {
                        let found = places.entry(kind).or_default();
                        found.extend(source_line(program, entry_file, func_idx, offset));
                    }
                }
                _ => {}
            }
        }
    }
    places
        .into_iter()
        .map(|(kind, found)| {
            let shown = found
                .into_iter()
                .map(|(file, line)| format!("{file}:{line}"));
            (kind, shown.collect())
        })
        .collect()
}

fn source_line(
    program: &Program,
    entry_file: &str,
    func_idx: u32,
    pc: u32,
) -> Option<(String, u32)> {
    let entry = program
        .debug_entries
        .iter()
        .filter(|entry| entry.func_idx == func_idx && entry.pc <= pc)
        .max_by_key(|entry| entry.pc)?;
    let module = get(&program.debug_sources, entry.source_id)?;
    // The entry is always compiled as `main`, whatever its file is called.
    let file = if module == ENTRY {
        entry_file.to_owned()
    } else {
        file_name(module)
    };
    Some((file, entry.line))
}

/// The file in an address such as `github.com/owner/repo/report.mr@a819dada78`.
fn file_name(address: &str) -> String {
    let file = address.rsplit('/').next().unwrap_or(address);
    let file = file.split('@').next().unwrap_or(file);
    field(file.strip_suffix(".mr").unwrap_or(file)) + ".mr"
}

fn get<T>(items: &[T], idx: u32) -> Option<&T> {
    items.get(usize::try_from(idx).ok()?)
}

fn compile(sources: &SourceSet) -> Result<Arc<Program>, String> {
    morrow::compile(sources, ENTRY, &CompileLimits::default())
        .map_err(|err| plain(&err.render(RenderOptions::plain())))
}

/// Hash names and lengths too, so moving text between files changes the result.
///
/// Besuch's own modules do not count. A new version of them is no change to the script, and
/// must not make every script ask again.
fn hash_sources(sources: &SourceSet) -> String {
    let mut bytes = Vec::new();
    let own = |name: &str| MODULES.iter().any(|(known, _)| *known == name);
    for file in sources.files().iter().filter(|file| !own(&file.name)) {
        for part in [file.name.as_str(), file.text.as_str()] {
            bytes.extend_from_slice(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_le_bytes());
            bytes.extend_from_slice(part.as_bytes());
        }
    }
    morrow::sha256::sha256_hex(&bytes)
}

fn check_entry(program: &Program) -> Result<(), String> {
    let Some((_, func)) = program.find_export(ENTRY) else {
        return Err(String::from("the script has no `pub fn main`"));
    };
    match func.sig.params.as_slice() {
        [] => Ok(()),
        [TypeRef::List(item)] if **item == TypeRef::String => Ok(()),
        _ => Err(String::from(
            "`main` must take no parameters or one `List<String>` of arguments",
        )),
    }
}

/// The value `main` is called with.
pub fn main_args(program: &Program, args: &[String]) -> Vec<HostValue> {
    match program.find_export(ENTRY) {
        Some((_, func)) if !func.sig.params.is_empty() => vec![HostValue::List(
            args.iter().cloned().map(HostValue::String).collect(),
        )],
        _ => Vec::new(),
    }
}

/// Require each host function to have exactly the shape the host implements.
fn check_interface(program: &Program) -> Result<(), String> {
    let mut sources = SourceSet::new();
    let imports = MODULES.iter().fold(String::new(), |text, (name, _)| {
        text + "import " + name + "\n"
    });
    let main = imports + "pub fn main() {}\n";
    for (name, text) in std::iter::once((ENTRY, main.as_str())).chain(MODULES) {
        let _ = sources.add(name, text).map_err(|err| err.to_string())?;
    }
    let reference = compile(&sources)?;
    for ext in &program.externs {
        let expected = reference
            .externs
            .iter()
            .find(|e| e.qualified_name == ext.qualified_name);
        let same = expected.is_some_and(|expected| {
            shape(&expected.sig.params, &expected.sig.ret, &reference.types)
                == shape(&ext.sig.params, &ext.sig.ret, &program.types)
        });
        if !same {
            return Err(format!(
                "`{}` does not match the function Besuch provides",
                ext.qualified_name
            ));
        }
    }
    Ok(())
}

fn shape(params: &[TypeRef], ret: &TypeRef, table: &TypeTable) -> Vec<String> {
    params
        .iter()
        .chain([ret])
        .map(|ty| type_shape(ty, table, 0))
        .collect()
}

fn type_shape(ty: &TypeRef, table: &TypeTable, depth: u32) -> String {
    let next = depth.saturating_add(1);
    match ty {
        TypeRef::List(inner) => format!("List<{}>", type_shape(inner, table, next)),
        TypeRef::Option(inner) => format!("Option<{}>", type_shape(inner, table, next)),
        TypeRef::Result(ok, err) => format!(
            "Result<{}, {}>",
            type_shape(ok, table, next),
            type_shape(err, table, next)
        ),
        TypeRef::Record(id) | TypeRef::Enum(id) if depth < 8 => match table.get(*id) {
            Some(TypeDef::Record { name, fields }) => {
                fields.iter().fold(format!("record {name}"), |text, field| {
                    text + " " + &field.name + ":" + &type_shape(&field.ty, table, next)
                })
            }
            Some(TypeDef::Enum { name, variants }) => {
                variants
                    .iter()
                    .fold(format!("enum {name}"), |text, variant| {
                        variant
                            .payload
                            .iter()
                            .fold(text + " " + &variant.name, |text, ty| {
                                text + "," + &type_shape(ty, table, next)
                            })
                    })
            }
            None => String::from("<invalid type>"),
        },
        other => other.display_with(table),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_scripts_own_files_change_its_hash() {
        let hash = |files: &[(&str, &str)]| {
            let mut sources = SourceSet::new();
            for (name, text) in files {
                sources.add(*name, *text).unwrap();
            }
            hash_sources(&sources)
        };
        let before = hash(&[("main", "a"), ("ui", "old"), ("words", "b")]);
        assert_eq!(
            before,
            hash(&[("main", "a"), ("ui", "new"), ("words", "b")])
        );
        assert_ne!(
            before,
            hash(&[("main", "a"), ("ui", "old"), ("words", "c")])
        );
    }
}
