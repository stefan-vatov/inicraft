use crate::{
    Document, Section, Table, Value,
    json::{self, Error, Object, Value as JsonValue, member_path},
};

pub(crate) fn to_json(document: Document, typed: bool, pretty: bool) -> Result<String, Error> {
    let mut root = json_table(document.global, typed);
    for (name, section) in document.sections {
        let section_path = member_path("$", &name);
        if root.contains_key(&name) {
            return Err(scope_collision(section_path));
        }

        let mut object = json_table(section.values, typed);
        for (label, table) in section.subsections {
            if object.contains_key(&label) {
                return Err(scope_collision(member_path(&section_path, &label)));
            }
            object.insert(label, JsonValue::Object(json_table(table, typed)));
        }
        root.insert(name, JsonValue::Object(object));
    }
    Ok(json::encode(&root, pretty))
}

fn scope_collision(path: String) -> Error {
    Error::Conversion {
        path,
        message: "INI assignment and scope share the same JSON member name",
    }
}

fn json_table(table: Table, typed: bool) -> Object {
    table
        .into_iter()
        .map(|(key, value)| (key, json_value(value, typed)))
        .collect()
}

fn json_value(value: Value, typed: bool) -> JsonValue {
    match value {
        Value::Quoted(text) => JsonValue::String(text),
        Value::Unquoted(text) if typed => match text.as_str() {
            "true" => JsonValue::Bool(true),
            "false" => JsonValue::Bool(false),
            _ => match text.parse::<i64>() {
                Ok(number) => JsonValue::Number(number.to_string()),
                Err(_) => JsonValue::String(text),
            },
        },
        Value::Unquoted(text) => JsonValue::String(text),
    }
}

pub(crate) fn from_json(input: &str) -> Result<Document, Error> {
    let mut document = Document::default();
    for (name, value) in json::decode(input)? {
        match value {
            JsonValue::Object(object) => {
                let path = member_path("$", &name);
                if name.is_empty()
                    || name.trim() != name
                    || name.contains(['"', ']', '#', ';', '\n'])
                {
                    return Err(Error::Conversion {
                        path,
                        message: "JSON member name cannot be represented as an INI section",
                    });
                }
                document.sections.insert(name, ini_section(object, &path)?);
            }
            leaf => insert_leaf(&mut document.global, "$", name, leaf)?,
        }
    }
    Ok(document)
}

fn ini_section(object: Object, path: &str) -> Result<Section, Error> {
    let mut section = Section::default();
    for (name, value) in object {
        match value {
            JsonValue::Object(object) => {
                let path = member_path(path, &name);
                if name.contains('\n') {
                    return Err(Error::Conversion {
                        path,
                        message: "JSON member name cannot be represented as an INI subsection",
                    });
                }
                let mut table = Table::new();
                for (key, leaf) in object {
                    insert_leaf(&mut table, &path, key, leaf)?;
                }
                section.subsections.insert(name, table);
            }
            leaf => insert_leaf(&mut section.values, path, name, leaf)?,
        }
    }
    Ok(section)
}

fn insert_leaf(table: &mut Table, path: &str, key: String, value: JsonValue) -> Result<(), Error> {
    let text = match value {
        JsonValue::String(text) | JsonValue::Number(text) => text,
        JsonValue::Bool(value) => value.to_string(),
        JsonValue::Null => return Ok(()),
        JsonValue::Object(_) => {
            return Err(Error::Conversion {
                path: member_path(path, &key),
                message: "JSON object exceeds subsection depth",
            });
        }
    };
    if key.is_empty()
        || key.trim() != key
        || key.starts_with('[')
        || key.contains(['=', ':', '#', ';', '\n'])
    {
        return Err(Error::Conversion {
            path: member_path(path, &key),
            message: "JSON member name cannot be represented as an INI key",
        });
    }
    table.insert(key, Value::Unquoted(text));
    Ok(())
}
