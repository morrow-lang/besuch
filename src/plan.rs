//! Works out what a script can do before any of it runs.

use std::fmt::Write as _;
use std::sync::Arc;

use morrow::{
    CompileLimits, HostValue, ImportLimits, Program, RenderOptions, SourceSet, TypeDef, TypeRef,
    TypeTable,
};

use crate::host::{SYS_INTERFACE, SYS_MODULE, lookup};
use crate::permissions::{KINDS, Kind, Permissions};
use crate::text::plain;

const ENTRY: &str = "main";

/// A compiled script with its declared permissions checked against its code.
#[derive(Debug)]
pub struct Plan {
    pub program: Arc<Program>,
    /// The granted rules, limited to kinds the code can reach.
    pub permissions: Permissions,
    /// SHA-256 over every source file of the script.
    pub hash: String,
}

/// Compile `entry` and check that every permission its code can reach is declared in its
/// header or in `extra`. `load` returns the source of an imported module.
pub fn plan(
    entry: &str,
    origin: &str,
    extra: &Permissions,
    mut load: impl FnMut(&str, usize) -> Result<String, String>,
) -> Result<Plan, String> {
    let declared = Permissions::from_source(entry)
        .map_err(|err| format!("{origin}: {err}"))?
        .union(extra);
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
        if name == SYS_MODULE {
            Ok(String::from(SYS_INTERFACE))
        } else {
            load(name, max)
        }
    })
    .map_err(|err| plain(&err.render(RenderOptions::plain())))?;
    let hash = hash_sources(&sources);
    let program = compile(&sources)?;
    check_entry(&program)?;

    let mut reached = Vec::new();
    for name in morrow::export_reaches(&program, ENTRY).unwrap_or_default() {
        let Some((_, kind)) = lookup(&name) else {
            return Err(format!(
                "the script calls `{name}`, which this tool does not provide"
            ));
        };
        reached.extend(kind);
    }
    let missing: Vec<Kind> = KINDS
        .into_iter()
        .filter(|kind| reached.contains(kind) && !declared.has(*kind))
        .collect();
    if !missing.is_empty() {
        return Err(undeclared(&missing));
    }
    check_interface(&program)?;
    Ok(Plan {
        permissions: declared.only(|kind| reached.contains(&kind)),
        program,
        hash,
    })
}

fn undeclared(missing: &[Kind]) -> String {
    let mut text = String::from("the script can do things it does not declare:\n");
    for kind in missing {
        text.push_str("  ");
        text.push_str(kind.title());
        text.push('\n');
    }
    text.push_str("No code ran. Add these to the top of the script, or pass them with --allow:\n");
    for kind in missing {
        let scope = match kind {
            Kind::Read | Kind::Write => " <path>",
            Kind::Env => " <VARIABLE>",
            Kind::Exec => " <program>",
            Kind::Stdin | Kind::Clock => "",
        };
        let _ = writeln!(text, "  // allow: {}{scope}", kind.word());
    }
    text.truncate(text.trim_end().len());
    text
}

fn compile(sources: &SourceSet) -> Result<Arc<Program>, String> {
    morrow::compile(sources, ENTRY, &CompileLimits::default())
        .map_err(|err| plain(&err.render(RenderOptions::plain())))
}

/// Hash names and lengths too, so moving text between files changes the result.
fn hash_sources(sources: &SourceSet) -> String {
    let mut bytes = Vec::new();
    for file in sources.files() {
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

/// Require each `sys` function to have exactly the shape the host implements.
fn check_interface(program: &Program) -> Result<(), String> {
    let mut sources = SourceSet::new();
    let _ = sources
        .add(ENTRY, "import sys\npub fn main() {}\n")
        .and_then(|_| sources.add(SYS_MODULE, SYS_INTERFACE))
        .map_err(|err| err.to_string())?;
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
                "`{}` does not match the function this tool provides",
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
