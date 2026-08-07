//! OpenAPI 3.1 documentation definition and Swagger UI integration.

use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::routes::health::health_check,
        crate::routes::health::ready_check,
        crate::routes::health::live_check,
        crate::routes::health::version_info,
    ),
    tags(
        (name = "Health", description = "System health, readiness, liveness, and version endpoints"),
        (name = "Identity", description = "User registration, WebAuthn passkeys, sessions, and device management"),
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
