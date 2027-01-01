// The JSON Schema check the tests of api/ share: the keywords the schemas
// of plugins use, and no other. Taken in with include! by schema.rs and by
// console/tests/it/plugin_list.rs, which holds what `tehas plugin --json`
// prints to it, so there is one check; each brings serde_json's json and
// Value into scope.

/// Whether `v` fits `s`. A keyword this does not know fails the test, so
/// none is passed over. `$ref` names another file of api/, which
/// console/tests/it/events_contract.rs resolves: here it adds nothing.
pub fn fits(v: &Value, s: &Value) -> bool {
    let s = s.as_object().unwrap();
    let known = [
        "$schema",
        "$id",
        "$ref",
        // The shared definitions beside a schema's own body: the reach
        // rows' kinds name the four of DS1 3.2. The reader is the
        // stricter on values, so nothing here resolves a `#/$defs`
        // reference; the definitions name the shapes in one place.
        "$defs",
        "title",
        "description",
        "type",
        "const",
        "enum",
        "required",
        "additionalProperties",
        "properties",
        "items",
        "minimum",
        "maximum",
        "minLength",
        "maxLength",
        "pattern",
        "maxItems",
        "uniqueItems",
        "contains",
        "minContains",
        "maxContains",
        "dependentSchemas",
        "not",
        "allOf",
        "anyOf",
        "if",
        "then",
        "else",
        "minItems",
        "prefixItems",
        "minProperties",
        "maxProperties",
        "propertyNames",
        "default",
    ];
    for key in s.keys() {
        assert!(known.contains(&key.as_str()), "the schema uses {key}");
    }
    let ty = |t: &Value| match t.as_str().unwrap() {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_u64() || v.is_i64() || v.as_f64().is_some_and(|n| n.fract() == 0.0),
        "null" => v.is_null(),
        "boolean" => v.is_boolean(),
        other => panic!("type {other}"),
    };
    let types = match s.get("type") {
        None => vec![],
        Some(Value::Array(list)) => list.iter().collect(),
        Some(t) => vec![t],
    };
    if !types.is_empty() && !types.into_iter().any(ty) {
        return false;
    }
    // 2.0 is 2 to a schema, where a reader may tell them apart.
    let same = |c: &Value| c == v || (v.is_f64() && c.as_f64() == v.as_f64());
    if s.get("const").is_some_and(|c| !same(c)) {
        return false;
    }
    if s.get("enum")
        .and_then(Value::as_array)
        .is_some_and(|words| !words.contains(v))
    {
        return false;
    }
    if s.get("not").is_some_and(|n| fits(v, n)) {
        return false;
    }
    if let Some(list) = s.get("allOf").and_then(Value::as_array) {
        if !list.iter().all(|p| fits(v, p)) {
            return false;
        }
    }
    if let Some(list) = s.get("anyOf").and_then(Value::as_array) {
        if !list.iter().any(|p| fits(v, p)) {
            return false;
        }
    }
    // if/then/else: the then arm when the if fits, the else arm when it does not.
    if let Some(p) = s.get("if") {
        let branch = if fits(v, p) {
            s.get("then")
        } else {
            s.get("else")
        };
        if branch.is_some_and(|b| !fits(v, b)) {
            return false;
        }
    }
    if let Some(n) = v.as_f64() {
        if s.get("minimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n < m)
            || s.get("maximum")
                .and_then(Value::as_f64)
                .is_some_and(|m| n > m)
        {
            return false;
        }
    }
    if let Some(text) = v.as_str() {
        let len = text.chars().count() as u64;
        if s.get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m)
            || s.get("maxLength")
                .and_then(Value::as_u64)
                .is_some_and(|m| len > m)
        {
            return false;
        }
        if let Some(p) = s.get("pattern").and_then(Value::as_str) {
            if !regex::Regex::new(p).unwrap().is_match(text) {
                return false;
            }
        }
    }
    if let Some(list) = v.as_array() {
        if s.get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| (list.len() as u64) < m)
        {
            return false;
        }
        if s.get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| list.len() as u64 > m)
        {
            return false;
        }
        if s.get("uniqueItems") == Some(&json!(true))
            && list.iter().enumerate().any(|(i, x)| list[..i].contains(x))
        {
            return false;
        }
        if let Some(prefix) = s.get("prefixItems").and_then(Value::as_array) {
            if !list.iter().zip(prefix).all(|(x, p)| fits(x, p)) {
                return false;
            }
        }
        if let Some(item) = s.get("items") {
            if !list.iter().all(|x| fits(x, item)) {
                return false;
            }
        }
        if let Some(c) = s.get("contains") {
            let count = list.iter().filter(|x| fits(x, c)).count() as u64;
            let bound = |key: &str| s.get(key).and_then(Value::as_u64);
            if count < bound("minContains").unwrap_or(1)
                || bound("maxContains").is_some_and(|m| count > m)
            {
                return false;
            }
        }
    }
    if let Some(m) = v.as_object() {
        if s.get("minProperties")
            .and_then(Value::as_u64)
            .is_some_and(|n| (m.len() as u64) < n)
        {
            return false;
        }
        if s.get("maxProperties")
            .and_then(Value::as_u64)
            .is_some_and(|n| (m.len() as u64) > n)
        {
            return false;
        }
        // A map's keys, each a string held to the schema there.
        if let Some(names) = s.get("propertyNames") {
            if !m.keys().all(|k| fits(&json!(k), names)) {
                return false;
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            if !req.iter().all(|k| m.contains_key(k.as_str().unwrap())) {
                return false;
            }
        }
        for (k, x) in m {
            match props.and_then(|p| p.get(k)) {
                Some(sub) if !fits(x, sub) => return false,
                Some(_) => {}
                None if s.get("additionalProperties") == Some(&json!(false)) => return false,
                // A map: the key is free and the value keeps to the schema
                // in additionalProperties, which is a schema, not false.
                None => {
                    if let Some(ap) = s.get("additionalProperties") {
                        if ap != &json!(true) && !fits(x, ap) {
                            return false;
                        }
                    }
                }
            }
        }
        if let Some(deps) = s.get("dependentSchemas").and_then(Value::as_object) {
            for (k, sub) in deps {
                if m.contains_key(k) && !fits(v, sub) {
                    return false;
                }
            }
        }
    }
    true
}
