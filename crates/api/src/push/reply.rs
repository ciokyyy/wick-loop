use std::time::{Duration, Instant};

pub const TITLE_CAP: usize = 120;
pub const BODY_CAP: usize = 500;
pub const ERROR_CAP: usize = 140;
pub const GUARD_WINDOW: Duration = Duration::from_secs(600);
pub const QUESTION_BODY: &str = "Waiting for your answer";
pub const ERROR_FALLBACK_BODY: &str = "Session error";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentKind {
    Markdown,
    OpenUi,
    Notify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub source: String,
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardOffer {
    Send(Alert),
    Queued,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardFlush {
    Send(Alert),
    Empty,
}

#[derive(Debug, Clone)]
pub struct GuardState {
    window: Duration,
    last_sent: Option<Instant>,
    pending: Vec<Alert>,
}

impl Default for GuardState {
    fn default() -> Self {
        Self::new()
    }
}

impl GuardState {
    pub fn new() -> Self {
        Self::with_window(GUARD_WINDOW)
    }

    pub fn with_window(window: Duration) -> Self {
        Self {
            window,
            last_sent: None,
            pending: Vec::new(),
        }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        if self.pending.is_empty() {
            None
        } else {
            self.last_sent.map(|sent| sent + self.window)
        }
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn drop_pending(&mut self) {
        self.pending.clear();
    }

    pub fn offer(&mut self, alert: Alert, now: Instant) -> GuardOffer {
        if self
            .last_sent
            .is_none_or(|sent| now.saturating_duration_since(sent) >= self.window)
        {
            self.last_sent = Some(now);
            if self.pending.is_empty() {
                return GuardOffer::Send(alert);
            }
            let mut batch = std::mem::take(&mut self.pending);
            batch.push(alert);
            return GuardOffer::Send(merge_alerts(batch));
        }
        self.pending.push(alert);
        GuardOffer::Queued
    }

    pub fn flush(&mut self, now: Instant) -> GuardFlush {
        if self.pending.is_empty() {
            return GuardFlush::Empty;
        }
        if let Some(sent) = self.last_sent {
            if now.saturating_duration_since(sent) < self.window {
                return GuardFlush::Empty;
            }
        }
        self.last_sent = Some(now);
        let batch = std::mem::take(&mut self.pending);
        GuardFlush::Send(merge_alerts(batch))
    }
}

pub fn scan_openui_blocks(text: &str) -> Vec<Segment> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut markdown: Vec<&str> = Vec::new();
    let mut openui: Vec<&str> = Vec::new();
    let mut in_openui = false;
    let mut in_other_fence: Option<(char, usize)> = None;

    for line in text.split('\n') {
        if let Some((ch, count)) = in_other_fence {
            markdown.push(line);
            if is_fence_close(line, ch, count) {
                in_other_fence = None;
            }
        } else if in_openui {
            if is_openui_close(line) {
                push_openui(&mut segments, &mut openui, true);
                in_openui = false;
            } else {
                openui.push(line);
            }
        } else if is_openui_open(line) {
            flush_markdown(&mut segments, &mut markdown);
            in_openui = true;
        } else {
            markdown.push(line);
            in_other_fence = parse_fence_open(line);
        }
    }

    if in_openui {
        push_openui(&mut segments, &mut openui, false);
    } else {
        flush_markdown(&mut segments, &mut markdown);
    }

    segments
}

fn push_openui(segments: &mut Vec<Segment>, openui: &mut Vec<&str>, closed: bool) {
    let source = openui.join("\n");
    openui.clear();
    let kind = if is_notify_source(&source) {
        SegmentKind::Notify
    } else {
        SegmentKind::OpenUi
    };
    segments.push(Segment {
        kind,
        source,
        closed,
    });
}

fn flush_markdown(segments: &mut Vec<Segment>, markdown: &mut Vec<&str>) {
    if markdown.is_empty() {
        return;
    }
    let joined = markdown.join("\n");
    markdown.clear();
    if !joined.trim().is_empty() {
        segments.push(Segment {
            kind: SegmentKind::Markdown,
            source: joined,
            closed: true,
        });
    }
}

pub fn extract_notify(text: &str) -> Option<Alert> {
    for seg in scan_openui_blocks(text) {
        if seg.kind == SegmentKind::Notify && seg.closed {
            if let Some(alert) = parse_notify_call(&seg.source) {
                return Some(alert);
            }
        }
    }
    None
}

pub fn has_question_floor(text: &str) -> bool {
    let segments = scan_openui_blocks(text);
    let last_visible = segments.iter().rev().find(|seg| match seg.kind {
        SegmentKind::Notify => false,
        SegmentKind::Markdown => !seg.source.trim().is_empty(),
        SegmentKind::OpenUi => true,
    });
    if let Some(seg) = last_visible {
        if seg.kind == SegmentKind::OpenUi
            && seg.closed
            && first_component_name(&seg.source, "Grill").is_some()
        {
            return true;
        }
    }
    let stripped = strip_trailing_closed_fences(text);
    stripped.ends_with('?') || stripped.ends_with('？')
}

pub fn question_floor_alert(session_title: &str) -> Alert {
    Alert {
        title: normalize_title(session_title),
        body: QUESTION_BODY.to_string(),
    }
}

pub fn error_floor_alert(session_title: &str, message: &str) -> Alert {
    let trimmed = message.trim();
    let body = if trimmed.is_empty() {
        ERROR_FALLBACK_BODY.to_string()
    } else {
        truncate_chars(trimmed, ERROR_CAP)
    };
    Alert {
        title: normalize_title(session_title),
        body,
    }
}

pub fn idle_alert(session_title: &str, reply: &str) -> Option<Alert> {
    if let Some(alert) = extract_notify(reply) {
        return Some(alert);
    }
    if has_question_floor(reply) {
        return Some(question_floor_alert(session_title));
    }
    None
}

fn normalize_title(session_title: &str) -> String {
    let trimmed = session_title.trim();
    if trimmed.is_empty() {
        "Wick".to_string()
    } else {
        truncate_chars(trimmed, TITLE_CAP)
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn merge_alerts(alerts: Vec<Alert>) -> Alert {
    let mut iter = alerts.into_iter();
    let first = iter.next().unwrap_or(Alert {
        title: "Wick".to_string(),
        body: String::new(),
    });
    let mut body = first.body;
    for extra in iter {
        body.push_str("\n\n");
        body.push_str(&extra.title);
        body.push_str(" — ");
        body.push_str(&extra.body);
    }
    Alert {
        title: truncate_chars(&first.title, TITLE_CAP),
        body: truncate_chars(&body, BODY_CAP),
    }
}

fn is_openui_open(line: &str) -> bool {
    let trimmed = line.trim();
    let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
    ticks >= 3 && trimmed[ticks..].trim().eq_ignore_ascii_case("openui")
}

fn is_openui_close(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.len() >= 3 && trimmed.bytes().all(|b| b == b'`')
}

fn parse_fence_open(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start();
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    (count >= 3).then_some((first, count))
}

fn is_fence_close(line: &str, ch: char, open_count: usize) -> bool {
    let trimmed = line.trim();
    trimmed.len() >= open_count && trimmed.bytes().all(|b| b == ch as u8)
}

fn is_notify_source(source: &str) -> bool {
    first_component_name(source, "Notify").is_some()
}

fn first_component_name<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    let first = source.lines().map(str::trim).find(|l| !l.is_empty())?;
    let rest = first.strip_prefix("root")?.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let rest = rest.strip_prefix(name)?.trim_start();
    rest.starts_with('(').then_some(rest)
}

// shortcut: parses a single-line root = Notify("title", "body") call directly; upgrade to the full OpenUI parser if Notify gains expressions or multiline calls (crates/prompts/prompts/ponytail.md:34).
fn parse_notify_call(source: &str) -> Option<Alert> {
    let after_name = first_component_name(source, "Notify")?;
    let rest = after_name.strip_prefix('(')?;
    let (raw_title, rest) = take_json_string(rest)?;
    let rest = rest.trim_start().strip_prefix(',')?;
    let (raw_body, rest) = take_json_string(rest)?;
    let rest = rest.trim_start().strip_prefix(')')?;
    if !rest.trim().is_empty() {
        return None;
    }
    let title = raw_title.trim();
    let body = raw_body.trim();
    if title.is_empty() || body.is_empty() {
        return None;
    }
    Some(Alert {
        title: truncate_chars(title, TITLE_CAP),
        body: truncate_chars(body, BODY_CAP),
    })
}

fn take_json_string(input: &str) -> Option<(String, &str)> {
    let s = input.trim_start();
    if !s.starts_with('"') {
        return None;
    }
    let mut escaped = false;
    for (idx, ch) in s.char_indices().skip(1) {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            let end = idx + 1;
            let parsed: String = serde_json::from_str(&s[..end]).ok()?;
            return Some((parsed, &s[end..]));
        }
    }
    None
}

fn strip_trailing_closed_fences(text: &str) -> &str {
    let mut closed_spans: Vec<(usize, usize)> = Vec::new();
    let mut open_fence: Option<(usize, char, usize)> = None;
    let mut offset = 0usize;

    for raw_line in text.split('\n') {
        let line_start = offset;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let line_end = offset + raw_line.len();
        offset = line_end + 1;

        if let Some((start, ch, count)) = open_fence {
            if is_fence_close(line, ch, count) {
                closed_spans.push((start, line_end));
                open_fence = None;
            }
        } else if let Some((ch, count)) = parse_fence_open(line) {
            open_fence = Some((line_start, ch, count));
        }
    }

    let mut end = text.trim_end().len();
    while let Some(&(span_start, span_end)) = closed_spans.last() {
        if span_end <= end && text[span_end..end].trim().is_empty() {
            closed_spans.pop();
            end = text[..span_start].trim_end().len();
        } else {
            break;
        }
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct CorpusSegment {
        kind: String,
        source: String,
        closed: bool,
    }

    #[derive(Deserialize)]
    struct CorpusAlert {
        title: String,
        body: String,
    }

    #[derive(Deserialize)]
    struct CorpusCase {
        name: String,
        input: String,
        segments: Vec<CorpusSegment>,
        notify: Option<CorpusAlert>,
    }

    #[test]
    fn shared_notify_corpus_matches_scanner_and_extractor() {
        let raw = include_str!("../../../../web/src/lib/openui/notify-corpus.json");
        let cases: Vec<CorpusCase> = serde_json::from_str(raw).unwrap();
        assert!(cases.len() >= 12);
        for case in cases {
            let scanned = scan_openui_blocks(&case.input);
            let got_segs: Vec<(String, String, bool)> = scanned
                .into_iter()
                .map(|seg| {
                    let kind = match seg.kind {
                        SegmentKind::Markdown => "markdown",
                        SegmentKind::OpenUi => "openui",
                        SegmentKind::Notify => "notify",
                    };
                    (kind.to_string(), seg.source, seg.closed)
                })
                .collect();
            let exp_segs: Vec<(String, String, bool)> = case
                .segments
                .into_iter()
                .map(|seg| (seg.kind, seg.source, seg.closed))
                .collect();
            assert_eq!(got_segs, exp_segs, "segments mismatch for {}", case.name);

            let extracted = extract_notify(&case.input);
            let expected = case.notify.map(|a| Alert {
                title: a.title,
                body: a.body,
            });
            assert_eq!(extracted, expected, "notify mismatch for {}", case.name);
        }
    }

    #[test]
    fn caps_and_truncation_respect_utf8_boundaries() {
        let long_title = "é".repeat(130);
        let long_body = "界".repeat(520);
        let block = format!("```openui\nroot = Notify(\"{long_title}\", \"{long_body}\")\n```");
        let alert = extract_notify(&block).expect("expected notify");
        assert_eq!(alert.title.chars().count(), TITLE_CAP);
        assert!(alert.title.ends_with('…'));
        assert_eq!(alert.body.chars().count(), BODY_CAP);
        assert!(alert.body.ends_with('…'));

        let long_err = "🔥".repeat(150);
        let err = error_floor_alert("", &long_err);
        assert_eq!(err.title, "Wick");
        assert_eq!(err.body.chars().count(), ERROR_CAP);
        assert!(err.body.ends_with('…'));

        let empty_err = error_floor_alert("My Session", "   ");
        assert_eq!(empty_err.title, "My Session");
        assert_eq!(empty_err.body, ERROR_FALLBACK_BODY);
    }

    #[test]
    fn question_floor_detects_grill_and_trailing_question_marks() {
        let grill = "Pick one:\n\n```openui\nroot = Grill(\"R1\", [])\n```";
        assert!(has_question_floor(grill));
        let unclosed_grill = "```openui\nroot = Grill(\"R1\", [";
        assert!(!has_question_floor(unclosed_grill));
        let q_before_fence = "Should I proceed?\n\n```ts\nconst x = 1;\n```\n\n```openui\nroot = Notify(\"\", \"bad\")\n```";
        assert!(has_question_floor(q_before_fence));
        let fullwidth = "続行しますか？\n\n```openui\nroot = Notify(\"\", \"\")\n```";
        assert!(has_question_floor(fullwidth));
        let q_inside_code = "Done.\n\n```ts\nconst x = a ? b : c;\n```";
        assert!(!has_question_floor(q_inside_code));
        let plain = "All checks passed.";
        assert!(!has_question_floor(plain));
        assert!(idle_alert("S", plain).is_none());

        let both = "Proceed?\n\n```openui\nroot = Notify(\"Milestone\", \"Shipped\")\n```";
        assert_eq!(
            idle_alert("S", both),
            Some(Alert {
                title: "Milestone".into(),
                body: "Shipped".into()
            })
        );
        assert_eq!(
            idle_alert("", grill),
            Some(Alert {
                title: "Wick".into(),
                body: QUESTION_BODY.into()
            })
        );
    }

    #[test]
    fn guard_state_enforces_ten_minute_window_and_merges_extras() {
        let t0 = Instant::now();
        let mut guard = GuardState::new();
        assert_eq!(
            guard.offer(
                Alert {
                    title: "First".into(),
                    body: "One".into()
                },
                t0
            ),
            GuardOffer::Send(Alert {
                title: "First".into(),
                body: "One".into()
            })
        );
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Second".into(),
                    body: "Two".into()
                },
                t0 + Duration::from_secs(180)
            ),
            GuardOffer::Queued
        );
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Third".into(),
                    body: "Three".into()
                },
                t0 + Duration::from_secs(300)
            ),
            GuardOffer::Queued
        );
        assert_eq!(
            guard.flush(t0 + Duration::from_secs(599)),
            GuardFlush::Empty
        );
        let merged = guard.flush(t0 + Duration::from_secs(600));
        assert_eq!(
            merged,
            GuardFlush::Send(Alert {
                title: "Second".into(),
                body: "Two\n\nThird — Three".into(),
            })
        );
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Fourth".into(),
                    body: "Four".into()
                },
                t0 + Duration::from_secs(660)
            ),
            GuardOffer::Queued
        );
        assert_eq!(
            guard.flush(t0 + Duration::from_secs(1199)),
            GuardFlush::Empty
        );
        assert_eq!(
            guard.flush(t0 + Duration::from_secs(1200)),
            GuardFlush::Send(Alert {
                title: "Fourth".into(),
                body: "Four".into(),
            })
        );
    }

    #[test]
    fn guard_offer_at_exact_boundary_merges_pending_and_new_alert() {
        let t0 = Instant::now();
        let mut guard = GuardState::new();
        assert!(matches!(
            guard.offer(
                Alert {
                    title: "First".into(),
                    body: "One".into()
                },
                t0
            ),
            GuardOffer::Send(_)
        ));
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Second".into(),
                    body: "Two".into()
                },
                t0 + Duration::from_secs(60)
            ),
            GuardOffer::Queued
        );
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Third".into(),
                    body: "Three".into()
                },
                t0 + Duration::from_secs(600)
            ),
            GuardOffer::Send(Alert {
                title: "Second".into(),
                body: "Two\n\nThird — Three".into(),
            })
        );
        assert!(!guard.has_pending());
        assert_eq!(
            guard.flush(t0 + Duration::from_secs(700)),
            GuardFlush::Empty
        );
    }

    #[test]
    fn guard_drop_pending_preserves_last_sent() {
        let t0 = Instant::now();
        let mut guard = GuardState::new();
        assert!(matches!(
            guard.offer(
                Alert {
                    title: "First".into(),
                    body: "One".into()
                },
                t0
            ),
            GuardOffer::Send(_)
        ));
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Second".into(),
                    body: "Two".into()
                },
                t0 + Duration::from_secs(60)
            ),
            GuardOffer::Queued
        );
        guard.drop_pending();
        assert!(!guard.has_pending());
        assert_eq!(
            guard.offer(
                Alert {
                    title: "Third".into(),
                    body: "Three".into()
                },
                t0 + Duration::from_secs(120)
            ),
            GuardOffer::Queued
        );
    }
}
