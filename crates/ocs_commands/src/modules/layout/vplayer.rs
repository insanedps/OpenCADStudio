// VPLAYER — per-viewport layer freeze/thaw/overrides command.
//
// Step by step, as the reference command asks (several operations in one run,
// ended by Enter at the option prompt):
//   VPLAYER
//   > F | T                    → Freeze / Thaw; then the layer names
//   > C | L | LW | TR          → Color / Ltype / LWeight / TRansparency; then the
//                                value, then the layer names
//   > names                    → ONE input, even with spaces: names separated by
//                                commas, the wildcards `*` and `?`
//   > C | A | S | Enter        → viewports: Current (default) / All / Select
//   > S: handles or picks      → the viewports to change (hex handles, as a
//                                script gives them), Enter ends the selection
//   > Enter                    → exit
//
// One line is still taken whole at the option prompt, for typing and scripts
// that give it all at once:
//   F <layer_name>             → freeze layer in the current viewport
//   F ALL <layer_name>         → freeze layer in ALL viewports
//   COLOR|LINETYPE|LINEWEIGHT|TRANSPARENCY [ALL] <layer> <value>
// Layer names are case-insensitive; a name with spaces goes in double quotes
// there.
// Colour override values are accepted as names (ByLayer, ByBlock, Red, ...),
// indices 1-255 or an R,G,B triple — the same syntax as CHPROP COLOR.

use crate::t;
use document::Handle;
use glam::DVec3;

use crate::command::{CadCommand, CmdResult, VpOverrideChannel};
use crate::scene::model::wire_model::WireModel;
use crate::command::result::DocumentEdit;

/// Split at spaces, except inside double quotes.
fn split_quoted(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            c => token.push(c),
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    tokens
}

/// What the next step changes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Op {
    Freeze,
    Thaw,
    Override { channel: VpOverrideChannel, value: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stage {
    /// The main prompt: which operation.
    Option,
    /// An override's value (colour, linetype, ...).
    Value(VpOverrideChannel),
    /// The layer names the operation applies to.
    Names(Op),
    /// Which viewports.
    Viewports { op: Op, layers: String },
    /// Viewports being selected, handle by handle.
    Select { op: Op, layers: String, picked: Vec<Handle> },
}

pub struct VplayerCommand {
    /// The viewport "Current" stands for, if one is active.
    vp_handle: Option<Handle>,
    stage: Stage,
}

impl VplayerCommand {
    pub fn new(vp_handle: Handle) -> Self {
        Self { vp_handle: Some(vp_handle), stage: Stage::Option }
    }

    /// The command with or without an active viewport; Current needs one, All and
    /// Select do not.
    pub fn with_current(vp_handle: Option<Handle>) -> Self {
        Self { vp_handle, stage: Stage::Option }
    }
}

/// `word` (as typed, without a leading `_`, upper case) is `full` or an
/// abbreviation of it at least `min` letters long.
fn is_abbrev(word: &str, full: &str, min: usize) -> bool {
    word.len() >= min && full.starts_with(word)
}

fn keyword(text: &str) -> String {
    text.trim().trim_matches('"').trim_start_matches('_').to_uppercase()
}

fn unquote(text: &str) -> String {
    text.replace('"', "").trim().to_string()
}

/// The option an input at the main prompt names.
enum Opt {
    Freeze,
    Thaw,
    Channel(VpOverrideChannel),
}

fn parse_option(word: &str) -> Option<Opt> {
    let w = word;
    if is_abbrev(w, "FREEZE", 1) {
        Some(Opt::Freeze)
    } else if is_abbrev(w, "THAW", 1) {
        Some(Opt::Thaw)
    } else if is_abbrev(w, "COLOR", 1) || is_abbrev(w, "COLOUR", 1) {
        Some(Opt::Channel(VpOverrideChannel::Color))
    } else if is_abbrev(w, "LTYPE", 1) || is_abbrev(w, "LINETYPE", 1) {
        Some(Opt::Channel(VpOverrideChannel::Linetype))
    } else if is_abbrev(w, "LWEIGHT", 2) || is_abbrev(w, "LINEWEIGHT", 2) {
        Some(Opt::Channel(VpOverrideChannel::Lineweight))
    } else if is_abbrev(w, "TRANSPARENCY", 2) || w == "ALPHA" || w == "A" {
        Some(Opt::Channel(VpOverrideChannel::Alpha))
    } else {
        None
    }
}

/// Handles in a typed or scripted list: hex, with or without `0x`, separated by
/// spaces or commas.
fn parse_handles(text: &str) -> Result<Vec<Handle>, String> {
    let mut out = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
        let hex = word.trim_matches('"');
        let hex = hex.strip_prefix("0x").or_else(|| hex.strip_prefix("0X")).unwrap_or(hex);
        match u64::from_str_radix(hex, 16) {
            Ok(v) if v != 0 => out.push(Handle::new(v)),
            _ => return Err(format!("\"{word}\" is not a viewport handle")),
        }
    }
    Ok(out)
}

impl VplayerCommand {
    fn rejection(msg: String) -> Option<CmdResult> {
        Some(CmdResult::ReportError(msg))
    }

    /// The edit for `op` on `layers` in the chosen viewports; back at the
    /// option prompt afterwards.
    fn edit(&mut self, op: Op, layers: String, target: Target) -> CmdResult {
        self.stage = Stage::Option;
        let one = |vp: Handle| match &op {
            Op::Freeze => DocumentEdit::VpLayerUpdate { vp_handle: vp, freeze: vec![layers.clone()], thaw: vec![] },
            Op::Thaw => DocumentEdit::VpLayerUpdate { vp_handle: vp, freeze: vec![], thaw: vec![layers.clone()] },
            Op::Override { channel, value } => DocumentEdit::VpLayerOverride {
                vp_handle: vp,
                layer: layers.clone(),
                channel: *channel,
                value: value.clone(),
            },
        };
        CmdResult::Edit(match target {
            Target::One(vp) => one(vp),
            Target::All => one(Handle::NULL),
            Target::Selected(vp_handles) => match &op {
                Op::Freeze => DocumentEdit::VpLayerUpdateIn { vp_handles, freeze: vec![layers], thaw: vec![] },
                Op::Thaw => DocumentEdit::VpLayerUpdateIn { vp_handles, freeze: vec![], thaw: vec![layers] },
                Op::Override { channel, value } => DocumentEdit::VpLayerOverrideIn {
                    vp_handles,
                    layer: layers,
                    channel: *channel,
                    value: value.clone(),
                },
            },
        })
    }

    /// A whole line at the option prompt: `F "zone a" PIPES`, `COLOR ALL walls 8`.
    fn one_line(&mut self, tokens: &[String]) -> Option<CmdResult> {
        let word = keyword(&tokens[0]);
        let option = parse_option(&word)?;
        let all = tokens.get(1).is_some_and(|s| s.eq_ignore_ascii_case("ALL"));
        let start = if all { 2 } else { 1 };
        let target = if all {
            Target::All
        } else {
            Target::One(self.vp_handle?)
        };
        match option {
            Opt::Freeze | Opt::Thaw => {
                let layers = tokens.get(start..)?.join(",");
                if layers.is_empty() {
                    return None;
                }
                let op = if matches!(option, Opt::Freeze) { Op::Freeze } else { Op::Thaw };
                Some(self.edit(op, layers, target))
            }
            Opt::Channel(channel) => {
                let layer = tokens.get(start)?.to_string();
                let value = tokens.get(start + 1..).map(|tail| tail.join(" ")).unwrap_or_default();
                if value.trim().is_empty() {
                    return None;
                }
                Some(self.edit(Op::Override { channel, value }, layer, target))
            }
        }
    }

    fn at_viewports(&mut self, op: Op, layers: String, word: &str) -> Option<CmdResult> {
        if word.is_empty() || is_abbrev(word, "CURRENT", 1) || is_abbrev(word, "ACTIVE", 2) {
            return match self.vp_handle {
                Some(vp) => Some(self.edit(op, layers, Target::One(vp))),
                None => {
                    self.stage = Stage::Viewports { op, layers };
                    Self::rejection(t!("VPLAYER: no active viewport; give All or Select.").into_owned())
                }
            };
        }
        if is_abbrev(word, "ALL", 1) {
            return Some(self.edit(op, layers, Target::All));
        }
        if is_abbrev(word, "SELECT", 1) {
            self.stage = Stage::Select { op, layers, picked: Vec::new() };
            return Some(CmdResult::NeedPoint);
        }
        self.stage = Stage::Viewports { op, layers };
        Self::rejection(t!("VPLAYER: enter All, Select or Current.").into_owned())
    }
}

enum Target {
    One(Handle),
    All,
    Selected(Vec<Handle>),
}

impl CadCommand for VplayerCommand {
    fn name(&self) -> &'static str {
        "VPLAYER"
    }

    fn prompt(&self) -> String {
        match &self.stage {
            Stage::Option => t!("VPLAYER  F|T <layer>  |  COLOR|LINETYPE|LINEWEIGHT|ALPHA <layer> <value>  |  Enter = Exit").into_owned(),
            Stage::Value(_) => t!("VPLAYER  Value for the override:").into_owned(),
            Stage::Names(_) => t!("VPLAYER  Layer name(s), separated by commas (wildcards * ? allowed):").into_owned(),
            Stage::Viewports { .. } => t!("VPLAYER  Viewports [All/Select/Current] <Current>:").into_owned(),
            Stage::Select { .. } => t!("VPLAYER  Select viewports (handles), Enter to finish:").into_owned(),
        }
    }

    fn wants_text_input(&self) -> bool {
        true
    }

    fn input_kind(&self) -> crate::command::InputKind {
        // Layer names and override values hold spaces: Space types one.
        match self.stage {
            Stage::Value(_) | Stage::Names(_) => crate::command::InputKind::FreeText,
            _ => crate::command::InputKind::SingleToken,
        }
    }

    fn needs_entity_pick(&self) -> bool {
        matches!(self.stage, Stage::Select { .. })
    }

    fn on_text_input(&mut self, text: &str) -> Option<CmdResult> {
        let text = text.trim();
        match self.stage.clone() {
            Stage::Option => {
                if text.is_empty() {
                    return Some(CmdResult::Cancel);
                }
                let tokens = split_quoted(text);
                if tokens.is_empty() {
                    return None;
                }
                if tokens.len() > 1 {
                    return self.one_line(&tokens);
                }
                match parse_option(&keyword(&tokens[0])) {
                    Some(Opt::Freeze) => self.stage = Stage::Names(Op::Freeze),
                    Some(Opt::Thaw) => self.stage = Stage::Names(Op::Thaw),
                    Some(Opt::Channel(channel)) => self.stage = Stage::Value(channel),
                    None => {
                        return Self::rejection(
                            crate::tf!("VPLAYER: \"{}\" is not an option.", tokens[0]).into_owned(),
                        )
                    }
                }
                Some(CmdResult::NeedPoint)
            }
            Stage::Value(channel) => {
                let value = unquote(text);
                self.stage = if value.is_empty() {
                    Stage::Option
                } else {
                    Stage::Names(Op::Override { channel, value })
                };
                Some(CmdResult::NeedPoint)
            }
            Stage::Names(op) => {
                let layers = unquote(text);
                self.stage = if layers.is_empty() {
                    Stage::Option
                } else {
                    Stage::Viewports { op, layers }
                };
                Some(CmdResult::NeedPoint)
            }
            Stage::Viewports { op, layers } => self.at_viewports(op, layers, &keyword(text)),
            Stage::Select { op, layers, mut picked } => {
                if text.is_empty() {
                    return Some(self.on_enter());
                }
                match parse_handles(text) {
                    Ok(handles) => {
                        picked.extend(handles);
                        self.stage = Stage::Select { op, layers, picked };
                        Some(CmdResult::NeedPoint)
                    }
                    Err(msg) => Self::rejection(msg),
                }
            }
        }
    }

    fn on_entity_pick(&mut self, handle: Handle, _pt: DVec3) -> CmdResult {
        if let Stage::Select { picked, .. } = &mut self.stage {
            if !handle.is_null() && !picked.contains(&handle) {
                picked.push(handle);
            }
        }
        CmdResult::NeedPoint
    }

    fn on_point(&mut self, _pt: DVec3) -> CmdResult {
        if matches!(self.stage, Stage::Option) {
            CmdResult::Cancel
        } else {
            CmdResult::NeedPoint
        }
    }

    fn on_enter(&mut self) -> CmdResult {
        match self.stage.clone() {
            Stage::Option => CmdResult::Cancel,
            // Enter at a value or names prompt gives the operation up.
            Stage::Value(_) | Stage::Names(_) => {
                self.stage = Stage::Option;
                CmdResult::NeedPoint
            }
            Stage::Viewports { op, layers } => {
                self.at_viewports(op, layers, "").unwrap_or(CmdResult::NeedPoint)
            }
            Stage::Select { op, layers, picked } => {
                if picked.is_empty() {
                    self.stage = Stage::Viewports { op, layers };
                    CmdResult::NeedPoint
                } else {
                    self.edit(op, layers, Target::Selected(picked))
                }
            }
        }
    }

    fn on_mouse_move(&mut self, _pt: DVec3) -> Option<WireModel> {
        None
    }
}

// ── Autocomplete registry ─────────────────────────────────
inventory::submit!(crate::command::CommandRegistration {
    names: &["VPLAYER"]
}); // VplayerCommand

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &str = "String - PVflow - Sir03,String - PVflow - Sir04";

    fn update(r: Option<CmdResult>) -> (Handle, Vec<String>, Vec<String>) {
        match r {
            Some(CmdResult::Edit(DocumentEdit::VpLayerUpdate { vp_handle, freeze, thaw })) => (vp_handle, freeze, thaw),
            _ => panic!("expected a VpLayerUpdate"),
        }
    }

    fn consumed(r: Option<CmdResult>) {
        assert!(matches!(r, Some(CmdResult::NeedPoint)), "the step takes the input and asks on");
    }

    #[test]
    fn freeze_names_with_spaces_then_current_viewport_then_enter() {
        let vp = Handle::new(0x2A);
        let mut cmd = VplayerCommand::new(vp);
        consumed(cmd.on_text_input("_F"));
        consumed(cmd.on_text_input(&format!("\"{NAMES}\"")));
        let (target, freeze, thaw) = update(cmd.on_text_input("_C"));
        assert_eq!((target, freeze, thaw), (vp, vec![NAMES.to_string()], vec![]));
        // Back at the option prompt: a second operation in the same run.
        consumed(cmd.on_text_input("_T"));
        consumed(cmd.on_text_input("String - PVflow - Sir*"));
        let (target, freeze, thaw) = update(cmd.on_text_input("_A"));
        assert_eq!((target, freeze, thaw), (Handle::NULL, vec![], vec!["String - PVflow - Sir*".to_string()]));
        assert!(matches!(cmd.on_enter(), CmdResult::Cancel), "Enter at the option prompt ends");
    }

    #[test]
    fn enter_at_the_viewport_prompt_means_current() {
        let vp = Handle::new(0x2A);
        let mut cmd = VplayerCommand::new(vp);
        consumed(cmd.on_text_input("FREEZE"));
        consumed(cmd.on_text_input("A B"));
        assert_eq!(update(Some(cmd.on_enter())).0, vp);
    }

    #[test]
    fn no_active_viewport_refuses_current_but_takes_all_and_select() {
        let mut cmd = VplayerCommand::with_current(None);
        consumed(cmd.on_text_input("F"));
        consumed(cmd.on_text_input("A"));
        assert!(matches!(cmd.on_text_input("C"), Some(CmdResult::ReportError(_))));
        assert_eq!(update(cmd.on_text_input("ALL")).0, Handle::NULL);
        consumed(cmd.on_text_input("F"));
        consumed(cmd.on_text_input("A"));
        consumed(cmd.on_text_input("S"));
        consumed(cmd.on_text_input("2A, 0x2B"));
        match cmd.on_enter() {
            CmdResult::Edit(DocumentEdit::VpLayerUpdateIn { vp_handles, freeze, .. }) => {
                assert_eq!(vp_handles, [Handle::new(0x2A), Handle::new(0x2B)]);
                assert_eq!(freeze, ["A"]);
            }
            _ => panic!("expected a VpLayerUpdateIn"),
        }
    }

    #[test]
    fn override_asks_value_then_names_then_viewports() {
        let vp = Handle::new(7);
        let mut cmd = VplayerCommand::new(vp);
        consumed(cmd.on_text_input("_C"));
        consumed(cmd.on_text_input("Red"));
        consumed(cmd.on_text_input("ZONE A,PIPES"));
        match cmd.on_text_input("_C") {
            Some(CmdResult::Edit(DocumentEdit::VpLayerOverride { vp_handle, layer, channel, value })) => {
                assert_eq!((vp_handle, layer.as_str(), channel, value.as_str()), (vp, "ZONE A,PIPES", VpOverrideChannel::Color, "Red"));
            }
            _ => panic!("expected a VpLayerOverride"),
        }
    }

    #[test]
    fn a_whole_line_at_the_option_prompt_still_works() {
        let vp = Handle::new(7);
        let (target, freeze, _) = update(VplayerCommand::new(vp).on_text_input(r#"F "zone a" PIPES"#));
        assert_eq!((target, freeze), (vp, vec!["zone a,PIPES".to_string()]));
    }
}
