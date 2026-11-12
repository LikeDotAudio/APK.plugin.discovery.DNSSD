// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! apkaudio-dnssd — DNS-SD / mDNS (Bonjour, Zeroconf) discovery agent.
//!
//! Was a 25-line stub; now browses the network for real. Strategy: browse
//! the meta-service `_services._dns-sd._udp.local.` to enumerate every
//! advertised service TYPE, then browse each type and publish one topic per
//! attribute of every resolved instance — QoS 0, NOT retained (`unkept::say`):
//!
//!   APK.audio/System/Protocols/dnssd/Device/{service_type}/{instance}/{key}
//!
//! (the same v40 field-per-topic shape the Discovered-tab builder sweeps —
//! Phase 4's Device Registry replaces this with one DeviceRecord document,
//! see contracts D1). Browsing is continuous: a resolved service is published
//! at once and every field is restated every `RESTATE` (120 s) from values in
//! hand; a vanished service is dropped from that register and so stops being
//! said. There is no empty-payload delete, because nothing was stored to
//! delete — the broker holds none of this tree, and a subscriber learns it
//! from the next resolution or restate. LOOSE-dnssd-3-17.
//!
//! # Layout (audit 2026-10-30)
//!
//! * [`browser`] — the mDNS adapter, the only file naming the mDNS crate; emits
//!   plain [`browser::Event`]s.
//! * [`domain`] — pure: the restate register, services folded into hosts,
//!   the classifier, TXT model/document, the host's presence sighting.
//! * [`topics`] — the dnssd tree, derived from `apkaudio_contracts::topics`.
//! * this file — the agent: the runner's `Session`, `unkept` statements and
//!   presence calls, on the restate clock.

pub mod browser;
pub mod domain;
pub mod topics;

use apk_plugin_runner::session::Session;
use apk_plugin_runner::unkept::{report_first, restate, say};
use apkaudio_contracts::agent_state::AgentReport;
use browser::Event;

/// How often the whole known picture is restated.
///
/// Nothing this agent publishes is kept, so this is not a refresh of a stored
/// value — between mDNS events it is the only reason anything is on the bus.
///
/// TWO MINUTES, NOT THIRTY SECONDS (PLAN-3386.01). At 30 s the picture was 624
/// topics twice a minute — 45 % of the whole live bus with nothing changed —
/// and every wide subscriber paid for each one. 120 s is still well inside the
/// five minutes after which nothing unverified is trusted, and an mDNS event is
/// still published the moment it arrives.
const RESTATE: std::time::Duration = std::time::Duration::from_secs(120);

/// How often the agent's own state (`AgentReport`) is restated: the small
/// liveness line, kept on its old cadence while the big picture slows down.
const STATE_RESTATE: std::time::Duration = std::time::Duration::from_secs(30);

/// Which restates are due. The loop wakes on mDNS events and on
/// [`STATE_RESTATE`]; this says, for one wake, whether the picture, the state
/// line, or both are owed.
struct RestateClock {
    picture: std::time::Instant,
    state: std::time::Instant,
}

impl RestateClock {
    fn new(now: std::time::Instant) -> Self {
        RestateClock { picture: now, state: now }
    }

    /// `(picture, state)`: which to restate now. Each one's clock restarts
    /// only when it is owed.
    fn due(&mut self, now: std::time::Instant) -> (bool, bool) {
        let picture = now.duration_since(self.picture) >= RESTATE;
        let state = now.duration_since(self.state) >= STATE_RESTATE;
        if picture {
            self.picture = now;
        }
        if state {
            self.state = now;
        }
        (picture, state)
    }
}

/// Blocking browse loop — run on a dedicated thread. Wiring only: the
/// browse is [`browser`], the meaning is [`domain::Picture`], the topics are
/// [`topics`]; this function joins them to the runner's session, `unkept`
/// statements and presence.
pub fn run_browse_agent(mqtt_host: &str, mqtt_port: u16) {
    // The runner's one session constructor: credentials, keep-alive, a client
    // id unique per node and process, the paced broker backoff.
    let mqtt_client = Session::new(topics::PROTO, "browse").to(mqtt_host, mqtt_port).capacity(64).spawn_drained();

    // One cache and one worker thread for the life of the agent: most of the
    // 50-odd instances are the same handful of hosts, so the OUI cache
    // collapses it to a few requests.
    let vendors = apkaudio_maclookup::MacVendors::start();

    let found = match browser::start() {
        Ok(rx) => rx,
        Err(why) => {
            apk_plugin_runner::elog!(error, "🛑 [DNSSD] {why}");
            apk_plugin_runner::loopback::fatal(why.clone());
            report_first(&mqtt_client, "DNSSD", AgentReport::unavailable("dnssd", &why));
            return;
        }
    };
    println!("🔎 [DNSSD] Browsing {} for service types...", browser::META_QUERY);
    // No interface is named: the mDNS daemon browses every interface it can join
    // and does not report which. `report_first` deletes whatever an older,
    // retaining agent left on these leaves, then says the account unkept;
    // the entries are kept in hand and restated for as long as they hold.
    let state_publications = report_first(
        &mqtt_client,
        "DNSSD",
        AgentReport::listening("dnssd", &format!("browsing {}", browser::META_QUERY)),
    );

    // The restate register and the host fold. mDNS re-announces continuously;
    // the LOG is deduped (only news is printed), the TOPICS are not — unkept,
    // a skipped write is a value no later subscriber can ever see.
    let mut picture = domain::Picture::new();
    let mut clock = RestateClock::new(std::time::Instant::now());

    loop {
        // Ticks the runner's watchdog: the wait is bounded by STATE_RESTATE,
        // so an idle LAN still comes round; a loop that stops is a stall.
        apk_plugin_runner::tick();
        let event = match found.recv_timeout(STATE_RESTATE) {
            Ok(event) => Some(event),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // Every browse thread has ended: the daemon is gone and nothing
                // more will be heard. Declared before the agent returns.
                apk_plugin_runner::elog!(error, "🛑 [DNSSD] the mDNS browse ended");
                apk_plugin_runner::loopback::fatal("the mDNS browse ended");
                break;
            }
        };

        // Checked on the event path too, so a chatty LAN that keeps
        // `recv_timeout` from expiring still restates on schedule.
        let (due_picture, due_state) = clock.due(std::time::Instant::now());
        if due_picture {
            restate(&mqtt_client, &picture.published);
        }
        if due_state {
            restate(&mqtt_client, &state_publications);
        }

        match event {
            Some(Event::Resolved(service)) => {
                let now_secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let done = picture.resolve(&service, &vendors, now_secs);
                for (topic, value) in done.statements {
                    say(&mqtt_client, topic, value.into_bytes());
                }
                if let Some(sighting) = &done.sighting {
                    // The link is per SERVICE row, to the one HOST document —
                    // the Discovered table draws services, presence is per host.
                    apk_plugin_runner::presence::seen(sighting, Some(&done.prefix));
                    if let Some(old) = &done.retire {
                        apk_plugin_runner::presence::retire(old, sighting);
                    }
                }
                if done.news > 0 {
                    println!("   ✅ [DNSSD] resolved {} @ {}:{}", service.fullname, service.host, service.port);
                }
            }
            Some(Event::Removed { ty_domain, fullname }) => {
                println!("   👋 [DNSSD] removed {fullname}");
                let done = picture.remove(&ty_domain, &fullname, &vendors);
                // Nothing to delete — nothing was retained; dropping it from
                // the register is the retraction. The row's presence link goes.
                apk_plugin_runner::presence::unlink(&done.prefix);
                for sighting in done.gone {
                    apk_plugin_runner::presence::gone(&sighting.device_id());
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    /// The manifest the binary compiles in parses, declares the loopback port
    /// and lists every key of config.ini's [dnssd] that code reads (ROAD-3472).
    #[test]
    fn the_compiled_in_manifest_parses_and_reads_every_config_key() {
        let manifest = apkaudio_contracts::embedded_manifest!().expect("agent.toml parses");
        assert_eq!(manifest.name, "dnssd");
        assert_eq!(manifest.telemetry_port, 8199);
        let config = apk_plugin_runner::ini_to_json(include_str!("../config.ini"));
        let keys: Vec<&str> = config["dnssd"].as_object().unwrap().keys().map(String::as_str).collect();
        // `enabled` is read by apk-plugin-runner (module_enabled; agent.toml [config]).
        assert_eq!(manifest.unread_config_keys(keys), Some(0), "every [dnssd] key is read — `enabled` by the runner (module_enabled)");
    }

    /// A steady known set restates its whole picture once per RESTATE and no
    /// more, while the state line keeps its 30 s beat (PLAN-3386.01).
    #[test]
    fn a_steady_picture_is_restated_once_a_window_and_the_state_line_every_beat() {
        let start = std::time::Instant::now();
        let mut clock = super::RestateClock::new(start);
        let (mut pictures, mut states) = (0, 0);
        let mut t = start;
        for _ in 0..20 {
            t += super::STATE_RESTATE;
            let (picture, state) = clock.due(t);
            pictures += picture as u32;
            states += state as u32;
        }
        assert_eq!(pictures, 5, "600 s / 120 s");
        assert_eq!(states, 20, "600 s / 30 s");
        assert!(super::RESTATE * 2 <= std::time::Duration::from_secs(300));
    }

    /// The unkept policy, enforced rather than merely documented: no file in
    /// this crate calls `publish` itself. Every statement goes through the
    /// runner's `unkept::say`/`restate` (QoS 0, retain clear), and the one
    /// retained publish — the empty delete of an older agent's kept state —
    /// is `report_first`'s `forget`. The needle is assembled at runtime so
    /// this test does not match itself.
    #[test]
    fn nothing_this_agent_publishes_is_kept() {
        let call = format!(".{}(", "publish");
        for (name, source) in [
            ("lib.rs", include_str!("lib.rs")),
            ("browser.rs", include_str!("browser.rs")),
            ("domain.rs", include_str!("domain.rs")),
            ("topics.rs", include_str!("topics.rs")),
        ] {
            assert_eq!(source.matches(&call).count(), 0, "{name}: publish only through unkept");
            for kept in [format!("At{}Once", "Least"), format!("Exactly{}", "Once")] {
                assert!(!source.contains(&kept), "{name}: {kept} would queue messages for absent subscribers");
            }
        }
    }

    /// The adapter seam: only `browser.rs` names the mDNS library.
    #[test]
    fn only_the_browser_names_the_mdns_crate() {
        let needle = format!("{}_sd", "mdns");
        for (name, source) in [("lib.rs", include_str!("lib.rs")), ("domain.rs", include_str!("domain.rs")), ("topics.rs", include_str!("topics.rs"))] {
            assert!(!source.contains(&needle), "{name} names the mDNS library");
        }
        assert!(include_str!("browser.rs").contains(&needle));
    }
}

/// This crate's own self test — what it can prove about itself with nothing
/// plugged in. Reached from the bus through `outgoing/selftest_run`; see
/// `apkaudio_contracts::self_test` for the two inputs and the withdrawal the
/// first of them performs. PLAN-459.01.
pub mod self_test;
