# Identity System — HavenPay

## Overview

HavenPay uses a **passkey-first, pseudonymous** identity model:

- Users register with an optional display name only — no email, phone, or government ID is collected at this layer.
- Authentication is entirely through **WebAuthn passkeys** (platform authenticators like Face ID / Touch ID, or hardware security keys like YubiKey).
- Sessions are server-side, opaque bearer tokens with a configurable TTL.
- RBAC roles are stored as a JSONB array on the `users` table.

---

## Data Model

```
users
├── id (UUID PK)
├── display_name (optional, pseudonymous)
├── status: pending | active | suspended | deleted
├── roles: JSONB ["user"]
├── mfa_method: NULL (reserved)
├── created_at, updated_at

devices
├── id (UUID PK)
├── user_id → users.id
├── name (human label, e.g. "iPhone 15")
├── status: pending | active | revoked
├── aaguid (authenticator model identifier)
├── attestation_fmt
├── last_used_at
├── created_at, updated_at

sessions
├── id (UUID PK)
├── user_id → users.id
├── device_id → devices.id (optional)
├── refresh_token_hash (SHA-256 of opaque bearer token — NEVER raw token)
├── expires_at
├── revoked (bool)
├── ip_address (INET)
├── user_agent
├── created_at

webauthn_credentials
├── id (UUID PK)
├── user_id → users.id
├── device_id → devices.id
├── credential_id (base64url, UNIQUE)
├── public_key (COSE / base64)
├── sign_count (must increase — clone detection)
├── aaguid, attestation_fmt, transports
├── backup_eligible, backup_state
├── created_at, last_used_at

webauthn_challenges (ephemeral)
├── id (UUID PK)
├── user_id → users.id (NULL for pre-user challenges)
├── kind: 'registration' | 'authentication'
├── challenge (base64url bytes)
├── expires_at (5 minute TTL)
├── created_at
```

---

## WebAuthn Registration Ceremony

```
1. Client → POST /v1/auth/register/begin
   Body: { display_name?: string, device_name: string }

2. Server:
   a. Creates User (status = pending)
   b. Creates Device stub (status = pending)
   c. Calls webauthn-rs: start_passkey_registration()
   d. Persists challenge state
   e. Returns { user_id, device_id, options: PublicKeyCredentialCreationOptions }

3. Client: calls navigator.credentials.create(options)
   → User authenticates with biometrics / security key

4. Client → POST /v1/auth/register/finish
   Body: { user_id, device_id, state, response: PublicKeyCredential }

5. Server:
   a. Retrieves challenge state
   b. Calls webauthn-rs: finish_passkey_registration()
      → Verifies attestation, extracts public key + sign count
   c. Persists Passkey to webauthn_credentials
   d. Activates Device (status = active)
   e. Activates User (status = active)
   f. Creates Session with opaque bearer token
   g. Returns { session_id, bearer_token, expires_at }
   h. Raw bearer token NEVER persisted — only SHA-256 hash stored
```

---

## WebAuthn Authentication Ceremony

```
1. Client → POST /v1/auth/authenticate/begin
   Body: { user_id: string }

2. Server:
   a. Loads user's passkeys from webauthn_credentials
   b. Calls webauthn-rs: start_passkey_authentication()
   c. Persists challenge state
   d. Returns { options: PublicKeyCredentialRequestOptions }

3. Client: calls navigator.credentials.get(options)
   → User authenticates with registered authenticator

4. Client → POST /v1/auth/authenticate/finish
   Body: { user_id, device_id, state, response: PublicKeyCredential }

5. Server:
   a. Retrieves challenge state
   b. Loads stored Passkey (matched by credential_id in response)
   c. Calls webauthn-rs: finish_passkey_authentication()
      → Verifies assertion signature
      → Validates sign_count > stored sign_count (clone detection)
   d. Updates sign_count in webauthn_credentials
   e. Records device last_used_at
   f. Creates Session
   g. Returns { session_id, bearer_token, expires_at }
```

---

## Session Management

| Operation | Endpoint | Auth required? |
|-----------|----------|----------------|
| Logout (revoke current) | `DELETE /v1/auth/session` | Yes |
| Get own profile | `GET /v1/users/me` | Yes |

**Bearer token usage:**
```http
GET /v1/users/me HTTP/1.1
Authorization: Bearer <raw_token>
```

The server looks up `SHA256(raw_token)` in `sessions.refresh_token_hash`. If the session is valid (not expired, not revoked) and the user is active, the request proceeds.

---

## RBAC Roles

| Role | Permissions |
|------|-------------|
| `user` | Read/update own profile, create payments, read own payments |
| `admin` | All `user` permissions + read all users, update user status |
| `compliance` | Read own profile, read all users, read audit logs, export reports |
| `service_account` | No permissions (used for internal service-to-service auth) |

Roles are checked in the service layer. HTTP handlers call `state.identity()` methods that internally verify the caller's role.

---

## Security Properties

- **No PII stored**: No email, phone, or name that could identify a real person.
- **Tokens hashed**: Raw bearer tokens are generated in-memory and sent to clients once. Only `SHA-256(token)` is persisted.
- **Clone detection**: `webauthn_credentials.sign_count` must strictly increase. A regression indicates a cloned authenticator.
- **Challenge replay protection**: Each WebAuthn challenge is single-use and has a 5-minute TTL.
- **Session revocability**: Sessions are server-side and can be revoked instantly (logout, account suspension).
- **Append-only audit**: All identity events are logged to `audit_logs`. Rows are never deleted or updated.

---

## Configuration

All settings use the `HAVENPAY__` prefix:

| Variable | Default | Description |
|----------|---------|-------------|
| `HAVENPAY__WEBAUTHN__RP_ID` | `localhost` | Relying Party ID (effective domain) |
| `HAVENPAY__WEBAUTHN__RP_NAME` | `HavenPay` | Human-readable RP name |
| `HAVENPAY__WEBAUTHN__RP_ORIGIN` | `http://localhost:3000` | Full origin URL |
| `HAVENPAY__SESSION__TTL_HOURS` | `24` | Session validity in hours |

> **Important**: In production, `RP_ID` must exactly match the effective domain of the web application (e.g. `havenpay.io`). The `RP_ORIGIN` must be `https://havenpay.io`. Mismatches will cause all WebAuthn ceremonies to fail.

---

## Implementation Status

| Feature | Status |
|---------|--------|
| User / Device / Session data model | ✅ Complete |
| WebAuthn registration ceremony | ✅ Complete |
| WebAuthn authentication ceremony (begin) | ✅ Complete |
| WebAuthn authentication ceremony (finish + sign count update) | 🔄 Pending (WebAuthnCredentialRepository) |
| Session auth middleware | ✅ Complete |
| RBAC role definitions + permission checks | ✅ Complete |
| Audit event emission | 🔄 Pending (Phase 2.5) |
| MFA (optional second factor) | ⏳ Reserved (Phase 3+) |
| Discoverable credential (username-less) flow | ⏳ Reserved (Phase 3+) |
