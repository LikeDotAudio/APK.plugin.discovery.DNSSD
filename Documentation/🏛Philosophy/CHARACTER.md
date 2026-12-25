# The character of PLUGIN.DNSSD

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares that only one file knows the mDNS library. It cares that nothing retained can outlive the truth.

## Its voice

The browser module states its limits as rules: "Must not: build a topic, decide what a host is, or touch the bus" (`src/browser.rs`).

The log is plain: "service type discovered", "resolved", "removed" (`src/browser.rs:57`, `src/lib.rs:169`, `:173`).

## Odd choices, and the scars behind them

- **Two minutes, not thirty seconds.** The comment at `src/lib.rs:45` records that at 30 seconds the picture was 624 messages for each restate (PLAN-3386.01).
- **The hostname is not the model.** An early sighting used the hostname as the model. The code now keeps it out (`src/domain.rs:77`).
- **`md` is not one thing.** For Google Cast it is a model. For RAOP it is a list of metadata types. The classifier reads it by service type (`src/domain.rs:57`, ROAD-3567).
- **The vendor keeps its evidence.** `mac` sits next to `vendor`, so you can see which address gave the name.
- **Dead config is removed.** The `service_type` key said `_osc._udp` while the agent browsed everything. No code read it (`config.ini`).

*Part of APK.audio. MIT Licence.*
