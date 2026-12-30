//! Wrapper around egui_code_editor with the Python highlighter.
//! Colors arrive from the app token module so the editor never owns a palette.

use egui::{Color32, Ui};
use egui_code_editor::{CodeEditor, Color32Theme, Syntax};

/// Token-resolved colors for the Python editor.
#[derive(Clone, Copy)]
pub struct EditorPalette {
    pub dark: bool,
    pub name: &'static str,
    pub bg: Color32,
    pub cursor: Color32,
    pub selection: Color32,
    pub comments: Color32,
    pub functions: Color32,
    pub keywords: Color32,
    pub literals: Color32,
    pub numerics: Color32,
    pub punctuation: Color32,
    pub strs: Color32,
    pub types: Color32,
    pub special: Color32,
}

impl EditorPalette {
    fn theme(&self) -> Color32Theme {
        Color32Theme {
            name: self.name.to_owned(),
            dark: self.dark,
            bg: self.bg,
            cursor: self.cursor,
            selection: self.selection,
            comments: self.comments,
            functions: self.functions,
            keywords: self.keywords,
            literals: self.literals,
            numerics: self.numerics,
            punctuation: self.punctuation,
            strs: self.strs,
            types: self.types,
            special: self.special,
        }
    }
}

pub struct EditorWidget {
    syntax: Syntax,
    palette: EditorPalette,
}

impl Default for EditorWidget {
    fn default() -> Self {
        Self {
            syntax: Syntax::python(),
            palette: EditorPalette {
                dark: true,
                name: "NumSpace Dark",
                bg: Color32::from_rgb(0x18, 0x18, 0x15),
                cursor: Color32::from_rgb(0xE9, 0xE5, 0xDB),
                selection: Color32::from_rgb(0x2A, 0x4D, 0x49),
                comments: Color32::from_rgb(0x8E, 0x89, 0x7D),
                functions: Color32::from_rgb(0xE9, 0xE5, 0xDB),
                keywords: Color32::from_rgb(0x7D, 0xBB, 0xE6),
                literals: Color32::from_rgb(0x7D, 0xBB, 0xE6),
                numerics: Color32::from_rgb(0xE6, 0xB5, 0x68),
                punctuation: Color32::from_rgb(0xA0, 0x9A, 0x8D),
                strs: Color32::from_rgb(0x78, 0xD0, 0x9A),
                types: Color32::from_rgb(0xCB, 0xC6, 0xBA),
                special: Color32::from_rgb(0xE6, 0xB5, 0x68),
            },
        }
    }
}

impl EditorWidget {
    pub fn set_palette(&mut self, palette: EditorPalette) {
        self.palette = palette;
    }

    pub fn show(&mut self, ui: &mut Ui, code: &mut String) -> egui::widgets::text_edit::TextEditOutput {
        let rows = ((ui.available_height() / 21.0).floor() as usize).max(8);
        let theme = self.palette.theme();
        let (out, _tokens) = CodeEditor::default()
            .id_source("numspace_editor")
            .with_rows(rows)
            .with_theme(&theme)
            .with_fontsize(14.0)
            .with_numlines(true)
            .vscroll(true)
            .desired_width(f32::INFINITY)
            .show(ui, code, &self.syntax);
        out
    }
}
