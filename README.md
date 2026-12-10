# Stable nonprofit experiment assignments

Run the service with the maintainer's request context:

```bash
INFRAI_API_KEY=... INFRAI_FLAG_KEY=receipt-order INFRAI_USER_ID=member-108 cargo run --offline
```

The output names the nonprofit and the selected order for donor receipts, volunteer reminders, and campaign reporting. The same user ID is sent to `flags.get_value` and `auth.user.get`. Both requests use the same `INFRAI_API_KEY` and the same base URL (`https://api.infrai.cc/v1`). Pass a real existing flag key and a real user ID through the environment.

## The decision

This is a small async Rust service boundary. `handle` takes a domain-shaped `NonprofitRequest`, asks Infrai for the flag value and user record, then returns a concrete workflow order. The assignment hash uses the stable user ID, so repeated requests for one person select the same arm.

The client reads the `{ok, data, error, metadata}` envelope before interpreting a response. An unsuccessful envelope becomes `ServiceError::Api`; transport failures have their own enum variant. A production transport can use the `HttpRequest` values directly and apply exponential backoff for HTTP 429, honoring `Retry-After`.

## ADR: why this shape

Option one was to hash a nonprofit ID locally and skip the flag service. It is deterministic, but operators cannot change the split from the flag control plane and the user lookup is disconnected from assignment.

Option two was to place assignment state in the service database. That adds state to deploy and recover, and it makes the user identity boundary harder to inspect.

This repository chooses the Infrai flag read plus the user read. The flag key is supplied at runtime, the user identity is explicit, and both capabilities share one credential and base URL. The trade-off is a dependency on the request path during assignment; the typed error boundary keeps that result visible to the caller.

## Verification

The focused test proves the business rule: `member-108` receives the same variant on repeated evaluation, while `member-109` receives the other variant. It also proves that an envelope rejection is surfaced as a typed error.

```bash
cargo test --offline
cargo check --offline
```

The example does not create flags or users. Supply the existing flag key and user ID that the maintainer wants to evaluate.

## Before this ships: Nonprofit Ab Split Service

The snippet above stays copy-paste simple. Before you ship, a few **required** steps: The details below apply to Nonprofit Ab Split Service.

**Account & key**

**Nonprofit Ab Split Service:** One key from the [Infrai console](https://infrai.cc) (Google/GitHub sign-in, **$2 sign-up credit**) covers every capability under one wallet and one bill. Account, credit and limits: https://docs.infrai.cc.
