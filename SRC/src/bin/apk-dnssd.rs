// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-dnssd` — DNS-SD continuous browse as its own container (PLAN-3316.01).

apk_plugin_runner::main!(token = "dnssd", lib = apkaudio_dnssd, run = [run_browse_agent]);
