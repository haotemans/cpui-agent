use cpui::{Align, IconName, Ui, t};
use cpui_agent_orchestrator::TaskRecord;
use cpui_agent_workspace::FileChangeKind;

use crate::app::{CpuiAgentApp, tinted};

pub(super) fn render_diff_review(app: &mut CpuiAgentApp, ui: &mut Ui<'_>, task: &TaskRecord) {
    let t = ui.theme();
    let diff = &task.diff;
    ui.column().fill().gap(6).p(10).children(|ui| {
        if diff.files.is_empty() {
            ui.column()
                .fill()
                .items_center()
                .justify_center()
                .p(12)
                .children(|ui| {
                    ui.empty(t!("diff-empty"))
                        .icon(IconName::FileDiff)
                        .description(t!("diff-help"));
                });
            return;
        }
        let selection = &mut app.selected_diff_file;
        if selection
            .as_ref()
            .is_some_and(|name| !diff.files.iter().any(|f| &f.path == name))
        {
            *selection = None;
        }
        let mut copy = false;
        ui.row().w_fill().items_center().gap(6).children(|ui| {
            ui.text(t!("pane-files")).font_semibold().text_sm();
            ui.text(diff.files.len()).text_sm().muted();
            ui.spacer();
            ui.text(format!("+{}", diff.total_additions))
                .mono()
                .text_sm()
                .text_color(t.success);
            ui.text(format!("−{}", diff.total_deletions))
                .mono()
                .text_sm()
                .text_color(t.danger);
            if selection.is_some()
                && ui
                    .button(t!("diff-file-all"))
                    .small()
                    .outline()
                    .tooltip(t!("all-files"))
                    .clicked()
            {
                *selection = None;
            }
            let mode = if app.raw_diff {
                t!("diff-rendered")
            } else {
                t!("diff-source")
            };
            if ui
                .button(&mode)
                .icon(if app.raw_diff {
                    IconName::ListOrdered
                } else {
                    IconName::Code
                })
                .icon_only()
                .small()
                .ghost()
                .tooltip(mode)
                .clicked()
            {
                app.raw_diff = !app.raw_diff;
            }
            copy = ui
                .button(t!("diff-copy"))
                .icon(IconName::Copy)
                .icon_only()
                .small()
                .ghost()
                .tooltip(t!("diff-copy"))
                .clicked();
        });
        ui.scroll()
            .w_fill()
            .h((diff.files.len().min(4) * 28) as f32)
            .gap(4)
            .children(|ui| {
                for file in &diff.files {
                    ui.key(file.path.as_str(), |ui| {
                        let selected = selection.as_deref() == Some(file.path.as_str());
                        let (kind, color) = match file.kind {
                            FileChangeKind::Added => ("A", t.success),
                            FileChangeKind::Deleted => ("D", t.danger),
                            FileChangeKind::Modified => ("M", t.warning),
                            FileChangeKind::Renamed => ("R", t.accent),
                        };
                        let background = if selected {
                            tinted(t.surface, t.accent, 0.09)
                        } else {
                            t.surface
                        };
                        ui.row()
                            .w_fill()
                            .px(6)
                            .gap(6)
                            .items_center()
                            .rounded_md()
                            .bg(background)
                            .children(|ui| {
                                ui.text(kind).mono().text_sm().text_color(color);
                                let path = display_path(&file.path);
                                let label = path.rsplit('/').next().unwrap_or(&path);
                                let name = if label.chars().count() > 23 {
                                    let skip = label.chars().count() - 22;
                                    format!("…{}", label.chars().skip(skip).collect::<String>())
                                } else {
                                    label.to_owned()
                                };
                                if ui
                                    .button(name)
                                    .aria_label(&path)
                                    .small()
                                    .ghost()
                                    .tooltip(&path)
                                    .clicked()
                                {
                                    *selection = if selected {
                                        None
                                    } else {
                                        Some(file.path.clone())
                                    };
                                }
                                ui.spacer();
                                ui.text(format!("+{}", file.additions))
                                    .text_sm()
                                    .mono()
                                    .text_color(t.success);
                                ui.text(format!("−{}", file.deletions))
                                    .text_sm()
                                    .mono()
                                    .text_color(t.danger);
                            });
                    });
                }
            });
        let patch = selected_patch(&diff.unified_diff, selection.as_deref());
        if patch.is_empty() && selection.is_some() {
            ui.text(t!("patch-unavailable")).text_sm().muted().w_fill();
            return;
        }
        if copy {
            ui.copy_text(patch);
        }
        ui.key(("patch", selection.as_deref(), app.raw_diff), |ui| {
            ui.scroll()
                .fill()
                .both_axes()
                .bg(t.surface)
                .border(1, t.border)
                .rounded_md()
                .children(|ui| {
                    if app.raw_diff {
                        super::workspace::code_text(ui, patch);
                    } else {
                        render_lines(ui, patch);
                    }
                });
        });
    });
}

// Git may quote UTF-8 paths as octal bytes. Keep the original spelling for matching and copying.
fn display_path(raw: &str) -> String {
    let Some(quoted) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return raw.to_owned();
    };
    let mut decoded = Vec::with_capacity(quoted.len());
    let mut input = quoted.as_bytes();
    while let Some((&byte, rest)) = input.split_first() {
        if let [
            first @ b'0'..=b'3',
            second @ b'0'..=b'7',
            third @ b'0'..=b'7',
            tail @ ..,
        ] = rest
            && byte == b'\\'
        {
            decoded.push((first - b'0') * 64 + (second - b'0') * 8 + (third - b'0'));
            input = tail;
        } else {
            decoded.push(byte);
            input = rest;
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| raw.to_owned())
}

fn selected_patch<'a>(diff: &'a str, path: Option<&str>) -> &'a str {
    let Some(target) = path else {
        return diff;
    };
    let new = if let Some(name) = target.strip_prefix('"') {
        format!(" \"b/{name}")
    } else {
        format!(" b/{target}")
    };
    let Some((offset, _)) = diff.match_indices("diff --git ").find(|(start, _)| {
        if *start > 0 && !diff[..*start].ends_with('\n') {
            return false;
        }
        let header = diff[*start..].lines().next().unwrap_or_default();
        header.ends_with(&new)
    }) else {
        // Do not copy the entire repository patch when the user selected one file.
        return "";
    };
    let remaining = &diff[offset..];
    let end = remaining
        .find("\ndiff --git ")
        .map_or(remaining.len(), |i| i + 1);
    &remaining[..end]
}

#[derive(Debug, Default)]
struct LineNumbers {
    original: usize,
    updated: usize,
}

impl LineNumbers {
    fn from_header(header: &str) -> Option<Self> {
        let mut parts = header.strip_prefix("@@ -")?.split_whitespace();
        let original = parts.next()?.split(',').next()?.parse().ok()?;
        let updated = parts
            .next()?
            .strip_prefix('+')?
            .split(',')
            .next()?
            .parse()
            .ok()?;
        (parts.next()? == "@@").then_some(Self { original, updated })
    }

    // Deleted lines use their original position. Added and unchanged lines use the new one.
    fn advance(&mut self, line: &str) -> Option<usize> {
        let number = match line.as_bytes().first()? {
            b'-' => self.original,
            b'+' | b' ' => self.updated,
            _ => return None,
        };
        if !line.starts_with('+') {
            self.original = self.original.saturating_add(1);
        }
        if !line.starts_with('-') {
            self.updated = self.updated.saturating_add(1);
        }
        Some(number)
    }
}

fn render_lines(ui: &mut Ui<'_>, patch: &str) {
    let t = ui.theme();
    let mut numbers = None;
    // Size once for the patch so every row shares a single horizontal scroll position.
    let width = (super::workspace::code_width(ui, patch) + 50.0).max(ui.available_width());
    ui.column().w(width).children(|ui| {
        for (index, line) in patch.lines().enumerate() {
            if let Some(header) = line.strip_prefix("diff --git ") {
                numbers = None;
                let path = if let Some((_, quoted)) = header.split_once(" \"b/") {
                    display_path(&format!("\"{quoted}"))
                } else {
                    header
                        .split_once(" b/")
                        .map_or(header, |(_, path)| path)
                        .to_owned()
                };
                ui.key(index, |ui| {
                    ui.row()
                        .w_fill()
                        .px(8)
                        .py(5)
                        .items_center()
                        .gap(6)
                        .bg(t.muted)
                        .children(|ui| {
                            ui.icon(IconName::FileCode)
                                .size(13)
                                .text_color(t.muted_foreground);
                            ui.text(path).text_sm().font_semibold().selectable();
                        });
                });
                continue;
            }
            if numbers.is_none()
                && (line.starts_with("index ")
                    || line.starts_with("--- ")
                    || line.starts_with("+++ "))
            {
                continue;
            }
            if let Some(start) = LineNumbers::from_header(line) {
                numbers = Some(start);
            }
            let position = numbers.as_mut().and_then(|cur| cur.advance(line));
            let (bg, fg) = match (position, line.as_bytes().first()) {
                (Some(_), Some(b'+')) => (tinted(t.surface, t.success, 0.14), t.foreground),
                (Some(_), Some(b'-')) => (tinted(t.surface, t.danger, 0.14), t.foreground),
                (None, Some(b'@')) => (tinted(t.surface, t.accent, 0.07), t.accent),
                _ => (t.surface, t.foreground),
            };
            ui.key(index, |ui| {
                ui.row()
                    .w_fill()
                    .bg(bg)
                    .gap(8)
                    .px(4)
                    .items_center()
                    .children(|ui| {
                        if let Some(n) = position {
                            ui.text(n)
                                .mono()
                                .text_size(11)
                                .text_align(Align::End)
                                .w(32)
                                .muted();
                        }
                        ui.text(if line.is_empty() { " " } else { line })
                            .mono()
                            .text_size(12)
                            .line_height(19)
                            .text_color(fg)
                            .selectable();
                    });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_handle_deletions_additions_and_git_markers() {
        let mut n = LineNumbers::from_header("@@ -18,2 +23,3 @@ fn f()").unwrap();
        assert_eq!(n.advance("-old"), Some(18));
        assert_eq!(n.advance("+first"), Some(23));
        assert_eq!(n.advance("\\ No newline at end of file"), None);
        assert_eq!(n.advance("+++a real addition"), Some(24));
        assert_eq!(n.advance(" context"), Some(25));
        let mut added = LineNumbers::from_header("@@ -0,0 +1 @@").unwrap();
        assert_eq!(added.advance("+hello"), Some(1));
        assert!(LineNumbers::from_header("@@ malformed @@").is_none());
    }

    #[test]
    fn matching_quoted_file_names_preserves_the_source() {
        let name = r#""\344\270\255.py""#;
        let patch = "diff --git \"a/\\344\\270\\255.py\" \"b/\\344\\270\\255.py\"\n+test\n";
        assert_eq!(display_path(name), "中.py");
        assert_eq!(selected_patch(patch, Some(name)), patch);
        assert_eq!(selected_patch(patch, Some("wrong")), "");
    }

    #[test]
    fn file_filter_retains_complete_patch_and_handles_spaces() {
        let diff = "diff --git a/a long.txt b/a long.txt\n+first\ndiff --git a/a b/a\n+second\n";
        assert_eq!(
            selected_patch(diff, Some("a")),
            "diff --git a/a b/a\n+second\n"
        );
        assert_eq!(
            selected_patch(diff, Some("a long.txt")),
            "diff --git a/a long.txt b/a long.txt\n+first\n"
        );
        assert_eq!(selected_patch(diff, None), diff);
    }
}
