//! Headless addon list, no network:
//!
//! - `cargo run -p tocsin-core --example export -- <AddOns>` prints the list
//!   Tocsin would export for that folder;
//! - `cargo run -p tocsin-core --example export -- <AddOns> <list.toml>`
//!   prints what importing that list there would do.

use std::path::PathBuf;

use tocsin_core::import::{Plan, Step};
use tocsin_core::{checker, export, Library, Manifest};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let dir = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("usage: export <path to Interface/AddOns> [list.toml]"))?;
    let manifest = Manifest::default_path()
        .map(|p| Manifest::load(&p))
        .transpose()?
        .unwrap_or_default();
    let lib = Library::load(&dir, &manifest)?;

    let Some(list) = args.next() else {
        let list = export::build(&lib.addons, &manifest, lib.client.flavor);
        print!("{}", export::to_text(&list)?);
        return Ok(());
    };

    let parsed = export::read(&list)?;
    let plan = Plan::new(parsed, &lib.addons, &checker::credentials(&manifest));
    if let Some(game) = plan.other_game(lib.client.flavor) {
        println!(
            "!! made on {}, importing into {}",
            game.label(),
            lib.client.flavor.label()
        );
    }
    for item in &plan.items {
        let detail = match &item.step {
            Step::Install(source) => source.provider().to_string(),
            Step::ByHand(Some(url)) => url.clone(),
            _ => String::new(),
        };
        println!("{:<32} {:<18} {detail}", item.entry.folder, item.step.label());
        for (member, own) in &item.members {
            let from = own.as_ref().map_or("with it", |s| s.provider());
            println!("  └ {member:<28} {from}");
        }
    }
    for r in &plan.rejected {
        println!(
            "{:<32} rejected: {}",
            r.folder.as_deref().unwrap_or("?"),
            r.reason
        );
    }
    let c = plan.counts();
    println!(
        "\n{} to install · {} by hand · {} already installed · {} rejected",
        c.install, c.by_hand, c.present, c.rejected
    );
    Ok(())
}
