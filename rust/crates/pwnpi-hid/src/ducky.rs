use crate::keymap::{parse_key_combo, Keymap};
use crate::write_key_report;
use anyhow::{bail, Context, Result};
use rand::Rng;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;
use tokio::sync::watch;

/// DuckyScript 1.0 / 2.0 / 3.0 AST statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DuckyStmt {
    Delay(String),
    DefaultDelay(u64),
    StringDelay(u64),
    TypeString(String),
    TypeStringLn(String),
    KeyCombo(u8, u8),
    HoldKey(u8, u8),
    ReleaseKey,
    Repeat(usize),
    VarDecl { name: String, expr: String },
    VarAssign { name: String, expr: String },
    If {
        cond: String,
        then_body: Vec<DuckyStmt>,
        else_body: Vec<DuckyStmt>,
    },
    While {
        cond: String,
        body: Vec<DuckyStmt>,
    },
    FuncDef {
        name: String,
        body: Vec<DuckyStmt>,
    },
    FuncCall(String),
    RandomChar(RandomKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RandomKind {
    Lower,
    Upper,
    Letter,
    Number,
    Special,
    Any,
}

/// Backward-compatible alias for tests/callers.
pub type DuckyCmd = DuckyStmt;

pub fn parse_ducky(script: &str, km: &Keymap) -> Result<Vec<DuckyStmt>> {
    // Pass 1: collect DEFINE macros and strip REM / REM_BLOCK comments
    let mut defines: Vec<(String, String)> = Vec::new();
    let mut raw_lines: Vec<String> = Vec::new();
    let mut in_rem_block = false;

    for raw in script.lines() {
        let trimmed = raw.trim();
        let up = trimmed.to_uppercase();
        if in_rem_block {
            if up == "END_REM" {
                in_rem_block = false;
            }
            continue;
        }
        if up == "REM_BLOCK" || up.starts_with("REM_BLOCK ") {
            in_rem_block = true;
            continue;
        }
        if trimmed.is_empty() || up == "REM" || up.starts_with("REM ") || trimmed.starts_with("//") {
            continue;
        }
        if let Some(rest) = strip_kw_prefix(trimmed, "DEFINE") {
            if let Some((k, v)) = rest.split_once(char::is_whitespace) {
                defines.push((k.trim().to_string(), v.trim().to_string()));
                continue;
            }
        }
        raw_lines.push(raw.to_string());
    }

    // Apply DEFINE substitutions (longest key first so #FOO_BAR wins over #FOO)
    defines.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let lines: Vec<String> = raw_lines
        .into_iter()
        .map(|mut l| {
            for (k, v) in &defines {
                l = l.replace(k, v);
            }
            l
        })
        .collect();

    let mut idx = 0usize;
    parse_block(&lines, &mut idx, km, &[])
}

fn strip_kw_prefix<'a>(line: &'a str, kw: &str) -> Option<&'a str> {
    let prefix = line.get(..kw.len())?;
    if !prefix.eq_ignore_ascii_case(kw) {
        return None;
    }
    let rest = &line[kw.len()..];
    if rest.is_empty() {
        return Some("");
    }
    if rest.starts_with(' ') || rest.starts_with('\t') {
        Some(&rest[1..])
    } else {
        None
    }
}

fn parse_block(
    lines: &[String],
    idx: &mut usize,
    km: &Keymap,
    stop_tokens: &[&str],
) -> Result<Vec<DuckyStmt>> {
    let mut out = Vec::new();
    while *idx < lines.len() {
        let raw_line = &lines[*idx];
        let trimmed = raw_line.trim();
        let up = trimmed.to_uppercase();

        if stop_tokens.iter().any(|t| up == *t || up.starts_with(&format!("{t} "))) {
            return Ok(out);
        }

        *idx += 1;

        // Multi-line STRING / STRINGLN blocks (DuckyScript 3.0)
        if up == "STRING" || up == "STRING_BLOCK" {
            let mut block = Vec::new();
            while *idx < lines.len() {
                let l = &lines[*idx];
                *idx += 1;
                if l.trim().eq_ignore_ascii_case("END_STRING") {
                    break;
                }
                block.push(l.as_str());
            }
            out.push(DuckyStmt::TypeString(block.join("\n")));
            continue;
        }
        if up == "STRINGLN" {
            let mut block = Vec::new();
            while *idx < lines.len() {
                let l = &lines[*idx];
                *idx += 1;
                if l.trim().eq_ignore_ascii_case("END_STRINGLN") {
                    break;
                }
                block.push(l.as_str());
            }
            for b in block {
                out.push(DuckyStmt::TypeStringLn(b.to_string()));
            }
            continue;
        }

        // VAR $X = expr
        if let Some(rest) = strip_kw_prefix(trimmed, "VAR") {
            if let Some((lhs, rhs)) = rest.split_once('=') {
                out.push(DuckyStmt::VarDecl {
                    name: lhs.trim().to_string(),
                    expr: rhs.trim().to_string(),
                });
            }
            continue;
        }

        // $X = expr
        if trimmed.starts_with('$') {
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                out.push(DuckyStmt::VarAssign {
                    name: lhs.trim().to_string(),
                    expr: rhs.trim().to_string(),
                });
                continue;
            }
        }

        // IF cond THEN ... [ELSE ...] END_IF
        if let Some(rest) = strip_kw_prefix(trimmed, "IF") {
            let cond = rest
                .trim()
                .strip_suffix("THEN")
                .or_else(|| rest.trim().strip_suffix("then"))
                .unwrap_or(rest.trim())
                .trim()
                .to_string();
            let then_body = parse_block(lines, idx, km, &["ELSE", "END_IF"])?;
            let mut else_body = Vec::new();
            if *idx < lines.len() && lines[*idx].trim().eq_ignore_ascii_case("ELSE") {
                *idx += 1;
                else_body = parse_block(lines, idx, km, &["END_IF"])?;
            }
            if *idx < lines.len() && lines[*idx].trim().eq_ignore_ascii_case("END_IF") {
                *idx += 1;
            }
            out.push(DuckyStmt::If {
                cond,
                then_body,
                else_body,
            });
            continue;
        }

        // WHILE cond ... END_WHILE
        if let Some(rest) = strip_kw_prefix(trimmed, "WHILE") {
            let cond = rest.trim().to_string();
            let body = parse_block(lines, idx, km, &["END_WHILE"])?;
            if *idx < lines.len() && lines[*idx].trim().eq_ignore_ascii_case("END_WHILE") {
                *idx += 1;
            }
            out.push(DuckyStmt::While { cond, body });
            continue;
        }

        // FUNCTION name() ... END_FUNCTION
        if let Some(rest) = strip_kw_prefix(trimmed, "FUNCTION") {
            let name = rest.trim().trim_end_matches("()").trim().to_string();
            let body = parse_block(lines, idx, km, &["END_FUNCTION"])?;
            if *idx < lines.len() && lines[*idx].trim().eq_ignore_ascii_case("END_FUNCTION") {
                *idx += 1;
            }
            out.push(DuckyStmt::FuncDef { name, body });
            continue;
        }

        // Function call: MY_FUNC()
        if trimmed.ends_with("()") && !trimmed.contains(' ') {
            out.push(DuckyStmt::FuncCall(
                trimmed.trim_end_matches("()").to_string(),
            ));
            continue;
        }

        // Single-line statements
        let (kw, raw_rest) = match trimmed.split_once(' ') {
            Some((k, r)) => (k.to_uppercase(), r),
            None => (up.clone(), ""),
        };
        let rest = raw_rest.trim();

        match kw.as_str() {
            "DELAY" => out.push(DuckyStmt::Delay(rest.to_string())),
            "DEFAULT_DELAY" | "DEFAULTDELAY" => {
                if let Ok(ms) = rest.parse::<u64>() {
                    out.push(DuckyStmt::DefaultDelay(ms));
                }
            }
            "STRING_DELAY" | "STRINGDELAY" => {
                if let Ok(ms) = rest.parse::<u64>() {
                    out.push(DuckyStmt::StringDelay(ms));
                }
            }
            "STRING" => out.push(DuckyStmt::TypeString(raw_rest.to_string())),
            "STRINGLN" => out.push(DuckyStmt::TypeStringLn(raw_rest.to_string())),
            "REPEAT" => {
                if let Ok(n) = rest.parse::<usize>() {
                    out.push(DuckyStmt::Repeat(n));
                }
            }
            "HOLD" => {
                if let Some((m, k)) = parse_key_combo(rest, km) {
                    out.push(DuckyStmt::HoldKey(m, k));
                }
            }
            "RELEASE" => out.push(DuckyStmt::ReleaseKey),
            "RANDOM_LOWERCASE_LETTER" => out.push(DuckyStmt::RandomChar(RandomKind::Lower)),
            "RANDOM_UPPERCASE_LETTER" => out.push(DuckyStmt::RandomChar(RandomKind::Upper)),
            "RANDOM_LETTER" => out.push(DuckyStmt::RandomChar(RandomKind::Letter)),
            "RANDOM_NUMBER" => out.push(DuckyStmt::RandomChar(RandomKind::Number)),
            "RANDOM_SPECIAL" => out.push(DuckyStmt::RandomChar(RandomKind::Special)),
            "RANDOM_CHAR" => out.push(DuckyStmt::RandomChar(RandomKind::Any)),
            "ATTACKMODE" | "LED_OFF" | "LED_R" | "LED_G" | "WAIT_FOR_CAPS_ON" => {
                // Recognized DuckyScript 3.0 directives (no-op on composite gadget)
            }
            _ => {
                if let Some((mods, key)) = parse_key_combo(trimmed, km) {
                    out.push(DuckyStmt::KeyCombo(mods, key));
                }
            }
        }
    }
    Ok(out)
}

struct ExecCtx<'a> {
    file: &'a mut File,
    km: &'a Keymap,
    cancel: watch::Receiver<bool>,
    vars: HashMap<String, i64>,
    funcs: HashMap<String, Vec<DuckyStmt>>,
    default_delay_ms: u64,
    string_delay_ms: u64,
    steps: usize,
}

const MAX_STEPS: usize = 50_000;

pub fn execute_ducky(
    dev: &Path,
    km: &Keymap,
    commands: &[DuckyStmt],
    cancel: watch::Receiver<bool>,
) -> Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .open(dev)
        .with_context(|| format!("opening keyboard HID device {}", dev.display()))?;

    let mut ctx = ExecCtx {
        file: &mut f,
        km,
        cancel,
        vars: HashMap::new(),
        funcs: HashMap::new(),
        default_delay_ms: 0,
        string_delay_ms: 0,
        steps: 0,
    };
    exec_block(&mut ctx, commands)
}

fn exec_block(ctx: &mut ExecCtx<'_>, stmts: &[DuckyStmt]) -> Result<()> {
    let mut prev: Option<&DuckyStmt> = None;
    for stmt in stmts {
        if *ctx.cancel.borrow() {
            return Ok(());
        }
        ctx.steps += 1;
        if ctx.steps > MAX_STEPS {
            bail!("DuckyScript exceeded maximum execution step limit ({MAX_STEPS})");
        }

        match stmt {
            DuckyStmt::DefaultDelay(ms) => {
                ctx.default_delay_ms = *ms;
                continue;
            }
            DuckyStmt::StringDelay(ms) => {
                ctx.string_delay_ms = *ms;
                continue;
            }
            DuckyStmt::FuncDef { name, body } => {
                ctx.funcs.insert(name.clone(), body.clone());
                continue;
            }
            DuckyStmt::Repeat(n) => {
                if let Some(p) = prev {
                    for _ in 0..*n {
                        if *ctx.cancel.borrow() {
                            return Ok(());
                        }
                        exec_one(ctx, p)?;
                        if ctx.default_delay_ms > 0 {
                            std::thread::sleep(Duration::from_millis(ctx.default_delay_ms));
                        }
                    }
                }
                continue;
            }
            other => {
                exec_one(ctx, other)?;
                prev = Some(other);
            }
        }

        if ctx.default_delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(ctx.default_delay_ms));
        }
    }
    Ok(())
}

fn exec_one(ctx: &mut ExecCtx<'_>, stmt: &DuckyStmt) -> Result<()> {
    match stmt {
        DuckyStmt::Delay(expr) => {
            let ms = eval_i64(expr, &ctx.vars).max(0) as u64;
            std::thread::sleep(Duration::from_millis(ms));
        }
        DuckyStmt::TypeString(s) => {
            let text = interpolate_vars(s, &ctx.vars);
            type_str(ctx, &text)?;
        }
        DuckyStmt::TypeStringLn(s) => {
            let text = interpolate_vars(s, &ctx.vars);
            type_str(ctx, &text)?;
            write_key_report(ctx.file, 0, 0x28)?;
        }
        DuckyStmt::KeyCombo(m, k) => write_key_report(ctx.file, *m, *k)?,
        DuckyStmt::HoldKey(m, k) => {
            ctx.file.write_all(&[*m, 0, *k, 0, 0, 0, 0, 0])?;
        }
        DuckyStmt::ReleaseKey => {
            ctx.file.write_all(&[0, 0, 0, 0, 0, 0, 0, 0])?;
        }
        DuckyStmt::VarDecl { name, expr } | DuckyStmt::VarAssign { name, expr } => {
            let v = eval_i64(expr, &ctx.vars);
            ctx.vars.insert(name.clone(), v);
        }
        DuckyStmt::If {
            cond,
            then_body,
            else_body,
        } => {
            if eval_cond(cond, &ctx.vars) {
                exec_block(ctx, then_body)?;
            } else {
                exec_block(ctx, else_body)?;
            }
        }
        DuckyStmt::While { cond, body } => {
            while !*ctx.cancel.borrow() && eval_cond(cond, &ctx.vars) {
                exec_block(ctx, body)?;
            }
        }
        DuckyStmt::FuncCall(name) => {
            if let Some(body) = ctx.funcs.get(name).cloned() {
                exec_block(ctx, &body)?;
            }
        }
        DuckyStmt::RandomChar(kind) => {
            let ch = pick_random_char(*kind);
            type_str(ctx, &ch.to_string())?;
        }
        DuckyStmt::DefaultDelay(_)
        | DuckyStmt::StringDelay(_)
        | DuckyStmt::FuncDef { .. }
        | DuckyStmt::Repeat(_) => {}
    }
    Ok(())
}

fn type_str(ctx: &mut ExecCtx<'_>, s: &str) -> Result<()> {
    for ch in s.chars() {
        if *ctx.cancel.borrow() {
            return Ok(());
        }
        if let Some(strokes) = ctx.km.lookup_char(ch) {
            for &(m, k) in strokes {
                write_key_report(ctx.file, m, k)?;
            }
            if ctx.string_delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(ctx.string_delay_ms));
            }
        }
    }
    Ok(())
}

fn pick_random_char(kind: RandomKind) -> char {
    let pool: &[u8] = match kind {
        RandomKind::Lower => b"abcdefghijklmnopqrstuvwxyz",
        RandomKind::Upper => b"ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        RandomKind::Letter => b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ",
        RandomKind::Number => b"0123456789",
        RandomKind::Special => b"!@#$%^&*()-_=+[]{}|;:,.<>?/",
        RandomKind::Any => b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%^&*",
    };
    let mut rng = rand::thread_rng();
    pool[rng.gen_range(0..pool.len())] as char
}

fn interpolate_vars(s: &str, vars: &HashMap<String, i64>) -> String {
    let mut out = s.to_string();
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort_by(|a, b| b.len().cmp(&a.len()));
    for k in keys {
        if let Some(v) = vars.get(k) {
            out = out.replace(k.as_str(), &v.to_string());
        }
    }
    out
}

fn eval_atom(tok: &str, vars: &HashMap<String, i64>) -> i64 {
    let t = tok.trim().trim_matches(|c| c == '(' || c == ')').trim();
    if t.eq_ignore_ascii_case("TRUE") {
        return 1;
    }
    if t.eq_ignore_ascii_case("FALSE") {
        return 0;
    }
    if let Some(v) = vars.get(t) {
        return *v;
    }
    t.parse::<i64>().unwrap_or(0)
}

fn eval_i64(expr: &str, vars: &HashMap<String, i64>) -> i64 {
    let e = expr.trim().trim_matches(|c| c == '(' || c == ')').trim();
    for (op, f) in [
        (" + ", (|a, b| a + b) as fn(i64, i64) -> i64),
        (" - ", |a, b| a - b),
        (" * ", |a, b| a * b),
        (" / ", |a, b| if b != 0 { a / b } else { 0 }),
        (" % ", |a, b| if b != 0 { a % b } else { 0 }),
    ] {
        if let Some((l, r)) = e.split_once(op) {
            return f(eval_i64(l, vars), eval_i64(r, vars));
        }
    }
    eval_atom(e, vars)
}

fn eval_cond(cond: &str, vars: &HashMap<String, i64>) -> bool {
    let c = cond.trim().trim_matches(|ch| ch == '(' || ch == ')').trim();
    for (op, f) in [
        ("==", (|a, b| a == b) as fn(i64, i64) -> bool),
        ("!=", |a, b| a != b),
        ("<=", |a, b| a <= b),
        (">=", |a, b| a >= b),
        ("<", |a, b| a < b),
        (">", |a, b| a > b),
    ] {
        if let Some((l, r)) = c.split_once(op) {
            return f(eval_i64(l, vars), eval_i64(r, vars));
        }
    }
    eval_i64(c, vars) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::MOD_LGUI;

    #[test]
    fn parses_standard_duckyscript() {
        let km = Keymap::builtin_us();
        let s = "REM hello\nDELAY 500\nGUI r\nSTRING notepad\nENTER\nREPEAT 2\n";
        let cmds = parse_ducky(s, &km).unwrap();
        assert_eq!(
            cmds,
            vec![
                DuckyStmt::Delay("500".into()),
                DuckyStmt::KeyCombo(MOD_LGUI, 0x15),
                DuckyStmt::TypeString("notepad".into()),
                DuckyStmt::KeyCombo(0, 0x28),
                DuckyStmt::Repeat(2),
            ]
        );
    }

    #[test]
    fn parses_duckyscript_3_control_flow_and_macros() {
        let km = Keymap::builtin_us();
        let s = r#"
REM_BLOCK
multi line comment
END_REM
DEFINE #WAIT 100
VAR $COUNT = 3
FUNCTION SAY_HI()
    STRINGLN hi $COUNT
END_FUNCTION
WHILE ($COUNT > 0)
    DELAY #WAIT
    SAY_HI()
    $COUNT = ($COUNT - 1)
END_WHILE
"#;
        let cmds = parse_ducky(s, &km).unwrap();
        assert_eq!(cmds.len(), 3);
        assert!(matches!(cmds[0], DuckyStmt::VarDecl { .. }));
        assert!(matches!(cmds[1], DuckyStmt::FuncDef { .. }));
        assert!(matches!(cmds[2], DuckyStmt::While { .. }));
    }
}
