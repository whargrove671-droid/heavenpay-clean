// Copyright (c) 2026 HavenPay Technologies Limited

//! Event bus port (trait) and Tokio broadcast in-memory implementation.

use crate::events::DomainEvent;
use async_trait::async_trait;
use tokio::sync::broadcast;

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

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[tokio::test]
    async fn test_in_memory_event_bus_default_and_new() {
        let bus1 = InMemoryEventBus::default();
        let bus2 = InMemoryEventBus::new(16);
        assert_eq!(bus1.sender.receiver_count(), 0);
        assert_eq!(bus2.sender.receiver_count(), 0);
    }

    #[tokio::test]
    async fn test_publish_without_subscribers() {
        let bus = InMemoryEventBus::default();
        let event = DomainEvent::UserRegistered {
            user_id: Uuid::new_v4(),
            display_name: Some("test@example.com".to_string()),
            occurred_at: chrono::Utc::now(),
        };
        let res = bus.publish(event).await;
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn test_publish_and_subscribe_multiple() {
        let bus = InMemoryEventBus::new(32);
        let mut rx1 = bus.subscribe();
        let mut rx2 = bus.subscribe();

        let event = DomainEvent::UserRegistered {
            user_id: Uuid::new_v4(),
            display_name: Some("user1@example.com".to_string()),
            occurred_at: chrono::Utc::now(),
        };

        bus.publish(event.clone()).await.unwrap();

        let received1 = rx1.recv().await.unwrap();
        let received2 = rx2.recv().await.unwrap();

        match (received1, received2) {
            (
                DomainEvent::UserRegistered {
                    display_name: e1, ..
                },
                DomainEvent::UserRegistered {
                    display_name: e2, ..
                },
            ) => {
                assert_eq!(e1, Some("user1@example.com".to_string()));
                assert_eq!(e2, Some("user1@example.com".to_string()));
            }
            _ => panic!("unexpected event variant"),
        }
    }

    #[test]
    fn test_event_bus_error_display() {
        let err1 = EventBusError::PublishFailed("channel closed".to_string());
        let err2 = EventBusError::SubscriptionFailed("lagged behind".to_string());
        assert_eq!(format!("{err1}"), "failed to publish event: channel closed");
        assert_eq!(format!("{err2}"), "subscription error: lagged behind");
    }
}
