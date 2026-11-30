//! Variables, user-defined functions, conditionals and loops.

use std::rc::Rc;

use super::{b, require, Builtin};
use crate::eval::{split_params, Args, Binding, Ctx, UserFn, Value, MAX_ITERATIONS};
use crate::node::Node;

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b(
            "var",
            var,
            "logic",
            ".var {name} {value}",
            "Defines a variable, read later with .name.",
            ".var {${1:name}} {${2:value}}",
            true,
        ),
        b(
            "function",
            function,
            "logic",
            ".function {name} <params: body>",
            "Defines a reusable function.",
            ".function {${1:greet}}\n    ${2:to}:\n    Hello, .${2:to}!",
            true,
        ),
        b(
            "let",
            let_,
            "logic",
            ".let {value} <name: body>",
            "Binds a value to a name inside the body.",
            ".let {${1:value}}\n    ${2:x}:\n    .${2:x}",
            true,
        ),
        b(
            "if",
            if_,
            "logic",
            ".if {condition} <body>",
            "Shows the body only when the condition is true.",
            ".if {${1:true}}\n    ${2:Content}",
            true,
        ),
        b(
            "ifnot",
            ifnot,
            "logic",
            ".ifnot {condition} <body>",
            "Shows the body only when the condition is false.",
            ".ifnot {${1:false}}\n    ${2:Content}",
            true,
        ),
        b(
            "foreach",
            foreach,
            "logic",
            ".foreach {iterable} <item: body>",
            "Repeats the body for each item.",
            ".foreach {.range {1} {3}}\n    ${1:n}:\n    Item .${1:n}",
            true,
        ),
        b(
            "repeat",
            repeat,
            "logic",
            ".repeat {times} <index: body>",
            "Repeats the body a number of times.",
            ".repeat {${1:3}}\n    ${2:i}:\n    Line .${2:i}",
            true,
        ),
        b(
            "range",
            range,
            "logic",
            ".range {start} {end} step:{1}",
            "List of numbers from start to end, inclusive.",
            ".range {${1:1}} {${2:5}}",
            false,
        ),
        b(
            "include",
            include,
            "logic",
            ".include {file}",
            "Inserts another note or file of this document.",
            ".include {${1:file.qd}}",
            true,
        ),
        b(
            "read",
            read,
            "logic",
            ".read {file}",
            "Reads a file of this document as plain text.",
            ".read {${1:file.txt}}",
            false,
        ),
        b(
            "string",
            string,
            "logic",
            ".string {value}",
            "Converts a value to plain text.",
            ".string {${1:value}}",
            false,
        ),
        b(
            "number",
            number,
            "logic",
            ".number {value}",
            "Converts a value to a number.",
            ".number {${1:42}}",
            false,
        ),
        b(
            "isnone",
            isnone,
            "logic",
            ".isnone {value}",
            "Whether an optional argument was left out.",
            ".isnone {.${1:x}}",
            false,
        ),
    ]
}

fn name_arg(ctx: &mut Ctx, args: &Args) -> Result<String, String> {
    let v = require(args.get(0), "name")?;
    let name = ctx.raw_text(v).trim().trim_start_matches('.').to_string();
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return Err(format!("'{name}' is not a valid name"));
    }
    Ok(name)
}

fn var(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let name = name_arg(ctx, args)?;
    let value = args.body_or(1).cloned().unwrap_or(Value::None);
    ctx.define(&name, Binding::Var(value));
    Ok(Value::None)
}

fn function(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let name = name_arg(ctx, args)?;
    let (src, base) = match require(args.body_or(1), "body")? {
        Value::Markup { src, base } => (src.clone(), *base),
        other => (ctx.to_text(other), args.span.start),
    };
    let (params, body, _) = split_params(&src);
    ctx.define(&name, Binding::Func(Rc::new(UserFn { params, body, base })));
    Ok(Value::None)
}

/// Runs a body with its parameter line bound to `values`.
fn run_body(ctx: &mut Ctx, body: &Value, values: &[Value], block: bool) -> Value {
    match body {
        Value::Markup { src, base } => {
            let (params, rest, _) = split_params(src);
            ctx.push_scope();
            for (p, v) in params.iter().zip(values) {
                ctx.define(&p.name, Binding::Var(v.clone()));
            }
            let out = ctx.eval_body(&rest, *base, block);
            ctx.pop_scope();
            out
        }
        other => other.clone(),
    }
}

fn let_(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let value = require(args.get(0), "value")?.clone();
    let body = require(args.body_or(1), "body")?.clone();
    Ok(run_body(ctx, &body, &[value], args.block))
}

fn if_(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let cond = ctx.to_bool(require(args.get(0), "condition")?)?;
    let body = require(args.body_or(1), "body")?.clone();
    Ok(if cond {
        run_body(ctx, &body, &[], args.block)
    } else {
        Value::None
    })
}

fn ifnot(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let cond = ctx.to_bool(require(args.get(0), "condition")?)?;
    let body = require(args.body_or(1), "body")?.clone();
    Ok(if !cond {
        run_body(ctx, &body, &[], args.block)
    } else {
        Value::None
    })
}

fn collect(results: Vec<Value>) -> Value {
    if results
        .iter()
        .all(|v| matches!(v, Value::Nodes(_) | Value::None))
    {
        let mut nodes: Vec<Node> = Vec::new();
        for r in results {
            if let Value::Nodes(n) = r {
                for node in n {
                    // Consecutive iterations that each produce a list item form one list.
                    if let (
                        Some(Node::List {
                            ordered: a, items, ..
                        }),
                        Node::List {
                            ordered: b,
                            items: more,
                            ..
                        },
                    ) = (nodes.last_mut(), &node)
                    {
                        if a == b {
                            items.extend(more.iter().cloned());
                            continue;
                        }
                    }
                    nodes.push(node);
                }
            }
        }
        Value::Nodes(nodes)
    } else {
        Value::List(results)
    }
}

fn foreach(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let items = ctx.to_list(require(args.get(0), "iterable")?)?;
    if items.len() > MAX_ITERATIONS {
        return Err(format!("too many iterations (max {MAX_ITERATIONS})"));
    }
    let body = require(args.body_or(1), "body")?.clone();
    let results = items
        .into_iter()
        .map(|it| run_body(ctx, &body, &[it], args.block))
        .collect();
    Ok(collect(results))
}

fn repeat(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let n = ctx.to_num(require(args.get(0), "times")?)?;
    if !(0.0..=MAX_ITERATIONS as f64).contains(&n) {
        return Err(format!("times must be between 0 and {MAX_ITERATIONS}"));
    }
    let body = require(args.body_or(1), "body")?.clone();
    let results = (1..=n as usize)
        .map(|i| run_body(ctx, &body, &[Value::Num(i as f64)], args.block))
        .collect();
    Ok(collect(results))
}

fn range(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let start = ctx.to_num(require(args.get(0), "start")?)?;
    let end = ctx.to_num(require(args.get(1), "end")?)?;
    let step = match args.arg(2, "step") {
        Some(v) => ctx.to_num(v)?,
        None => 1.0,
    };
    if step == 0.0 || (end - start) / step < 0.0 {
        return Ok(Value::List(Vec::new()));
    }
    let count = ((end - start) / step).floor() as usize + 1;
    if count > MAX_ITERATIONS {
        return Err(format!("range is too long (max {MAX_ITERATIONS})"));
    }
    Ok(Value::List(
        (0..count)
            .map(|i| Value::Num(start + step * i as f64))
            .collect(),
    ))
}

fn file<'a>(ctx: &mut Ctx<'a>, args: &Args) -> Result<(String, &'a str), String> {
    let name = ctx
        .raw_text(require(args.get(0), "file name")?)
        .trim()
        .to_string();
    let files = ctx.files;
    files
        .get(&name)
        .map(|c| (name.clone(), c.as_str()))
        .ok_or_else(|| format!("file '{name}' is not part of this document"))
}

fn include(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let (_, content) = file(ctx, args)?;
    let blocks = crate::block::parse_blocks(content, args.span.start);
    let mut nodes = ctx.eval_blocks(&blocks);
    crate::node::strip_src(&mut nodes);
    Ok(Value::Nodes(nodes))
}

fn read(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let (_, content) = file(ctx, args)?;
    Ok(Value::Str(content.to_string()))
}

fn string(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let v = require(args.get(0), "value")?;
    Ok(Value::Str(ctx.to_text(v)))
}

fn number(ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    let v = require(args.get(0), "value")?;
    Ok(Value::Num(ctx.to_num(v)?))
}

fn isnone(_ctx: &mut Ctx, args: &Args) -> Result<Value, String> {
    Ok(Value::Bool(matches!(args.get(0), None | Some(Value::None))))
}
