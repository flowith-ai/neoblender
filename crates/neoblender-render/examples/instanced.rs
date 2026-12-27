#[cfg(target_os = "macos")]
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let number = |value: Option<String>, name: &str| -> Result<u32, String> {
        value
            .ok_or_else(|| format!("missing {name}"))?
            .parse()
            .map_err(|_| format!("invalid {name}"))
    };
    let first = args.next().ok_or("expected a snapshot or --precompile")?;
    let result = if first == "--precompile" {
        let dir = args.next().ok_or("missing snapshot")?;
        let spp = number(args.next(), "samples")?;
        if args.next().is_some() {
            return Err("unexpected precompile argument".into());
        }
        neoblender_render::huge::instanced::precompile(std::path::Path::new(&dir), spp)?
    } else {
        let samples = number(args.next(), "samples")?;
        let seed = number(args.next(), "seed")?;
        let runs = number(args.next(), "runs")?;
        let tag = args.next().ok_or("missing output")?;
        neoblender_render::huge::instanced::render(std::path::Path::new(&first), samples, seed, runs, &tag)?
    };
    println!("RESULT {result}");
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {
    panic!("Metal required")
}
