use pwnpi_core::{ActionKind, TriggerAction, TriggerEvent};
use std::collections::HashSet;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tracing::{info, warn};

/// Event bus and TriggerAction evaluator for PwnPi.
pub struct TriggerEngine {
    rules: Arc<Mutex<Vec<TriggerAction>>>,
    fired_oneshot: Arc<Mutex<HashSet<String>>>,
    tx: broadcast::Sender<TriggerEvent>,
}

impl Default for TriggerEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TriggerEngine {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            rules: Arc::new(Mutex::new(Vec::new())),
            fired_oneshot: Arc::new(Mutex::new(HashSet::new())),
            tx,
        }
    }

    pub fn set_rules(&self, rules: Vec<TriggerAction>) {
        *self.rules.lock().expect("rules lock") = rules;
        self.fired_oneshot.lock().expect("oneshot lock").clear();
    }

    pub fn list_rules(&self) -> Vec<TriggerAction> {
        self.rules.lock().expect("rules lock").clone()
    }

    pub fn emit(&self, ev: TriggerEvent) -> Vec<ActionKind> {
        let _ = self.tx.send(ev.clone());
        let rules = self.rules.lock().expect("rules lock").clone();
        let mut fired = self.fired_oneshot.lock().expect("oneshot lock");
        let mut actions = Vec::new();

        for rule in rules {
            if !rule.enabled {
                continue;
            }
            if rule.one_shot && fired.contains(&rule.id) {
                continue;
            }
            if matches_event(&rule.trigger, &ev) {
                if rule.one_shot {
                    fired.insert(rule.id.clone());
                }
                info!("trigger '{}' matched {:?}", rule.name, ev);
                if let ActionKind::RunShellScript { command } = &rule.action {
                    let cmd = command.clone();
                    tokio::spawn(async move {
                        let res = tokio::task::spawn_blocking(move || {
                            Command::new("/bin/sh").args(["-c", &cmd]).status()
                        })
                        .await;
                        if let Err(e) = res {
                            warn!("trigger shell task error: {e}");
                        }
                    });
                } else if let ActionKind::LogMessage { message } = &rule.action {
                    info!("trigger log: {message}");
                } else {
                    actions.push(rule.action.clone());
                }
            }
        }
        actions
    }
}

fn matches_event(rule: &TriggerEvent, ev: &TriggerEvent) -> bool {
    match (rule, ev) {
        (TriggerEvent::ServiceStarted, TriggerEvent::ServiceStarted) => true,
        (TriggerEvent::UsbConnected, TriggerEvent::UsbConnected) => true,
        (TriggerEvent::UsbDisconnected, TriggerEvent::UsbDisconnected) => true,
        (TriggerEvent::WifiApStarted, TriggerEvent::WifiApStarted) => true,
        (TriggerEvent::WifiStaConnected, TriggerEvent::WifiStaConnected) => true,
        (
            TriggerEvent::DhcpLeaseGranted { interface: a },
            TriggerEvent::DhcpLeaseGranted { interface: b },
        ) => a.is_empty() || a == b,
        (TriggerEvent::GpioTriggered { pin: a }, TriggerEvent::GpioTriggered { pin: b }) => a == b,
        _ => false,
    }
}
