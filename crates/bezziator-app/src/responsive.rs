// SPDX-License-Identifier: GPL-3.0-or-later
//! Shrinkable native container: wide child minima cannot prevent entering narrow mode.
use gtk::{glib, prelude::*, subclass::prelude::*};
use std::cell::{Cell, RefCell};
mod imp {
    use super::*;
    #[derive(Default)]
    pub struct Responsive {
        pub canvas: RefCell<Option<gtk::Widget>>,
        pub inspector: RefCell<Option<gtk::Widget>>,
        pub back: RefCell<Option<gtk::Button>>,
        pub show: Cell<bool>,
        pub settings: Cell<bool>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Responsive {
        const NAME: &'static str = "BezziatorResponsive";
        type Type = super::Responsive;
        type ParentType = gtk::Widget;
        fn class_init(klass: &mut Self::Class) {
            klass.set_accessible_role(gtk::AccessibleRole::Group);
        }
    }
    impl ObjectImpl for Responsive {
        fn dispose(&self) {
            if let Some(child) = self.canvas.borrow_mut().take() {
                child.unparent();
            }
            if let Some(child) = self.inspector.borrow_mut().take() {
                child.unparent();
            }
            self.back.borrow_mut().take();
        }
    }
    impl WidgetImpl for Responsive {
        fn measure(&self, orientation: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                (320, 1160, -1, -1)
            } else {
                (360, 760, -1, -1)
            }
        }
        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.obj().layout(width, height, baseline);
        }
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            for child in [&*self.canvas.borrow(), &*self.inspector.borrow()]
                .into_iter()
                .flatten()
            {
                if child.is_visible() {
                    self.obj().snapshot_child(child, snapshot);
                }
            }
        }
    }
}
glib::wrapper! {pub struct Responsive(ObjectSubclass<imp::Responsive>) @extends gtk::Widget,@implements gtk::Accessible,gtk::Buildable,gtk::ConstraintTarget;}
impl Responsive {
    pub fn focus_settings(&self) {
        if let Some(inspector) = self.imp().inspector.borrow().as_ref() {
            inspector.child_focus(gtk::DirectionType::TabForward);
        }
    }
    pub fn new(
        canvas: &impl IsA<gtk::Widget>,
        inspector: &impl IsA<gtk::Widget>,
        back: &gtk::Button,
    ) -> Self {
        let obj: Self = glib::Object::new();
        let imp = obj.imp();
        let canvas = canvas.clone().upcast::<gtk::Widget>();
        let inspector = inspector.clone().upcast::<gtk::Widget>();
        canvas.set_parent(&obj);
        inspector.set_parent(&obj);
        *imp.canvas.borrow_mut() = Some(canvas);
        *imp.inspector.borrow_mut() = Some(inspector);
        *imp.back.borrow_mut() = Some(back.clone());
        obj.set_hexpand(true);
        obj.set_vexpand(true);
        obj
    }
    pub fn is_narrow(&self) -> bool {
        let preferred = self.preferred();
        (self.width() as f64) < preferred + (preferred * 28. / 24.).max(376.)
    }
    fn preferred(&self) -> f64 {
        let metrics = self.pango_context().metrics(None, None);
        (metrics.approximate_digit_width() as f64 / gtk::pango::SCALE as f64 * 36.).max(260.)
    }
    pub fn state(&self, show: bool, settings: bool) {
        let imp = self.imp();
        let changed_show = imp.show.replace(show) != show;
        let changed_settings = imp.settings.replace(settings) != settings;
        if changed_show || changed_settings {
            self.queue_allocate();
        }
        self.layout(self.width(), self.height(), -1);
    }
    fn layout(&self, width: i32, height: i32, baseline: i32) {
        if width <= 0 || height <= 0 {
            return;
        }
        let imp = self.imp();
        let preferred = self.preferred() as i32;
        let narrow = (width as f64) < self.preferred() + (self.preferred() * 28. / 24.).max(376.);
        let canvas = imp.canvas.borrow();
        let inspector = imp.inspector.borrow();
        let show_inspector = if narrow {
            imp.settings.get()
        } else {
            imp.show.get()
        };
        let show_canvas = !narrow || !show_inspector;
        if let Some(back) = &*imp.back.borrow() {
            back.set_visible(narrow && show_inspector);
        }
        if let Some(canvas) = canvas.as_ref() {
            canvas.set_visible(show_canvas);
            if show_canvas {
                canvas.allocate(
                    if show_inspector {
                        width - preferred
                    } else {
                        width
                    },
                    height,
                    baseline,
                    None,
                );
            }
        }
        if let Some(inspector) = inspector.as_ref() {
            inspector.set_visible(show_inspector);
            inspector.set_width_request(-1);
            if show_inspector {
                let iw = if narrow { width } else { preferred };
                let x = if narrow { 0 } else { width - iw };
                let transform =
                    gtk::gsk::Transform::new().translate(&gtk::graphene::Point::new(x as f32, 0.));
                inspector.allocate(iw, height, baseline, Some(transform));
            }
        }
    }
}
