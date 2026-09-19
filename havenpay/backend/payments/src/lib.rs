// Copyright (c) 2026 HavenPay Technologies Limited

//! HavenPay Lightning payment processing, invoice lifecycle, and settlement engine.

pub mod domain;
pub mod provider;
pub mod repository;
pub mod service;

pub use domain::{
    invoice::{Invoice, InvoiceId, InvoiceStatus},
    payment::{Payment, PaymentId, PaymentStatus},
};
pub use provider::{
    cln::{ClnConfig, ClnRestProvider},
    create_lightning_provider,
    lnd::{LndConfig, LndRestProvider},
    CreateInvoiceResult, LightningProvider, MockLightningProvider, NodeInfo, PayInvoiceResult,
    ProviderError,
};
pub use repository::{
    invoice_repo::{InvoiceRepository, PgInvoiceRepository},
    payment_repo::{PaymentRepository, PgPaymentRepository},
};
pub use service::payment_service::PaymentService;
