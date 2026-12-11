//! Check caller text in the ordering module while resolving its imports on disk.
use villanelle_v2::surface;

pub const ENTRY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/library/ordering.rails");

pub fn elaborate(source: &str) -> Result<surface::Elaborated, surface::Error> {
    surface::elaborate_with_files(ENTRY, &mut |path| {
        if path == ENTRY {
            Ok(source.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
}
