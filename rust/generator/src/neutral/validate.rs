use super::{ModelId, ModelKind, ModelSet, System};
use std::collections::{BTreeMap, BTreeSet};

/// Start at the smallest ID so diagnostics do not depend on traversal roots.
pub(super) fn cycle(path: &[ModelId]) -> String {
    let start = path.iter().enumerate().min_by_key(|(_, id)| *id).unwrap().0;
    let chain = path[start..]
        .iter()
        .chain(&path[..=start])
        .map(ModelId::as_str)
        .collect::<Vec<_>>()
        .join(" -> ");
    format!("cyclic alias: {chain}")
}

fn alias_cycles<M>(models: &ModelSet<M>, errors: &mut Vec<String>) {
    // Only alias edges participate. A recursive structure is a valid stopping point.
    let mut visited = BTreeSet::new();
    let mut active = BTreeMap::new();
    let mut path = Vec::new();
    for root in models.keys() {
        let mut stack = vec![(root, false)];
        while let Some((id, leaving)) = stack.pop() {
            if leaving {
                active.remove(id);
                path.pop();
                continue;
            }
            if let Some(&start) = active.get(id) {
                errors.push(cycle(&path[start..]));
                continue;
            }
            if !visited.insert(id) {
                continue;
            }
            if let Some(ModelKind::Alias(ty)) = models.get(id).map(|m| &m.kind) {
                active.insert(id, path.len());
                path.push(id.clone());
                stack.push((id, true));
                stack.extend(
                    ty.direct_refs()
                        .into_iter()
                        .rev()
                        .map(|child| (child, false)),
                );
            }
        }
    }
}

impl<M, S, O> System<M, S, O> {
    /// Collect structural, service and cross-entity errors in stable order.
    pub fn diagnostics(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let mut model_ids = BTreeSet::new();
        let mut service_ids = BTreeSet::new();
        for (id, model) in &self.models {
            if id != &model.id {
                errors.push(format!("model key {id} differs from ID {}", model.id));
            }
            if !model_ids.insert(&model.id) {
                errors.push(format!("duplicate model ID: {}", model.id));
            }
            for target in model.used_types() {
                if !self.models.contains_key(target) {
                    errors.push(format!("{id}: unresolved model reference: {target}"));
                }
            }
        }
        for id in &self.selected {
            if !self.models.contains_key(id) {
                errors.push(format!("unresolved selected model: {id}"));
            }
        }
        alias_cycles(&self.models, &mut errors);
        for service in &self.services {
            if !service_ids.insert(&service.id) {
                errors.push(format!("duplicate service ID: {}", service.id));
            }
            if model_ids.contains(&service.id) || self.selected.contains(&service.id) {
                errors.push(format!("duplicate model and service ID: {}", service.id));
            }
        }
        for service in &self.services {
            for target in &service.errors {
                if !self.models.contains_key(target) {
                    errors.push(format!(
                        "errors of service {}: unresolved model reference: {target}",
                        service.id
                    ));
                }
            }
            // Different services may legitimately select the same operation.
            let mut operation_ids = BTreeSet::new();
            for op in &service.operations {
                if !operation_ids.insert(&op.id) {
                    errors.push(format!("{}: duplicate operation ID: {}", service.id, op.id));
                }
                if model_ids.contains(&op.id)
                    || self.selected.contains(&op.id)
                    || service_ids.contains(&op.id)
                {
                    errors.push(format!("duplicate cross-entity operation ID: {}", op.id));
                }
                let mut check = |role: &str, target: &ModelId| {
                    if !self.models.contains_key(target) {
                        errors.push(format!(
                            "{role} of operation {}: unresolved model reference: {target}",
                            op.id
                        ));
                    }
                };
                for (role, slot) in [("input", &op.input), ("output", &op.output)] {
                    if let Some(ty) = slot {
                        for target in ty.direct_refs() {
                            check(role, target);
                        }
                    }
                }
                for target in &op.errors {
                    check("errors", target);
                }
            }
        }
        errors.sort();
        errors.dedup();
        errors
    }

    pub fn validate(&self) -> Result<(), String> {
        self.check(Vec::new())
    }

    pub(super) fn check(&self, mut errors: Vec<String>) -> Result<(), String> {
        errors.extend(self.diagnostics());
        errors.sort();
        errors.dedup();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("\n"))
        }
    }
}
