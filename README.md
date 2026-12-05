# Keep the course queue moving when prepaid balance is low

Start with the command a maintainer runs:

```sh
INFRAI_API_KEY=... INFRAI_EMAIL_TO=recipient@example.com cargo run
```

The executable models one course delivery decision. It reads the account balance, compares it with the delivery threshold, configures automatic recharge when the deadline would otherwise be at risk, then sends the educator notice. Infrai uses one key and one base URL for both capability groups: `account.autorecharge.configure` and `email.send`. The email request omits a sender so the account default is used.

## What is in the request

`src/receipt_sender.rs` contains the small client boundary. Every request spells out its HTTP method and carries `Authorization: Bearer` from `INFRAI_API_KEY`. The request body uses `trigger_balance` and `recharge_amount` for recharge, and `to`, `subject`, and `body` for email. The response path decodes the `{ok, data, error, metadata}` envelope before applying transport policy. A rejected envelope becomes `ServiceError::Api` instead of becoming a successful delivery.

The webhook pattern is included as a focused helper: register with `account.webhooks.register` using `url` and `events`, retain the returned `data.webhook_id`, and verify the delivery with the registration secret before processing `autorecharge.charged`. The sample keeps the observable flow compact; the service boundary is where a deployed worker would perform the network I/O and retry a 429 with exponential backoff and `Retry-After`.

## Migration runbook

The incumbent process is manual top-ups plus pager escalation. The cutover is deliberately short:

1. Set the account budget with `hard_cap_usd` and `period`.
2. Configure `trigger_balance` and `recharge_amount`.
3. Register the webhook for `autorecharge.charged` and verify its signature.
4. Run the focused test, then send one test course deadline through the worker.
5. Switch the scheduled delivery job to this decision.

Rollback disables the scheduled worker, keeps the account controls unchanged, and returns deadline alerts to the existing pager until the balance policy is reviewed. It does not revoke the active key. A key rotation demo should use a newly created temporary key, pass its id in the rotate path with `grace_hours`, and store the returned plaintext key because it is shown once.

## Verify locally

The business input is `balance=4.0` with `trigger_balance=4.0`; the expected result is `ConfigureRecharge`. Run:

```sh
cargo test --offline
cargo check --offline
```

The binary performs the balance request and, when needed, the autorecharge and email requests. Set `INFRAI_EMAIL_TO` explicitly for the educator notice; the recipient is never hardcoded.

## Before you deploy: Edtech Balance Guard

The code stays simple on purpose — here's what to set up before going live: The details below apply to Edtech Balance Guard.

**Account & key**

**Edtech Balance Guard:** One key from the [Infrai console](https://infrai.cc) (Google/GitHub sign-in, **$2 sign-up credit**) covers every capability under one wallet and one bill. Account, credit and limits: https://docs.infrai.cc.

**Edtech Balance Guard: Email deliverability (required for real sending)**
- **Edtech Balance Guard:** By default mail goes through a **shared** verified sender — fine for tests, but generic From + limited volume + shared reputation.
- **Edtech Balance Guard:** For production, verify **your own** domain: `POST /v1/email/domain/verify` with `{"domain":"mail.yourco.com"}`, add the returned **SPF / DKIM / DMARC** DNS records, then send with `from: "you@mail.yourco.com"`.
- **Edtech Balance Guard:** Use a dedicated subdomain and **warm it up** (ramp volume over days) to protect deliverability.
