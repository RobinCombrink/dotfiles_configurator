use {
    super::Advancing,
    gix::{
        odb::pack::index::write::ProgressId,
        progress::{
            Count, Id, MessageLevel, NestedProgress, Progress, Step, StepShared, UNKNOWN, Unit,
        },
    },
    std::sync::{Arc, atomic::Ordering},
};

pub struct ObjectsReceived {
    advancing: Arc<Advancing>,
    stage: Id,
    step: StepShared,
}

impl ObjectsReceived {
    pub fn shown_by(advancing: Arc<Advancing>) -> Self {
        Self::at(advancing, UNKNOWN)
    }

    fn at(advancing: Arc<Advancing>, stage: Id) -> Self {
        Self {
            advancing,
            stage,
            step: StepShared::default(),
        }
    }

    fn counts_what_arrives(&self) -> bool {
        self.stage == Id::from(ProgressId::IndexObjects)
    }

    fn name_the_total(&self, total: Option<Step>) {
        if let Some(total) = total
            && self.counts_what_arrives()
        {
            self.advancing.set_length(total as u64);
        }
    }

    fn show(&self, received: Step) {
        if self.counts_what_arrives() {
            self.advancing.set_position(received as u64);
        }
    }
}

impl Count for ObjectsReceived {
    fn set(&self, step: Step) {
        self.step.store(step, Ordering::Relaxed);
        self.show(step);
    }

    fn step(&self) -> Step {
        self.step.load(Ordering::Relaxed)
    }

    fn inc_by(&self, step: Step) {
        let before = self.step.fetch_add(step, Ordering::Relaxed);
        self.show(before + step);
    }

    fn counter(&self) -> StepShared {
        Arc::clone(&self.step)
    }
}

impl Progress for ObjectsReceived {
    fn init(&mut self, max: Option<Step>, _unit: Option<Unit>) {
        self.name_the_total(max);
    }

    fn set_max(&mut self, max: Option<Step>) -> Option<Step> {
        self.name_the_total(max);
        None
    }

    fn set_name(&mut self, _name: String) {}

    fn name(&self) -> Option<String> {
        None
    }

    fn id(&self) -> Id {
        self.stage
    }

    fn message(&self, _level: MessageLevel, _message: String) {}
}

impl NestedProgress for ObjectsReceived {
    type SubProgress = Self;

    fn add_child(&mut self, name: impl Into<String>) -> Self {
        self.add_child_with_id(name, UNKNOWN)
    }

    fn add_child_with_id(&mut self, _name: impl Into<String>, id: Id) -> Self {
        Self::at(Arc::clone(&self.advancing), id)
    }
}
