use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::event::Event;

pub trait EventSink {
    fn begin_backtest(&mut self) {}
    fn record(&mut self, event: Event);
    fn end_backtest(&mut self) {}
    fn name(&self) -> &str;
}

#[derive(Default)]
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

pub struct JsonEventSink {
    writer: Option<BufWriter<File>>,
    first: bool,
    event_count: usize,
}

impl JsonEventSink {
    pub fn new(path: &Path) -> Result<Self, std::io::Error> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        write!(writer, "[")?;
        Ok(Self {
            writer: Some(writer),
            first: true,
            event_count: 0,
        })
    }
}

impl EventSink for JsonEventSink {
    fn begin_backtest(&mut self) {}

    fn record(&mut self, event: Event) {
        if let Some(ref mut w) = self.writer {
            let ser = event.to_serializable();
            let json = serde_json::to_string(&ser).unwrap_or_default();
            if self.first {
                self.first = false;
            } else {
                let _ = write!(w, ",");
            }
            let _ = write!(w, "\n  {}", json);
            self.event_count += 1;
        }
    }

    fn end_backtest(&mut self) {
        if let Some(mut w) = self.writer.take() {
            let _ = write!(w, "\n]");
            let _ = w.flush();
        }
    }

    fn name(&self) -> &str {
        "json"
    }
}
