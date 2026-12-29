//! The fonts that can be used in the exports: those that are always there, and those that
//! the user imported once for all the projects.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use ttf_parser::{Face, Language, PlatformId, name_id};

use super::media_tools;
use super::project::ProjectError;
use super::storage;

/// The identifier of the font that comes with the application.
pub(super) const DEFAULT: &str = "montserrat";
const MONTSERRAT: &[u8] = include_bytes!("../../fonts/Montserrat-ExtraBold.ttf");

/// The fonts of macOS that suit a short text over an image.
const SYSTEM_DIR: &str = "/System/Library/Fonts/Supplemental";
const SYSTEM_FONTS: [(&str, &str); 6] = [
    ("arial-black", "Arial Black.ttf"),
    ("arial-rounded", "Arial Rounded Bold.ttf"),
    ("comic-sans", "Comic Sans MS Bold.ttf"),
    ("din-condensed", "DIN Condensed Bold.ttf"),
    ("impact", "Impact.ttf"),
    ("trebuchet", "Trebuchet MS Bold.ttf"),
];

const EXTENSIONS: [&str; 2] = ["ttf", "otf"];

/// A font of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FontChoice {
    /// What the settings of a project refer to.
    pub id: String,
    pub name: String,
    /// The user added it.
    pub imported: bool,
}

/// Lists the fonts that can be used now, the imported ones last.
pub(super) fn list(data_dir: &Path) -> Vec<FontChoice> {
    let system = SYSTEM_FONTS.iter().map(|(id, _)| (*id).to_owned());
    let choice = |id: String, imported| {
        let name = load(data_dir, &id)?.name;
        Some(FontChoice { id, name, imported })
    };
    let mut fonts: Vec<FontChoice> = [DEFAULT.to_owned()]
        .into_iter()
        .chain(system)
        .filter_map(|id| choice(id, false))
        .collect();
    let mut imported: Vec<FontChoice> = imported_files(data_dir)
        .into_iter()
        .filter_map(|(id, _)| choice(id, true))
        .collect();
    imported.sort_by_key(|font| font.name.to_lowercase());
    fonts.extend(imported);
    fonts
}

/// Copies a font in the application data, so that every project can use it even when the
/// original is deleted. The same font is only kept once.
pub(super) fn import(data_dir: &Path, file: &Path) -> Result<FontChoice, ProjectError> {
    let bytes = fs::read(file).map_err(|_| ProjectError::UnreadableFont)?;
    if Face::parse(&bytes, 0).is_ok_and(|face| face.is_variable()) {
        return Err(ProjectError::VariableFont);
    }
    let font = Font::new(bytes).ok_or(ProjectError::UnreadableFont)?;
    let known = imported_files(data_dir)
        .into_iter()
        .find(|(_, path)| fs::read(path).is_ok_and(|known| known == font.bytes));
    let id = match known {
        Some((id, _)) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            let path = dir(data_dir).join(format!("{id}.{}", font.extension()));
            storage::write(&path, &font.bytes).map_err(|error| ProjectError::NotSaved {
                reason: error.to_string(),
            })?;
            id
        }
    };
    Ok(FontChoice {
        id,
        name: font.name,
        imported: true,
    })
}

/// Returns `None` when this font is not there any more, or cannot be used.
pub(super) fn load(data_dir: &Path, id: &str) -> Option<Font> {
    if id == DEFAULT {
        return Font::new(MONTSERRAT.to_vec());
    }
    let path = match SYSTEM_FONTS.iter().find(|(system, _)| *system == id) {
        Some((_, file)) => Path::new(SYSTEM_DIR).join(file),
        None => {
            let mut files = imported_files(data_dir).into_iter();
            files.find(|(imported, _)| imported == id)?.1
        }
    };
    Font::new(fs::read(path).ok()?)
}

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("fonts")
}

/// The identifier and the path of each imported font.
fn imported_files(data_dir: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(dir(data_dir)).into_iter().flatten().flatten();
    entries
        .map(|entry| entry.path())
        .filter(|path| {
            let extension = path.extension().and_then(|extension| extension.to_str());
            extension.is_some_and(|extension| EXTENSIONS.contains(&extension))
        })
        .filter_map(|path| Some((path.file_stem()?.to_str()?.to_owned(), path)))
        .collect()
}

/// A font that FFmpeg can draw with, which also measures the text as it will be drawn.
pub(super) struct Font {
    bytes: Vec<u8>,
    /// Shown to the user.
    name: String,
    /// What the `ass` filter finds the font by.
    ass_name: String,
}

impl Font {
    fn new(bytes: Vec<u8>) -> Option<Self> {
        let face = Face::parse(&bytes, 0).ok()?;
        // The `ass` filter only reads these names too. Some fonts have one for each language.
        let read = |id| {
            let names = face.names().into_iter();
            names
                .filter(|name| name.platform_id == PlatformId::Windows && name.name_id == id)
                .filter_map(|name| Some((name.language(), name.to_string()?)))
                .filter(|(_, name)| !name.trim().is_empty())
                .min_by_key(|(language, _)| *language != Language::English_UnitedStates)
                .map(|(_, name)| name)
        };
        read(name_id::FAMILY)?;
        let name = read(name_id::FULL_NAME)?;
        // The filter knows the fonts with this kind of outlines by another name.
        let ass_name = if face.tables().cff.is_some() {
            read(name_id::POST_SCRIPT_NAME)?
        } else {
            name.clone()
        };
        // These characters would end the name in an ASS file. A font without letters is not
        // one for text.
        if ass_name.contains([',', '\n', '\r']) || face.glyph_index('a').is_none() {
            return None;
        }
        Some(Self {
            bytes,
            name,
            ass_name,
        })
    }

    pub(super) fn ass_name(&self) -> &str {
        &self.ass_name
    }

    fn face(&self) -> Face<'_> {
        Face::parse(&self.bytes, 0).expect("the font was read when it was loaded")
    }

    fn extension(&self) -> &'static str {
        EXTENSIONS[usize::from(self.face().tables().cff.is_some())]
    }

    /// Above and below the base line, compared with the size of the font. The `ass` filter
    /// uses the Windows metrics.
    fn extent(&self) -> (f64, f64) {
        let face = self.face();
        let windows = face.tables().os2.map(|os2| {
            let below = -f64::from(os2.windows_descender());
            (f64::from(os2.windows_ascender()), below)
        });
        let (above, below) = windows
            .filter(|(above, below)| above + below > 0.0)
            .unwrap_or((f64::from(face.ascender()), -f64::from(face.descender())));
        let units = f64::from(face.units_per_em());
        (above / units, below / units)
    }

    /// The height of a line, compared with the size of the font. An ASS file asks for the
    /// height of a line, not for the size of the font.
    pub(super) fn line_height(&self) -> f64 {
        let (above, below) = self.extent();
        above + below
    }

    /// How far the middle of the capitals is under the middle of the line, compared with the
    /// size of the font.
    pub(super) fn capitals_offset(&self) -> f64 {
        let face = self.face();
        let units = f64::from(face.units_per_em());
        let capitals = face.capital_height().filter(|height| *height > 0);
        let capitals = capitals.map_or(0.7, |height| f64::from(height) / units);
        let (above, below) = self.extent();
        (above - capitals / 2.0) - (above + below) / 2.0
    }

    /// Compared with the size of the font.
    pub(super) fn width(&self, text: &str) -> f64 {
        let face = self.face();
        let units = f64::from(face.units_per_em());
        let advance = |character| {
            let glyph = face.glyph_index(character);
            let advance = glyph.and_then(|glyph| face.glyph_hor_advance(glyph));
            // Drawn with another font, unknown here: at worst, it is as wide as high.
            advance.map_or(units, f64::from)
        };
        text.chars().map(advance).sum::<f64>() / units
    }

    /// Makes the font available to the `ass` filter, in a new folder.
    pub(super) fn install(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir(dir)?;
        fs::write(dir.join(format!("font.{}", self.extension())), &self.bytes)
    }
}

/// Draws an ASS file, with the font installed in `fonts_dir`.
pub(super) fn ass_filter(ass: &Path, fonts_dir: &Path) -> String {
    format!(
        "ass=filename={}:fontsdir={}",
        media_tools::filter_value(ass),
        media_tools::filter_value(fonts_dir)
    )
}
