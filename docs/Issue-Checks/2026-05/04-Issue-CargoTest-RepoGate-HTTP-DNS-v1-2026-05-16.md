# Issue: Cargo Test Repo Gate HTTP/DNS Failures

## Context

- Repo: `/Users/sourcefire/X-lab/chimera-iceclaw`
- Branch observed: `codex/s11-c-skills-ingestion-readiness-v1`
- Date: 2026-05-16
- Related packet: S11.C / Packet A2

S11.C targeted checks are green, but repo-level `cargo test` is not green in the current local environment. This issue tracks the repo-level red gate separately from the Packet A2 skills ingestion implementation.

## Current Gate Status

Command:

```bash
cargo test
```

Observed result:

- `3785 passed`
- `26 failed`
- `3 ignored`

Packet A2 targeted commands remain green:

```bash
cargo fmt --check
cargo check
cargo test skills::host_ingestion
```

## Failure Groups

The failures are outside the S11.C changed path (`src/skills/host_ingestion.rs`, `src/skills/mod.rs`, `src/config/skills.rs`, `src/cli/skills.rs`). They cluster around HTTP/OAuth/MCP/DNS/tunnel behavior.

Failing tests observed:

- `channels::web::server::tests::test_csp_header_present_on_responses`
- `channels::web::server::tests::test_oauth_callback_happy_path_with_dedicated_proxy_auth_token`
- `channels::web::server::tests::test_oauth_callback_happy_path_with_gateway_token_fallback`
- `channels::webhook_server::tests::test_restart_with_addr_rebinds_listener`
- `channels::webhook_server::tests::test_restart_with_addr_rollback_on_bind_failure`
- `cli::oauth_defaults::tests::test_exchange_via_proxy_does_not_follow_redirects`
- `cli::oauth_defaults::tests::test_exchange_via_proxy_sends_auth_and_form`
- `cli::oauth_defaults::tests::test_refresh_token_via_proxy_does_not_follow_redirects`
- `cli::oauth_defaults::tests::test_refresh_token_via_proxy_sends_auth_and_form`
- `config::helpers::tests::validate_base_url_rejects_dns_failure`
- `config::helpers::tests::validate_base_url_rejects_ipv4_mapped_ipv6`
- `config::helpers::tests::validate_base_url_rejects_ipv6_link_local`
- `config::helpers::tests::validate_base_url_rejects_ipv6_loopback_https`
- `config::helpers::tests::validate_base_url_rejects_ipv6_multicast`
- `config::helpers::tests::validate_base_url_rejects_ipv6_unspecified`
- `config::helpers::tests::validate_base_url_rejects_ula_ipv6`
- `extensions::manager::tests::test_send_telegram_text_message_posts_expected_payload`
- `setup::channels::tests::test_validate_public_https_url_fails_closed_on_dns_error`
- `tools::mcp::factory::tests::test_factory_non_oauth_http_transport_captures_session_id`
- `tools::mcp::http_transport::tests::test_accepted_notification_returns_empty_response`
- `tools::mcp::http_transport::tests::test_wire_202_accepted_for_notification`
- `tools::mcp::http_transport::tests::test_wire_custom_auth_preserved_when_no_per_request_auth`
- `tools::mcp::http_transport::tests::test_wire_custom_headers_sent`
- `tools::mcp::http_transport::tests::test_wire_per_request_headers_override_custom`
- `tools::wasm::wrapper::tests::test_resolve_host_credentials_refreshes_via_proxy_without_direct_token_url_validation`
- `tunnel::custom::tests::health_with_unreachable_url_is_false`

## Symptoms

- Multiple local HTTP test servers return `502 Bad Gateway` where tests expect `200`, `202`, or redirect-specific behavior.
- Several DNS guard tests expect private/invalid host rejection but receive successful resolution or validation.
- OAuth proxy refresh/exchange tests see proxy-level `502 Bad Gateway`.

## Initial Assessment

This looks like a repo/environment test gate issue rather than a Packet A2 code regression:

- Packet A2 does not modify the failing modules.
- S11.C ingestion tests and smoke checks pass.
- Failures concentrate in networking, proxy, DNS, and external HTTP validation code paths.

## Proposed Next Step

Open a separate stabilization pass for the Iceclaw full-test gate:

1. Re-run the failing groups with isolated network/proxy/DNS settings.
2. Check whether local transparent proxy, DNS interception, or test server binding behavior is affecting loopback tests.
3. Decide whether to harden tests against proxy/DNS interception or quarantine them behind an integration-test profile.
4. Keep Packet A2 merge decision explicit: targeted S11.C green, full repo gate still red until this issue is resolved.
