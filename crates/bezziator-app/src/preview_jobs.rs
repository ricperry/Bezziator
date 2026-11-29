// SPDX-License-Identifier: GPL-3.0-or-later
//! One raster worker and no queued intermediate revisions. GTK only installs Cairo surfaces.
use super::*;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};
#[derive(Clone, PartialEq, Eq, Debug)]
struct Key {
    epoch: u64,
    hash: [u8; 32],
    hidden: BTreeSet<ObjectId>,
    backdrop: bool,
}
struct Running {
    key: Key,
    token: Option<PreviewToken>,
    receiver: mpsc::Receiver<std::result::Result<RasterPixels, PreviewIssue>>,
}
struct Backdrop {
    key: Key,
    raster: Raster,
}
pub(super) struct ReferencePaint {
    png: Arc<Vec<u8>>,
    surface: cairo::ImageSurface,
}
#[derive(Default)]
pub(crate) struct Scheduler {
    epoch: u64,
    running: Option<Running>,
    backdrop: Option<Backdrop>,
    backdrop_failed: Option<Key>,
    reference: Option<ReferencePaint>,
    pub pending: bool,
    pub failed: bool,
    paper_size: Option<(f64, f64)>,
    pub live_paths: BTreeSet<ObjectId>,
    pub stale_results: u64,
}

impl Scheduler {
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"pending":self.pending,"failed":self.failed,"running":self.running(),"stale_results":self.stale_results,"live_paths":self.live_paths.iter().map(|id|id.0.to_string()).collect::<Vec<_>>(),"backdrop_ready":self.backdrop.is_some(),"epoch":self.epoch})
    }
    pub fn reset(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.backdrop = None;
        self.backdrop_failed = None;
        self.reference = None;
        self.pending = false;
        self.failed = false;
        self.paper_size = None;
        self.live_paths.clear();
    }
    pub fn running(&self) -> bool {
        self.running.is_some()
    }
    pub fn paper_size(&self) -> Option<(f64, f64)> {
        self.paper_size
    }
    pub fn backdrop(&self) -> Option<&Raster> {
        self.backdrop.as_ref().map(|b| &b.raster)
    }
    pub fn paint_reference(&self, s: &Model, cr: &cairo::Context) -> Result<()> {
        let Some(paint) = &self.reference else {
            return Ok(());
        };
        let Some(image) = s.session.document().reference_image()? else {
            return Ok(());
        };
        if !Arc::ptr_eq(&paint.png, &image.png) || !image.pose.visible {
            return Ok(());
        }
        let map = image.pose.matrix()?.then(screen_map(s)?)?;
        let [a, b, c, d, e, f] = map.values();
        cr.save().map_err(|e| Error(e.to_string()))?;
        cr.transform(cairo::Matrix::new(a, b, c, d, e, f));
        cr.set_source_surface(
            &paint.surface,
            -f64::from(image.width) / 2.,
            -f64::from(image.height) / 2.,
        )
        .map_err(|e| Error(e.to_string()))?;
        cr.paint_with_alpha(image.pose.opacity)
            .map_err(|e| Error(e.to_string()))?;
        cr.restore().map_err(|e| Error(e.to_string()))?;
        Ok(())
    }
}
pub(crate) fn install_poll(ui: &Rc<Ui>) {
    let weak = Rc::downgrade(ui);
    glib::timeout_add_local(Duration::from_millis(16), move || {
        let Some(ui) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if ui.state.borrow().preview_jobs.running() {
            ui.canvas.queue_draw();
        }
        glib::ControlFlow::Continue
    });
}
fn publish(
    s: &mut Model,
    token: PreviewToken,
    hidden: BTreeSet<ObjectId>,
    result: std::result::Result<Raster, PreviewIssue>,
) {
    let mut observations = Vec::new();
    let failed = result.is_err();
    match result {
        Ok(raster) => {
            if raster.scale < 1. {
                observations.push(PreviewObservation {
                    token: token.clone(),
                    subject: PreviewSubject::Document,
                    issue: PreviewIssue::Downsample {
                        scale: raster.scale,
                    },
                });
            }
            for id in &raster.limited {
                observations.push(PreviewObservation {
                    token: token.clone(),
                    subject: PreviewSubject::Object(*id),
                    issue: PreviewIssue::RootClip,
                });
            }
            if s.cache.is_none() && s.view.autofit {
                s.view.initialized = false;
            }
            s.preview_jobs.paper_size = Some(raster.size);
            s.cache = Some(raster);
        }
        Err(issue) => {
            s.status = issue.detail();
            s.cache = None;
            observations.push(PreviewObservation {
                token: token.clone(),
                subject: PreviewSubject::Document,
                issue,
            });
        }
    }
    s.preview_attempt = Some(PreviewAttempt {
        token,
        observations,
        failed,
        hidden_objects: hidden,
    });
}
pub(super) fn update(s: &mut Model) -> Result<()> {
    let hidden = s.session.preview_hidden_objects();
    let document = s.session.document_snapshot();
    let hash: [u8; 32] = Sha256::digest(document.source().as_bytes()).into();
    let full = Key {
        epoch: s.preview_jobs.epoch,
        hash,
        hidden: hidden.clone(),
        backdrop: false,
    };
    let mut moving = if s.session.edit_mode() {
        s.session.selection().edit_scope.clone()
    } else {
        s.session
            .selection()
            .selected
            .iter()
            .map(|r| r.object())
            .collect()
    };
    // Drawing can create a new provisional owner before it joins normal selection.
    // Include every changed/new geometry owner so live input never enters the static backdrop.
    if s.session.operation_active() {
        for object in document.objects() {
            if s.session
                .committed_document()
                .object(object.id)
                .map_or(true, |old| {
                    old.path != object.path || old.local_to_document != object.local_to_document
                })
            {
                moving.insert(object.id);
            }
        }
    }
    moving.retain(|id| !hidden.contains(id));
    let mut backdrop_hidden = hidden.clone();
    backdrop_hidden.extend(&moving);
    let backdrop = Key {
        epoch: s.preview_jobs.epoch,
        hash: document.preview_backdrop_key(&backdrop_hidden),
        hidden: backdrop_hidden,
        backdrop: true,
    };
    if s.preview_jobs
        .backdrop
        .as_ref()
        .is_some_and(|b| b.key != backdrop)
    {
        s.preview_jobs.backdrop = None;
    }
    if s.preview_attempt
        .as_ref()
        .is_some_and(|a| a.token.source_sha256 != hash || a.hidden_objects != hidden)
    {
        s.cache = None;
    }
    // A result is installable only for the current document epoch and desired source/visibility.
    let ready = s
        .preview_jobs
        .running
        .as_ref()
        .and_then(|job| match job.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(PreviewIssue::WorkerFailure(
                "preview worker disconnected".into(),
            ))),
            Err(mpsc::TryRecvError::Empty) => None,
        });
    if let Some(result) = ready {
        let job = s.preview_jobs.running.take().unwrap();
        let expected = if job.key.backdrop { &backdrop } else { &full };
        if job.key != *expected {
            s.preview_jobs.stale_results += 1;
        } else {
            let result = result.and_then(|mut pixels| {
                if let Some((png, width, height, data)) = pixels.reference.take() {
                    let surface = cairo::ImageSurface::create_for_data(
                        data,
                        cairo::Format::ARgb32,
                        width as i32,
                        height as i32,
                        width as i32 * 4,
                    )
                    .map_err(|e| PreviewIssue::AllocationFailure(e.to_string()))?;
                    s.preview_jobs.reference = Some(ReferencePaint { png, surface });
                }
                pixels.into_raster()
            });
            if job.key.backdrop {
                match result {
                    Ok(raster) => {
                        s.preview_jobs.paper_size = Some(raster.size);
                        s.preview_jobs.backdrop = Some(Backdrop {
                            key: job.key,
                            raster,
                        });
                        s.preview_jobs.backdrop_failed = None;
                    }
                    Err(issue) => {
                        s.preview_jobs.backdrop = None;
                        s.preview_jobs.backdrop_failed = Some(job.key);
                        s.status = issue.detail();
                    }
                }
            } else {
                publish(s, job.token.unwrap(), job.key.hidden, result);
            }
        }
    }
    let full_ready = s.cache.is_some()
        && s.preview_attempt.as_ref().is_some_and(|a| {
            a.token.source_sha256 == hash && a.hidden_objects == hidden && !a.failed
        });
    let full_failed = s
        .preview_attempt
        .as_ref()
        .is_some_and(|a| a.token.source_sha256 == hash && a.hidden_objects == hidden && a.failed);
    let backdrop_ready = s
        .preview_jobs
        .backdrop
        .as_ref()
        .is_some_and(|b| b.key == backdrop);
    let operation = s.session.operation_active() && !s.session.reference_transform_active();
    let request = if operation || full_ready && !moving.is_empty() && !backdrop_ready {
        (!backdrop_ready && s.preview_jobs.backdrop_failed.as_ref() != Some(&backdrop))
            .then_some(backdrop.clone())
    } else {
        (!full_ready && !full_failed).then_some(full.clone())
    };
    s.preview_jobs.pending = !full_ready || operation;
    s.preview_jobs.failed =
        full_failed || operation && s.preview_jobs.backdrop_failed.as_ref() == Some(&backdrop);
    s.preview_jobs.live_paths = if s.preview_jobs.pending {
        if backdrop_ready {
            moving
        } else {
            document
                .objects()
                .iter()
                .filter(|o| o.visible && !hidden.contains(&o.id))
                .map(|o| o.id)
                .collect()
        }
    } else {
        BTreeSet::new()
    };
    if s.preview_jobs.running.is_none()
        && let Some(key) = request
    {
        let (sender, receiver) = mpsc::sync_channel(1);
        let token = if key.backdrop {
            None
        } else {
            s.render_generation = s.render_generation.wrapping_add(1);
            Some(document.preview_token(&PreviewProfile::cpu(), s.render_generation))
        };
        let excluded = key.hidden.clone();
        let need_reference = document
            .reference_image()
            .ok()
            .flatten()
            .is_some_and(|image| {
                s.preview_jobs
                    .reference
                    .as_ref()
                    .is_none_or(|paint| !Arc::ptr_eq(&paint.png, &image.png))
            });
        let result = std::thread::Builder::new()
            .name("bezziator-preview".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    RasterPixels::build_with_reference(&document, &excluded, need_reference)
                }))
                .unwrap_or_else(|_| {
                    Err(PreviewIssue::WorkerFailure(
                        "preview worker panicked".into(),
                    ))
                });
                let _ = sender.send(result);
            });
        if let Err(error) = result {
            let issue = PreviewIssue::WorkerFailure(error.to_string());
            if let Some(token) = token {
                publish(s, token, key.hidden, Err(issue));
            } else {
                s.preview_jobs.backdrop_failed = Some(key);
                s.status = issue.detail();
            }
        } else {
            s.preview_jobs.running = Some(Running {
                key,
                token,
                receiver,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn model() -> Model {
        new_model(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><path id='moving' d='M10 20C20 0 40 0 50 20' fill='none' stroke='red'/><path id='stationary' d='M0 80H100' stroke='blue'/></svg>")).unwrap(),None)
    }
    fn settle(s: &mut Model, backdrop: bool) {
        let start = std::time::Instant::now();
        loop {
            update(s).unwrap();
            if !s.preview_jobs.running()
                && (if backdrop {
                    s.preview_jobs.backdrop().is_some()
                } else {
                    s.cache.is_some()
                })
            {
                return;
            }
            assert!(
                start.elapsed().as_secs() < 5,
                "bounded raster worker failed to settle"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    #[test]
    fn static_backdrop_survives_motion_then_full_commit_and_cancel_are_fresh() {
        let mut s = model();
        settle(&mut s, false);
        let original = s.session.document().source().to_string();
        s.session.cycle_path_or_node(false).unwrap();
        let id = s.session.selection().active.unwrap().object();
        let mut selection = s.session.selection().clone();
        selection.edit_scope.insert(id);
        s.session.set_selection(selection).unwrap();
        s.session.set_edit_mode(true).unwrap();
        s.session.cycle_path_or_node(false).unwrap();
        settle(&mut s, true);
        let backdrop_key = s.preview_jobs.backdrop.as_ref().unwrap().key.clone();
        s.session.begin_transform().unwrap();
        for x in [5., 10., -10., 0., 15.] {
            s.session
                .preview_transform(bezziator_session::Transform::Move { x, y: 0. })
                .unwrap();
            update(&mut s).unwrap();
            assert!(s.preview_jobs.pending);
            assert_eq!(s.preview_jobs.backdrop.as_ref().unwrap().key, backdrop_key);
            assert_eq!(s.preview_jobs.live_paths, BTreeSet::from([id]));
            assert!(!s.preview_jobs.running());
        }
        s.session.cancel();
        settle(&mut s, false);
        assert_eq!(s.session.document().source(), original);
        s.session.begin_transform().unwrap();
        s.session
            .preview_transform(bezziator_session::Transform::Move { x: 15., y: 0. })
            .unwrap();
        s.session.confirm().unwrap();
        settle(&mut s, false);
        assert!(!s.preview_jobs.pending);
        assert_eq!(
            s.preview_attempt.as_ref().unwrap().token.source_sha256,
            <[u8; 32]>::from(Sha256::digest(s.session.document().source().as_bytes()))
        );
    }
    #[test]
    fn pending_old_document_and_hidden_results_are_discarded_and_current_failure_clears_raster() {
        let mut s = model();
        settle(&mut s, false);
        let (sender, receiver) = mpsc::sync_channel(1);
        let old = Key {
            epoch: s.preview_jobs.epoch,
            hash: [7; 32],
            hidden: BTreeSet::new(),
            backdrop: false,
        };
        sender
            .send(Err(PreviewIssue::WorkerFailure(
                "old document failure must not publish".into(),
            )))
            .unwrap();
        s.preview_jobs.running = Some(Running {
            key: old,
            token: None,
            receiver,
        });
        s.session=Session::new(SvgDocument::parse(format!("<svg xmlns='{SVG_NS}' width='100' height='100'><path d='M0 0L100 100' stroke='green'/></svg>")).unwrap());
        reset_document_view(&mut s);
        assert!(s.cache.is_none());
        assert!(s.preview_jobs.backdrop().is_none());
        update(&mut s).unwrap();
        assert_eq!(s.preview_jobs.stale_results, 1);
        assert!(!s.status.contains("old document failure"));
        settle(&mut s, false);
        let id = s.session.document().objects()[0].id;
        let (sender, receiver) = mpsc::sync_channel(1);
        let old = Key {
            epoch: s.preview_jobs.epoch,
            hash: s.session.document().preview_backdrop_key(&BTreeSet::new()),
            hidden: BTreeSet::new(),
            backdrop: true,
        };
        sender
            .send(Err(PreviewIssue::WorkerFailure(
                "old visibility failure".into(),
            )))
            .unwrap();
        s.preview_jobs.running = Some(Running {
            key: old,
            token: None,
            receiver,
        });
        s.session.cycle_path_or_node(false).unwrap();
        s.session
            .apply_visibility(VisibilityCommand::HideSelected, &BTreeSet::from([id]))
            .unwrap();
        update(&mut s).unwrap();
        assert_eq!(s.preview_jobs.stale_results, 2);
        settle(&mut s, false);
        let (sender, receiver) = mpsc::sync_channel(1);
        sender
            .send(Err(PreviewIssue::WorkerFailure(
                "current render failed".into(),
            )))
            .unwrap();
        let hidden = s.session.preview_hidden_objects();
        let hash = Sha256::digest(s.session.document().source().as_bytes()).into();
        s.preview_jobs.running = Some(Running {
            key: Key {
                epoch: s.preview_jobs.epoch,
                hash,
                hidden,
                backdrop: false,
            },
            token: Some(
                s.session
                    .document()
                    .preview_token(&PreviewProfile::cpu(), 99),
            ),
            receiver,
        });
        update(&mut s).unwrap();
        assert!(s.cache.is_none());
        assert!(s.preview_jobs.failed);
        assert!(s.status.contains("current render failed"));
        assert!(!s.preview_jobs.running());
        update(&mut s).unwrap();
        assert!(!s.preview_jobs.running());
    }
}
