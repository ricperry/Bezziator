// SPDX-License-Identifier: GPL-3.0-or-later
//! Tracing uses the same captured operation and document history, without path selection.
use super::*;
pub use bezziator_svg::{ReferenceImage, ReferencePose};
impl Session {
    fn reference_operation(&mut self, document: SvgDocument, transform: bool) -> Result<()> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        self.operation = Some(Operation {
            reference_transform: transform,
            captured: self.current.clone(),
            seed: self.current.document.clone(),
            preview: Arc::new(document),
            selection: self.current.selection.clone(),
            validation_error: None,
            drawing: None,
            reshape: None,
            refinement: None,
            snap: None,
            construction_move: false,
            reversed_handles: BTreeSet::new(),
            relocated_refs: BTreeMap::new(),
            focus_adoption: None,
            visibility_copies: BTreeMap::new(),
        });
        Ok(())
    }
    pub fn replace_reference(
        &mut self,
        png: Vec<u8>,
        center: Point<Document>,
        fit_size: (f64, f64),
    ) -> Result<bool> {
        if self.operation.is_some() {
            return Err(Error("Finish or cancel the active operation first".into()));
        }
        let (w, h) = bezziator_svg::validate_reference_png(&png)?;
        let pose = if let Some(old) = self.current.document.reference_image()? {
            old.pose
        } else {
            finite(&[fit_size.0, fit_size.1])?;
            if fit_size.0 <= 0. || fit_size.1 <= 0. {
                return Err(Error("Reference fit dimensions must be positive".into()));
            }
            let scale = (fit_size.0 / f64::from(w)).min(fit_size.1 / f64::from(h));
            ReferencePose {
                cx: center.x,
                cy: center.y,
                scale: scale.clamp(0.01, 10000.),
                degrees: 0.,
                opacity: 0.6,
                visible: true,
                locked: true,
            }
        };
        let image = ReferenceImage {
            png: Arc::new(png),
            width: w,
            height: h,
            pose,
        };
        let doc = self.current.document.set_reference_image(Some(&image))?;
        self.reference_operation(doc, false)?;
        self.confirm()
    }
    pub fn set_reference_pose(&mut self, pose: ReferencePose) -> Result<bool> {
        let mut image = self
            .current
            .document
            .reference_image()?
            .ok_or_else(|| Error("No tracing reference loaded".into()))?
            .clone();
        if image.pose.locked
            && (image.pose.cx != pose.cx
                || image.pose.cy != pose.cy
                || image.pose.scale != pose.scale
                || image.pose.degrees != pose.degrees)
        {
            return Err(Error(
                "Unlock the reference before changing its pose".into(),
            ));
        }
        image.pose = pose;
        let doc = self.current.document.set_reference_image(Some(&image))?;
        self.reference_operation(doc, false)?;
        self.confirm()
    }
    pub fn remove_reference(&mut self) -> Result<bool> {
        let doc = self.current.document.set_reference_image(None)?;
        self.reference_operation(doc, false)?;
        self.confirm()
    }
    pub fn begin_reference_transform(&mut self) -> Result<()> {
        let r = self
            .current
            .document
            .reference_image()?
            .ok_or_else(|| Error("Load a tracing reference first".into()))?;
        if r.pose.locked {
            return Err(Error("Unlock the reference before adjusting it".into()));
        }
        if !r.pose.visible {
            return Err(Error("Show the reference before adjusting it".into()));
        }
        self.reference_operation((*self.current.document).clone(), true)
    }
    pub fn reference_transform_active(&self) -> bool {
        self.operation
            .as_ref()
            .is_some_and(|o| o.reference_transform)
    }
    pub fn preview_reference_transform(&mut self, request: Transform) -> Result<()> {
        let o = self
            .operation
            .as_ref()
            .ok_or_else(|| Error("No active reference transform".into()))?;
        let result = (|| {
            if !o.reference_transform {
                return Err(Error("Not a reference transform".into()));
            }
            let mut image = o
                .seed
                .reference_image()?
                .ok_or_else(|| Error("No tracing reference".into()))?
                .clone();
            let original = image.pose;
            match request {
                Transform::Move { x, y } => {
                    finite(&[x, y])?;
                    image.pose.cx += x;
                    image.pose.cy += y;
                }
                Transform::Rotate { degrees, pivot } => {
                    finite(&[degrees])?;
                    if pivot.x != original.cx || pivot.y != original.cy {
                        return Err(Error("Reference rotation uses its own center".into()));
                    }
                    if degrees % 360. == 0. {
                        return Ok(o.seed.clone());
                    }
                    image.pose.degrees = (original.degrees + degrees) % 360.;
                }
                Transform::Scale { x, y, pivot } => {
                    finite(&[x, y])?;
                    if x != y || x <= 0. || pivot.x != original.cx || pivot.y != original.cy {
                        return Err(Error(
                            "Reference scale is positive and uniform about its center".into(),
                        ));
                    }
                    image.pose.scale = original.scale * x;
                }
            }
            image.pose.validate()?;
            if image.pose == original {
                return Ok(o.seed.clone());
            }
            o.seed.set_reference_image(Some(&image)).map(Arc::new)
        })();
        let o = self.operation.as_mut().unwrap();
        match result {
            Ok(doc) => {
                o.preview = doc;
                o.validation_error = None;
                Ok(())
            }
            Err(e) => {
                o.validation_error = Some(e.clone());
                Err(e)
            }
        }
    }
}
