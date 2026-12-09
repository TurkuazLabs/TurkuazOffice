// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-presentation/src/model.rs
// Amac: Platform bagimsiz slide scene modelini tanimlar
// Modul - FileType: Model - Rust
// Version: 0.1.0
// Aciklama: Fixed-point geometry, stable identity ve immutable public read model
// Bagimli Oldugu Katman: Model

// Geometry uses 1/1000 point units; no float or OS rendering dependency.
pub(crate) const MAX_DIMENSION: u32 = 10_000_000;
pub(crate) const MAX_SLIDES: usize = 1_000;
pub(crate) const MAX_ELEMENTS_PER_SLIDE: usize = 1_000;
pub(crate) const MAX_TEXT_BYTES: usize = 64 * 1024;
pub(crate) const MAX_PRESENTATION_TEXT_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlideId(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementId(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlideSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextElement {
    pub(crate) id: ElementId,
    pub(crate) rect: SceneRect,
    pub(crate) text: String,
}

impl TextElement {
    #[must_use]
    pub fn id(&self) -> ElementId {
        self.id
    }

    #[must_use]
    pub fn rect(&self) -> SceneRect {
        self.rect
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slide {
    pub(crate) id: SlideId,
    pub(crate) elements: Vec<TextElement>,
}

impl Slide {
    #[must_use]
    pub fn id(&self) -> SlideId {
        self.id
    }

    #[must_use]
    pub fn elements(&self) -> &[TextElement] {
        &self.elements
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub(crate) size: SlideSize,
    pub(crate) revision: u64,
    pub(crate) next_id: u64,
    pub(crate) text_bytes: usize,
    pub(crate) slides: Vec<Slide>,
}

impl Presentation {
    #[must_use]
    pub fn size(&self) -> SlideSize {
        self.size
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn slides(&self) -> &[Slide] {
        &self.slides
    }
}
