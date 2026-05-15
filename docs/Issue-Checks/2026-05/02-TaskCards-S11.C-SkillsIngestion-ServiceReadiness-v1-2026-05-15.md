# Task Cards: S11.C Skills Ingestion and Service Readiness

## T01: Configurable Armory Path

- add config/env support for the `chimera-skills` path
- default should be explicit and visible in inspect output
- do not assume development and runtime paths are identical

## T02: Contract Reader

- parse `registry/skills.index.json`
- parse each referenced `skill.yaml`
- preserve id, owner, category, risk, entrypoints, capabilities, requirements, service endpoints, evidence contract, fallback hint

## T03: Readiness Model

- implement typed readiness enum
- separate policy state from runtime readiness
- keep degraded/fallback reason in structured output

## T04: Probe Abstraction

- add trait or module boundary for service probes
- support TCP/HTTP/command shape at least structurally
- gate command probes by policy/allowlist

## T05: Inspect Surface

- add CLI or JSON inspect command for skill readiness
- include active armory path
- include reason/fallback/evidence fields

## T06: Regression

- run cargo fmt/check/test
- add fixture-based tests using sample `chimera-skills` manifests
- document any unsupported probe kind as `unchecked`, not silently ready
