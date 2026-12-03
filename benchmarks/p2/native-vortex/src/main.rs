//! Standalone native metadata reader. Reads the identical Vortex and SQLite
//! files used by the Python screen, checking all pages against its independent
//! packed-source oracle. No dependency on PlyByte's shared-core MSRV.
use arrow_array::{Array, StringArray, StructArray, UInt16Array, UInt64Array};
use arrow_schema::{DataType, Field};
use futures::{StreamExt, pin_mut};
use rusqlite::{Connection, OpenFlags, params_from_iter, types::Value};
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use std::{collections::BinaryHeap, path::Path, time::Instant};
use vortex::{
    VortexSessionDefault,
    array::VortexSessionExecute,
    arrow::ExecuteArrowExt,
    dtype::Nullability,
    expr::{Expression, and, col, eq, gt_eq, lit, lt_eq, or, pack},
    file::{OpenOptionsSessionExt, VortexFile},
    session::VortexSession,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
type Clause = (String, String, Json);
type Answer = (u64, Vec<u64>);
type Rank = (bool, u16, u64);

fn clauses(q: &Json) -> R<Vec<Clause>> {
    Ok(serde_json::from_value(q.clone())?)
}
fn is_numeric(c: &str) -> bool {
    matches!(c, "year" | "white_elo" | "black_elo")
}
fn rank_col(s: &str) -> R<&str> {
    match s {
        "year" => Ok("year"),
        "elo" => Ok("white_elo"),
        _ => Err("invalid sort".into()),
    }
}
fn checked_column(c: &str) -> R<&str> {
    if matches!(
        c,
        "id" | "year"
            | "white_elo"
            | "black_elo"
            | "eco"
            | "result"
            | "white"
            | "black"
            | "event"
            | "site"
    ) {
        Ok(c)
    } else {
        Err("invalid column".into())
    }
}
fn literal(c: &str, v: &Json) -> R<Expression> {
    if is_numeric(c) {
        Ok(lit(u16::try_from(v.as_u64().ok_or("numeric literal")?)?))
    } else {
        Ok(lit(v.as_str().ok_or("string literal")?.to_owned()))
    }
}
async fn vortex_page(
    session: &VortexSession,
    file: &VortexFile,
    q: &[Clause],
    sort: &str,
    offset: usize,
) -> R<Answer> {
    let rank = rank_col(sort)?;
    let mut columns = vec!["id", rank];
    let mut residual = Vec::new();
    let mut filter: Option<Expression> = None;
    for (c, op, v) in q {
        let c = checked_column(c)?;
        let l = literal(c, v)?;
        let expr = match op.as_str() {
            "ge" => gt_eq(col(c), l),
            "le" => lt_eq(col(c), l),
            "eq" => eq(col(c), l),
            "either" => or(eq(col("white"), l.clone()), eq(col("black"), l)),
            "prefix" | "contains" => {
                if !columns.contains(&c) {
                    columns.push(c);
                }
                residual.push((c, op.as_str(), v.as_str().ok_or("residual literal")?));
                continue;
            }
            _ => return Err("invalid predicate".into()),
        };
        filter = Some(match filter {
            Some(prev) => and(prev, expr),
            None => expr,
        });
    }
    let projection = pack(
        columns.iter().map(|c| (*c, col(*c))),
        Nullability::NonNullable,
    )
    .bind(file.dtype())?
    .optimize_recursive()?;
    let mut scan = file.scan()?.with_projection(projection).with_concurrency(1);
    if let Some(f) = filter {
        scan = scan.with_filter(f.bind(file.dtype())?.optimize_recursive()?);
    }
    let target = Field::new_struct(
        "",
        columns
            .iter()
            .map(|c| {
                Field::new(
                    *c,
                    match *c {
                        "id" => DataType::UInt64,
                        "year" | "white_elo" | "black_elo" => DataType::UInt16,
                        _ => DataType::Utf8,
                    },
                    *c != "id",
                )
            })
            .collect::<Vec<_>>(),
        false,
    );
    let stream = scan.into_array_stream()?;
    pin_mut!(stream);
    let mut ctx = session.create_execution_ctx();
    let k = offset.checked_add(50).ok_or("offset overflow")?;
    let mut heap = BinaryHeap::<Rank>::new();
    let mut total = 0;
    while let Some(chunk) = stream.next().await {
        let arrow = chunk?.execute_arrow(Some(&target), &mut ctx)?;
        let data = arrow
            .as_any()
            .downcast_ref::<StructArray>()
            .ok_or("struct projection")?;
        let ids = data
            .column(0)
            .as_any()
            .downcast_ref::<UInt64Array>()
            .ok_or("id type")?;
        let ranks = data
            .column(1)
            .as_any()
            .downcast_ref::<UInt16Array>()
            .ok_or("rank type")?;
        let text: Vec<_> = residual
            .iter()
            .map(|(c, op, v)| {
                let i = columns
                    .iter()
                    .position(|x| x == c)
                    .ok_or("residual column")?;
                Ok((
                    data.column(i)
                        .as_any()
                        .downcast_ref::<StringArray>()
                        .ok_or("text type")?,
                    *op,
                    *v,
                ))
            })
            .collect::<R<_>>()?;
        for i in 0..ids.len() {
            if ids.is_null(i) {
                return Err("null id".into());
            }
            if !text.iter().all(|(a, op, v)| {
                !a.is_null(i)
                    && if *op == "prefix" {
                        a.value(i).starts_with(*v)
                    } else {
                        a.value(i).contains(*v)
                    }
            }) {
                continue;
            }
            total += 1;
            let missing = ranks.is_null(i);
            let row = (
                missing,
                if missing {
                    0
                } else {
                    u16::MAX - ranks.value(i)
                },
                ids.value(i),
            );
            if heap.len() < k {
                heap.push(row);
            } else if heap.peek().is_some_and(|worst| row < *worst) {
                heap.pop();
                heap.push(row);
            }
        }
    }
    Ok((
        total,
        heap.into_sorted_vec()
            .into_iter()
            .skip(offset)
            .map(|x| x.2)
            .collect(),
    ))
}
fn prefix_successor(v: &str) -> Option<String> {
    let mut chars: Vec<char> = v.chars().collect();
    while let Some(c) = chars.pop() {
        if let Some(next) =
            char::from_u32(c as u32 + 1).or_else(|| (c as u32 == 0xd7ff).then_some('\u{e000}'))
        {
            chars.push(next);
            return Some(chars.into_iter().collect());
        }
    }
    None
}
fn sqlite_page(c: &Connection, q: &[Clause], sort: &str, offset: usize) -> R<Answer> {
    let mut parts = Vec::new();
    let mut args = Vec::new();
    for (field, op, v) in q {
        let field = checked_column(field)?;
        let val = if is_numeric(field) {
            Value::Integer(v.as_i64().ok_or("numeric literal")?)
        } else {
            Value::Text(v.as_str().ok_or("text literal")?.to_owned())
        };
        match op.as_str() {
            "either" => {
                parts.push("(white=? OR black=?)".to_owned());
                args.extend([val.clone(), val]);
            }
            "prefix" => {
                let v = v.as_str().ok_or("prefix")?;
                if v.is_empty() {
                    parts.push(format!("{field} IS NOT NULL"));
                } else if let Some(hi) = prefix_successor(v) {
                    parts.push(format!("({field}>=? AND {field}<?)"));
                    args.extend([val, Value::Text(hi)]);
                } else {
                    parts.push(format!("{field}>=?"));
                    args.push(val);
                }
            }
            "contains" => {
                parts.push(format!("instr({field},?)>0"));
                args.push(val);
            }
            "ge" | "le" | "eq" => {
                parts.push(format!(
                    "{field}{}?",
                    match op.as_str() {
                        "ge" => ">=",
                        "le" => "<=",
                        _ => "=",
                    }
                ));
                args.push(val);
            }
            _ => return Err("invalid SQL predicate".into()),
        }
    }
    let where_sql = if parts.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", parts.join(" AND "))
    };
    let count = c
        .prepare_cached(&format!("SELECT count(*) FROM metadata{where_sql}"))?
        .query_row(params_from_iter(args.iter()), |r| r.get::<_, u64>(0))?;
    let rank = rank_col(sort)?;
    let mut stmt=c.prepare_cached(&format!("SELECT id FROM metadata{where_sql} ORDER BY {rank} IS NULL,{rank} DESC,id LIMIT 50 OFFSET ?"))?;
    args.push(Value::Integer(i64::try_from(offset)?));
    let ids = stmt
        .query_map(params_from_iter(args.iter()), |r| r.get::<_, u64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok((count, ids))
}
fn digest(a: &Answer) -> String {
    // Match Python json.dumps((count, ids)) byte-for-byte.
    let bytes = format!(
        "[{}, [{}]]",
        a.0,
        a.1.iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    format!("{:x}", Sha256::digest(bytes.as_bytes()))
}
fn verify(a: &Answer, expected: &Json) -> R<()> {
    if a.0 != expected["exact_total"].as_u64().ok_or("expected count")?
        || digest(a) != expected["page_sha256"].as_str().ok_or("expected digest")?
    {
        return Err("independent oracle mismatch".into());
    }
    Ok(())
}
#[tokio::main(flavor = "multi_thread", worker_threads = 1)]
async fn main() -> R<()> {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let out = Path::new(&args[2]);
    let expected: Json = serde_json::from_reader(std::fs::File::open(root.join("report.json"))?)?;
    let session = VortexSession::default();
    let file = session
        .open_options()
        .open_path(root.join("metadata.vortex"))
        .await?;
    let db = Connection::open_with_flags(
        root.join("metadata.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    db.execute_batch("PRAGMA query_only=ON; PRAGMA cache_size=-32768;")?;
    assert!(db.execute("DELETE FROM metadata", []).is_err());
    let mut report = json!({"scope":"Native Rust Vortex 0.95 and SQLite; same Python-written immutable metadata files, bounded heap rank, exact source oracle, single Tokio worker and scan concurrency 1; process-warm; no game hydration or native writer claimed","file_bytes":expected["bytes"],"queries":{}});
    for (name, case) in expected["queries"].as_object().ok_or("queries")? {
        let q = clauses(&case["predicate"])?;
        let sort = case["sort"].as_str().ok_or("sort")?;
        let offset = usize::try_from(case["offset"].as_u64().ok_or("offset")?)?;
        verify(&sqlite_page(&db, &q, sort, offset)?, case)?;
        verify(&vortex_page(&session, &file, &q, sort, offset).await?, case)?;
        let mut v = Vec::new();
        let mut s = Vec::new();
        for pair in 0..5 {
            for engine in if pair % 2 == 0 { [0, 1] } else { [1, 0] } {
                let t = Instant::now();
                let a = if engine == 0 {
                    sqlite_page(&db, &q, sort, offset)?
                } else {
                    vortex_page(&session, &file, &q, sort, offset).await?
                };
                let ns = t.elapsed().as_nanos() as u64;
                verify(&a, case)?;
                if engine == 0 {
                    s.push(ns);
                } else {
                    v.push(ns);
                }
            }
        }
        report["queries"][name] = json!({"exact_total":case["exact_total"],"page_sha256":case["page_sha256"],"sqlite_ns":s,"vortex_ns":v});
        std::fs::write(out, serde_json::to_vec_pretty(&report)?)?;
    }
    Ok(())
}
