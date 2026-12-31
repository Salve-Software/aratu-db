//! Addresses with gaps, as `updatedAfter={since}&limit={limit}`.

use aratu::net::encoded;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Gap(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Template(Vec<Part>);

pub(crate) const BASE_PATH: &str = "basePath";

impl Template {
    pub(crate) fn parse(text: &str, gaps: &[&str]) -> Result<Self, String> {
        let (mut parts, mut literal) = (Vec::new(), String::new());
        let mut rest = text;
        while let Some(letter) = rest.chars().next() {
            rest = &rest[letter.len_utf8()..];
            let is_twice = matches!(letter, '{' | '}') && rest.starts_with(letter);
            if is_twice {
                rest = &rest[1..];
            }
            match letter {
                '{' if !is_twice => {
                    let (name, after) = rest
                        .split_once('}')
                        .ok_or_else(|| format!("`{text}` has a `{{` without a `}}`"))?;
                    if !gaps.contains(&name) {
                        let known = gaps.join("}`, `{");
                        return Err(format!(
                            "`{text}` has `{{{name}}}`, but there is only `{{{known}}}`"
                        ));
                    }
                    parts.push(Part::Text(std::mem::take(&mut literal)));
                    parts.push(Part::Gap(name.to_owned()));
                    rest = after;
                }
                '}' if !is_twice => return Err(format!("`{text}` has a `}}` without a `{{`")),
                ' ' => literal.push_str("%20"),
                '#' | '"' | '<' | '>' | '`' => {
                    return Err(format!(
                        "`{text}` has a `{letter}`, which an address cannot have"
                    ));
                }
                letter if !letter.is_ascii_graphic() => {
                    return Err(format!(
                        "`{text}` has a `{letter}`, which an address cannot have"
                    ));
                }
                letter => literal.push(letter),
            }
        }
        parts.push(Part::Text(literal));
        Ok(Self(parts))
    }

    pub(crate) fn fill(&self, values: &[(&str, &str)]) -> String {
        let mut address = String::new();
        for part in &self.0 {
            match part {
                Part::Text(text) => address.push_str(text),
                Part::Gap(name) => {
                    let value = values.iter().find(|(known, _)| known == name);
                    let value = value.map_or("", |(_, value)| *value);
                    if name == BASE_PATH {
                        address.push_str(value);
                    } else {
                        address.push_str(&encoded(value));
                    }
                }
            }
        }
        address
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: [&str; 2] = ["since", "limit"];

    #[test]
    fn values_are_encoded_and_the_rest_stays() {
        let query = Template::parse("$filter=changed gt {since}&$top={limit}", &LIST);
        let query = query.expect("a template");
        let address = query.fill(&[("since", "a&b=c"), ("limit", "50")]);
        assert_eq!(address, "$filter=changed%20gt%20a%26b%3Dc&$top=50");
    }

    #[test]
    fn a_path_is_not_encoded() {
        let item = Template::parse("{basePath}({id})", &[BASE_PATH, "id"]).expect("a template");
        assert_eq!(
            item.fill(&[(BASE_PATH, "/v2/tasks"), ("id", "a/b")]),
            "/v2/tasks(a%2Fb)"
        );
    }

    #[test]
    fn two_braces_are_one() {
        let query = Template::parse("a={{x}}", &LIST).expect("a template");
        assert_eq!(query.fill(&[]), "a={x}");
    }

    #[test]
    fn a_mistake_says_what_is_wrong() {
        let error = |text: &str| Template::parse(text, &LIST).expect_err("a mistake");
        assert_eq!(
            error("a={sinse}"),
            "`a={sinse}` has `{sinse}`, but there is only `{since}`, `{limit}`"
        );
        assert_eq!(error("a={since"), "`a={since` has a `{` without a `}`");
        assert_eq!(error("a=since}"), "`a=since}` has a `}` without a `{`");
        assert_eq!(
            error("a=#1"),
            "`a=#1` has a `#`, which an address cannot have"
        );
    }
}
