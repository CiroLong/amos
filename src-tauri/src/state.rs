use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::Context;

use crate::collector::codex::CodexCollector;
use crate::collector::UsageCollector;
use crate::pricing::PricingTable;
use crate::scanner::Scanner;
use crate::storage::Storage;

pub struct AppState {
    pub storage: Arc<Mutex<Storage>>,
    pub scanner: Arc<Scanner>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&app_data_dir)
            .with_context(|| format!("create app data dir {}", app_data_dir.display()))?;
        let storage_path = app_data_dir.join("amos.sqlite");
        let storage = Storage::open(&storage_path)?;
        storage.init_schema()?;

        let storage = Arc::new(Mutex::new(storage));
        let collectors: Vec<Arc<dyn UsageCollector>> = vec![Arc::new(CodexCollector::new())];
        let scanner = Arc::new(Scanner::new(
            Arc::clone(&storage),
            collectors,
            PricingTable::codex_defaults(),
        ));

        Ok(Self { storage, scanner })
    }
}
