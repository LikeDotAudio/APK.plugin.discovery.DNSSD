# PLUGIN.DNSSD contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. Paths are under `SRC/`.

## MQTT topics

| Topic | Direction | Retained | Payload | Kept by |
|---|---|---|---|---|
| `APK.audio/System/Protocols/dnssd/Device/{service_type}/{instance}/{key}` | publish | no (QoS 0) | one text value | `src/topics.rs:43`, `:50` |

`key` is one of the 11 `DEVICE_KEYS`, in column order (`src/topics.rs:24`): `service_type`, `instance`, `hostname`, `addresses`, `mac`, `vendor`, `port`, `txt`, `status`, `last_online` (`-1` while resolving), `online_since`. `txt` is a JSON document; an empty record is `{}` (`src/domain.rs:119`).

The plugin subscribes to no topic of its own.

## Timing

| Item | Value | Kept by |
|---|---|---|
| Restate every leaf | 120 s | `src/lib.rs:50` |
| Restate agent state | 30 s | `src/lib.rs:54` |
| Panel expiry | 480 s (`panels_expire_after_s`) | `config.ini` |

## External protocol

DNS-SD over mDNS (RFC 6762, RFC 6763). The meta-query is `_services._dns-sd._udp.local.` (`src/browser.rs:16`). Then one browse for each service type.

## Configuration keys (`config.ini`, `[dnssd]`)

`raise` = `compose`, `enabled`, `presence_protocols` = `dnssd`, `presence_inactive_after_s` = 0, `panels_expire_after_s` = 480. The plugin has no `service_type` key, because it browses every type.

## Exported API

`apkaudio-dnssd` exports `run_browse_agent`, the pure module `domain` (`Picture`, `dnssd_device_class`, `txt_model`, `txt_document`) and `topics` (`PROTO`, `DEVICE_KEYS`, `device_root`, `service`, `field`).

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. File paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:363` (usage text), `Docker/plugin-base.yml` |
| Config, retained | `APK.audio/System/Protocols/dnssd/config` (the compiled-in `config.ini` as JSON), `/status` = `online`, `/host` on a broker the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/dnssd/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/dnssd/incoming/telemetry`: `uptime_s`, `pid`, `last_tick_age_s`, `image_rev`, `counters` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:409` |
| API description | `APK.audio/System/Protocols/dnssd/incoming/api` (retained); asked again on `APK.audio/System/Protocols/dnssd/outgoing/api_get` | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:262`, `wire.rs:152` |
| Self test | `APK.audio/System/Protocols/dnssd/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in the `incoming/` family | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:159`, `wire.rs:337` |
| Override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:369` |
| Command line | no arguments runs; `--help`, `--version` print and exit; anything else exits 2 | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:355` |
| Disable | `enabled = false` in the module section: the process idles and reports `stub`, "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:446` |
| Health check | `apk-plugin-health` reads the file the tick writes | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8199`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `SRC` `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |
| Presence, retained | `APK.audio/Discovery/dnssd/{deviceId}`, plus a `presence_topic` leaf beside each device | `DISCOVERY.Engine/SRC/RUNNER/src/presence/mod.rs:4` |
| Device panels, retained | `APK.audio/System/Gui/Panels/<key>`, built from `gui/manifest.json` and its template | `DISCOVERY.Engine/SRC/RUNNER/src/panels.rs:92` |

## Container

`Plugin-DNSSD`, service `dnssd`, profile `discovery`, host network through `plugin-host` in `DISCOVERY.Engine/Docker/plugin-base.yml`. Labels `audio.apk.raise=compose` and `audio.apk.serves=dnssd`. It listens on mDNS `224.0.0.251:5353` (`Docker/docker-compose.yml`).

## Panel manifest

`gui/manifest.json` declares the family `dnssd`: `tab` `11_DNS_SD`, `tree` `7_Device_Consoles`, `bim.part` `protocol/dnssd`, and `bim.models` from a device class to a BIM model. Keys that begin with `_` are notes. The panel template is `gui/dnssd/dnssd.json`.

## Log lines and problem records (shared runner)

| Topic | Direction | Retained | Content | Kept by (engine tree) |
|---|---|---|---|---|
| `APK.audio/System/Log/dnssd/{level}` | publish | no | contract `LogLine`: every line the runner or `elog!` prints | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:5`, `:273` |
| `APK.audio/System/Problems/dnssd/{key}` | publish, clear | yes | contract `ProblemRecord`: raised while a fault lasts | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:177`, `:185` |

## Names in the source that are not contracts

The source holds these names. Each one is not a contract, for the reason given.

| Name | File and line | Why |
|---|---|---|
| `APK.audio/System/Protocols/dnssd/Device/_ipp__tcp/Office` | `SRC/src/domain.rs:423` | test value in unit test code: instance of pattern `APK.audio/System/Protocols/<protocol>/Device/<device path>` |

## Additions from the line-by-line audit

Paths follow the convention at the top of this page.

### Values and exports

| Contract | Detail | Kept at |
|---|---|---|
| Agent state | published and restated every 30 s | `src/lib.rs:103-116` |
| Row values | `status` is `identified`; instance and service type are sanitised, `.local` removed; TXT keys that give the model | `src/domain.rs:62-70`, `:277-280` |
| Presence | classes `Printer`, `Media Player`, `Audio Interface`, `Workstation`, `Network Host`; serial = MAC; `raw_idn` = the service types | `src/domain.rs:95-106` |
| Library | module `browser`: `start`, `Service`, `Event`, `META_QUERY` | `src/browser.rs` |

## Audit coverage

**Read line by line** (12 files): `.gitignore`, `Docker/docker-compose.yml`, `SRC/Cargo.toml`, `SRC/agent.toml`, `SRC/config.ini`, `SRC/gui/manifest.json`, `SRC/src/bin/apk-dnssd.rs`, `SRC/src/browser.rs`, `SRC/src/domain.rs`, `SRC/src/lib.rs`, `SRC/src/self_test.rs`, `SRC/src/topics.rs`.

Limit of that reading: blank lines, comment-only `//` lines, lines that hold only a closing bracket, and inline `#[cfg(test)]` modules were left out. A line was cut at 300 characters.

**Scanned by script only** for widget types and topics: `SRC/gui/dnssd/dnssd.json`.

**Not read:** `.github/workflows/ci.yml`.

*Part of APK.audio. MIT Licence.*
