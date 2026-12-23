// SPDX-License-Identifier: MIT OR Apache-2.0
//! A shop's named tools: the cutters a person keeps, each with the feeds and speed that work for
//! it, ready to pick instead of typing the numbers again. The library is plain data; reading it
//! from and writing it to a file is the caller's job (the crate has no I/O).

use crate::{CamError, Tool, invalid};

/// Most tools one library holds.
pub const MAX_TOOLS: usize = 500;
/// Longest tool name, in characters.
pub const MAX_NAME: usize = 64;

/// What kind of cutter a library tool is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    EndMill,
    Drill,
    /// A V (chamfer) cutter; `angle` is its included angle.
    VCutter,
}

impl ToolKind {
    /// The name the kind goes by in files and calls.
    pub fn name(self) -> &'static str {
        match self {
            ToolKind::EndMill => "end_mill",
            ToolKind::Drill => "drill",
            ToolKind::VCutter => "v_cutter",
        }
    }

    pub fn parse(name: &str) -> Result<ToolKind, CamError> {
        match name {
            "end_mill" => Ok(ToolKind::EndMill),
            "drill" => Ok(ToolKind::Drill),
            "v_cutter" => Ok(ToolKind::VCutter),
            other => Err(invalid(&format!("The kind of tool is \"end_mill\", \"drill\" or \"v_cutter\", not \"{other}\"."))),
        }
    }
}

/// One tool in the library.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryTool {
    /// What the person calls it; unique in a library, ignoring case.
    pub name: String,
    pub kind: ToolKind,
    /// Cutting diameter and the feeds and speed.
    pub tool: Tool,
    /// Number of flutes, 1 to 12.
    pub flutes: u32,
    /// A V cutter's included angle, degrees, over 0 and under 180; ignored by the other kinds.
    pub angle: f64,
}

impl LibraryTool {
    /// The tool's numbers and name checked: what [`Library::save`] requires.
    pub fn check(&self) -> Result<(), CamError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(invalid(&format!("A tool's name has 1 to {MAX_NAME} characters and no control characters.")));
        }
        self.tool.check()?;
        if self.flutes == 0 || self.flutes > 12 {
            return Err(invalid("Give the number of flutes, from 1 to 12."));
        }
        if self.kind == ToolKind::VCutter && !(self.angle.is_finite() && self.angle > 0.0 && self.angle < 180.0) {
            return Err(invalid("A V cutter's angle is over 0 and under 180 degrees."));
        }
        if self.kind != ToolKind::EndMill && self.tool.corner > 0.0 {
            return Err(invalid("Only an end mill has a rounded edge."));
        }
        Ok(())
    }
}

/// A set of named tools, kept sorted by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    tools: Vec<LibraryTool>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Library {
    pub fn new() -> Library {
        Library::default()
    }

    /// A library from tools read from a file: each is checked, a repeated name keeps the later
    /// one, and more than [`MAX_TOOLS`] are refused.
    pub fn from_tools(tools: Vec<LibraryTool>) -> Result<Library, CamError> {
        if tools.len() > MAX_TOOLS {
            return Err(CamError::TooLarge(format!("More than {MAX_TOOLS} tools.")));
        }
        let mut lib = Library::new();
        for t in tools {
            lib.save(t)?;
        }
        Ok(lib)
    }

    /// The tools, by name.
    pub fn tools(&self) -> &[LibraryTool] {
        &self.tools
    }

    pub fn get(&self, name: &str) -> Option<&LibraryTool> {
        self.tools.iter().find(|t| same(&t.name, name))
    }

    /// Adds the tool, or replaces the one with the same name. The name is trimmed.
    pub fn save(&mut self, mut tool: LibraryTool) -> Result<(), CamError> {
        tool.check()?;
        tool.name = tool.name.trim().to_string();
        match self.tools.iter().position(|t| same(&t.name, &tool.name)) {
            Some(i) => self.tools[i] = tool,
            None => {
                if self.tools.len() >= MAX_TOOLS {
                    return Err(CamError::TooLarge(format!("The library holds {MAX_TOOLS} tools; delete one first.")));
                }
                self.tools.push(tool);
            }
        }
        self.tools.sort_by_key(|t| t.name.to_lowercase());
        Ok(())
    }

    /// Takes the tool out; whether there was one.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.tools.len();
        self.tools.retain(|t| !same(&t.name, name));
        self.tools.len() != before
    }
}
