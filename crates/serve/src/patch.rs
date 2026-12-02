//! The patch protocol (E8.3): what changed between two bundles, as a list
//! of operations the viewer applies in place, so a save never reloads the
//! page. Collections of things with IDs change item by item; everything
//! else is replaced where it differs.
//!
//! Every patch names the revision it applies to (`base`) and the one it
//! makes (`rev`). A viewer that missed one asks for the whole bundle again.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Arrays whose items are matched by key rather than replaced whole.
/// Keys are one field, or several joined by a space.
const KEYED: &[(&str, &[&str])] = &[
    ("graph.nodes", &["id"]),
    ("graph.edges", &["from", "kind", "to"]),
    ("graph.environments", &["id"]),
    ("layouts.logical.parts", &["id"]),
    ("layouts.logical.regions", &["id"]),
    ("layouts.deployment.parts", &["id"]),
    ("layouts.deployment.regions", &["id"]),
    ("domains", &["id"]),
    ("tours", &["id"]),
    ("boundaries", &["id"]),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Replace the value at `path`; `null` removes it.
    Set { path: Vec<String>, value: Value },
    /// Add or replace items of a keyed array.
    Upsert {
        path: Vec<String>,
        key: Vec<String>,
        items: Vec<Value>,
    },
    /// Remove items of a keyed array by key.
    Remove {
        path: Vec<String>,
        key: Vec<String>,
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub base: u64,
    pub rev: u64,
    pub ops: Vec<Op>,
}

fn keyed(path: &[String]) -> Option<&'static [&'static str]> {
    let p = path.join(".");
    KEYED.iter().find(|(k, _)| *k == p).map(|(_, f)| *f)
}

/// An item's key, from its key fields.
pub fn key_of(v: &Value, fields: &[&str]) -> String {
    fields
        .iter()
        .map(|f| match v.get(*f) {
            Some(Value::String(s)) => s.clone(),
            Some(x) => x.to_string(),
            None => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The operations that turn `a` into `b`.
pub fn diff(a: &Value, b: &Value) -> Vec<Op> {
    let mut ops = Vec::new();
    walk(&mut Vec::new(), a, b, &mut ops);
    ops
}

fn walk(path: &mut Vec<String>, a: &Value, b: &Value, ops: &mut Vec<Op>) {
    if a == b {
        return;
    }
    if let (Some(fields), Value::Array(xa), Value::Array(xb)) = (keyed(path), a, b) {
        let ka: Map<String, Value> = xa.iter().map(|v| (key_of(v, fields), v.clone())).collect();
        let kb: Map<String, Value> = xb.iter().map(|v| (key_of(v, fields), v.clone())).collect();
        let upsert: Vec<Value> = xb
            .iter()
            .filter(|v| ka.get(&key_of(v, fields)) != Some(v))
            .cloned()
            .collect();
        let remove: Vec<String> = ka
            .keys()
            .filter(|k| !kb.contains_key(*k))
            .cloned()
            .collect();
        let key: Vec<String> = fields.iter().map(|f| f.to_string()).collect();
        if !remove.is_empty() {
            ops.push(Op::Remove {
                path: path.clone(),
                key: key.clone(),
                ids: remove,
            });
        }
        if !upsert.is_empty() {
            ops.push(Op::Upsert {
                path: path.clone(),
                key,
                items: upsert,
            });
        }
        return;
    }
    if let (Value::Object(oa), Value::Object(ob)) = (a, b) {
        let mut keys: Vec<&String> = oa.keys().chain(ob.keys()).collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            path.push(k.clone());
            match (oa.get(k), ob.get(k)) {
                (Some(x), Some(y)) => walk(path, x, y, ops),
                (None, Some(y)) => ops.push(Op::Set {
                    path: path.clone(),
                    value: y.clone(),
                }),
                (Some(_), None) => ops.push(Op::Set {
                    path: path.clone(),
                    value: Value::Null,
                }),
                (None, None) => {}
            }
            path.pop();
        }
        return;
    }
    ops.push(Op::Set {
        path: path.clone(),
        value: b.clone(),
    });
}

fn at<'v>(v: &'v mut Value, path: &[String]) -> Option<&'v mut Value> {
    let mut cur = v;
    for p in path {
        cur = cur.as_object_mut()?.entry(p.clone()).or_insert(Value::Null);
    }
    Some(cur)
}

/// Apply operations in place (the viewer does the same in TypeScript).
pub fn apply(v: &mut Value, ops: &[Op]) {
    for op in ops {
        match op {
            Op::Set { path, value } => {
                let Some((last, parent)) = path.split_last() else {
                    *v = value.clone();
                    continue;
                };
                if let Some(Value::Object(o)) = at(v, parent) {
                    if value.is_null() {
                        o.remove(last);
                    } else {
                        o.insert(last.clone(), value.clone());
                    }
                }
            }
            Op::Upsert { path, key, items } => {
                let fields: Vec<&str> = key.iter().map(String::as_str).collect();
                if let Some(slot) = at(v, path) {
                    if !slot.is_array() {
                        *slot = Value::Array(Vec::new());
                    }
                    let arr = slot.as_array_mut().expect("array");
                    for item in items {
                        let k = key_of(item, &fields);
                        match arr.iter_mut().find(|x| key_of(x, &fields) == k) {
                            Some(x) => *x = item.clone(),
                            None => arr.push(item.clone()),
                        }
                    }
                }
            }
            Op::Remove { path, key, ids } => {
                let fields: Vec<&str> = key.iter().map(String::as_str).collect();
                if let Some(Value::Array(arr)) = at(v, path) {
                    arr.retain(|x| !ids.contains(&key_of(x, &fields)));
                }
            }
        }
    }
}

/// Bring keyed arrays into a canonical order, so equality ignores order.
pub fn canonical(v: &mut Value) {
    fn go(path: &mut Vec<String>, v: &mut Value) {
        if let (Some(fields), Value::Array(arr)) = (keyed(path), &mut *v) {
            arr.sort_by_key(|x| key_of(x, fields));
            return;
        }
        if let Value::Object(o) = v {
            for (k, x) in o.iter_mut() {
                path.push(k.clone());
                go(path, x);
                path.pop();
            }
        }
    }
    go(&mut Vec::new(), v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keyed_arrays_change_item_by_item() {
        let a = json!({"graph": {"nodes": [{"id": "svc:a", "name": "A"}, {"id": "svc:b", "name": "B"}], "edges": []}, "notes": [1]});
        let b = json!({"graph": {"nodes": [{"id": "svc:a", "name": "A2"}, {"id": "svc:c", "name": "C"}], "edges": [{"from": "svc:a", "kind": "calls", "to": "svc:c"}]}, "notes": [1, 2], "source": {"root": "/r"}});
        let ops = diff(&a, &b);
        assert!(
            ops.iter()
                .any(|o| matches!(o, Op::Remove { ids, .. } if ids == &vec!["svc:b".to_string()]))
        );
        let mut x = a.clone();
        apply(&mut x, &ops);
        let (mut x, mut b) = (x, b);
        canonical(&mut x);
        canonical(&mut b);
        assert_eq!(x, b);
        // Removing a field.
        let ops = diff(&b, &a);
        let mut y = b.clone();
        apply(&mut y, &ops);
        let mut a = a;
        canonical(&mut y);
        canonical(&mut a);
        assert_eq!(y, a);
        assert!(diff(&a, &a).is_empty());
    }
}
