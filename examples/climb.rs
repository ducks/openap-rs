use openap_rs::{Climb, Database};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = args.next().ok_or("usage: climb <openap/data> [aircraft]")?;
    let aircraft = args.next().unwrap_or_else(|| "A320".to_owned());
    let db = Database::open(root)?;
    let wrap = db.wrap(&aircraft)?;
    let climb = Climb::from_wrap(&wrap, 1.0, None)?;
    println!("{climb:#?}");
    Ok(())
}
