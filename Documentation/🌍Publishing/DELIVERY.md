# Delivery — PLUGIN.DNSSD

How it is built, tested and shipped, and where it lands.

← [Publishing](INDEX.md) · [Wiki home](../README.md)

## Build

- **No Dockerfile of its own.** `apk-dnssd` is built into the shared plugin image `apk-plugins:local` by `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile` (`cargo build --release --locked --bins --keep-going` over the `DISCOVERY.Engine/SRC` workspace, of which `SRC/` is a member). A crate that fails to compile becomes a sleeping stub listed in `/usr/local/bin/FAILED`. `config.ini` is compiled in.

## Test

By hand, before a push; CI runs the SDK's `plugin-ci.yml@sdk-v0.9` on push and PR (`.github/workflows/ci.yml`):

```sh
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-dnssd
```

`python3 .apk.scripts/smoke.py PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD` writes [SMOKE.md](../%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md).

## Ship

- **Where it lands:** container `Plugin-DNSSD` in the compose project `apk-audio`, host networking (mDNS needs the LAN), started by DockTor when a node declares the `discovery` role; `DISCOVERY.Engine/Docker/docker-compose.yml` `include:`s `Docker/docker-compose.yml`.
- **No port, no volume** beyond the shared log and OUI-cache volumes. It browses only and never announces.
- **Live URL:** none; it is reached through the bus.
- **Source:** pushed with the monorepo's `.apk.scripts/deploy_all.py`.

## Not automated

- The monorepo root CI builds and tests nothing here, on purpose (checks run by hand / `check.sh`).
- Plugin CI (`plugin-ci.yml@sdk-v0.9`) is red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.3.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner. A standalone build is green locally (below); in the monorepo the engine `[patch]` resolves the same names to the checkout.
- No registry: the image is built on each bench.
- What the browse finds on a real LAN is checked by hand.

## Delivered 2026-10-31: portable file names (no `:` `|` or case twins)

- The monorepo now checks out on Windows and macOS: no tracked name holds `<>:"|?*`, a trailing dot or space, a device name or a case-only twin. Colon folders became dot folders (the POD.x convention).
- References to the renamed folders updated (`K8.runner.py`). Docs/comments only, no behaviour change.

## Delivered from the 2026-10-30 audit

PLUGIN.DNSSD is one agent of the shared plugin image (`apk-plugins:local`, DISCOVERY.Engine workspace member), running as `Plugin-DNSSD`.

- **`lib.rs` split into adapter / domain / topics** — `src/browser.rs` is the only file naming the mDNS crate and emits plain `Event`s; `src/domain.rs` (`Picture`, classifier, TXT, sighting, a `Vendors` seam) is pure and tested without a daemon (new tests `a_resolution_states_every_field_and_a_repeat_is_not_news`, `a_host_leaves_with_its_last_service`, `the_id_moves_to_the_mac_once_and_retires_the_hostname`, `the_class_comes_from_the_service_types`); `lib.rs` is wiring. A removal now drops only `{prefix}/…` (it used to also drop a sibling instance whose name merely started with the same text). Verified: `cargo test -p apkaudio-dnssd` 20 pass.
- **Local publish helpers replaced by the SDK's** — `say`/`forget`/`restate`/`report`/`first_state`/`restate_state`/`publications_of` and the hand-built rumqttc session are gone for `apk_plugin_runner::session::Session` and `unkept::{say, restate, report_first}`; `nothing_this_agent_publishes_is_kept` now holds every file to zero direct `.publish(` calls.
- **`topics.rs` owns the dnssd root** — `PROTO`, `DEVICE_KEYS`, `device_root()`, `service()`, `field()` from `apkaudio_contracts::topics::protocols`; test `every_field_topic_is_under_the_root_and_parses`.
- **CI pinned** — `.github/workflows/ci.yml` used `plugin-ci.yml@sdk-v0.5` (since re-pinned to `sdk-v0.7`). Crate releases are tagged: `dnssd-v0.1.0` (see below).
- **Compose** — the copied volume block is replaced by `include:` of `../../../DISCOVERY.Engine/Docker/plugin-volumes.yml` (`docker compose config` byte-identical before/after). The `extends:` of the engine's `plugin-base.yml`: Kept by design — the house plugin pattern, recorded in PRINCIPLES.
- **LIB.MAC_LOOKUP pinned by tag** — `apkaudio-maclookup` moved from `rev = "7ba39dd…"` to `tag = "maclookup-v0.2.0"` (published 2026-10-31), so a standalone build gets the shared multi-writer cache and the typed `Mac`; the workspace keeps resolving it through the engine `[patch]`. Verified: workspace `cargo test -p` and a standalone clean copy (no local `[patch]`, tags fetched from GitHub) both pass.
- **SDK pins at `sdk-v0.7`** — runner, contracts and `plugin-ci.yml` (the peer session's re-pin, carried in this commit). Verified 2026-10-31: `git archive HEAD` alone, `cargo test --all-targets` against GitHub — 20 pass; plugin-ci's compose step reproduced (`plugin-base.yml` + `plugin-volumes.yml` from `sdk-v0.7`, `docker compose config -q`) passes. On GitHub the CI is red on GitHub until the repository secret `APK_DEPS_TOKEN` is set (the crate links the private LIB.MAC_LOOKUP (`maclookup-v0.2.0`); the 2026-10-31 run fails `cargo test` at `could not read Username`) — needs owner.
- **Crate releases tagged** — `apkaudio-dnssd` 0.1.0 is published as tag `dnssd-v0.1.0` on 5b3679e (owner-authorised tag wave, 2026-10-31).
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`; LIB.MAC_LOOKUP at `maclookup-v0.3.0` (each released on `sdk-v0.9`). Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC` — 20 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- pin sdk-v2.4 and the providers re-released on it (ROAD-3731: contracts 2.4.0 published) (`3fcfb55`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (2 lines) so they reach System/Log/<token>/<level> (`b975046`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
