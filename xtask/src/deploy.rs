//! `cargo xtask deploy`: build and install into larp's folder.

use crate::Options;
use crate::install;

pub fn run(options: &Options<'_>) -> Result<(), String> {
    let larp = options.path("--larp", "Larp");
    if !larp.join("bin").join("larp.exe").is_file() {
        return Err(format!(
            "{}: no bin\\larp.exe there (pass larp's folder with --larp)",
            larp.display()
        ));
    }
    let proxy = install::proxy(options)?;

    // Another mod may already use this way in. Its file is not ours to replace.
    let slot = larp.join("bin").join(format!("{proxy}.dll"));
    if slot.exists() && !install::is_loader(&slot)? {
        return Err(format!(
            "{} is another program's DLL (a different mod's loader?). Move it away, or use the other --proxy",
            slot.display()
        ));
    }

    let built = install::build(proxy)?;
    let installed = install::install(&built, &larp, proxy)
        .map_err(|error| format!("{error} (is the game still running?)"))?;
    println!("installed {}", installed.loader.display());
    println!("installed {}", installed.scripthook.display());
    println!(
        "Start the game as usual. The scripthook reports in vi_scripthook.log beside its DLL."
    );
    println!("To remove it, delete the two installed files.");
    Ok(())
}
