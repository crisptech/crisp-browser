//! The 0 to 100 safety score. Every point traces back to one measurement, and a
//! category that was not measured is left out of the total instead of guessed.

#[derive(Debug, Clone, PartialEq)]
pub struct Inputs {
    /// Browser child processes (console hosts excluded).
    pub child_processes: u32,
    /// Children running below Medium integrity or in an AppContainer.
    pub sandboxed_children: u32,
    /// Mitigations switched on, summed over every process that could be read.
    pub mitigations_on: u32,
    /// Processes whose mitigations could be read (4 checks each).
    pub mitigation_processes: u32,
    /// Private working set of the whole browser, in MB.
    pub private_working_set_mb: f64,
    /// The user's RAM cap, in MB.
    pub ram_cap_mb: f64,
    /// Remote endpoints whose cached name is a Google domain.
    pub google_endpoints: u32,
    /// Distinct remote endpoints contacted during an idle test, if one ran.
    pub idle_endpoints: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Category {
    pub key: &'static str,
    pub name: &'static str,
    pub points: f64,
    pub max: f64,
    pub measured: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// 0 to 100 over the measured categories.
    pub total: u32,
    pub categories: Vec<Category>,
}

pub const SANDBOX_MAX: f64 = 30.0;
pub const MITIGATION_MAX: f64 = 20.0;
pub const IDLE_MAX: f64 = 20.0;
pub const GOOGLE_MAX: f64 = 15.0;
pub const MEMORY_MAX: f64 = 15.0;
/// Points lost per server contacted while idle.
pub const IDLE_PENALTY: f64 = 5.0;

pub fn score(i: &Inputs) -> Score {
    let mut c = Vec::new();

    let (pts, detail) = if i.child_processes == 0 {
        (0.0, "No separate page processes: pages run inside the main process with your full user rights.".to_string())
    } else {
        (
            SANDBOX_MAX * i.sandboxed_children as f64 / i.child_processes as f64,
            format!("{} of {} child processes are sandboxed (below Medium integrity or in an AppContainer).", i.sandboxed_children, i.child_processes),
        )
    };
    c.push(Category { key: "sandbox", name: "Sandbox", points: pts, max: SANDBOX_MAX, measured: true, detail });

    let measured = i.mitigation_processes > 0;
    let possible = i.mitigation_processes * 4;
    c.push(Category {
        key: "mitigations",
        name: "Exploit protections",
        points: if measured { MITIGATION_MAX * i.mitigations_on as f64 / possible as f64 } else { 0.0 },
        max: MITIGATION_MAX,
        measured,
        detail: if measured {
            format!("{} of {} protections on (DEP, ASLR, Control Flow Guard, Arbitrary Code Guard across {} processes).", i.mitigations_on, possible, i.mitigation_processes)
        } else {
            "Could not read any process's protections.".to_string()
        },
    });

    c.push(match i.idle_endpoints {
        Some(n) => Category {
            key: "idle",
            name: "Self-initiated traffic",
            points: (IDLE_MAX - IDLE_PENALTY * n as f64).max(0.0),
            max: IDLE_MAX,
            measured: true,
            detail: format!("Contacted {n} server(s) by itself while idle."),
        },
        None => Category { key: "idle", name: "Self-initiated traffic", points: 0.0, max: IDLE_MAX, measured: false, detail: "Not measured: run an idle test.".to_string() },
    });

    c.push(Category {
        key: "google",
        name: "Google contact",
        points: if i.google_endpoints == 0 { GOOGLE_MAX } else { 0.0 },
        max: GOOGLE_MAX,
        measured: true,
        detail: format!("{} connection{} to Google-owned servers.", i.google_endpoints, if i.google_endpoints == 1 { "" } else { "s" }),
    });

    let over = (i.private_working_set_mb - i.ram_cap_mb).max(0.0);
    c.push(Category {
        key: "memory",
        name: "Memory",
        points: if i.ram_cap_mb <= 0.0 { 0.0 } else { (MEMORY_MAX * (1.0 - over / i.ram_cap_mb)).clamp(0.0, MEMORY_MAX) },
        max: MEMORY_MAX,
        measured: i.ram_cap_mb > 0.0,
        detail: format!("Using {:.0} MB of a {:.0} MB cap.", i.private_working_set_mb, i.ram_cap_mb),
    });

    let (got, max) = c.iter().filter(|k| k.measured).fold((0.0, 0.0), |(g, m), k| (g + k.points, m + k.max));
    let total = if max > 0.0 { (100.0 * got / max).round() as u32 } else { 0 };
    Score { total, categories: c }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perfect() -> Inputs {
        Inputs {
            child_processes: 4,
            sandboxed_children: 4,
            mitigations_on: 20,
            mitigation_processes: 5,
            private_working_set_mb: 400.0,
            ram_cap_mb: 1000.0,
            google_endpoints: 0,
            idle_endpoints: Some(0),
        }
    }

    fn pts(s: &Score, key: &str) -> f64 {
        s.categories.iter().find(|c| c.key == key).unwrap().points
    }

    #[test]
    fn perfect_browser_scores_100() {
        assert_eq!(score(&perfect()).total, 100);
    }

    #[test]
    fn single_process_browser_gets_no_sandbox_points() {
        let s = score(&Inputs { child_processes: 0, sandboxed_children: 0, ..perfect() });
        assert_eq!(pts(&s, "sandbox"), 0.0);
        assert_eq!(s.total, 70);
    }

    #[test]
    fn partial_sandbox_is_proportional() {
        let s = score(&Inputs { child_processes: 6, sandboxed_children: 4, ..perfect() });
        assert!((pts(&s, "sandbox") - 20.0).abs() < 1e-9);
    }

    #[test]
    fn idle_traffic_costs_five_points_per_server() {
        assert_eq!(pts(&score(&Inputs { idle_endpoints: Some(2), ..perfect() }), "idle"), 10.0);
        assert_eq!(pts(&score(&Inputs { idle_endpoints: Some(9), ..perfect() }), "idle"), 0.0);
    }

    #[test]
    fn unmeasured_idle_is_excluded_not_zeroed() {
        let s = score(&Inputs { idle_endpoints: None, ..perfect() });
        assert_eq!(s.total, 100, "a perfect browser stays at 100 when the idle test has not run");
    }

    #[test]
    fn any_google_contact_loses_all_google_points() {
        assert_eq!(pts(&score(&Inputs { google_endpoints: 1, ..perfect() }), "google"), 0.0);
    }

    #[test]
    fn memory_falls_linearly_above_the_cap() {
        assert_eq!(pts(&score(&Inputs { private_working_set_mb: 1000.0, ..perfect() }), "memory"), 15.0);
        assert!((pts(&score(&Inputs { private_working_set_mb: 1500.0, ..perfect() }), "memory") - 7.5).abs() < 1e-9);
        assert_eq!(pts(&score(&Inputs { private_working_set_mb: 2500.0, ..perfect() }), "memory"), 0.0);
    }

    #[test]
    fn maxima_add_up_to_100() {
        assert_eq!(SANDBOX_MAX + MITIGATION_MAX + IDLE_MAX + GOOGLE_MAX + MEMORY_MAX, 100.0);
    }
}
