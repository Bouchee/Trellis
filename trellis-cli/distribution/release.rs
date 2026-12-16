//! Build with the signer before supplying release credentials.
mod assets;
use std::{env, path::Path, process::Command};

fn main() -> assets::Result<()> {
    let [source, output, tag, commit]: [String; 4] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "Expected SOURCE OUTPUT TAG COMMIT")?;
    let signer = env::current_exe()?.with_file_name(format!("sign{}", env::consts::EXE_SUFFIX));
    assets::check_identity(&mut Command::new(&signer), &commit)?;
    assets::assemble(
        Path::new(&source),
        Path::new(&output),
        &tag,
        &commit,
        &mut Command::new(signer),
    )
}
