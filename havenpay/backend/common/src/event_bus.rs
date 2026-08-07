//! Event bus port (trait) and Tokio broadcast in-memory implementation.

use crate::events::DomainEvent;
use async_trait::async_trait;
use tokio::sync::broadcast;
use std::sync::Arc;

/// Error type for event bus publishing/subscription.
#[derive(Debug, thiserror::Error)]
pub enum EventBusError {
    #[error("failed to publish event: {0}")]
    PublishFailed(String),
    #[error("subscription error: {0}")]
    SubscriptionFailed(String),
}

/// Port: Async event bus publisher and subscriber interface.
#[async_trait]
pub trait EventBus: Send + Sync {
    async fn publish(&self, event: DomainEvent) -> Result<(), EventBusError>;
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent>;
}

/// In-memory broadcast-channel implementation of `EventBus`.
#[derive(Clone)]
pub struct InMemoryEventBus {
    sender: broadcast::Sender<DomainEvent>,
}

impl InMemoryEventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity);
        Self { sender }
    }
}

impl Default for InMemoryEventBus {
    fn default() -> Self {
        Self::new(1024)
    }
}

#[async_trait]
impl EventBus for InMemoryEventBus {
    async fn publish(&self, event: DomainEvent) -> Result<(), EventBusError> {
        // Send to broadcast subscribers. It's ok if there are 0 subscribers.
        let _ = self.sender.send(event);
        Ok(())
    }

    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.sender.subscribe()
    }
}
