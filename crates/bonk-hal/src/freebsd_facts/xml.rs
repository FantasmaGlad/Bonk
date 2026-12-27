// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

#[derive(Debug, Default)]
pub(super) struct Element {
    pub name: String,
    pub id: Option<String>,
    pub reference: Option<String>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn first(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }

    pub fn text_of(&self, name: &str) -> Option<String> {
        self.first(name)
            .map(|child| child.text.trim())
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let length = tag[start..].find('"')?;
    Some(tag[start..start + length].to_owned())
}

fn unescape(text: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let length = rest[start..]
            .find(';')
            .ok_or_else(|| format!("unterminated entity near {:?}", &rest[start..]))?;
        let entity = &rest[start + 1..start + length];
        let character = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| entity.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        out.push(character.ok_or_else(|| format!("unknown entity &{entity};"))?);
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn open(tag: &str) -> Element {
    let body = tag.trim_end_matches('/');
    Element {
        name: body
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned(),
        id: attribute(body, "id"),
        reference: attribute(body, "ref"),
        ..Element::default()
    }
}

pub(super) fn parse(text: &str) -> Result<Element, String> {
    let mut stack = vec![Element::default()];
    let mut rest = text.trim_end_matches('\0');
    while let Some(start) = rest.find('<') {
        let end = rest[start..]
            .find('>')
            .map(|length| start + length)
            .ok_or("unclosed tag")?;
        let content = unescape(&rest[..start])?;
        let tag = &rest[start + 1..end];
        rest = &rest[end + 1..];
        if let Some(parent) = stack.last_mut() {
            parent.text.push_str(&content);
        }
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let element = stack
                .pop()
                .filter(|element| element.name == name.trim() && !stack.is_empty())
                .ok_or_else(|| format!("unexpected </{name}>"))?;
            if let Some(parent) = stack.last_mut() {
                parent.children.push(element);
            }
        } else if tag.ends_with('/') {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(open(tag));
            }
        } else {
            stack.push(open(tag));
        }
    }
    let mut document = stack
        .pop()
        .filter(|_| stack.is_empty())
        .ok_or("unclosed element")?;
    if !rest.trim().is_empty() {
        return Err("text after the last element".to_owned());
    }
    document
        .children
        .pop()
        .filter(|_| document.children.is_empty())
        .ok_or_else(|| "not exactly one root element".to_owned())
}
