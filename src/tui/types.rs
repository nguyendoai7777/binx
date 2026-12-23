use std::path::PathBuf;

use crate::completions::{Candidate, compute_candidates};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Commands,
    Processes,
    Disk,
    Network,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FocusPane {
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProcSort {
    Cpu,
    Ram,
    Pid,
    Name,
}

impl ProcSort {
    pub fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Ram,
            Self::Ram => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::Cpu,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Pid => "PID",
            Self::Name => "Name",
        }
    }
}

pub struct ArgPrompt {
    pub cmd_name: String,
    pub input: String,
    pub suggestions: Vec<Candidate>,
    pub selected_suggestion: usize,
}

impl ArgPrompt {
    pub fn new(cmd_name: &str) -> Self {
        let mut prompt = Self {
            cmd_name: cmd_name.to_string(),
            input: String::new(),
            suggestions: Vec::new(),
            selected_suggestion: 0,
        };
        prompt.refresh_suggestions();
        prompt
    }

    pub fn refresh_suggestions(&mut self) {
        let words = split_input_words(&self.input);
        self.suggestions = compute_candidates(&self.cmd_name, &words);
        if self.suggestions.is_empty() {
            self.selected_suggestion = 0;
        } else if self.selected_suggestion >= self.suggestions.len() {
            self.selected_suggestion = self.suggestions.len() - 1;
        }
    }

    pub fn apply_selected_suggestion(&mut self) {
        let Some(cand) = self.suggestions.get(self.selected_suggestion) else {
            return;
        };
        let replacement = cand.value.clone();
        if self.input.ends_with(' ') || self.input.is_empty() {
            self.input.push_str(&replacement);
        } else if let Some(last_space) = self.input.rfind(' ') {
            self.input.truncate(last_space + 1);
            self.input.push_str(&replacement);
        } else {
            self.input = replacement;
        }
        if !self.input.ends_with('/') && !self.input.ends_with('\\') {
            self.input.push(' ');
        }
        self.refresh_suggestions();
    }
}

pub struct KillConfirm {
    pub pid: u32,
    pub name: String,
    pub ports: Vec<u16>,
    pub force_default: bool,
}

pub struct CopyItem {
    pub key: Option<char>,
    pub label: &'static str,
    pub value: Option<String>,
    pub is_cancel: bool,
}

impl CopyItem {
    pub fn new(key: Option<char>, label: &'static str, value: Option<String>) -> Self {
        Self {
            key,
            label,
            value,
            is_cancel: false,
        }
    }

    pub fn cancel() -> Self {
        Self {
            key: None,
            label: "Cancel",
            value: None,
            is_cancel: true,
        }
    }

    pub fn is_disabled(&self) -> bool {
        !self.is_cancel && self.value.is_none()
    }
}

pub struct CopyMenu {
    pub items: Vec<CopyItem>,
    pub selected: usize,
}

pub enum Modal {
    None,
    Help,
    ArgInput(ArgPrompt),
    KillConfirm(KillConfirm),
    CopyMenu(CopyMenu),
}

#[derive(Clone)]
pub struct DiskEntry {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

pub fn command_needs_args(name: &str) -> bool {
    matches!(
        name,
        "ba" | "bd"
            | "br"
            | "pa"
            | "pr"
            | "nr"
            | "na"
            | "gcl"
            | "grhc"
            | "gcmm"
            | "grc"
            | "grho"
            | "gmg"
            | "gnb"
            | "pkill"
            | "rm"
            | "cat"
            | "grep"
            | "touch"
            | "which"
            | "head"
            | "tail"
            | "wc"
            | "mkdir"
            | "cp"
            | "mv"
            | "nano"
            | "sudo"
    )
}

fn split_input_words(input: &str) -> Vec<String> {
    let mut words = parse_shell_like_args(input);
    if input.is_empty() || input.ends_with(' ') {
        words.push(String::new());
    }
    words
}

pub fn parse_shell_like_args(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut curr = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';

    for ch in input.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                curr.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !curr.is_empty() {
                out.push(std::mem::take(&mut curr));
            }
        } else {
            curr.push(ch);
        }
    }
    if !curr.is_empty() {
        out.push(curr);
    }
    out
}

pub fn strip_ansi_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
