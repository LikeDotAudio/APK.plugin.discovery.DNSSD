# Principles — PLUGIN.DNSSD

The rules this browser keeps, each pointed at the code that keeps it. Ecosystem rules (identity is serial/MAC never IP, unreachable is dead, nothing unverified is trusted for long) live in the monorepo's root `Documentation/🏛Philosophy/` and are cited, not copied. The repo [README](../../README.md#philosophy) has the short list. Paths are under `SRC/`.

← [Philosophy](INDEX.md) · [Wiki home](../README.md)

## Kept

| Principle | Where the code keeps it |
|---|---|
| **Discovery is not kept; stopping is the retraction.** Every publish goes through the runner's `unkept::say`/`restate` (QoS 0, retain false); a vanished service is dropped from the restate register and never said again — there is no delete because nothing was stored. | `Picture::remove` (`src/domain.rs`); test `nothing_this_agent_publishes_is_kept` (no `.publish(` in any file of the crate) |
| **The bus is a shared cost.** The big picture restates every 120 s, the liveness line every 30 s, and the log prints only what is news. | `RESTATE`, `STATE_RESTATE`, `RestateClock` in `src/lib.rs` |
| **A device is a box, a service is one thing it offers.** Rows stay per service; presence is per host (joined on hostname); a host goes inactive only when its last service does. | `DnssdHost`, `Picture` in `src/domain.rs`; test `a_host_leaves_with_its_last_service` |
| **Refusal over fabrication.** `model` comes only from a TXT key that states one; an unrecognised set of services stays `Network Host`; `vendor` stays blank for privacy addresses. | `TXT_MODEL_KEYS`, `txt_model`, `dnssd_device_class` in `src/domain.rs` |
| **Identity is hardware, not an address.** The presence id moves to the MAC when one is readable and retires the hostname id. | `dnssd_sighting` and `Picture`'s `reported` map in `src/domain.rs`; test `the_id_moves_to_the_mac_once_and_retires_the_hostname` |
| **Say whether you can see the network.** The agent publishes its own `listening` / `unavailable`, because a config's presence cannot know whether the mDNS daemon came up. | the runner's `unkept::report_first` in `run_browse_agent` — its first account deletes (empty retained payload, `forget`) any `Agent/*` leaf an older agent kept, then says the account unkept |
| **Structured over pretty.** A TXT record is a JSON object, not a `k=v \| k=v` string. | `txt_document` in `src/domain.rs` |
| **Comments say what the code does.** The header and removal arm describe unretained, restated topics and no deletes (LOOSE-dnssd-3-17). | `src/lib.rs` header, `DEVICE_KEYS` in `src/topics.rs`, `Picture::remove` |

| **The library stays at the edge.** The mDNS crate is named only in `browser.rs`, which emits plain events; the domain and topics are tested without it. | `src/browser.rs`; test `only_the_browser_names_the_mdns_crate` |
| **One base service, one volume declaration.** The compose `extends:` of `DISCOVERY.Engine/Docker/plugin-base.yml` is deliberate — the house plugin pattern (image, caps, broker env, healthcheck said once). The SDK publishes a copy of the base for standalone CI; in the pod the engine's own file is the one source. The shared volumes come from the engine's `plugin-volumes.yml` by `include:`. | `Docker/docker-compose.yml` |

## Where the code falls short

- **Only the browse loop ticks.** It calls `apk_plugin_runner::tick()` each pass (bounded by the 30 s `STATE_RESTATE` wait); the per-type mDNS forwarding threads do not, so one of those wedged is not caught.
- **A fresh subscriber waits up to 120 s** for the full per-service picture between mDNS events — the price of not retaining the chattiest tree on the bus.
