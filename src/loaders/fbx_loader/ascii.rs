//! Line-oriented text form of FBX 7.x. Numeric arrays are counted as
//! they arrive, including continuation lines without the `a:` prefix.
use super::{invalid, Error, Node, Value};

pub(super) fn parse(bytes: &[u8]) -> Result<Node, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("invalid text encoding"))?;
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with(';'));
    let mut stack = vec![Node::default()];
    let mut values_left = 16_000_000usize;
    let mut nodes_left = 200_000usize;
    while let Some(line) = lines.next() {
        if line == "}" {
            let node = stack.pop().unwrap();
            stack
                .last_mut()
                .ok_or_else(|| invalid("unexpected closing brace"))?
                .children
                .push(node);
            continue;
        }
        nodes_left = nodes_left
            .checked_sub(1)
            .ok_or_else(|| invalid("node budget exceeded"))?;
        let (key, entry) = line
            .split_once(':')
            .ok_or_else(|| invalid("invalid property"))?;
        let group = entry.ends_with('{');
        let data = entry.strip_suffix('{').unwrap_or(entry).trim();
        let mut node = Node {
            name: key.trim().to_owned(),
            ..Default::default()
        };
        if let Some(length) = data.strip_prefix('*') {
            if !group {
                return Err(invalid("expected array body"));
            }
            let count = length
                .parse::<usize>()
                .map_err(|_| invalid("invalid array length"))?;
            values_left = values_left
                .checked_sub(count)
                .ok_or_else(|| invalid("array budget exceeded"))?;
            node.props.push(Value::Array(array(&mut lines, count)?));
        } else {
            node.props = properties(data)?;
            if group {
                if stack.len() > 64 {
                    return Err(invalid("excessive nesting"));
                }
                if let Some(Value::Text(name)) = node.props.get_mut(1) {
                    // ASCII objects prefix the name with their class, e.g.
                    // Model::Stanford Bunny. The binary form uses a NUL.
                    if let Some((_, bare)) = name.split_once("::") {
                        *name = bare.to_owned();
                    }
                }
                stack.push(node);
                continue;
            }
        }
        stack.last_mut().unwrap().children.push(node);
    }
    if stack.len() != 1 {
        return Err(invalid("truncated text record"));
    }
    let root = stack.pop().unwrap();
    if !(7000..8000).contains(
        &root
            .need("FBXHeaderExtension")?
            .need("FBXVersion")?
            .integer(0)?,
    ) {
        return Err(invalid("expected FBX 7.x"));
    }
    Ok(root)
}

fn properties(mut line: &str) -> Result<Vec<Value>, Error> {
    let mut props = Vec::new();
    while !line.is_empty() {
        if props.len() > 1024 {
            return Err(invalid("excessive property count"));
        }
        if let Some(quoted) = line.strip_prefix('"') {
            let (value, tail) = quoted
                .split_once('"')
                .ok_or_else(|| invalid("unterminated string"))?;
            props.push(Value::Text(value.to_owned()));
            line = tail.trim_start();
        } else {
            let end = line.find(',').unwrap_or(line.len());
            let token = line[..end].trim_end();
            let value = match token {
                "T" => Value::Integer(1),
                "F" => Value::Integer(0),
                _ => match token.parse::<i64>() {
                    Ok(n) => Value::Integer(n),
                    Err(_) => Value::Number(number(token)?),
                },
            };
            props.push(value);
            line = &line[end..];
        }
        if !line.is_empty() {
            line = line
                .strip_prefix(',')
                .ok_or_else(|| invalid("missing property separator"))?
                .trim_start();
        }
    }
    Ok(props)
}

fn number(token: &str) -> Result<f64, Error> {
    token
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| invalid("invalid number"))
}

fn array<'a>(lines: &mut impl Iterator<Item = &'a str>, count: usize) -> Result<Vec<f64>, Error> {
    let mut values = Vec::new();
    let mut first = true;
    let mut continuation = true;
    for line in lines {
        if line == "}" {
            if first || values.len() != count {
                return Err(invalid("array size mismatch"));
            }
            return Ok(values);
        }
        if !continuation {
            return Err(invalid("missing array separator"));
        }
        let body = if first {
            line.strip_prefix("a:")
                .ok_or_else(|| invalid("missing array data"))?
                .trim_start()
        } else {
            line
        };
        first = false;
        continuation = body.ends_with(',');
        for token in body.split_terminator(',') {
            if values.len() >= count {
                return Err(invalid("array exceeds declared size"));
            }
            values.push(number(token.trim())?);
        }
    }
    Err(invalid("truncated array"))
}
