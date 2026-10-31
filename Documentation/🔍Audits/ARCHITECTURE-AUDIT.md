# 🔍 Architecture audit — PLUGIN.DNSSD (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
Continuous DNS-SD browse of every service type on the LAN, published as `APK.audio/System/Protocols/dnssd/Device/{type}/{instance}` plus agent state. Rust 2024, ~1,100 lines in `browser.rs` (mDNS adapter), `domain.rs` (pure), `topics.rs`, `lib.rs` (agent wiring), `self_test.rs`.

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| APK.plugin.SDK (`apk-plugin-runner`, `apkaudio-contracts`) | Cargo git dep, `tag = "sdk-v0.5"` ([SRC/Cargo.toml](../../SRC/Cargo.toml)) | Conformist to the SDK (Shared Kernel for topic grammar, self-test, presence, broker auth/backoff) |
| DISCOVERY.Engine | compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml`; the engine's compose `include:`s this file (`x-apk-plugin: true`) | Customer–Supplier (engine supplies the base service) — by sibling file path, not via the SDK's published `docker/plugin-base.yml` |
| DATABASE.volume.Log-STORAGE | named volume `apk-audio-logs` bound to `Documentation/LOGS`, declared once in the engine's `plugin-volumes.yml` and `include:`d | Shared mutable state (by design: one log volume per node) |
| NODE.BareMetal supervisor / `GET /plugins` | retained `…/incoming/api` written by the runner | Published Language |
| DockTor | container labels `audio.apk.purpose*`, `audio.apk.endpoint.*` | Published Language (labels read by `docker inspect`) |
| APK.plugin.protocol.MAC_LOOKUP | Cargo git dep pinned by `rev` (OUI from SLAAC link-local) | Customer–Supplier |
| Shell / Gui panels | `SRC/gui/dnssd/dnssd.json` via `panels = [dnssd]` | Published Language |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | No source reach into siblings; compose `extends` of plugin-base.yml is the house pattern (kept by design); volumes by `include:`. |
| Boundary Integrity | 3 | The mDNS crate is confined to `browser.rs`; the domain (`domain.rs`) is pure and tested without a daemon; the bus is the runner's `Session` + `unkept`. |
| Duplication Control | 3 | Publish helpers and the session come from `apk-plugin-runner`; the topic root lives once in `topics.rs`, from the contract. |
| Testing & Contracts | 2 | 20 tests incl. the domain's picture/host/identity rules and topic parse-back, SDK CI; no schema check of the `Device/…` payloads (per-field strings, no document). |
| Change management | 2 | SDK pinned by tag, CI `@sdk-v0.5`; crate `0.1.0` untagged (tags: needs owner). |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. GOOD — publishes through contracts types: `Sighting`, `DeviceRecordStatus`, `presence`, `AgentReport`; TXT records go out as JSON via `serde_json` rather than a hand escaper.
2. GOOD — adapter seam: `browser.rs` alone names the mDNS crate (test `only_the_browser_names_the_mdns_crate`), so `domain.rs` is tested with stub vendors and plain `Service` values.
3. Open — Needs owner: tag crate releases (`0.1.0`, no tags); publishing tags is the owner's.
4. **Open — Needs owner: LIB.MAC_LOOKUP tag.** `apkaudio-maclookup` is pinned by `rev = 7ba39dd…`; repin to `tag = "maclookup-v0.2.0"` once the owner pushes LIB.MAC_LOOKUP and publishes the tag (W03 handoff).
