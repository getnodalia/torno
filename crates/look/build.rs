// SPDX-License-Identifier: MIT OR Apache-2.0
//! Generates compiled icon tables (`icon_data.rs`) and built-in theme tables (`builtin_themes.rs`)
//! from the design manifests and assets under `crates/look/`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use toml::Value;

const SVG_FAMILIES: [&str; 4] = ["model", "workspace", "flat", "small"];

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);

    println!("cargo:rerun-if-changed=build.rs");

    let icon_rs = generate_icon_data(&manifest_dir)?;
    fs::write(out_dir.join("icon_data.rs"), icon_rs)?;

    let themes_rs = generate_builtin_themes(&manifest_dir)?;
    fs::write(out_dir.join("builtin_themes.rs"), themes_rs)?;

    Ok(())
}

fn generate_icon_data(manifest_dir: &Path) -> Result<String, Box<dyn Error>> {
    let palette_rel = "icons/design/palette.toml";
    let aliases_rel = "icons/design/aliases.toml";
    println!("cargo:rerun-if-changed={palette_rel}");
    println!("cargo:rerun-if-changed={aliases_rel}");

    let palette_text = fs::read_to_string(manifest_dir.join(palette_rel))?;
    let palette_doc: toml::Table = palette_text.parse()?;

    let roles_tbl = require_table(&palette_doc, "roles", palette_rel)?;
    let mut role_names: Vec<String> = Vec::new();
    let mut role_source_hex: Vec<String> = Vec::new();
    let mut light_palette: Vec<[u8; 3]> = Vec::new();
    let mut dark_palette: Vec<[u8; 3]> = Vec::new();
    let mut role_index: BTreeMap<String, usize> = BTreeMap::new();

    // `toml::Table` iterates in sorted key order, guaranteeing `"ink"` precedes `"line"`.
    for (name, val) in roles_tbl {
        let entry = val.as_table().ok_or_else(|| format!("{palette_rel}: [roles.{name}] must be a table"))?;
        let light_str = require_str(entry, "light", &format!("roles.{name}"))?;
        let dark_str = require_str(entry, "dark", &format!("roles.{name}"))?;
        let source_str = match entry.get("source") {
            Some(v) => v.as_str().ok_or_else(|| format!("{palette_rel}: roles.{name}.source must be a string"))?,
            None => light_str,
        };
        let light_rgb = parse_hex_rgb(light_str, &format!("roles.{name}.light"))?;
        let dark_rgb = parse_hex_rgb(dark_str, &format!("roles.{name}.dark"))?;
        let _ = parse_hex_rgb(source_str, &format!("roles.{name}.source"))?;

        let idx = role_names.len();
        role_index.insert(name.clone(), idx);
        role_names.push(name.clone());
        role_source_hex.push(source_str.to_ascii_lowercase());
        light_palette.push(light_rgb);
        dark_palette.push(dark_rgb);
    }

    let accents_tbl = require_table(&palette_doc, "accents", palette_rel)?;
    let mut accent_names: Vec<String> = Vec::new();
    let mut accent_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut accents_entries: Vec<Vec<(usize, [u8; 3], [u8; 3])>> = Vec::new();

    for (accent_name, val) in accents_tbl {
        let role_tbl = val.as_table().ok_or_else(|| format!("{palette_rel}: [accents.{accent_name}] must be a table"))?;
        let acc_idx = accent_names.len();
        accent_names.push(accent_name.clone());
        accent_index.insert(accent_name.clone(), acc_idx);

        let mut resolved_roles: BTreeMap<String, ([u8; 3], [u8; 3])> = BTreeMap::new();
        let mut linked_roles: Vec<(String, String)> = Vec::new();

        for (role_name, role_val) in role_tbl {
            if role_name == "guide" {
                return Err(format!("{palette_rel}: accents.{accent_name} cannot override guide role").into());
            }
            if !role_index.contains_key(role_name) {
                return Err(format!("{palette_rel}: unknown role {role_name:?} in accents.{accent_name}").into());
            }
            let entry = role_val.as_table().ok_or_else(|| format!("{palette_rel}: [accents.{accent_name}.{role_name}] must be a table"))?;
            if let Some(target_val) = entry.get("use") {
                let target = target_val.as_str().ok_or_else(|| format!("{palette_rel}: accents.{accent_name}.{role_name}.use must be a string"))?;
                linked_roles.push((role_name.clone(), target.to_owned()));
            } else {
                let l = parse_hex_rgb(
                    require_str(entry, "light", &format!("accents.{accent_name}.{role_name}"))?,
                    &format!("accents.{accent_name}.{role_name}.light"),
                )?;
                let d = parse_hex_rgb(
                    require_str(entry, "dark", &format!("accents.{accent_name}.{role_name}"))?,
                    &format!("accents.{accent_name}.{role_name}.dark"),
                )?;
                resolved_roles.insert(role_name.clone(), (l, d));
            }
        }

        for (role_name, target) in linked_roles {
            let &(l, d) = resolved_roles
                .get(&target)
                .ok_or_else(|| format!("{palette_rel}: accents.{accent_name}.{role_name} references missing role {target:?}"))?;
            resolved_roles.insert(role_name, (l, d));
        }

        let mut ramp = Vec::with_capacity(resolved_roles.len());
        for (role_name, (l, d)) in resolved_roles {
            let Some(&r_idx) = role_index.get(&role_name) else {
                return Err(format!("{palette_rel}: missing role index for {role_name:?}").into());
            };
            ramp.push((r_idx, l, d));
        }
        ramp.sort_by_key(|&(r_idx, _, _)| r_idx);
        accents_entries.push(ramp);
    }

    let mut accent_variants: Vec<(String, usize, usize, [u8; 3], [u8; 3])> = Vec::new();
    if let Some(variants_val) = palette_doc.get("variants") {
        let variants_tbl = variants_val.as_table().ok_or_else(|| format!("{palette_rel}: [variants] must be a table"))?;
        for (vision, vision_val) in variants_tbl {
            let acc_map = vision_val.as_table().ok_or_else(|| format!("{palette_rel}: [variants.{vision}] must be a table"))?;
            for (accent_name, acc_val) in acc_map {
                let &a_idx =
                    accent_index.get(accent_name).ok_or_else(|| format!("{palette_rel}: unknown accent {accent_name:?} in variants.{vision}"))?;
                let role_map = acc_val.as_table().ok_or_else(|| format!("{palette_rel}: [variants.{vision}.{accent_name}] must be a table"))?;
                for (role_name, role_val) in role_map {
                    let &r_idx = role_index
                        .get(role_name)
                        .ok_or_else(|| format!("{palette_rel}: unknown role {role_name:?} in variants.{vision}.{accent_name}"))?;
                    let entry =
                        role_val.as_table().ok_or_else(|| format!("{palette_rel}: [variants.{vision}.{accent_name}.{role_name}] must be a table"))?;
                    let l = parse_hex_rgb(
                        require_str(entry, "light", &format!("variants.{vision}.{accent_name}.{role_name}"))?,
                        &format!("variants.{vision}.{accent_name}.{role_name}.light"),
                    )?;
                    let d = parse_hex_rgb(
                        require_str(entry, "dark", &format!("variants.{vision}.{accent_name}.{role_name}"))?,
                        &format!("variants.{vision}.{accent_name}.{role_name}.dark"),
                    )?;
                    accent_variants.push((vision.clone(), a_idx, r_idx, l, d));
                }
            }
        }
    }

    let mut icon_accents: Vec<(String, String)> = Vec::new();
    if let Some(ia_val) = palette_doc.get("icon-accents") {
        let ia_tbl = ia_val.as_table().ok_or_else(|| format!("{palette_rel}: [icon-accents] must be a table"))?;
        for (accent_name, list_val) in ia_tbl {
            if !accent_index.contains_key(accent_name) {
                return Err(format!("{palette_rel}: unknown accent {accent_name:?} in [icon-accents]").into());
            }
            let arr = list_val.as_array().ok_or_else(|| format!("{palette_rel}: icon-accents.{accent_name} must be an array"))?;
            for item in arr {
                let id = item.as_str().ok_or_else(|| format!("{palette_rel}: icon-accents.{accent_name} entries must be strings"))?;
                icon_accents.push((id.to_owned(), accent_name.clone()));
            }
        }
    }

    let aliases_text = fs::read_to_string(manifest_dir.join(aliases_rel))?;
    let aliases_doc: toml::Table = aliases_text.parse()?;
    let alias_tbl = require_table(&aliases_doc, "alias", aliases_rel)?;
    let mut aliases: Vec<(String, String, String)> = Vec::new();

    for (alias_id, val) in alias_tbl {
        let (master, accent) = match val {
            Value::String(m) => (m.as_str(), ""),
            Value::Table(tbl) => {
                let m = require_str(tbl, "master", &format!("alias.{alias_id}"))?;
                let a = match tbl.get("accent") {
                    Some(av) => av.as_str().ok_or_else(|| format!("{aliases_rel}: alias.{alias_id}.accent must be a string"))?,
                    None => "",
                };
                (m, a)
            }
            _ => return Err(format!("{aliases_rel}: alias.{alias_id} must be a string or table").into()),
        };
        if master.is_empty() {
            return Err(format!("{aliases_rel}: alias.{alias_id} has empty master").into());
        }
        if !accent.is_empty() && !accent_index.contains_key(accent) {
            return Err(format!("{aliases_rel}: alias.{alias_id} references unknown accent {accent:?}").into());
        }
        aliases.push((alias_id.clone(), master.to_owned(), accent.to_owned()));
    }

    let svg_root_rel = "icons/design/svg";
    println!("cargo:rerun-if-changed={svg_root_rel}");
    let svg_root = manifest_dir.join(svg_root_rel);
    let mut masters: Vec<(String, &'static str, String)> = Vec::new();

    for family in SVG_FAMILIES {
        let fam_dir = svg_root.join(family);
        if !fam_dir.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={svg_root_rel}/{family}");
        let mut family_files: Vec<(String, String)> = Vec::new();
        for entry in fs::read_dir(&fam_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("svg") {
                continue;
            }
            let file_name = entry.file_name().into_string().map_err(|_| format!("non-UTF-8 SVG filename in {family}"))?;
            let stem = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| format!("non-UTF-8 SVG stem for {file_name:?}"))?;
            let rel_path = format!("{svg_root_rel}/{family}/{file_name}");
            println!("cargo:rerun-if-changed={rel_path}");
            family_files.push((stem.to_owned(), rel_path));
        }
        family_files.sort_by(|a, b| a.0.cmp(&b.0));
        for (stem, rel_path) in family_files {
            masters.push((stem, family, rel_path));
        }
    }

    let mut out = String::with_capacity(64 * 1024);
    out.push_str("// Generated by crates/look/build.rs — do not edit by hand.\n\n");

    writeln!(out, "/// Ordered icon colour role names.")?;
    out.push_str("pub const ROLE_NAMES: &[&str] = &[\n");
    for name in &role_names {
        writeln!(out, "    {name:?},")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Source hex colour tokens aligned with [`ROLE_NAMES`].")?;
    out.push_str("pub const ROLE_SOURCE_HEX: &[&str] = &[\n");
    for hex in &role_source_hex {
        writeln!(out, "    {hex:?},")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Base `[light, dark]` RGB palettes aligned with [`ROLE_NAMES`].")?;
    out.push_str("pub const PALETTE: [&[[u8; 3]]; 2] = [\n    &[\n");
    for rgb in &light_palette {
        writeln!(out, "        {rgb:?},")?;
    }
    out.push_str("    ],\n    &[\n");
    for rgb in &dark_palette {
        writeln!(out, "        {rgb:?},")?;
    }
    out.push_str("    ],\n];\n\n");

    writeln!(out, "/// Ordered accent ramp names.")?;
    out.push_str("pub const ACCENT_NAMES: &[&str] = &[\n");
    for name in &accent_names {
        writeln!(out, "    {name:?},")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Per-accent role overrides aligned with [`ACCENT_NAMES`].")?;
    out.push_str("pub const ACCENTS: &[&[(usize, [u8; 3], [u8; 3])]] = &[\n");
    for ramp in &accents_entries {
        out.push_str("    &[\n");
        for &(r_idx, light_rgb, dark_rgb) in ramp {
            writeln!(out, "        ({r_idx}, {light_rgb:?}, {dark_rgb:?}),")?;
        }
        out.push_str("    ],\n");
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Colour-vision accessibility accent overrides.")?;
    out.push_str("pub const ACCENT_VARIANTS: &[(&str, usize, usize, [u8; 3], [u8; 3])] = &[\n");
    for (vision, a_idx, r_idx, light_rgb, dark_rgb) in &accent_variants {
        writeln!(out, "    ({vision:?}, {a_idx}, {r_idx}, {light_rgb:?}, {dark_rgb:?}),")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Compiled SVG icon masters ordered by family precedence (`model`, `workspace`, `flat`, `small`).")?;
    out.push_str("pub const MASTERS: &[(&str, &str, &str)] = &[\n");
    for (stem, family, rel_path) in &masters {
        let include_arg = format!("/{rel_path}");
        writeln!(out, "    ({stem:?}, {family:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {include_arg:?}))),")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Icon alias mappings `(alias_id, master_id, optional_accent)`.")?;
    out.push_str("pub const ALIASES: &[(&str, &str, &str)] = &[\n");
    for (alias_id, master, accent) in &aliases {
        writeln!(out, "    ({alias_id:?}, {master:?}, {accent:?}),")?;
    }
    out.push_str("];\n\n");

    writeln!(out, "/// Default icon-to-accent assignments `(icon_id, accent_name)`.")?;
    out.push_str("pub const ICON_ACCENTS: &[(&str, &str)] = &[\n");
    for (icon_id, accent_name) in &icon_accents {
        writeln!(out, "    ({icon_id:?}, {accent_name:?}),")?;
    }
    out.push_str("];\n");

    Ok(out)
}

fn generate_builtin_themes(manifest_dir: &Path) -> Result<String, Box<dyn Error>> {
    let themes_rel = "themes";
    println!("cargo:rerun-if-changed={themes_rel}");
    let themes_dir = manifest_dir.join(themes_rel);

    let mut entries: Vec<(String, String)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for entry in fs::read_dir(&themes_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let file_name = entry.file_name().into_string().map_err(|_| "non-UTF-8 theme filename in themes/")?;
        let id = path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| format!("non-UTF-8 theme stem for {file_name:?}"))?;
        if id.is_empty() {
            return Err(format!("empty theme id for {file_name:?}").into());
        }
        if !seen.insert(id.to_owned()) {
            return Err(format!("duplicate theme id {id:?}").into());
        }
        let rel_path = format!("{themes_rel}/{file_name}");
        println!("cargo:rerun-if-changed={rel_path}");
        entries.push((id.to_owned(), rel_path));
    }

    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut out = String::with_capacity(4 * 1024);
    out.push_str("// Generated by crates/look/build.rs — do not edit by hand.\n\n");
    out.push_str("/// Built-in theme files sorted strictly ascending by theme ID.\n");
    out.push_str("pub const BUILTIN: &[(&str, &str)] = &[\n");
    for (id, rel_path) in &entries {
        let include_arg = format!("/{rel_path}");
        writeln!(out, "    ({id:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {include_arg:?}))),")?;
    }
    out.push_str("];\n");

    Ok(out)
}

fn require_table<'a>(doc: &'a toml::Table, key: &str, file: &str) -> Result<&'a toml::Table, Box<dyn Error>> {
    doc.get(key).and_then(Value::as_table).ok_or_else(|| format!("{file}: missing table [{key}]").into())
}

fn require_str<'a>(tbl: &'a toml::Table, key: &str, ctx: &str) -> Result<&'a str, Box<dyn Error>> {
    tbl.get(key).and_then(Value::as_str).ok_or_else(|| format!("{ctx}: missing string field {key:?}").into())
}

fn parse_hex_rgb(raw: &str, ctx: &str) -> Result<[u8; 3], Box<dyn Error>> {
    let bytes = raw.as_bytes();
    if bytes.len() != 7 || bytes.first() != Some(&b'#') || !bytes.get(1..).is_some_and(|rest| rest.iter().all(u8::is_ascii_hexdigit)) {
        return Err(format!("{ctx}: expected #rrggbb hex colour, got {raw:?}").into());
    }
    let r = u8::from_str_radix(raw.get(1..3).ok_or("hex slice")?, 16)?;
    let g = u8::from_str_radix(raw.get(3..5).ok_or("hex slice")?, 16)?;
    let b = u8::from_str_radix(raw.get(5..7).ok_or("hex slice")?, 16)?;
    Ok([r, g, b])
}
