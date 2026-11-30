# Free-tier access: why ocd got `429` and how it is fixed

## Symptom

A keyless `opencode/*-free` request failed with:

```json
{"type":"error","error":{"type":"FreeUsageLimitError",
 "message":"Free usage limit reached. Free models work in OpenCode…"}}
```

with a large `retry-after`. The message looks like a quota error, but it is the free tier's
**runtime fingerprint gate**. Real TypeScript opencode gets `200` from the same bytes.

## Root cause

`ocd` sent the chat-completions request through `reqwest` 0.12 with **rustls**
(`Cargo.toml: reqwest … features = ["rustls-tls", …, "http2"]`). Cloudflare in front of
`opencode.ai/inference/openai/v1` fingerprints the outbound TLS ClientHello and only accepts
the one produced by **Bun 1.4.x** (JA4 `t13d17131_5b57614c22b0_8ead3c2f989e`). Live ablation:

| Client | Result with the same body/headers |
| --- | --- |
| `curl` (OpenSSL) | `429` |
| Node `fetch` / reqwest-rustls | `429` |
| Bun `fetch` | `200` |
| BoringSSL with Bun's exact hello | `200` |

The other two gate inputs were already correct in ocd and did **not** need changing:

* the `<env>` block is assembled by `crates/oc-core/src/instructions.rs::environment_source()`;
* the session headers (`x-opencode-session`, `x-opencode-session-id`, `x-session-affinity`,
  `x-session-id`, `x-opencode-project`, `User-Agent`) are set by
  `crates/oc-core/src/runner.rs::session_http()`;
* session ids come from `oc_schema::id::session()` with the right `ses_` shape.

## Fix

A new crate **`crates/oc-bun-fetch`** is a Bun-fingerprinted HTTP client:

* BoringSSL via `boring` v4 with `features = ["pq-experimental"]` (exposes `X25519MLKEM768`);
* ALPN `http/1.1` only, minimum TLS 1.2;
* groups `X25519MLKEM768:X25519:P-256:P-384`;
* signature algorithms in Bun's order, including raw `0x0201` for ECDSA-SHA1
  (BoringSSL's own constant is `0x0203` and changes the hello bytes);
* `status_request` + `signed_cert_timestamps`; CA bundle from `SSL_CERT_FILE`;
* `connection: close` and a plain HTTP/1.1 request head.

`crates/oc-ai/src/route/transport.rs` routes requests whose URL is an HTTPS
`opencode.ai/inference/…` or `opencode.ai/zen/…` endpoint through that client via
`execute_bun()`. Everything else keeps using reqwest. The Bun path preserves the existing
contract: request/response hooks, `b3`/`traceparent` trace headers, body compression, header
timeout, `>=400` error classification, and the streaming `HttpExecution` shape.

**Important:** any HTTPS proxy/MITM in front of this connection replaces the ClientHello and
restores the `429`. Debug the endpoint directly with no `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`.

## Verification

```sh
cargo test -p oc-ai -p oc-bun-fetch
cargo build --release -p ocd
env -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy \
  -u ALL_PROXY -u all_proxy \
  ./target/release/ocd run --model opencode/hy4-flash-free "Reply with exactly: pong"
# expect exactly: pong
```

The `retry-after` on a remaining `429` can be up to ~midnight UTC; it reflects the free-tier
daily window and is not an immediate retry hint. A `429` with a perfect TLS hello usually means
the `<env>` block was removed from the system prompt or the session id shape is malformed.
