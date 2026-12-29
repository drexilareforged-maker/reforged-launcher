// A member's trips to the game relays, kept current while they sit in a lobby (28 Dec 2026). The server picks each game's
// relay from them. Until 0.23.17 the relay list was asked for once and the trips were measured once, on entering the lobby:
// when that one call failed the member counted as reaching nothing and the whole game took the wrong way, and a VPN switched on
// later was never seen. Now the list is asked for until it is there, the trips are measured again every 30 s until the game
// begins and at once after a start that failed, and the server is told only what changed clearly.
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

/// A trip to a relay: Some(ms), or None when it does not answer this PC
type Trip = Option<u64>;
/// The main relay's address, and the remote relays' (id, address)
pub(crate) type Targets = (SocketAddr, Vec<(String, SocketAddr)>);

/// Where this launcher stands, for the thread that measures
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Phase {
    /// in the lobby, no game begun: measure
    Waiting,
    /// a start is under way (it may fail, and everyone is back): nothing now
    Starting,
    /// the lobby is left, or its game runs: over
    Over,
}

pub(crate) struct Waits {
    /// between two rounds
    pub every: Duration,
    /// before the relay list is asked for again, or a call that failed is made again (the last one again and again)
    pub retry: Vec<Duration>,
    /// before a relay that lost a whole round is measured once more
    pub again: Duration,
    /// how often the phase is looked at
    pub look: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        let s = Duration::from_secs;
        Waits { every: s(30), retry: vec![s(1), s(2), s(4), s(8), s(15), s(30)], again: s(1), look: Duration::from_millis(250) }
    }
}

/// What the server was told, or what was measured last: a relay not measured yet is not in it
#[derive(Clone, Default, PartialEq, Debug)]
struct Trips {
    main: Option<Trip>,
    remote: BTreeMap<String, Trip>,
}

impl Trips {
    /// Relays were measured, and none of them answers this PC
    fn reaches_none(&self) -> bool {
        self.main == Some(None) && self.remote.values().all(|t| t.is_none())
    }
}

/// Whether a trip changed clearly: a relay that began or stopped answering, or more than 15 ms or a fifth (of a few ms a
/// fifth is nothing: 5 ms at least)
fn changed(told: Option<Trip>, now: Trip) -> bool {
    match (told, now) {
        (None, _) => true,
        (Some(None), None) => false,
        (Some(Some(a)), Some(b)) => {
            let d = a.abs_diff(b);
            d > 15 || (d >= 5 && d * 5 > a)
        }
        _ => true,
    }
}

/// The stats that tell the server what changed between `told` and `now`: "ping", or "main_relay": "unreachable" (the server
/// then forgets the ping; a later ping takes the word back), and "relay_pings", which replaces what the server held, so it is
/// always whole (null for a relay that does not answer: the server reads only numbers there). None: nothing worth telling.
fn news(told: &Trips, now: &Trips) -> Option<Value> {
    let mut stats = json!({});
    if let Some(m) = now.main.filter(|m| changed(told.main, *m)) {
        match m {
            Some(ms) => stats["ping"] = json!(ms),
            None => stats["main_relay"] = json!("unreachable"),
        }
    }
    if now.remote.iter().any(|(id, t)| changed(told.remote.get(id).copied(), *t)) {
        stats["relay_pings"] = json!(now.remote);
    }
    stats.as_object().filter(|o| !o.is_empty()).map(|_| stats.clone())
}

/// One relay's trip; one that lost the whole round is measured once more a little later, before it is said not to answer
/// (a short break of the line must not throw a good trip away). None: not measured (no UDP port here).
fn trip(ping: &dyn Fn(SocketAddr) -> Option<Trip>, addr: SocketAddr, again: Duration) -> Option<Trip> {
    match ping(addr) {
        Some(None) => {
            std::thread::sleep(again);
            ping(addr)
        }
        t => t,
    }
}

/// Every relay at the same time (each on a thread of its own); what was not measured stays as it was. A remote relay the server
/// lists no more is forgotten: its old trip must not hide that no relay answers this PC.
fn measure(ping: &(dyn Fn(SocketAddr) -> Option<Trip> + Sync), targets: &Targets, again: Duration, seen: &mut Trips) {
    seen.remote.retain(|id, _| targets.1.iter().any(|(t, _)| t == id));
    std::thread::scope(|s| {
        let remote: Vec<_> = targets.1.iter().map(|(id, addr)| (id, s.spawn(move || trip(&ping, *addr, again)))).collect();
        if let Some(t) = trip(&ping, targets.0, again) {
            seen.main = Some(t);
        }
        for (id, t) in remote {
            if let Ok(Some(t)) = t.join() {
                seen.remote.insert(id.clone(), t);
            }
        }
    });
}

/// Measures and tells until the phase is Over. `first`: what goes with the first word (the launcher's version and its relay
/// format), `cpu` this PC's speed, `tell` one call to the server, `none` is told after each round whether no relay answers.
pub(crate) fn keep(phase: &dyn Fn() -> Phase, targets: &dyn Fn() -> Result<Targets, String>, ping: &(dyn Fn(SocketAddr) -> Option<Trip> + Sync),
                   tell: &dyn Fn(&Value) -> Result<(), String>, none: &dyn Fn(bool), first: Value, cpu: u32, waits: &Waits) {
    let (mut told, mut seen) = (Trips::default(), Trips::default());
    let mut list: Option<Targets> = None;
    let (mut said_first, mut said_cpu) = (false, false);
    let mut failed = 0usize;
    let mut next = Instant::now();
    let retry = |failed: &mut usize| {
        let w = waits.retry.get(*failed).or(waits.retry.last()).copied().unwrap_or(waits.every);
        *failed += 1;
        Instant::now() + w
    };
    loop {
        match phase() {
            Phase::Over => return,
            // (back in the lobby after a start that failed: measured at once)
            Phase::Starting => next = Instant::now(),
            Phase::Waiting if Instant::now() >= next => {
                // (asked for each time: a relay may have come up since; when the call fails, the list there was still serves)
                match targets() {
                    Ok(t) => list = Some(t),
                    Err(_) if list.is_some() => {}
                    Err(_) => {
                        // (the launcher's version and relay format do not wait for the list: without them the game could not
                        // use a remote relay at all. The PC's speed waits: the server tells the lobby of the first trip only
                        // when it comes with the first speed)
                        if !said_first {
                            said_first = tell(&first).is_ok();
                        }
                        next = retry(&mut failed);
                        continue;
                    }
                }
                measure(ping, list.as_ref().unwrap(), waits.again, &mut seen);
                if phase() != Phase::Waiting {
                    continue;
                }
                none(seen.reaches_none());
                let mut stats = if said_cpu { json!({}) } else { first.clone() };
                if !said_cpu {
                    stats["cpu"] = json!(cpu);
                }
                let changes = news(&told, &seen);
                if let Some(Value::Object(o)) = changes.clone() {
                    stats.as_object_mut().unwrap().extend(o);
                }
                next = if said_cpu && changes.is_none() {
                    failed = 0;
                    Instant::now() + waits.every
                } else if tell(&stats).is_ok() {
                    // (what was not told stays as the server has it, so that a slow drift is told in the end)
                    if let Some(c) = &changes {
                        if c.get("ping").is_some() || c.get("main_relay").is_some() {
                            told.main = seen.main;
                        }
                        if c.get("relay_pings").is_some() {
                            told.remote = seen.remote.clone();
                        }
                    }
                    (said_first, said_cpu, failed) = (true, true, 0);
                    Instant::now() + waits.every
                } else {
                    retry(&mut failed)
                };
            }
            Phase::Waiting => {}
        }
        std::thread::sleep(waits.look);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::sync::Mutex;

    fn quick() -> Waits {
        let ms = Duration::from_millis;
        Waits { every: ms(100), retry: vec![ms(20), ms(40), ms(80)], again: ms(10), look: ms(5) }
    }

    fn first() -> Value {
        json!({ "launcher": "0.0.1", "relay_proto": 1 })
    }

    const MAIN: ([u8; 4], u16) = ([127, 0, 0, 1], 1);
    const FAR: ([u8; 4], u16) = ([127, 0, 0, 1], 2);

    fn both() -> Result<Targets, String> {
        Ok((MAIN.into(), vec![("moscow".into(), FAR.into())]))
    }

    // runs `keep` for `rounds` looks at the list, with trips from `ping(main?, n-th call)`, and gives what the server was told
    fn run(rounds: usize, targets: impl Fn(usize) -> Result<Targets, String>, ping: impl Fn(bool, u64) -> Option<Trip> + Sync) -> Vec<Value> {
        let (asked, told) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let n = [AtomicU64::new(0), AtomicU64::new(0)];
        keep(
            &|| if asked.load(Ordering::SeqCst) > rounds { Phase::Over } else { Phase::Waiting },
            &|| targets(asked.fetch_add(1, Ordering::SeqCst)),
            &|a| {
                let main = a == SocketAddr::from(MAIN);
                ping(main, n[main as usize].fetch_add(1, Ordering::SeqCst))
            },
            &|v| {
                told.lock().unwrap().push(v.clone());
                Ok(())
            },
            &|_| {},
            first(),
            900,
            &quick(),
        );
        told.into_inner().unwrap()
    }

    // The list call fails twice: the version and the relay format are told at once, the trips as soon as the list is there
    #[test]
    fn a_relay_list_that_fails_twice_is_asked_for_again() {
        let told = run(4, |n| if n < 2 { Err("cut".into()) } else { both() }, |main, _| Some(Some(if main { 150 } else { 30 })));
        assert_eq!(told, vec![first(), json!({ "launcher": "0.0.1", "relay_proto": 1, "cpu": 900, "ping": 150, "relay_pings": { "moscow": 30 } })]);
    }

    // Trips that wander a little are told once, not every round; a clear change and a slow drift are told
    #[test]
    fn small_changes_do_not_flood_the_lobby() {
        let told = run(12, |_| both(), |main, n| Some(Some(if main { 150 + n % 14 } else { 30 + n % 5 })));
        assert_eq!(told.len(), 1, "{:?}", told);
        let told = run(12, |_| both(), |main, n| Some(Some(if main { 150 + 4 * n } else { 30 })));
        assert!((2..=4).contains(&told.len()), "a drift of 4 ms a round is told every fourth round: {:?}", told);
        assert!(told[1].get("relay_pings").is_none() && told[1].get("cpu").is_none(), "only what changed: {:?}", told[1]);
        assert!(!changed(Some(Some(2)), Some(5)) && changed(Some(Some(20)), Some(26)) && !changed(Some(Some(100)), Some(115)) && changed(Some(Some(100)), Some(116)));
    }

    // One round lost is not the end of a good trip; a relay that stays silent is told once, and once more when it answers again
    #[test]
    fn a_relay_that_stops_answering_is_told_and_one_lost_round_is_not() {
        // (Moscow's 3rd round of eight is lost, the measurement just after it is good)
        let told = run(6, |_| both(), |main, n| Some(if !main && n == 2 { None } else { Some(50) }));
        assert_eq!(told.len(), 1, "{:?}", told);
        // (the main relay is silent from its 3rd round to its 8th: rounds 3, 4 and 5, each measured twice)
        let told = run(9, |_| both(), |main, n| Some(if main && (2..8).contains(&n) { None } else { Some(50) }));
        assert_eq!(told[1..], [json!({ "main_relay": "unreachable" }), json!({ "ping": 50 })], "{:?}", told);
        // (a remote one: the whole list goes, null for it)
        let told = run(6, |_| both(), |main, n| Some(if !main && n >= 2 { None } else { Some(50) }));
        assert_eq!(told[1..], [json!({ "relay_pings": { "moscow": null } })], "{:?}", told);
    }

    // A start under way: nothing is measured; after it failed, at once; the game begun or the lobby left: over
    #[test]
    fn measured_again_at_once_after_a_failed_start() {
        let phase = Mutex::new(Phase::Waiting);
        let (pings, over) = (AtomicU64::new(0), AtomicBool::new(false));
        let mut waits = quick();
        waits.every = Duration::from_secs(60);
        std::thread::scope(|s| {
            s.spawn(|| {
                keep(&|| *phase.lock().unwrap(), &|| Ok((MAIN.into(), vec![])), &|_| { pings.fetch_add(1, Ordering::SeqCst); Some(Some(40)) }, &|_| Ok(()), &|_| {}, first(), 1, &waits);
                over.store(true, Ordering::SeqCst);
            });
            let pause = || std::thread::sleep(Duration::from_millis(150));
            pause();
            assert_eq!(pings.load(Ordering::SeqCst), 1);
            *phase.lock().unwrap() = Phase::Starting;
            pause();
            assert_eq!(pings.load(Ordering::SeqCst), 1);
            *phase.lock().unwrap() = Phase::Waiting;
            pause();
            assert_eq!(pings.load(Ordering::SeqCst), 2);
            *phase.lock().unwrap() = Phase::Over;
            pause();
            assert!(over.load(Ordering::SeqCst));
        });
    }

    // What could not be told is told again; and whether no relay answers at all is said, and taken back
    #[test]
    fn a_word_that_did_not_arrive_is_said_again_and_no_relay_at_all_is_known() {
        let (tries, rounds, nones) = (AtomicUsize::new(0), AtomicU64::new(0), Mutex::new(Vec::new()));
        keep(&|| if nones.lock().unwrap().len() >= 5 { Phase::Over } else { Phase::Waiting }, &both,
             &|_| Some(if rounds.load(Ordering::SeqCst) < 2 { None } else { Some(60) }),
             &|_| if tries.fetch_add(1, Ordering::SeqCst) == 0 { Err("cut".into()) } else { Ok(()) },
             &|n| { rounds.fetch_add(1, Ordering::SeqCst); nones.lock().unwrap().push(n) }, first(), 1, &quick());
        assert_eq!(nones.into_inner().unwrap(), [true, true, false, false, false]);
        assert_eq!(tries.load(Ordering::SeqCst), 3, "failed, told, and told that both answer now");
    }

    // The main relay never answers, and the remote one goes down and leaves the server's list: no relay answers this PC now
    #[test]
    fn a_relay_that_left_the_list_does_not_count() {
        let (n, nones) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        keep(&|| if nones.lock().unwrap().len() >= 4 { Phase::Over } else { Phase::Waiting },
             &|| if n.fetch_add(1, Ordering::SeqCst) < 2 { both() } else { Ok((MAIN.into(), vec![])) },
             &|a| Some(if a == SocketAddr::from(MAIN) { None } else { Some(40) }), &|_| Ok(()), &|x| nones.lock().unwrap().push(x), first(), 1, &quick());
        assert_eq!(nones.into_inner().unwrap(), [false, false, true, true]);
    }
}
