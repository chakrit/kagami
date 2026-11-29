//! `$VAR` values in `kagami.toml`, replaced whole from the environment before the file
//! is read into its types; an unset variable fails loading (`docs/spec/config.md`,
//! "Shape").

use toml::{Table, Value};

#[derive(Debug, PartialEq, Eq)]
pub struct UnsetVar(pub String);

pub fn substitute(table: Table, get: &impl Fn(&str) -> Option<String>) -> Result<Table, UnsetVar> {
    table
        .into_iter()
        .map(|(key, value)| Ok((key, substitute_value(value, get)?)))
        .collect()
}

fn substitute_value(
    value: Value,
    get: &impl Fn(&str) -> Option<String>,
) -> Result<Value, UnsetVar> {
    match value {
        Value::String(text) => match var_name(&text) {
            Some(name) => get(name)
                .map(Value::String)
                .ok_or_else(|| UnsetVar(name.to_string())),
            None => Ok(Value::String(text)),
        },
        Value::Array(items) => items
            .into_iter()
            .map(|item| substitute_value(item, get))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Table(inner) => substitute(inner, get).map(Value::Table),
        other => Ok(other),
    }
}

/// The variable a value names when the whole value is `$NAME`.
fn var_name(text: &str) -> Option<&str> {
    let name = text.strip_prefix('$')?;
    let mut chars = name.chars();
    let first = chars.next()?;
    let valid = (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');

    valid.then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(key: &str) -> Option<String> {
        (key == "KEY").then(|| "secret".to_string())
    }

    fn table(text: &str) -> Table {
        text.parse().expect("valid toml")
    }

    #[test]
    fn replaces_whole_values_at_any_depth() {
        let input = table("a = \"$KEY\"\n[t]\nlist = [\"$KEY\", \"plain\"]\n");

        let output = substitute(input, &env).expect("substitutes");

        assert_eq!(
            output,
            table("a = \"secret\"\n[t]\nlist = [\"secret\", \"plain\"]\n")
        );
    }

    #[test]
    fn leaves_values_that_only_contain_a_dollar() {
        let input = table("a = \"pre$KEY\"\nb = \"$\"\nc = \"$1X\"\n");

        let output = substitute(input.clone(), &env).expect("substitutes");

        assert_eq!(output, input);
    }

    #[test]
    fn an_unset_variable_fails() {
        let result = substitute(table("a = \"$MISSING\"\n"), &env);

        assert_eq!(result, Err(UnsetVar("MISSING".to_string())));
    }
}
