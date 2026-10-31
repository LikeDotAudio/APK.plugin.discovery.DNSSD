# Architecture — PLUGIN.DNSSD

How to use it and how it works inside. The repo [README](../../README.md) has the topic table; this page is the map. Paths are under `SRC/`.

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md)

## Using it

1. Start it on a node with the `discovery` role (DockTor `K8:runner.py up`), or alone: `COMPOSE_PROFILES=discovery docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD/Docker/docker-compose.yml' up -d`.
2. Subscribe to `APK.audio/System/Protocols/dnssd/Device/#` — one leaf per attribute per service instance, `{service_type}/{instance}/{key}` — and `APK.audio/Discovery/dnssd/#` for one presence document per host.
3. Give it up to 120 s: the per-service picture is restated on that period, and immediately on each resolution.

## Entry point

`src/bin/apk-dnssd.rs` — `apk_plugin_runner::main!(token = "dnssd", lib = apkaudio_dnssd, run = [run_browse_agent])`. If the mDNS daemon or the meta-browse is refused, `run_browse_agent` reports `unavailable` and returns; the runner exits and Docker restarts the container.

## Inside (`src/`) — adapter, domain, topics, agent

| File | Role |
|---|---|
| `browser.rs` | **The mDNS adapter** — the only file naming the mDNS crate (a test holds it). Meta-browse `_services._dns-sd._udp.local.`, one browse per discovered type, all translated into plain `browser::Event::{Resolved(Service), Removed{..}}` on one channel. |
| `domain.rs` | **Pure.** `Picture` (the restate register, arrival stamps, services folded into `DnssdHost`s by hostname, the hostname→MAC id move), `dnssd_sighting`, `dnssd_device_class`, `txt_model`, `txt_document`, `strip_local_domain`, and the `Vendors` seam (LIB.MAC_LOOKUP in the agent, a stub in tests). Tested without a daemon or a broker. |
| `topics.rs` | **The dnssd tree**, owned once: `PROTO`, `DEVICE_KEYS`, `device_root()`, `service()`, `field()` — all from `apkaudio_contracts::topics::protocols`; tests parse every field topic back. |
| `lib.rs` | `run_browse_agent` — wiring only: the runner's `Session`, `browser::start()`, `Picture`, `unkept::{say, restate, report_first}`, presence `seen`/`retire`/`unlink`/`gone`, and the `RestateClock`. |
| `self_test.rs` | Own-depth checks, no socket. |

## Data flow

```
 mDNS meta-browse ─▶ service types ─▶ browse each ─▶ Event::Resolved ─▶ Picture ─▶ say() Device/<type>/<instance>/<key>
                                                                    └─▶ DnssdHost (by hostname) ─▶ presence (retained, MAC else host)
                                           Event::Removed ─▶ drop from restate register; last service of a host ─▶ presence gone
 every 120 s: restate all leaves   every 30 s: restate Agent/state
```

## Tests

`cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-dnssd` — checked 2026-10-30 after the split: 20 passed.
