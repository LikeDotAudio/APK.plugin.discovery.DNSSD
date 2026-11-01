// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-dnssd` — DNS-SD continuous browse as its own container (PLAN-3316.01).

//!
//! `panels = [dnssd]`: every resolved service presents its own panel, retained
//! at `APK.audio/System/Gui/Panels/dnssd-<service_type>-<instance>`.
//!
//! `manifest = "agent.toml"` (ROAD-3472): the manifest is compiled in, and the
//! runner serves `GET /status` / `GET /telemetry` on 127.0.0.1:8199 — `running`
//! until the first mDNS answer, `serving` after.

apk_plugin_runner::main!(token = "dnssd", lib = apkaudio_dnssd, run = [run_browse_agent], panels = [dnssd], manifest = "agent.toml");
