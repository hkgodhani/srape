use crate::event::Event;

pub trait EventSink {
    fn begin_backtest(&mut self) {}
    fn record(&mut self, event: Event);
    fn end_backtest(&mut self) {}
    fn name(&self) -> &str;
}

pub struct MemoryEventSink {
    pub events: Vec<Event>,
}

impl MemoryEventSink {
    pub fn new() -> Self {
        Self { events: Vec::new() }
    }
}

impl EventSink for MemoryEventSink {
    fn record(&mut self, event: Event) {
        self.events.push(event);
    }

    fn name(&self) -> &str {
        "memory"
    }
}

pub struct NullEventSink;

impl EventSink for NullEventSink {
    fn record(&mut self, _event: Event) {}

    fn name(&self) -> &str {
        "null"
    }
}
