// Copyright (c) 2026 HavenPay Technologies Limited

//! OpenAPI 3.1 documentation definition and Swagger UI integration.

use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::routes::network::get_network_status,
        crate::routes::network::get_network_node,
        crate::routes::network::get_network_health,
    ),
    components(
        schemas(
            crate::routes::network::NetworkStatusResponse,
            crate::routes::network::LightningNetworkStatus,
            crate::routes::network::DatabaseNetworkStatus,
            crate::routes::network::NetworkNodeResponse,
            crate::routes::network::NetworkHealthResponse,
        )
    ),
    tags(
        (name = "Health", description = "System health, readiness, liveness, and version endpoints"),
        (name = "Identity", description = "User registration, WebAuthn passkeys, sessions, and device management"),
        (name = "Network", description = "Network monitoring, Lightning Network node telemetry, and ingress health"),
    ),
    info(
        title = "HavenPay API",
        version = "0.1.0",
        description = "HavenPay secure, privacy-preserving humanitarian remittance platform API."
    )
)]
pub struct ApiDoc;

pub fn swagger_router() -> SwaggerUi {
    SwaggerUi::new("/api-docs").url("/api-docs/openapi.json", ApiDoc::openapi())
}
