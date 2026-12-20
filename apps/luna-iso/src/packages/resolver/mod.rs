//! Rozwiązywanie zależności, wykrywanie konfliktów i analiza usuwania.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::packages::backend::clean_dependency_name;
use crate::packages::model::PackageRecord;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MissingDependency {
    pub package: String,
    pub dependency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conflict {
    pub package: String,
    pub conflicts_with: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResolutionPlan {
    /// Pakiety żądane przez użytkownika (istniejące w indeksie).
    pub requested: Vec<String>,
    /// Wszystkie pakiety do zainstalowania, w kolejności zależności-first.
    pub ordered: Vec<String>,
    /// Rekordy paczek w kolejności `ordered`.
    pub packages: Vec<PackageRecord>,
    pub missing: Vec<MissingDependency>,
    pub conflicts: Vec<Conflict>,
    pub cycles: Vec<Vec<String>>,
    pub unknown_requested: Vec<String>,
}

impl ResolutionPlan {
    pub fn total_size(&self) -> u64 {
        self.packages.iter().map(|p| p.size_bytes).sum()
    }

    pub fn has_errors(&self) -> bool {
        !self.missing.is_empty() || !self.conflicts.is_empty() || !self.unknown_requested.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemovalImpact {
    pub package: String,
    pub critical: bool,
    pub dependents: Vec<String>,
    pub affected_services: Vec<String>,
    pub message: String,
}

/// Indeks pakietów z obsługą `provides`.
pub struct PackageIndex<'a> {
    by_name: HashMap<String, &'a PackageRecord>,
    providers: HashMap<String, Vec<String>>,
}

impl<'a> PackageIndex<'a> {
    pub fn new(records: &'a [PackageRecord]) -> Self {
        let mut by_name = HashMap::new();
        let mut providers: HashMap<String, Vec<String>> = HashMap::new();
        for record in records {
            by_name.entry(record.name.clone()).or_insert(record);
            for provide in record.provider_names() {
                let entry = providers.entry(provide.to_owned()).or_default();
                if !entry.contains(&record.name) {
                    entry.push(record.name.clone());
                }
            }
        }
        for list in providers.values_mut() {
            list.sort();
        }
        Self { by_name, providers }
    }

    pub fn record(&self, name: &str) -> Option<&'a PackageRecord> {
        self.by_name.get(name).copied()
    }

    /// Rozwiązuje nazwę zależności (nazwa bezpośrednia albo `provides`).
    pub fn resolve_dependency(&self, dep: &str) -> Option<&'a PackageRecord> {
        let clean = clean_dependency_name(dep);
        if let Some(record) = self.by_name.get(clean) {
            return Some(*record);
        }
        let candidates = self.providers.get(clean)?;
        // Preferuj zainstalowany, potem pierwszy alfabetycznie.
        candidates
            .iter()
            .filter_map(|name| self.by_name.get(name).copied())
            .max_by_key(|record| (record.installed, std::cmp::Reverse(record.name.clone())))
    }

    pub fn provider_names(&self, dep: &str) -> Vec<String> {
        let clean = clean_dependency_name(dep);
        self.providers.get(clean).cloned().unwrap_or_default()
    }
}

/// Pełne rozwiązanie zależności dla listy żądanych pakietów.
pub fn resolve(records: &[PackageRecord], requested: &[String]) -> ResolutionPlan {
    let index = PackageIndex::new(records);
    let mut plan = ResolutionPlan::default();
    let mut state: HashMap<String, u8> = HashMap::new(); // 1 = visiting, 2 = done
    let mut stack: Vec<String> = Vec::new();
    let mut ordered: Vec<String> = Vec::new();
    let mut missing: Vec<MissingDependency> = Vec::new();
    let mut cycles: Vec<Vec<String>> = Vec::new();

    for name in requested {
        let Some(record) = index.record(name) else {
            plan.unknown_requested.push(name.clone());
            continue;
        };
        if !plan.requested.contains(name) {
            plan.requested.push(name.clone());
        }
        visit(
            record,
            &index,
            &mut state,
            &mut stack,
            &mut ordered,
            &mut missing,
            &mut cycles,
        );
    }

    // Konflikty: jawne `conflicts` + wzajemne wykluczenia z deklaracji.
    let selected: BTreeSet<&str> = ordered.iter().map(String::as_str).collect();
    let mut conflicts: Vec<Conflict> = Vec::new();
    for name in &ordered {
        let Some(record) = index.record(name) else {
            continue;
        };
        for conflict in &record.conflicts {
            let conflict_name = clean_dependency_name(conflict);
            let matches: Vec<&str> = selected
                .iter()
                .copied()
                .filter(|other| {
                    *other != record.name
                        && (conflict_name == *other
                            || index
                                .record(other)
                                .map(|r| r.provides.iter().any(|p| p == conflict_name))
                                .unwrap_or(false))
                })
                .collect();
            for other in matches {
                let entry = Conflict {
                    package: record.name.clone(),
                    conflicts_with: other.to_owned(),
                    reason: format!("{} deklaruje konflikt z {}", record.name, conflict_name),
                };
                if !conflicts.contains(&entry) {
                    conflicts.push(entry);
                }
            }
        }
    }

    // Deduplikacja braków i cykli.
    missing.sort_by(|a, b| (&a.package, &a.dependency).cmp(&(&b.package, &b.dependency)));
    missing.dedup();
    cycles.sort();
    cycles.dedup();

    let packages: Vec<PackageRecord> = ordered
        .iter()
        .filter_map(|name| index.record(name).cloned())
        .collect();

    plan.ordered = ordered;
    plan.packages = packages;
    plan.missing = missing;
    plan.conflicts = conflicts;
    plan.cycles = cycles;
    plan
}

#[allow(clippy::too_many_arguments)]
fn visit<'a>(
    record: &'a PackageRecord,
    index: &PackageIndex<'a>,
    state: &mut HashMap<String, u8>,
    stack: &mut Vec<String>,
    ordered: &mut Vec<String>,
    missing: &mut Vec<MissingDependency>,
    cycles: &mut Vec<Vec<String>>,
) {
    match state.get(&record.name).copied() {
        Some(2) => return,
        Some(1) => {
            // Cykl: zapisz ścieżkę od wystąpienia na stosie.
            if let Some(pos) = stack.iter().position(|n| n == &record.name) {
                let mut cycle = stack[pos..].to_vec();
                cycle.push(record.name.clone());
                cycles.push(cycle);
            }
            return;
        }
        _ => {}
    }
    state.insert(record.name.clone(), 1);
    stack.push(record.name.clone());
    for dep in &record.dependencies {
        let dep_name = clean_dependency_name(dep);
        if dep_name.is_empty() {
            continue;
        }
        match index.resolve_dependency(dep_name) {
            Some(dep_record) => visit(dep_record, index, state, stack, ordered, missing, cycles),
            None => missing.push(MissingDependency {
                package: record.name.clone(),
                dependency: dep_name.to_owned(),
            }),
        }
    }
    stack.pop();
    state.insert(record.name.clone(), 2);
    ordered.push(record.name.clone());
}

/// Wpływ odznaczenia/usunięcia pakietu z zaznaczonego zbioru.
pub fn removal_impact(
    records: &[PackageRecord],
    selected: &BTreeSet<String>,
    package: &str,
) -> RemovalImpact {
    let index = PackageIndex::new(records);
    let Some(_record) = index.record(package) else {
        return RemovalImpact {
            package: package.to_owned(),
            critical: false,
            dependents: Vec::new(),
            affected_services: Vec::new(),
            message: "pakiet nie istnieje w indeksie".into(),
        };
    };

    // BFS po reverse dependencies w obrębie zaznaczonego zbioru.
    let mut dependents: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = vec![package.to_owned()];
    while let Some(current) = queue.pop() {
        for other in selected {
            if other == &current || dependents.contains(other) {
                continue;
            }
            let Some(other_record) = index.record(other) else {
                continue;
            };
            let depends = other_record.dependencies.iter().any(|dep| {
                let dep_name = clean_dependency_name(dep);
                dep_name == current
                    || (dep_name != package
                        && index
                            .record(&current)
                            .map(|r| r.provides.iter().any(|p| p == dep_name))
                            .unwrap_or(false))
            });
            if depends {
                dependents.insert(other.clone());
                queue.push(other.clone());
            }
        }
    }

    let mut services: BTreeSet<String> = BTreeSet::new();
    for dependent in &dependents {
        if let Some(service) = service_hint(dependent) {
            services.insert(service.to_owned());
        }
    }
    if let Some(service) = service_hint(package) {
        services.insert(service.to_owned());
    }

    let dependents_vec: Vec<String> = dependents.into_iter().collect();
    let affected_services: Vec<String> = services.into_iter().collect();
    let message = if dependents_vec.is_empty() {
        format!("Odznaczenie {package} nie narusza zależności zaznaczonych pakietów.")
    } else {
        format!(
            "Odznaczenie {package} uszkodzi/pozbawi zależności: {} (usługi: {}).",
            dependents_vec.join(", "),
            if affected_services.is_empty() {
                "brak danych".to_owned()
            } else {
                affected_services.join(", ")
            }
        )
    };
    RemovalImpact {
        package: package.to_owned(),
        critical: record_is_critical(package),
        dependents: dependents_vec,
        affected_services,
        message,
    }
}

fn record_is_critical(name: &str) -> bool {
    crate::packages::scanner::critical_root_reason(name).is_some()
}

fn service_hint(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    if name.contains("networkmanager") || name.contains("dhcpcd") || name.contains("wpa") {
        Some("NetworkManager")
    } else if name.contains("pipewire") || name.contains("wireplumber") || name.contains("alsa") {
        Some("audio (PipeWire/ALSA)")
    } else if name.contains("greetd") || name.contains("sddm") || name.contains("lightdm") {
        Some("display manager")
    } else if name == "selene" || name == "luna" || name == "luna-desktop" {
        Some("graficzna sesja Luna")
    } else if name == "systemd" || name == "dbus" {
        Some("systemd/dbus")
    } else if name.starts_with("grub") || name == "kernel" {
        Some("bootowanie systemu")
    } else {
        None
    }
}

/// Pełna weryfikacja spójności planu (do testów i preflight).
pub fn summarize(plan: &ResolutionPlan) -> String {
    format!(
        "{} pakietów, {} brakujących zależności, {} konfliktów, {} cykli",
        plan.packages.len(),
        plan.missing.len(),
        plan.conflicts.len(),
        plan.cycles.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(name: &str, deps: &[&str], provides: &[&str], conflicts: &[&str]) -> PackageRecord {
        PackageRecord {
            name: name.into(),
            version: "1.0".into(),
            dependencies: deps.iter().map(|s| s.to_string()).collect(),
            provides: provides.iter().map(|s| s.to_string()).collect(),
            conflicts: conflicts.iter().map(|s| s.to_string()).collect(),
            size_bytes: 100,
            available: true,
            ..Default::default()
        }
    }

    #[test]
    fn resolves_transitive_dependencies_in_order() {
        let records = vec![
            rec("app", &["lib"], &[], &[]),
            rec("lib", &["base"], &[], &[]),
            rec("base", &[], &[], &[]),
        ];
        let plan = resolve(&records, &["app".into()]);
        assert!(plan.missing.is_empty());
        assert_eq!(plan.ordered, vec!["base", "lib", "app"]);
        assert_eq!(plan.total_size(), 300);
    }

    #[test]
    fn resolves_virtual_provides() {
        let records = vec![
            rec("app", &["virtual-shell"], &[], &[]),
            rec("bash", &[], &["virtual-shell"], &[]),
        ];
        let plan = resolve(&records, &["app".into()]);
        assert!(plan.missing.is_empty());
        assert!(plan.ordered.contains(&"bash".to_string()));
    }

    #[test]
    fn reports_missing_dependencies_and_unknown_packages() {
        let records = vec![rec("app", &["ghost"], &[], &[])];
        let plan = resolve(&records, &["app".into(), "nope".into()]);
        assert_eq!(plan.missing.len(), 1);
        assert_eq!(plan.missing[0].dependency, "ghost");
        assert_eq!(plan.unknown_requested, vec!["nope".to_string()]);
    }

    #[test]
    fn detects_cycles_without_infinite_loop() {
        let records = vec![rec("a", &["b"], &[], &[]), rec("b", &["a"], &[], &[])];
        let plan = resolve(&records, &["a".into()]);
        assert!(!plan.cycles.is_empty());
        assert_eq!(plan.packages.len(), 2);
    }

    #[test]
    fn detects_conflicts() {
        let records = vec![rec("a", &[], &[], &["b"]), rec("b", &[], &[], &[])];
        let plan = resolve(&records, &["a".into(), "b".into()]);
        assert_eq!(plan.conflicts.len(), 1);
    }

    #[test]
    fn removal_impact_lists_dependents() {
        let records = vec![
            rec("base", &[], &[], &[]),
            rec("lib", &["base"], &[], &[]),
            rec("app", &["lib"], &[], &[]),
            rec("other", &[], &[], &[]),
        ];
        let selected: BTreeSet<String> = ["base", "lib", "app", "other"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let impact = removal_impact(&records, &selected, "base");
        assert_eq!(
            impact.dependents,
            vec!["app".to_string(), "lib".to_string()]
        );
        assert!(impact.message.contains("lib"));
        let impact2 = removal_impact(&records, &selected, "other");
        assert!(impact2.dependents.is_empty());
    }
}
