//! Brendan Gregg's collapsed/folded stacks (`perf script | stackcollapse-perf.pl`,
//! `inferno-collapse-*`, py-spy `--format raw`): `a;b;c 123` per line.

use flamegraph_format::{Builder, Profile};

pub fn parse(text: &str, sample_ns: u64) -> Result<Profile, String> {
    let mut b = Builder::new("");
    let mut any = false;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (stack, count) = line
            .rsplit_once(' ')
            .ok_or_else(|| format!("line {}: expected '<stack> <count>'", i + 1))?;
        let count: f64 = count.parse().map_err(|_| format!("line {}: bad count '{count}'", i + 1))?;
        let frames: Vec<&str> = stack.split(';').filter(|f| !f.is_empty()).collect();
        if frames.is_empty() || count <= 0.0 {
            continue;
        }
        b.add_stack(&frames, (count * sample_ns as f64).round() as u64, count.round().max(1.0) as u64);
        any = true;
    }
    if !any {
        return Err("no stacks found (expected lines like 'main;foo;bar 12')".into());
    }
    Ok(b.finish())
}

#[cfg(test)]
mod tests {
    #[test]
    fn folds() {
        let p = super::parse("main;a 3\nmain;b 1\n# comment\nmain;a;c 2\n", 1000).unwrap();
        assert_eq!(p.total_time(), 6000);
        assert_eq!(p.total_steps(), 6);
        let main = p.children(0).next().unwrap();
        let a = p.children(main).next().unwrap();
        assert_eq!((p.name(a), p.nodes[a].time, p.self_time(a)), ("a", 5000, 3000));
    }
}
