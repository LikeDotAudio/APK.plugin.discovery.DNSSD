# Principles — PLUGIN.DNSSD

The rules this browser keeps, each pointed at the code that keeps it. Ecosystem rules (identity is serial/MAC never IP, unreachable is dead, nothing unverified is trusted for long) live in the monorepo's root `Documentation/🏛Philosophy/` and are cited, not copied. The repo [README](../../README.md#philosophy) has the short list. Paths are under `SRC/`.

← [Philosophy](INDEX.md) · [Wiki home](../README.md)

## Kept

| Principle | Where the code keeps it |
|---|---|
| **Discovery is not kept; stopping is the retraction.** Every publish goes through `say` (QoS 0, retain false); a vanished service is dropped from the restate register and never said again — there is no delete because nothing was stored. | `src/lib.rs:186` (`say`), `:191` (`restate`), the `ServiceRemoved` arm; test that reads `say`'s source |
| **The bus is a shared cost.** The big picture restates every 120 s, the liveness line every 30 s, and the log prints only what is news. | `src/lib.rs:145` (`RESTATE`), `:149` (`STATE_RESTATE`), `RestateClock` |
| **A device is a box, a service is one thing it offers.** Rows stay per service; presence is per host (joined on hostname); a host goes inactive only when its last service does. | `src/lib.rs:35` (`DnssdHost`), `:233` (`run_browse_agent`) |
| **Refusal over fabrication.** `model` comes only from a TXT key that states one; an unrecognised set of services stays `Network Host`; `vendor` stays blank for privacy addresses. | `src/lib.rs:54` (`TXT_MODEL_KEYS`), `:61` (`txt_model`), `:77` (`dnssd_device_class`) |
| **Identity is hardware, not an address.** The presence id moves to the MAC when one is readable and retires the hostname id. | `src/lib.rs:700` (`dnssd_sighting`) and the `reported` map in `run_browse_agent` |
| **Say whether you can see the network.** The agent publishes its own `listening` / `unavailable`, because a config's presence cannot know whether the mDNS daemon came up. | `src/lib.rs:205` (`publications_of`), `:218` (`report`) |
| **Structured over pretty.** A TXT record is a JSON object, not a `k=v \| k=v` string. | `src/lib.rs:540` (`txt_document`) |
| **Comments say what the code does.** The header and removal arm describe unretained, restated topics and no deletes (LOOSE-dnssd-3-17). | `src/lib.rs` header, `DEVICE_KEYS`, `ServiceRemoved` arm |

## Where the code falls short

- **Its own `Agent/*` leaves are unretained too**, so the empty `Agent/interface` leaf it sends cannot clear a retained one an older agent left on the broker (stated in `run_browse_agent`).
- **No `tick()`.** The browse loop never calls `apk_plugin_runner::tick()`, so a wedged loop that does not return is not caught by the runner's stall watchdog.
- **A fresh subscriber waits up to 120 s** for the full per-service picture between mDNS events — the price of not retaining the chattiest tree on the bus.
