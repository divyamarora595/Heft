mod load;
mod measure;

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

const USAGE: &str = "heft: find icons whose stroke weight does not match the rest of the set

usage: heft [options] PATH...

PATH can be an SVG or PNG file, a folder of them, or a TTF/OTF icon font.

  --tolerance N   flag icons more than N percent from the set median (default 10)
  --all           list every icon, not only the flagged ones
  --json FILE     write every measurement as JSON
  --html FILE     write a report page
  --no-fail       exit 0 even when icons are flagged

Strokes are given in pixels at a 24 px icon size. Exit code 1 means icons were flagged.
";

pub struct Icon {
    name: String,
    w: measure::Weight,
    rel: f64,
    flag: bool,
    thumb: Vec<u8>,
}

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut opt = (10.0, false, None::<String>, None::<String>, false);
    let mut paths = vec![];
    while !args.is_empty() {
        let a = args.remove(0);
        let mut val = || -> Result<String> { (!args.is_empty()).then(|| args.remove(0)).context(format!("{a} needs a value")) };
        match a.as_str() {
            "--tolerance" => opt.0 = val()?.trim_end_matches('%').parse().context("--tolerance takes a number")?,
            "--all" => opt.1 = true,
            "--json" => opt.2 = Some(val()?),
            "--html" => opt.3 = Some(val()?),
            "--no-fail" => opt.4 = true,
            "-h" | "--help" => return Ok(print!("{USAGE}")),
            "-V" | "--version" => return Ok(println!("heft {}", env!("CARGO_PKG_VERSION"))),
            _ => paths.push(PathBuf::from(a)),
        }
    }
    let (tol, all, json, html, no_fail) = opt;
    if paths.is_empty() {
        eprint!("{USAGE}");
        std::process::exit(2);
    }

    let mut icons = vec![];
    for p in &paths {
        collect(p, &mut icons)?;
    }
    if icons.is_empty() {
        anyhow::bail!("no icons found in {}", paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
    }
    let median = measure::median(&mut icons.iter().map(|i| i.w.stroke).collect::<Vec<_>>()).unwrap();
    for i in &mut icons {
        i.rel = (i.w.stroke - median) / median;
        i.flag = i.rel.abs() * 100.0 > tol;
    }
    let flagged = icons.iter().filter(|i| i.flag).count();

    println!("{} icons, median stroke {median:.2} px at 24, tolerance {tol}%", icons.len());
    let mut shown: Vec<&Icon> = icons.iter().filter(|i| all || i.flag).collect();
    shown.sort_by(|a, b| b.rel.abs().total_cmp(&a.rel.abs()));
    for i in shown {
        println!("{:>6.2}  {:>+5.0}%  ink {:>4.1}%  {}{}", i.w.stroke, i.rel * 100.0, i.w.ink * 100.0, i.name, if i.flag { "  flagged" } else { "" });
    }
    println!("{flagged} flagged");

    if let Some(f) = json {
        std::fs::write(&f, to_json(&icons, median, tol, false)).with_context(|| f.clone())?;
    }
    if let Some(f) = html {
        let page = include_str!("report.html").replace("/*DATA*/null", &to_json(&icons, median, tol, true));
        std::fs::write(&f, page).with_context(|| f.clone())?;
    }
    std::process::exit(if flagged > 0 && !no_fail { 1 } else { 0 });
}

fn collect(p: &Path, out: &mut Vec<Icon>) -> Result<()> {
    let mut files = vec![];
    list(p, &mut files)?;
    // Each worker loads and measures one file at a time, so only a few rasters are in memory at once.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let found: Vec<Vec<(usize, Icon)>> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut got = vec![];
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(f) = files.get(i) else { return got };
                        got.extend(measure_file(f).into_iter().map(|icon| (i, icon)));
                    }
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let mut found: Vec<(usize, Icon)> = found.into_iter().flatten().collect();
    found.sort_by_key(|(i, _)| *i); // stable order for fonts and files alike
    out.extend(found.into_iter().map(|(_, icon)| icon));
    Ok(())
}

fn list(p: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !p.is_dir() {
        files.push(p.to_path_buf());
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(p)?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for e in entries {
        if e.is_dir() || matches!(ext(&e).as_str(), "svg" | "png" | "ttf" | "otf") {
            list(&e, files)?;
        }
    }
    Ok(())
}

fn measure_file(p: &Path) -> Vec<Icon> {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let data = match std::fs::read(p) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("heft: {}: {e}, skipped", p.display());
            return vec![];
        }
    };
    let rasters = match ext(p).as_str() {
        "png" => vec![(name, load::png(&data))],
        "ttf" | "otf" => match load::font(data) {
            Ok(g) => g.into_iter().map(|(n, r)| (format!("{name} {n}"), Ok(r))).collect(),
            Err(e) => vec![(name, Err(e))],
        },
        _ => vec![(name, load::svg(&data))],
    };
    let mut out = vec![];
    for (name, r) in rasters {
        match r {
            Ok(r) => match measure::measure(&r.0, r.1, r.2) {
                Some(w) if w.samples == 0 => eprintln!("heft: {name} is only dots, no stroke to measure, skipped"),
                Some(w) => out.push(Icon { name, w, rel: 0.0, flag: false, thumb: load::thumb(&r) }),
                None => eprintln!("heft: {name} has no ink, skipped"),
            },
            Err(e) => eprintln!("heft: {name}: {e}, skipped"),
        }
    }
    out
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn to_json(icons: &[Icon], median: f64, tol: f64, thumbs: bool) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let rows: Vec<String> = icons
        .iter()
        .map(|i| {
            let t = if thumbs { format!(",\"thumb\":\"{}\"", base64(&i.thumb)) } else { String::new() };
            format!(
                "{{\"name\":\"{}\",\"stroke\":{:.3},\"ink\":{:.4},\"rel\":{:.4},\"flag\":{},\"samples\":{}{t}}}",
                esc(&i.name), i.w.stroke, i.w.ink, i.rel, i.flag, i.w.samples
            )
        })
        .collect();
    format!("{{\"median\":{median:.3},\"tolerance\":{tol},\"icons\":[\n{}\n]}}\n", rows.join(",\n"))
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_thin_icon_is_flagged() {
        let dir = std::env::temp_dir().join(format!("heft-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bodies = ["M4 12h16", "M12 4v16", "M5 5l14 14", "M5 19L19 5", "M4 8h16M4 16h16", "M8 4v16M16 4v16"];
        for (i, b) in bodies.iter().enumerate() {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2"><path d="{b}"/><circle cx="12" cy="12" r="9"/></svg>"#);
            std::fs::write(dir.join(format!("set-{i}.svg")), svg).unwrap();
        }
        std::fs::write(dir.join("foreign.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.5"><path d="M4 12h16"/><circle cx="12" cy="12" r="9"/></svg>"#).unwrap();
        let mut icons = vec![];
        collect(&dir, &mut icons).unwrap();
        let median = measure::median(&mut icons.iter().map(|i| i.w.stroke).collect::<Vec<_>>()).unwrap();
        let flagged: Vec<&str> = icons.iter().filter(|i| ((i.w.stroke - median) / median).abs() > 0.10).map(|i| i.name.as_str()).collect();
        assert_eq!(flagged, vec!["foreign.svg"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn base64_known() {
        assert_eq!(base64(b"heft"), "aGVmdA==");
        assert_eq!(base64(b"abc"), "YWJj");
    }
}
