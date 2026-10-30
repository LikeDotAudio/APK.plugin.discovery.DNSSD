# Architecture — PLUGIN.DNSSD

How to use it and how it works inside. The repo [README](../../README.md) has the topic table; this page is the map. Paths are under `SRC/`.

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md)

## Using it

1. Start it on a node with the `discovery` role (DockTor `K8:runner.py up`), or alone: `COMPOSE_PROFILES=discovery docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.DNSSD/Docker/docker-compose.yml' up -d`.
2. Subscribe to `APK.audio/System/Protocols/dnssd/Device/#` — one leaf per attribute per service instance, `{service_type}/{instance}/{key}` — and `APK.audio/Discovery/dnssd/#` for one presence document per host.
3. Give it up to 120 s: the per-service picture is restated on that period, and immediately on each resolution.

## Entry point

`src/bin/apk-dnssd.rs` — `apk_plugin_runner::main!(token = "dnssd", lib = apkaudio_dnssd, run = [run_browse_agent])`. If the mDNS daemon or the meta-browse is refused, `run_browse_agent` reports `unavailable` and returns; the runner exits and Docker restarts the container.

## Inside (`src/lib.rs`)

| Piece | Role |
|---|---|
| `run_browse_agent` | Meta-browse `_services._dns-sd._udp.local.`; one browse per discovered type, all funnelled into one channel; on `ServiceResolved` build the `DEVICE_KEYS` leaves and `say` them, fold the service into its `DnssdHost`, report presence; on `ServiceRemoved` drop the leaves from the register and retire the host when its last service goes. |
| `say` / `restate` / `RestateClock` | The single publish path (QoS 0, not retained) and the two restate periods. |
| `DnssdHost`, `dnssd_sighting`, `dnssd_device_class`, `txt_model` | The per-host view and its identity, class and model. |
| `txt_document`, `strip_local_domain` | TXT → JSON object; topic segments without `.local.`. |
| `publications_of`, `report`, `first_state`, `forget`, `restate_state` | The agent's own `Agent/*` state; the first account deletes any leaf an older agent kept (empty retained payload), then everything is said unkept. |
| `src/self_test.rs` | Own-depth checks, no socket. |

## Data flow

```
 mDNS meta-browse ─▶ service types ─▶ browse each ─▶ ServiceResolved ─▶ say() Device/<type>/<instance>/<key>
                                                                    └─▶ DnssdHost (by hostname) ─▶ presence (retained, MAC else host)
                                           ServiceRemoved ─▶ drop from restate register; last service of a host ─▶ presence gone
 every 120 s: restate all leaves   every 30 s: restate Agent/state
```

## Tests

`cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-dnssd` — checked 2026-10-30: 13 passed.
