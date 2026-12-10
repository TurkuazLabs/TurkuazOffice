// Dosya Yolu: REPO_ROOT/crates/turkuaz-office-presentation/src/service.rs
// Amac: Scene mutation ve veri butunlugu kurallarini uygular
// Modul - FileType: Service - Rust
// Version: 0.2.0
// Aciklama: Revision guard, bounded scene, stable ID ve element geometry/order/delete
// Bagimli Oldugu Katman: Service -> Model

use crate::model::{
    ElementId, MAX_DIMENSION, MAX_ELEMENTS_PER_SLIDE, MAX_PRESENTATION_TEXT_BYTES,
    MAX_SAFE_INTEGER, MAX_SLIDES, MAX_TEXT_BYTES, Presentation, SceneRect, Slide, SlideId,
    SlideSize, TextElement,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationError {
    InvalidSlideSize,
    InvalidGeometry,
    RevisionConflict,
    RevisionExhausted,
    IdentityExhausted,
    SlideLimit,
    ElementLimit,
    TextLimit,
    SlideNotFound,
    ElementNotFound,
    InvalidSlideIndex,
    InvalidElementIndex,
}

impl Presentation {
    /// Creates an empty, platform-independent presentation.
    ///
    /// # Errors
    /// Returns `InvalidSlideSize` for zero or oversized dimensions.
    pub fn new(size: SlideSize) -> Result<Self, PresentationError> {
        if size.width == 0
            || size.height == 0
            || size.width > MAX_DIMENSION
            || size.height > MAX_DIMENSION
        {
            return Err(PresentationError::InvalidSlideSize);
        }
        Ok(Self {
            size,
            revision: 0,
            next_id: 1,
            text_bytes: 0,
            slides: Vec::new(),
        })
    }

    /// Appends a blank slide with a never-reused document-local ID.
    ///
    /// # Errors
    /// Returns a typed conflict or capacity error without mutation.
    pub fn append_slide(&mut self, expected: u64) -> Result<SlideId, PresentationError> {
        let revision = self.next_revision(expected)?;
        if self.slides.len() >= MAX_SLIDES {
            return Err(PresentationError::SlideLimit);
        }
        let id = SlideId(self.allocate_id()?);
        self.slides.push(Slide {
            id,
            elements: Vec::new(),
        });
        self.revision = revision;
        Ok(id)
    }

    /// Inserts a bounded text element into an existing slide.
    ///
    /// # Errors
    /// Rejects stale revisions, invalid geometry, and resource limits.
    pub fn append_text(
        &mut self,
        expected: u64,
        slide: SlideId,
        rect: SceneRect,
        text: String,
    ) -> Result<ElementId, PresentationError> {
        let revision = self.next_revision(expected)?;
        self.validate_rect(rect)?;
        let index = self.slide_index(slide)?;
        if self.slides[index].elements.len() >= MAX_ELEMENTS_PER_SLIDE {
            return Err(PresentationError::ElementLimit);
        }
        let total = self.validate_text(0, text.len())?;
        let id = ElementId(self.allocate_id()?);
        self.slides[index]
            .elements
            .push(TextElement { id, rect, text });
        self.text_bytes = total;
        self.revision = revision;
        Ok(id)
    }

    /// Replaces element text atomically. Identical text is a revision no-op.
    ///
    /// # Errors
    /// Returns a typed identity, revision, or text-budget error.
    pub fn set_text(
        &mut self,
        expected: u64,
        slide: SlideId,
        element: ElementId,
        text: String,
    ) -> Result<bool, PresentationError> {
        self.check_revision(expected)?;
        let (slide_index, element_index) = self.element_indices(slide, element)?;
        let previous = &self.slides[slide_index].elements[element_index].text;
        if previous == &text {
            return Ok(false);
        }
        let total = self.validate_text(previous.len(), text.len())?;
        let revision = self.next_revision(expected)?;
        self.slides[slide_index].elements[element_index].text = text;
        self.text_bytes = total;
        self.revision = revision;
        Ok(true)
    }

    /// Moves or resizes a text element without changing its identity or content.
    ///
    /// # Errors
    /// Returns a revision, identity, or geometry error without mutation.
    pub fn set_element_rect(
        &mut self,
        expected: u64,
        slide: SlideId,
        element: ElementId,
        rect: SceneRect,
    ) -> Result<bool, PresentationError> {
        self.check_revision(expected)?;
        let (slide_index, element_index) = self.element_indices(slide, element)?;
        self.validate_rect(rect)?;
        if self.slides[slide_index].elements[element_index].rect == rect {
            return Ok(false);
        }
        let revision = self.next_revision(expected)?;
        self.slides[slide_index].elements[element_index].rect = rect;
        self.revision = revision;
        Ok(true)
    }

    /// Moves an element to a zero-based final stacking position.
    /// Elements are ordered from back to front.
    ///
    /// # Errors
    /// Returns a revision, identity, or index error without mutation.
    pub fn move_element(
        &mut self,
        expected: u64,
        slide: SlideId,
        element: ElementId,
        destination: usize,
    ) -> Result<bool, PresentationError> {
        self.check_revision(expected)?;
        let (slide_index, source) = self.element_indices(slide, element)?;
        if destination >= self.slides[slide_index].elements.len() {
            return Err(PresentationError::InvalidElementIndex);
        }
        if source == destination {
            return Ok(false);
        }
        let revision = self.next_revision(expected)?;
        let elements = &mut self.slides[slide_index].elements;
        let item = elements.remove(source);
        elements.insert(destination, item);
        self.revision = revision;
        Ok(true)
    }

    /// Deletes an element and reclaims its text budget without reusing its ID.
    ///
    /// # Errors
    /// Returns a revision or identity error without mutation.
    pub fn remove_element(
        &mut self,
        expected: u64,
        slide: SlideId,
        element: ElementId,
    ) -> Result<(), PresentationError> {
        let revision = self.next_revision(expected)?;
        let (slide_index, element_index) = self.element_indices(slide, element)?;
        let item = self.slides[slide_index].elements.remove(element_index);
        self.text_bytes -= item.text.len();
        self.revision = revision;
        Ok(())
    }

    /// Moves a slide to a zero-based final position without changing its ID.
    ///
    /// # Errors
    /// Returns a typed conflict, identity, or index error.
    pub fn move_slide(
        &mut self,
        expected: u64,
        slide: SlideId,
        destination: usize,
    ) -> Result<bool, PresentationError> {
        self.check_revision(expected)?;
        let source = self.slide_index(slide)?;
        if destination >= self.slides.len() {
            return Err(PresentationError::InvalidSlideIndex);
        }
        if source == destination {
            return Ok(false);
        }
        let revision = self.next_revision(expected)?;
        let item = self.slides.remove(source);
        self.slides.insert(destination, item);
        self.revision = revision;
        Ok(true)
    }

    /// Deletes a slide and frees its text budget, but never reuses its IDs.
    ///
    /// # Errors
    /// Returns a typed identity or revision error without mutation.
    pub fn remove_slide(&mut self, expected: u64, slide: SlideId) -> Result<(), PresentationError> {
        let revision = self.next_revision(expected)?;
        let index = self.slide_index(slide)?;
        let removed = self.slides.remove(index);
        self.text_bytes -= removed
            .elements
            .iter()
            .map(|item| item.text.len())
            .sum::<usize>();
        self.revision = revision;
        Ok(())
    }

    fn check_revision(&self, expected: u64) -> Result<(), PresentationError> {
        if self.revision != expected {
            return Err(PresentationError::RevisionConflict);
        }
        Ok(())
    }

    fn next_revision(&self, expected: u64) -> Result<u64, PresentationError> {
        self.check_revision(expected)?;
        if self.revision >= MAX_SAFE_INTEGER {
            return Err(PresentationError::RevisionExhausted);
        }
        Ok(self.revision + 1)
    }

    fn allocate_id(&mut self) -> Result<u64, PresentationError> {
        if self.next_id > MAX_SAFE_INTEGER {
            return Err(PresentationError::IdentityExhausted);
        }
        let id = self.next_id;
        self.next_id += 1;
        Ok(id)
    }

    fn slide_index(&self, id: SlideId) -> Result<usize, PresentationError> {
        self.slides
            .iter()
            .position(|slide| slide.id == id)
            .ok_or(PresentationError::SlideNotFound)
    }

    fn element_indices(
        &self,
        slide: SlideId,
        element: ElementId,
    ) -> Result<(usize, usize), PresentationError> {
        let slide_index = self.slide_index(slide)?;
        let element_index = self.slides[slide_index]
            .elements
            .iter()
            .position(|item| item.id == element)
            .ok_or(PresentationError::ElementNotFound)?;
        Ok((slide_index, element_index))
    }

    fn validate_rect(&self, rect: SceneRect) -> Result<(), PresentationError> {
        if rect.width == 0
            || rect.height == 0
            || rect
                .x
                .checked_add(rect.width)
                .is_none_or(|end| end > self.size.width)
            || rect
                .y
                .checked_add(rect.height)
                .is_none_or(|end| end > self.size.height)
        {
            return Err(PresentationError::InvalidGeometry);
        }
        Ok(())
    }

    fn validate_text(&self, previous: usize, next: usize) -> Result<usize, PresentationError> {
        if next > MAX_TEXT_BYTES {
            return Err(PresentationError::TextLimit);
        }
        let total = self.text_bytes - previous + next;
        if total > MAX_PRESENTATION_TEXT_BYTES {
            return Err(PresentationError::TextLimit);
        }
        Ok(total)
    }
}
