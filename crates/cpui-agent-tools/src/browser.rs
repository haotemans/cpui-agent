use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

const USER_AGENT: &str = concat!("StackSail-AIBrowser/", env!("CARGO_PKG_VERSION"));
const MAX_BODY_BYTES: u64 = 2 * 1024 * 1024;
const MAX_RAW_DISPLAY_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserAccessPolicy {
    #[default]
    AllowWeb,
    LocalhostOnly,
}

impl BrowserAccessPolicy {
    pub fn label(self) -> &'static str {
        match self {
            BrowserAccessPolicy::AllowWeb => "Allow Web",
            BrowserAccessPolicy::LocalhostOnly => "Localhost Only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
}

impl HttpMethod {
    pub fn label(self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiElementKind {
    Link,
    Button,
    Input,
    Form,
}

impl AiElementKind {
    pub fn label(self) -> &'static str {
        match self {
            AiElementKind::Link => "link",
            AiElementKind::Button => "button",
            AiElementKind::Input => "input",
            AiElementKind::Form => "form",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiElementRef {
    pub ref_id: String,
    pub kind: AiElementKind,
    pub label: String,
    pub href: Option<String>,
    pub method: Option<String>,
    pub input_name: Option<String>,
    pub input_type: Option<String>,
    pub placeholder: Option<String>,
    pub form_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ReaderBlock {
    Heading { level: u8, text: String },
    Paragraph(String),
    ListItem(String),
    Quote(String),
    CodeBlock(String),
    TableRow(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedHtml {
    pub title: String,
    pub description: Option<String>,
    pub reader_blocks: Vec<ReaderBlock>,
    pub markdown: String,
    pub elements: Vec<AiElementRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserPage {
    pub requested_url: String,
    pub final_url: String,
    pub method: String,
    pub status: u16,
    pub status_text: String,
    pub content_type: String,
    pub duration_ms: u64,
    pub title: String,
    pub description: Option<String>,
    pub reader_blocks: Vec<ReaderBlock>,
    pub markdown: String,
    pub elements: Vec<AiElementRef>,
    pub headers: Vec<(String, String)>,
    pub raw_body: String,
    pub truncated: bool,
    pub estimated_tokens: usize,
}

impl BrowserPage {
    pub fn to_ai_snapshot(&self, max_chars: usize) -> String {
        let mut header = vec![
            "# AI Browser Snapshot".to_string(),
            format!("- URL: `{}`", self.final_url),
            format!(
                "- Status: {} {} ({}, {} ms)",
                self.status, self.status_text, self.content_type, self.duration_ms
            ),
            format!(
                "- Title: {}",
                if self.title.is_empty() {
                    "(untitled)"
                } else {
                    &self.title
                }
            ),
            format!("- Interactive refs: {}", self.elements.len()),
        ];
        if let Some(desc) = &self.description
            && !desc.trim().is_empty()
        {
            header.push(format!("- Description: {}", desc.trim()));
        }

        let mut elements_section = String::new();
        if !self.elements.is_empty() {
            let mut lines = vec!["\n## Interactive Elements".to_string()];
            for el in &self.elements {
                let mut detail = format!("- {} [{}]", el.ref_id, el.kind.label());
                if !el.label.trim().is_empty() {
                    detail.push_str(&format!(" \"{}\"", el.label.trim()));
                }
                if let Some(href) = &el.href {
                    detail.push_str(&format!(" -> {href}"));
                }
                if let Some(name) = &el.input_name {
                    detail.push_str(&format!(" (name={name})"));
                }
                if let Some(method) = &el.method {
                    detail.push_str(&format!(" [{method}]"));
                }
                lines.push(detail);
            }
            elements_section = lines.join("\n");
        }

        let prefix = header.join("\n");
        let content_heading = "\n\n## Content\n";
        let fixed_len = prefix.len() + content_heading.len() + elements_section.len();
        let content_budget = max_chars.saturating_sub(fixed_len).max(200);
        let body = if self.markdown.len() > content_budget {
            let mut end = content_budget;
            while end > 0 && !self.markdown.is_char_boundary(end) {
                end -= 1;
            }
            format!(
                "{}\n... [truncated for AI token budget]",
                &self.markdown[..end]
            )
        } else {
            self.markdown.clone()
        };

        format!("{prefix}{content_heading}{body}{elements_section}")
    }
}

#[derive(Debug, Error)]
pub enum BrowserError {
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("URL blocked by browser policy: {0}")]
    BlockedByPolicy(String),
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn normalize_url(raw: &str) -> Result<Url, BrowserError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BrowserError::InvalidUrl("URL is empty".to_string()));
    }

    let candidate = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("localhost")
            || lower.starts_with("127.0.0.1")
            || lower.starts_with("[::1]")
        {
            format!("http://{trimmed}")
        } else {
            format!("https://{trimmed}")
        }
    };

    let url = Url::parse(&candidate)
        .map_err(|err| BrowserError::InvalidUrl(format!("{trimmed}: {err}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(BrowserError::InvalidUrl(format!(
            "unsupported scheme `{}`; only http and https are allowed",
            url.scheme()
        )));
    }
    Ok(url)
}

pub fn check_url_policy(url: &Url, policy: BrowserAccessPolicy) -> Result<(), BrowserError> {
    if policy == BrowserAccessPolicy::LocalhostOnly {
        let host = url
            .host_str()
            .unwrap_or("")
            .trim_matches(['[', ']'])
            .to_ascii_lowercase();
        let allowed = matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1");
        if !allowed {
            return Err(BrowserError::BlockedByPolicy(format!(
                "`{url}` is not localhost under Localhost Only mode"
            )));
        }
    }
    Ok(())
}

pub fn fetch_page(
    raw_url: &str,
    method: HttpMethod,
    post_body: Option<&str>,
    req_content_type: Option<&str>,
    policy: BrowserAccessPolicy,
) -> Result<BrowserPage, BrowserError> {
    let url = normalize_url(raw_url)?;
    check_url_policy(&url, policy)?;

    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .max_redirects(10)
        .timeout_global(Some(Duration::from_secs(20)))
        .build();
    let agent = ureq::Agent::new_with_config(config);

    let started = Instant::now();
    let url_str = url.to_string();

    let mut response = match method {
        HttpMethod::Get => agent
            .get(&url_str)
            .header("User-Agent", USER_AGENT)
            .header(
                "Accept",
                "text/html,application/json,text/plain;q=0.9,*/*;q=0.5",
            )
            .call()
            .map_err(|err| BrowserError::Http(err.to_string()))?,
        HttpMethod::Post => {
            let ct = req_content_type.unwrap_or("application/x-www-form-urlencoded");
            agent
                .post(&url_str)
                .header("User-Agent", USER_AGENT)
                .header("Content-Type", ct)
                .header(
                    "Accept",
                    "text/html,application/json,text/plain;q=0.9,*/*;q=0.5",
                )
                .send(post_body.unwrap_or(""))
                .map_err(|err| BrowserError::Http(err.to_string()))?
        }
    };

    let duration_ms = started.elapsed().as_millis() as u64;
    let status = response.status().as_u16();
    let status_text = response
        .status()
        .canonical_reason()
        .unwrap_or("")
        .to_string();

    let final_url = {
        use ureq::ResponseExt;
        response.get_uri().to_string()
    };

    let mut headers = Vec::new();
    let mut content_type = String::new();
    for (name, value) in response.headers() {
        let k = name.as_str().to_string();
        let lower = k.to_ascii_lowercase();
        let raw_v = value.to_str().unwrap_or("<binary>").to_string();
        if lower == "content-type" && content_type.is_empty() {
            content_type = raw_v.clone();
        }
        let safe_v = if matches!(
            lower.as_str(),
            "set-cookie" | "authorization" | "x-api-key" | "proxy-authorization"
        ) {
            "[REDACTED]".to_string()
        } else {
            raw_v
        };
        headers.push((k, safe_v));
    }
    if content_type.is_empty() {
        content_type = "text/plain".to_string();
    }

    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY_BYTES)
        .read_to_vec()
        .map_err(|err| BrowserError::Http(err.to_string()))?;
    let body = String::from_utf8_lossy(&bytes).into_owned();
    let ct_lower = content_type.to_ascii_lowercase();

    let (title, description, reader_blocks, markdown, elements, display_raw) =
        if ct_lower.contains("html") || looks_like_html(&body) {
            let parsed = parse_html_for_ai(&final_url, &body);
            (
                parsed.title,
                parsed.description,
                parsed.reader_blocks,
                parsed.markdown,
                parsed.elements,
                body,
            )
        } else if ct_lower.contains("json") {
            let pretty = serde_json::from_str::<serde_json::Value>(&body)
                .and_then(|v| serde_json::to_string_pretty(&v))
                .unwrap_or_else(|_| body.clone());
            let keys_summary = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()))
                .map(|keys| format!("Top-level keys: {}", keys.join(", ")));
            let mut blocks = Vec::new();
            if let Some(summary) = &keys_summary {
                blocks.push(ReaderBlock::Paragraph(summary.clone()));
            }
            blocks.push(ReaderBlock::CodeBlock(pretty.clone()));
            let md = format!(
                "{}```json\n{}\n```",
                keys_summary
                    .as_deref()
                    .map(|s| format!("{s}\n\n"))
                    .unwrap_or_default(),
                pretty
            );
            (
                "JSON Response".to_string(),
                keys_summary,
                blocks,
                md,
                Vec::new(),
                pretty,
            )
        } else {
            let blocks = body
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| ReaderBlock::Paragraph(l.to_string()))
                .collect::<Vec<_>>();
            (
                final_url.clone(),
                None,
                blocks,
                body.trim().to_string(),
                Vec::new(),
                body,
            )
        };

    let (raw_body, truncated) = if display_raw.len() > MAX_RAW_DISPLAY_BYTES {
        let mut end = MAX_RAW_DISPLAY_BYTES;
        while end > 0 && !display_raw.is_char_boundary(end) {
            end -= 1;
        }
        (format!("{}\n... [truncated]", &display_raw[..end]), true)
    } else {
        (display_raw, false)
    };

    let estimated_tokens = (markdown.len() + elements.len() * 24).div_ceil(4);

    Ok(BrowserPage {
        requested_url: raw_url.trim().to_string(),
        final_url,
        method: method.label().to_string(),
        status,
        status_text,
        content_type,
        duration_ms,
        title,
        description,
        reader_blocks,
        markdown,
        elements,
        headers,
        raw_body,
        truncated,
        estimated_tokens,
    })
}

pub fn submit_form_url(
    form: &AiElementRef,
    fields: &[(String, String)],
) -> Result<(String, HttpMethod, Option<String>, Option<String>), BrowserError> {
    let base = form
        .href
        .as_deref()
        .ok_or_else(|| BrowserError::InvalidUrl("form has no action URL".to_string()))?;
    let mut url =
        Url::parse(base).map_err(|err| BrowserError::InvalidUrl(format!("{base}: {err}")))?;

    let is_post = form
        .method
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("POST"));

    if is_post {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in fields {
            if !k.trim().is_empty() {
                serializer.append_pair(k, v);
            }
        }
        let encoded = serializer.finish();
        Ok((
            url.to_string(),
            HttpMethod::Post,
            Some(encoded),
            Some("application/x-www-form-urlencoded".to_string()),
        ))
    } else {
        {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in fields {
                if !k.trim().is_empty() {
                    pairs.append_pair(k, v);
                }
            }
        }
        Ok((url.to_string(), HttpMethod::Get, None, None))
    }
}

fn looks_like_html(body: &str) -> bool {
    let sample = body
        .trim_start()
        .chars()
        .take(256)
        .collect::<String>()
        .to_ascii_lowercase();
    sample.starts_with("<!doctype html") || sample.starts_with("<html") || sample.contains("<body")
}

pub fn parse_html_for_ai(base_url: &str, html: &str) -> ParsedHtml {
    let base = Url::parse(base_url).ok();
    let mut title = String::new();
    let mut description: Option<String> = None;
    let mut reader_blocks = Vec::new();
    let mut markdown_lines = Vec::new();
    let mut elements = Vec::new();
    let mut next_ref = 1usize;

    let mut ignore_depth = 0usize;
    let mut in_title = false;
    let mut in_pre = false;
    let mut active_heading: Option<u8> = None;
    let mut active_block: Option<BlockKind> = None;
    let mut active_link: Option<(String, Option<String>)> = None; // (ref_id, href)
    let mut active_button_ref: Option<String> = None;
    let mut active_form_ref: Option<String> = None;
    let mut active_row: Option<Vec<String>> = None;
    let mut active_cell: Option<String> = None;
    let mut text_buf = String::new();
    let mut pre_buf = String::new();
    let mut link_label = String::new();
    let mut button_label = String::new();

    let mut i = 0usize;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i += 4 + end + 3;
                } else {
                    break;
                }
                continue;
            }
            let Some(gt_rel) = html[i + 1..].find('>') else {
                break;
            };
            let tag_inner = &html[i + 1..i + 1 + gt_rel];
            i += gt_rel + 2;

            let trimmed_tag = tag_inner.trim();
            if trimmed_tag.is_empty()
                || trimmed_tag.starts_with('!')
                || trimmed_tag.starts_with('?')
            {
                continue;
            }

            let is_closing = trimmed_tag.starts_with('/');
            let content = if is_closing {
                trimmed_tag[1..].trim()
            } else {
                trimmed_tag
            };
            let (tag_name, attrs) = parse_tag(content);

            if is_ignored_tag(&tag_name) {
                if is_closing {
                    ignore_depth = ignore_depth.saturating_sub(1);
                } else if !tag_inner.trim_end().ends_with('/') {
                    ignore_depth += 1;
                }
                continue;
            }
            if ignore_depth > 0 {
                continue;
            }

            if !is_closing {
                match tag_name.as_str() {
                    "title" => {
                        in_title = true;
                        text_buf.clear();
                    }
                    "meta" => {
                        let name = get_attr(&attrs, "name").unwrap_or("").to_ascii_lowercase();
                        if name == "description"
                            && let Some(val) = get_attr(&attrs, "content")
                        {
                            let decoded = decode_entities(val).trim().to_string();
                            if !decoded.is_empty() {
                                description = Some(decoded);
                            }
                        }
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                        let lvl = tag_name[1..].parse::<u8>().unwrap_or(2);
                        active_heading = Some(lvl);
                    }
                    "p" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                        active_block = Some(BlockKind::Paragraph);
                    }
                    "li" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                        active_block = Some(BlockKind::ListItem);
                    }
                    "blockquote" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                        active_block = Some(BlockKind::Quote);
                    }
                    "pre" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                        in_pre = true;
                        pre_buf.clear();
                    }
                    "br" => {
                        if in_pre {
                            pre_buf.push('\n');
                        } else if !text_buf.ends_with(' ') && !text_buf.is_empty() {
                            text_buf.push(' ');
                        }
                    }
                    "tr" => {
                        active_row = Some(Vec::new());
                    }
                    "th" | "td" => {
                        active_cell = Some(String::new());
                    }
                    "form" => {
                        let ref_id = format!("@e{next_ref}");
                        next_ref += 1;
                        let action = get_attr(&attrs, "action").unwrap_or("");
                        let resolved = resolve_href(base.as_ref(), action);
                        let method = get_attr(&attrs, "method")
                            .unwrap_or("GET")
                            .to_ascii_uppercase();
                        elements.push(AiElementRef {
                            ref_id: ref_id.clone(),
                            kind: AiElementKind::Form,
                            label: get_attr(&attrs, "aria-label")
                                .or_else(|| get_attr(&attrs, "id"))
                                .unwrap_or("form")
                                .to_string(),
                            href: resolved,
                            method: Some(method),
                            input_name: None,
                            input_type: None,
                            placeholder: None,
                            form_ref: None,
                        });
                        active_form_ref = Some(ref_id);
                    }
                    "a" => {
                        if let Some(href_raw) = get_attr(&attrs, "href") {
                            let href_trim = href_raw.trim();
                            if !href_trim.is_empty()
                                && !href_trim.to_ascii_lowercase().starts_with("javascript:")
                            {
                                let ref_id = format!("@e{next_ref}");
                                next_ref += 1;
                                let resolved = resolve_href(base.as_ref(), href_trim);
                                active_link = Some((ref_id, resolved));
                                link_label.clear();
                            }
                        }
                    }
                    "button" => {
                        let ref_id = format!("@e{next_ref}");
                        next_ref += 1;
                        active_button_ref = Some(ref_id);
                        button_label.clear();
                    }
                    "input" | "textarea" | "select" => {
                        let input_type = get_attr(&attrs, "type")
                            .unwrap_or("text")
                            .to_ascii_lowercase();
                        if input_type != "hidden" {
                            let ref_id = format!("@e{next_ref}");
                            next_ref += 1;
                            let name = get_attr(&attrs, "name").map(str::to_string);
                            let placeholder = get_attr(&attrs, "placeholder")
                                .map(|s| decode_entities(s).trim().to_string());
                            let label = get_attr(&attrs, "aria-label")
                                .map(|s| decode_entities(s).trim().to_string())
                                .or_else(|| placeholder.clone())
                                .or_else(|| name.clone())
                                .unwrap_or_else(|| tag_name.clone());
                            elements.push(AiElementRef {
                                ref_id,
                                kind: AiElementKind::Input,
                                label,
                                href: None,
                                method: None,
                                input_name: name,
                                input_type: Some(input_type),
                                placeholder,
                                form_ref: active_form_ref.clone(),
                            });
                        }
                    }
                    _ => {}
                }
            } else {
                match tag_name.as_str() {
                    "title" => {
                        in_title = false;
                        let candidate = normalize_ws(&text_buf);
                        if !candidate.is_empty() {
                            title = candidate;
                        }
                        text_buf.clear();
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "li" | "blockquote" => {
                        flush_active_block(
                            &mut active_block,
                            &mut active_heading,
                            &mut text_buf,
                            &mut reader_blocks,
                            &mut markdown_lines,
                        );
                    }
                    "pre" => {
                        in_pre = false;
                        let code = pre_buf.trim_matches('\n').to_string();
                        if !code.trim().is_empty() {
                            reader_blocks.push(ReaderBlock::CodeBlock(code.clone()));
                            markdown_lines.push(format!("```\n{code}\n```"));
                        }
                        pre_buf.clear();
                    }
                    "th" | "td" => {
                        if let Some(cell) = active_cell.take()
                            && let Some(row) = active_row.as_mut()
                        {
                            row.push(normalize_ws(&cell));
                        }
                    }
                    "tr" => {
                        if let Some(row) = active_row.take()
                            && row.iter().any(|c| !c.is_empty())
                        {
                            markdown_lines.push(format!("| {} |", row.join(" | ")));
                            reader_blocks.push(ReaderBlock::TableRow(row));
                        }
                    }
                    "form" => {
                        active_form_ref = None;
                    }
                    "a" => {
                        if let Some((ref_id, href)) = active_link.take() {
                            let label = normalize_ws(&link_label);
                            let final_label = if label.is_empty() {
                                href.clone().unwrap_or_else(|| "link".to_string())
                            } else {
                                label
                            };
                            elements.push(AiElementRef {
                                ref_id: ref_id.clone(),
                                kind: AiElementKind::Link,
                                label: final_label.clone(),
                                href,
                                method: None,
                                input_name: None,
                                input_type: None,
                                placeholder: None,
                                form_ref: active_form_ref.clone(),
                            });
                            if active_block.is_some() || active_heading.is_some() {
                                if !text_buf.is_empty() && !text_buf.ends_with(' ') {
                                    text_buf.push(' ');
                                }
                                text_buf.push_str(&format!("[{final_label}]({ref_id}) "));
                            } else {
                                reader_blocks.push(ReaderBlock::Paragraph(format!(
                                    "[{final_label}]({ref_id})"
                                )));
                                markdown_lines.push(format!("[{final_label}]({ref_id})"));
                            }
                            link_label.clear();
                        }
                    }
                    "button" => {
                        if let Some(ref_id) = active_button_ref.take() {
                            let label = normalize_ws(&button_label);
                            elements.push(AiElementRef {
                                ref_id,
                                kind: AiElementKind::Button,
                                label: if label.is_empty() {
                                    "button".to_string()
                                } else {
                                    label
                                },
                                href: None,
                                method: None,
                                input_name: None,
                                input_type: None,
                                placeholder: None,
                                form_ref: active_form_ref.clone(),
                            });
                            button_label.clear();
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let next_lt = html[i..].find('<').unwrap_or(html.len() - i);
            let raw_text = &html[i..i + next_lt];
            i += next_lt;
            if ignore_depth > 0 {
                continue;
            }
            let decoded = decode_entities(raw_text);
            if in_title {
                text_buf.push_str(&decoded);
            } else if in_pre {
                pre_buf.push_str(&decoded);
            } else {
                if active_link.is_some() {
                    link_label.push_str(&decoded);
                } else if active_button_ref.is_some() {
                    button_label.push_str(&decoded);
                } else if let Some(cell) = active_cell.as_mut() {
                    cell.push_str(&decoded);
                } else if active_block.is_some() || active_heading.is_some() {
                    text_buf.push_str(&decoded);
                }
            }
        }
    }

    flush_active_block(
        &mut active_block,
        &mut active_heading,
        &mut text_buf,
        &mut reader_blocks,
        &mut markdown_lines,
    );

    ParsedHtml {
        title,
        description,
        reader_blocks,
        markdown: markdown_lines.join("\n\n"),
        elements,
    }
}

#[derive(Clone, Copy)]
enum BlockKind {
    Paragraph,
    ListItem,
    Quote,
}

fn flush_active_block(
    active_block: &mut Option<BlockKind>,
    active_heading: &mut Option<u8>,
    text_buf: &mut String,
    reader_blocks: &mut Vec<ReaderBlock>,
    markdown_lines: &mut Vec<String>,
) {
    let text = normalize_ws(text_buf);
    text_buf.clear();
    if let Some(level) = active_heading.take() {
        *active_block = None;
        if !text.is_empty() {
            let hashes = "#".repeat(level.clamp(1, 6) as usize);
            markdown_lines.push(format!("{hashes} {text}"));
            reader_blocks.push(ReaderBlock::Heading { level, text });
        }
        return;
    }
    if let Some(kind) = active_block.take()
        && !text.is_empty()
    {
        match kind {
            BlockKind::Paragraph => {
                markdown_lines.push(text.clone());
                reader_blocks.push(ReaderBlock::Paragraph(text));
            }
            BlockKind::ListItem => {
                markdown_lines.push(format!("- {text}"));
                reader_blocks.push(ReaderBlock::ListItem(text));
            }
            BlockKind::Quote => {
                markdown_lines.push(format!("> {text}"));
                reader_blocks.push(ReaderBlock::Quote(text));
            }
        }
    }
}

fn is_ignored_tag(tag: &str) -> bool {
    matches!(tag, "script" | "style" | "noscript" | "svg" | "template")
}

fn parse_tag(content: &str) -> (String, Vec<(String, String)>) {
    let mut chars = content.char_indices().peekable();
    let mut name = String::new();
    while let Some(&(_, ch)) = chars.peek() {
        if ch.is_whitespace() || ch == '/' {
            break;
        }
        name.push(ch.to_ascii_lowercase());
        chars.next();
    }

    let mut attrs = Vec::new();
    while let Some(&(idx, ch)) = chars.peek() {
        if ch.is_whitespace() || ch == '/' {
            chars.next();
            continue;
        }
        let rest = &content[idx..];
        let mut attr_name = String::new();
        let mut consumed = 0usize;
        for c in rest.chars() {
            if c.is_whitespace() || c == '=' || c == '/' {
                break;
            }
            attr_name.push(c.to_ascii_lowercase());
            consumed += c.len_utf8();
        }
        for _ in 0..rest[..consumed].chars().count() {
            chars.next();
        }
        if attr_name.is_empty() {
            chars.next();
            continue;
        }
        while let Some(&(_, ws)) = chars.peek() {
            if ws.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
        let mut value = String::new();
        if let Some(&(_, '=')) = chars.peek() {
            chars.next();
            while let Some(&(_, ws)) = chars.peek() {
                if ws.is_whitespace() {
                    chars.next();
                } else {
                    break;
                }
            }
            if let Some(&(_, quote @ ('"' | '\''))) = chars.peek() {
                chars.next();
                while let Some(&(_, vc)) = chars.peek() {
                    chars.next();
                    if vc == quote {
                        break;
                    }
                    value.push(vc);
                }
            } else {
                while let Some(&(_, vc)) = chars.peek() {
                    if vc.is_whitespace() {
                        break;
                    }
                    value.push(vc);
                    chars.next();
                }
            }
        }
        attrs.push((attr_name, value));
    }

    (name, attrs)
}

fn get_attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn resolve_href(base: Option<&Url>, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return base.map(|u| u.to_string());
    }
    if let Some(b) = base {
        b.join(trimmed).ok().map(|u| u.to_string())
    } else {
        Some(trimmed.to_string())
    }
}

fn normalize_ws(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        if input.as_bytes()[i] == b'&'
            && let Some(semi_rel) = input[i + 1..].find(';')
            && semi_rel <= 12
        {
            let entity = &input[i + 1..i + 1 + semi_rel];
            let replacement = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = replacement {
                out.push(ch);
                i += semi_rel + 2;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn spawn_test_server() -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let handle = thread::spawn(move || {
            for stream in listener.incoming().take(4) {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status, ct, body) = match path {
                    "/" => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        r#"<!doctype html><html><head><title>Local Demo</title><meta name="description" content="AI browser test"><style>.x{color:red}</style><script>evil()</script></head><body><h1>Local Demo</h1><p>Pricing &amp; caps healthy.</p><a href="/details">View Details</a><form action="/search" method="GET"><input name="q" placeholder="Query"></form></body></html>"#,
                    ),
                    "/details" => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        "<html><head><title>Details</title></head><body><h1>Details Page</h1><p>Discount cap active.</p></body></html>",
                    ),
                    "/api/status" => (
                        "200 OK",
                        "application/json",
                        r#"{"ok":true,"service":"pricing"}"#,
                    ),
                    p if p.starts_with("/search?q=") => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        "<html><body><h1>Search Results</h1><p>Found matching items.</p></body></html>",
                    ),
                    _ => ("404 Not Found", "text/plain", "not found"),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nSet-Cookie: session=secret123\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        (base_url, handle)
    }

    #[test]
    fn browser_fetches_html_strips_scripts_follows_refs_json_and_masks_cookies() {
        let (base_url, handle) = spawn_test_server();

        let page = fetch_page(
            &format!("{base_url}/"),
            HttpMethod::Get,
            None,
            None,
            BrowserAccessPolicy::LocalhostOnly,
        )
        .unwrap();
        assert_eq!(page.status, 200);
        assert_eq!(page.title, "Local Demo");
        assert!(page.markdown.contains("Local Demo"));
        assert!(page.markdown.contains("Pricing & caps healthy."));
        assert!(!page.markdown.contains("evil()"));
        assert!(!page.markdown.contains("color:red"));
        assert!(
            page.headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("set-cookie") && v == "[REDACTED]")
        );

        let link = page
            .elements
            .iter()
            .find(|e| e.kind == AiElementKind::Link)
            .expect("link ref");
        assert_eq!(link.ref_id, "@e1");
        let details_url = link.href.as_deref().unwrap();
        assert!(details_url.ends_with("/details"));

        let details = fetch_page(
            details_url,
            HttpMethod::Get,
            None,
            None,
            BrowserAccessPolicy::LocalhostOnly,
        )
        .unwrap();
        assert!(details.markdown.contains("Details Page"));

        let form = page
            .elements
            .iter()
            .find(|e| e.kind == AiElementKind::Form)
            .expect("form ref");
        let (search_url, method, _, _) =
            submit_form_url(form, &[("q".to_string(), "cap".to_string())]).unwrap();
        assert_eq!(method, HttpMethod::Get);
        let search_page = fetch_page(
            &search_url,
            method,
            None,
            None,
            BrowserAccessPolicy::LocalhostOnly,
        )
        .unwrap();
        assert!(search_page.markdown.contains("Search Results"));

        let json_page = fetch_page(
            &format!("{base_url}/api/status"),
            HttpMethod::Get,
            None,
            None,
            BrowserAccessPolicy::LocalhostOnly,
        )
        .unwrap();
        assert!(json_page.raw_body.contains("\"service\": \"pricing\""));

        let snap = page.to_ai_snapshot(2000);
        assert!(snap.contains("# AI Browser Snapshot"));
        assert!(snap.contains("@e1 [link]"));

        // Ensure LocalhostOnly policy blocks public web URLs.
        let err = fetch_page(
            "https://example.com",
            HttpMethod::Get,
            None,
            None,
            BrowserAccessPolicy::LocalhostOnly,
        )
        .unwrap_err();
        assert!(matches!(err, BrowserError::BlockedByPolicy(_)));

        let _ = handle.join();
    }

    #[test]
    fn normalize_url_defaults_schemes_and_rejects_non_http() {
        assert_eq!(
            normalize_url("localhost:3000").unwrap().as_str(),
            "http://localhost:3000/"
        );
        assert_eq!(
            normalize_url("example.com/docs").unwrap().as_str(),
            "https://example.com/docs"
        );
        assert!(normalize_url("file:///etc/passwd").is_err());
        assert!(normalize_url("javascript:alert(1)").is_err());
    }
}
