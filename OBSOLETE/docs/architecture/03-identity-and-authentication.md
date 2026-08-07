# Chunk 3 — Identity and Authentication

Give each user an immutable UUID, status, roles, trusted devices, and security settings. Prefer WebAuthn passkeys; optionally support Argon2id passwords, TOTP, and hardware keys. Passwords need unique salts, breach checks, rate limits, and never exist in recoverable form.

Store server-side sessions represented by opaque signed tokens with idle and absolute expiration, revocation, device binding, secure web cookies, and secure mobile storage. Devices hold an ID, public key, friendly name, lifecycle dates, and status; users can revoke them individually.

Use centralised authorization and least-privilege RBAC: user, limited support, read-only auditor, and administrator. Audit log login outcomes, device changes, MFA changes, password changes, session revocation, and recovery initiation without secrets or excess PII. Mitigate fixation, stuffing, brute force, replay, CSRF, token theft, and escalation. Test validation, authorization, session flows, MFA, recovery, rate limits, and fuzz inputs.
