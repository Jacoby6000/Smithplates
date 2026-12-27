use super::{Field::*, Language, Value};
use std::collections::HashSet;

impl Language<'_> {
    pub(super) fn outputs(&mut self, path: &str, target: &mut Value, http: bool) {
        let server = target["server"].is_object();
        let client = target["client"].is_object();
        let Some(entries) = target
            .get_mut("outputs")
            .and_then(Value::as_array_mut)
            .filter(|entries| !entries.is_empty())
        else {
            self.errors
                .push(format!("{path} requires at least one entry in `outputs`"));
            return;
        };
        let mut schema = vec![
            ("services", Array),
            ("sourceOutputDir", Text),
            ("testOutputDir", Text),
            ("packageName", Text),
        ];
        if http {
            schema.extend([
                ("targets", Selector),
                ("namespaces", Selector),
                ("tags", Selector),
            ]);
        }
        for (index, entry) in entries.iter_mut().enumerate() {
            let path = format!("{path}.outputs[{index}]");
            if !entry.is_object() {
                self.errors.push(format!("{path} must be an object"));
                continue;
            }
            self.fields(&path, entry, &schema);
            self.services(&path, entry);
            if http {
                self.selectors(&path, entry, server, client);
            }
            for key in ["sourceOutputDir", "testOutputDir"] {
                if entry[key].is_null() {
                    self.errors.push(format!("{path} requires `{key}`"));
                }
            }
        }
    }

    fn services(&mut self, path: &str, entry: &mut Value) {
        let Some(services) = entry.get_mut("services").and_then(Value::as_array_mut) else {
            return;
        };
        for (index, service) in services.iter().enumerate() {
            if !service.is_string() {
                self.errors
                    .push(format!("{path}.services[{index}] must be a string"));
            }
        }
        services.retain(|service| service != "");
        if services.is_empty() {
            entry.as_object_mut().unwrap().remove("services");
        }
    }

    fn selectors(&mut self, path: &str, entry: &mut Value, server: bool, client: bool) {
        for key in ["targets", "namespaces", "tags"] {
            let Some(items) = entry.get_mut(key).and_then(Value::as_array_mut) else {
                continue;
            };
            if items.is_empty() {
                self.errors
                    .push(format!("{path}.{key} must be a nonempty array"));
            }
            for (index, item) in items.iter().enumerate() {
                let field = format!("{path}.{key}[{index}]");
                let Some(text) = item.as_str() else {
                    self.errors.push(format!("{field} must be a string"));
                    continue;
                };
                if key == "targets" {
                    match text {
                        "server" if !server => self.errors.push(format!("{field} requires http.server for target server")),
                        "client" if !client => self.errors.push(format!("{field} requires http.client for target client")),
                        "models" | "runtime" | "server" | "client" => (),
                        _ => self.errors.push(format!("{field}: unknown HTTP output target '{text}' (expected client, server, models or runtime)")),
                    }
                } else if text.trim().is_empty() {
                    self.errors
                        .push(format!("{field} must be a nonblank string"));
                }
            }
            let mut seen = HashSet::new();
            items.retain(|item| seen.insert(item.clone()));
        }
        let selected = entry["targets"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if entry.get("namespaces").is_some() && !(selected.len() == 1 && selected[0] == "models") {
            self.errors.push(format!(
                "{path}.namespaces requires targets [models]; use services to select service outputs"
            ));
        }
        if !selected.is_empty() && entry["testOutputDir"].is_null() {
            entry["testOutputDir"] = "tests".into();
        }
    }
}
