use crate::{Document, Table, Value};

pub(crate) fn render_ini(document: &Document) -> String {
    let mut output = String::new();
    write_table(&mut output, &document.global);

    for (name, section) in &document.sections {
        // A subsection header already introduces its parent section.
        if !section.values.is_empty() || section.subsections.is_empty() {
            start_block(&mut output, name);
            output.push_str("]\n");
            write_table(&mut output, &section.values);
        }
    }
    for (name, section) in &document.sections {
        for (label, table) in &section.subsections {
            start_block(&mut output, name);
            output.push_str(" \"");
            for ch in label.chars() {
                if matches!(ch, '"' | '\\') {
                    output.push('\\');
                }
                output.push(ch);
            }
            output.push_str("\"]\n");
            write_table(&mut output, table);
        }
    }
    output
}

fn start_block(output: &mut String, name: &str) {
    if !output.is_empty() {
        output.push('\n');
    }
    output.push('[');
    output.push_str(name);
}

fn write_table(output: &mut String, table: &Table) {
    for (key, value) in table {
        output.push_str(key);
        output.push_str(" = ");
        match value {
            Value::Unquoted(text) if !requires_quotes(text) => output.push_str(text),
            Value::Unquoted(text) | Value::Quoted(text) => write_quoted(output, text),
        }
        output.push('\n');
    }
}

fn requires_quotes(text: &str) -> bool {
    text.trim() != text || text.contains(['#', ';', '"', '\\', '\n', '\r'])
}

fn write_quoted(output: &mut String, text: &str) {
    output.push('"');
    for ch in text.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            _ => output.push(ch),
        }
    }
    output.push('"');
}
