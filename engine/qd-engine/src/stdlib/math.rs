//! Arithmetic and comparisons. The first argument is the receiver in chains:
//! `.sqrt {16}::multiply {2}` is `multiply(sqrt(16), 2)`.

use super::{b, require, Builtin};
use crate::eval::{Args, Ctx, Value};

pub(super) fn functions() -> Vec<Builtin> {
    vec![
        b(
            "sum",
            sum,
            "math",
            ".sum {a} {b} ...",
            "Adds numbers.",
            ".sum {${1:1}} {${2:2}}",
            false,
        ),
        b(
            "subtract",
            subtract,
            "math",
            ".subtract {a} {b}",
            "Subtracts b from a.",
            ".subtract {${1:5}} {${2:2}}",
            false,
        ),
        b(
            "multiply",
            multiply,
            "math",
            ".multiply {a} {b} ...",
            "Multiplies numbers.",
            ".multiply {${1:3}} {${2:4}}",
            false,
        ),
        b(
            "divide",
            divide,
            "math",
            ".divide {a} {b}",
            "Divides a by b.",
            ".divide {${1:10}} {${2:4}}",
            false,
        ),
        b(
            "rem",
            rem,
            "math",
            ".rem {a} {b}",
            "Remainder of a divided by b.",
            ".rem {${1:10}} {${2:3}}",
            false,
        ),
        b(
            "pow",
            pow,
            "math",
            ".pow {base} {exponent}",
            "Raises base to a power.",
            ".pow {${1:2}} {${2:8}}",
            false,
        ),
        b(
            "sqrt",
            sqrt,
            "math",
            ".sqrt {x}",
            "Square root.",
            ".sqrt {${1:16}}",
            false,
        ),
        b(
            "abs",
            abs,
            "math",
            ".abs {x}",
            "Absolute value.",
            ".abs {${1:-3}}",
            false,
        ),
        b(
            "round",
            round,
            "math",
            ".round {x}",
            "Rounds to the nearest integer.",
            ".round {${1:2.5}}",
            false,
        ),
        b(
            "floor",
            floor,
            "math",
            ".floor {x}",
            "Rounds down.",
            ".floor {${1:2.7}}",
            false,
        ),
        b(
            "ceil",
            ceil,
            "math",
            ".ceil {x}",
            "Rounds up.",
            ".ceil {${1:2.1}}",
            false,
        ),
        b(
            "truncate",
            truncate,
            "math",
            ".truncate {x} {decimals}",
            "Keeps a number of decimal places.",
            ".truncate {${1:3.14159}} {${2:2}}",
            false,
        ),
        b("pi", pi, "math", ".pi", "The constant π.", ".pi", false),
        b(
            "sin",
            sin,
            "math",
            ".sin {radians}",
            "Sine.",
            ".sin {${1:0}}",
            false,
        ),
        b(
            "cos",
            cos,
            "math",
            ".cos {radians}",
            "Cosine.",
            ".cos {${1:0}}",
            false,
        ),
        b(
            "tan",
            tan,
            "math",
            ".tan {radians}",
            "Tangent.",
            ".tan {${1:0}}",
            false,
        ),
        b(
            "logn",
            logn,
            "math",
            ".logn {x}",
            "Natural logarithm.",
            ".logn {${1:10}}",
            false,
        ),
        b(
            "log",
            log,
            "math",
            ".log {x} base:{10}",
            "Logarithm in a base (10 by default).",
            ".log {${1:100}}",
            false,
        ),
        b(
            "min",
            min,
            "math",
            ".min {a} {b} ...",
            "Smallest number.",
            ".min {${1:1}} {${2:2}}",
            false,
        ),
        b(
            "max",
            max,
            "math",
            ".max {a} {b} ...",
            "Largest number.",
            ".max {${1:1}} {${2:2}}",
            false,
        ),
        b(
            "iseven",
            iseven,
            "math",
            ".iseven {x}",
            "Whether a number is even.",
            ".iseven {${1:4}}",
            false,
        ),
        b(
            "isodd",
            isodd,
            "math",
            ".isodd {x}",
            "Whether a number is odd.",
            ".isodd {${1:3}}",
            false,
        ),
        b(
            "equals",
            equals,
            "math",
            ".equals {a} {b}",
            "Whether two values are equal.",
            ".equals {${1:a}} {${2:b}}",
            false,
        ),
        b(
            "isgreater",
            isgreater,
            "math",
            ".isgreater {a} {b}",
            "Whether a > b.",
            ".isgreater {${1:2}} {${2:1}}",
            false,
        ),
        b(
            "islower",
            islower,
            "math",
            ".islower {a} {b}",
            "Whether a < b.",
            ".islower {${1:1}} {${2:2}}",
            false,
        ),
        b(
            "not",
            not,
            "math",
            ".not {condition}",
            "Negates a condition.",
            ".not {${1:true}}",
            false,
        ),
        b(
            "and",
            and,
            "math",
            ".and {a} {b}",
            "True when both are true.",
            ".and {${1:true}} {${2:false}}",
            false,
        ),
        b(
            "or",
            or,
            "math",
            ".or {a} {b}",
            "True when either is true.",
            ".or {${1:true}} {${2:false}}",
            false,
        ),
    ]
}

fn nums(ctx: &mut Ctx, args: &Args, min: usize) -> Result<Vec<f64>, String> {
    if args.pos.len() < min {
        return Err(format!("expects at least {min} number(s)"));
    }
    let pos = args.pos.clone();
    pos.iter().map(|v| ctx.to_num(v)).collect()
}

fn n1(ctx: &mut Ctx, args: &Args) -> Result<f64, String> {
    ctx.to_num(require(args.get(0), "number")?)
}

fn n2(ctx: &mut Ctx, args: &Args) -> Result<(f64, f64), String> {
    let a = ctx.to_num(require(args.get(0), "first number")?)?;
    let b = ctx.to_num(require(args.get(1), "second number")?)?;
    Ok((a, b))
}

fn num(x: f64) -> Result<Value, String> {
    if x.is_finite() {
        Ok(Value::Num(x))
    } else {
        Err("result is not a finite number".into())
    }
}

fn sum(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(nums(ctx, a, 1)?.iter().sum())
}
fn subtract(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    num(x - y)
}
fn multiply(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(nums(ctx, a, 1)?.iter().product())
}
fn divide(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    if y == 0.0 {
        return Err("division by zero".into());
    }
    num(x / y)
}
fn rem(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    if y == 0.0 {
        return Err("division by zero".into());
    }
    num(x % y)
}
fn pow(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    num(x.powf(y))
}
fn sqrt(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.sqrt())
}
fn abs(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.abs())
}
fn round(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.round())
}
fn floor(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.floor())
}
fn ceil(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.ceil())
}
fn truncate(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let x = n1(ctx, a)?;
    let d = match a.get(1) {
        Some(v) => ctx.to_num(v)?.clamp(0.0, 12.0),
        None => 0.0,
    };
    let f = 10f64.powi(d as i32);
    num((x * f).trunc() / f)
}
fn pi(_: &mut Ctx, _: &Args) -> Result<Value, String> {
    Ok(Value::Num(std::f64::consts::PI))
}
fn sin(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.sin())
}
fn cos(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.cos())
}
fn tan(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.tan())
}
fn logn(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(n1(ctx, a)?.ln())
}
fn log(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let x = n1(ctx, a)?;
    let base = match a.arg(1, "base") {
        Some(v) => ctx.to_num(v)?,
        None => 10.0,
    };
    num(x.log(base))
}
fn min(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(nums(ctx, a, 1)?.into_iter().fold(f64::INFINITY, f64::min))
}
fn max(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    num(nums(ctx, a, 1)?
        .into_iter()
        .fold(f64::NEG_INFINITY, f64::max))
}
fn iseven(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    Ok(Value::Bool(n1(ctx, a)? % 2.0 == 0.0))
}
fn isodd(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    Ok(Value::Bool(n1(ctx, a)?.abs() % 2.0 == 1.0))
}
fn equals(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let x = require(a.get(0), "first value")?.clone();
    let y = require(a.get(1), "second value")?.clone();
    if let (Ok(p), Ok(q)) = (ctx.to_num(&x), ctx.to_num(&y)) {
        return Ok(Value::Bool(p == q));
    }
    Ok(Value::Bool(ctx.to_text(&x) == ctx.to_text(&y)))
}
fn isgreater(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    Ok(Value::Bool(x > y))
}
fn islower(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let (x, y) = n2(ctx, a)?;
    Ok(Value::Bool(x < y))
}
fn not(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    Ok(Value::Bool(!ctx.to_bool(require(a.get(0), "condition")?)?))
}
fn and(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let x = ctx.to_bool(require(a.get(0), "first condition")?)?;
    let y = ctx.to_bool(require(a.get(1), "second condition")?)?;
    Ok(Value::Bool(x && y))
}
fn or(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let x = ctx.to_bool(require(a.get(0), "first condition")?)?;
    let y = ctx.to_bool(require(a.get(1), "second condition")?)?;
    Ok(Value::Bool(x || y))
}
